// WebRTC service for remote sessions

import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:web_socket_channel/web_socket_channel.dart';
import 'device_service.dart';

class ConnectionQuality {
  final int latencyMs;
  final int packetLoss;
  final int bitrate;
  final String status;

  const ConnectionQuality({
    this.latencyMs = 0,
    this.packetLoss = 0,
    this.bitrate = 0,
    this.status = 'unknown',
  });

  bool get isGood => latencyMs < 50 && packetLoss < 2;
  bool get isFair => latencyMs < 100 && packetLoss < 5;
  bool get isPoor => !isGood && !isFair;
}

enum SessionState {
  disconnected,
  connecting,
  signaling,
  connected,
  reconnecting,
  failed,
}

class WebRTCSession {
  final String hostDeviceId;
  final String signalingUrl;
  final DeviceService deviceService;

  String? _clientId;
  RTCPeerConnection? _peerConnection;
  RTCVideoRenderer? _remoteRenderer;
  RTCDataChannel? _dataChannel;
  RTCDataChannel? _videoChannel;
  WebSocketChannel? _signaling;

  SessionState _state = SessionState.disconnected;
  final _stateController = StreamController<SessionState>.broadcast();
  final _qualityController = StreamController<ConnectionQuality>.broadcast();
  final _jpegFrameController = StreamController<Uint8List>.broadcast();

  Timer? _statsTimer;
  bool _useRelay = false;
  bool _connectInProgress = false;

  WebRTCSession({
    required this.hostDeviceId,
    required this.deviceService,
    String? signalingUrl,
  }) : signalingUrl = signalingUrl ?? ServerConfig.signalingBaseUrl;

  String get clientId => _clientId ?? 'mobile-pending';

  Stream<SessionState> get stateStream => _stateController.stream;
  Stream<ConnectionQuality> get qualityStream => _qualityController.stream;
  Stream<Uint8List> get jpegFrameStream => _jpegFrameController.stream;
  SessionState get state => _state;
  RTCVideoRenderer? get remoteRenderer => _remoteRenderer;

  Stream<SessionState> watchState() {
    return Stream<SessionState>.multi((controller) {
      controller.add(_state);
      final sub = _stateController.stream.listen(
        controller.add,
        onError: controller.addError,
        onDone: controller.close,
      );
      controller.onCancel = () => sub.cancel();
    });
  }

  void _markConnected() {
    if (_state == SessionState.connected) return;
    _setState(SessionState.connected);
    _startStatsCollection();
  }

  void _setState(SessionState newState) {
    _state = newState;
    _stateController.add(newState);
  }

  Future<void> initialize() async {
    _remoteRenderer = RTCVideoRenderer();
    await _remoteRenderer!.initialize();
  }

  Future<void> connect() async {
    if (_state == SessionState.connected && _peerConnection != null) return;
    if (_connectInProgress) return;
    _connectInProgress = true;

    try {
      if (_remoteRenderer == null) {
        await initialize();
      }
      await _teardownPeerConnection();
      _clientId = await deviceService.getOrCreateClientId();
      _setState(SessionState.connecting);

      _signaling = WebSocketChannel.connect(
        Uri.parse('$signalingUrl/$_clientId'),
      );

      _setState(SessionState.signaling);

      final config = <String, dynamic>{
        'iceServers': [
          {'urls': 'stun:stun.l.google.com:19302'},
          {'urls': 'stun:stun1.l.google.com:19302'},
        ],
        'sdpSemantics': 'unified-plan',
      };

      _peerConnection = await createPeerConnection(config);

      _peerConnection!.onIceCandidate = (candidate) {
        _sendSignalingMessage({
          'type': 'ice-candidate',
          'payload': candidate.toMap(),
        });
      };

      _peerConnection!.onTrack = (event) {
        if (event.track.kind == 'video') {
          _remoteRenderer!.srcObject = event.streams[0];
          _markConnected();
        }
      };

      _peerConnection!.onDataChannel = (channel) {
        if (channel.label == 'input' || (channel.label?.isEmpty ?? true)) {
          _dataChannel = channel;
          _setupDataChannel();
        } else if (channel.label == 'nexus-video') {
          _attachVideoChannel(channel);
        }
      };

      _peerConnection!.onConnectionState = (state) {
        switch (state) {
          case RTCPeerConnectionState.RTCPeerConnectionStateConnected:
            _markConnected();
            break;
          case RTCPeerConnectionState.RTCPeerConnectionStateDisconnected:
            _setState(SessionState.reconnecting);
            break;
          case RTCPeerConnectionState.RTCPeerConnectionStateFailed:
            _tryRelayFallback();
            break;
          default:
            break;
        }
      };

      _signaling!.stream.listen(
        (message) => _handleSignalingMessage(jsonDecode(message as String)),
        onError: (_) => _setState(SessionState.failed),
      );

      _dataChannel = await _peerConnection!.createDataChannel(
        'input',
        RTCDataChannelInit()..ordered = true,
      );
      _setupDataChannel();

      // Offerer-owned video channel — reliably negotiated on iOS WebRTC.
      _videoChannel = await _peerConnection!.createDataChannel(
        'nexus-video',
        RTCDataChannelInit()..ordered = true,
      );
      _attachVideoChannel(_videoChannel!);

      _peerConnection!.onIceConnectionState = (state) {
        if (state == RTCIceConnectionState.RTCIceConnectionStateConnected ||
            state == RTCIceConnectionState.RTCIceConnectionStateCompleted) {
          _markConnected();
        }
      };

      final offer = await _peerConnection!.createOffer({
        'offerToReceiveVideo': true,
        'offerToReceiveAudio': false,
      });

      await _peerConnection!.setLocalDescription(offer);

      _sendSignalingMessage({
        'type': 'offer',
        'payload': offer.toMap(),
      });
    } catch (e) {
      _setState(SessionState.failed);
      rethrow;
    } finally {
      _connectInProgress = false;
    }
  }

  Future<void> _teardownPeerConnection() async {
    _statsTimer?.cancel();
    _statsTimer = null;
    await _dataChannel?.close();
    await _videoChannel?.close();
    await _peerConnection?.close();
    _dataChannel = null;
    _videoChannel = null;
    _peerConnection = null;
  }

  Future<void> _tryRelayFallback() async {
    if (_useRelay) {
      _setState(SessionState.failed);
      return;
    }

    final tokenData = await deviceService.requestRelayToken(
      clientId,
      'mobile-client',
    );
    if (tokenData == null) {
      _setState(SessionState.failed);
      return;
    }

    _useRelay = true;
    _setState(SessionState.reconnecting);
    await disconnect();
    await connect();
  }

  Future<void> _handleSignalingMessage(Map<String, dynamic> message) async {
    final type = message['type'] as String;
    final payload = message['payload'];

    switch (type) {
      case 'answer':
        final answer = RTCSessionDescription(
          payload['sdp'] as String,
          payload['type'] as String,
        );
        await _peerConnection!.setRemoteDescription(answer);
        break;
      case 'ice-candidate':
        final candidate = RTCIceCandidate(
          payload['candidate'] as String?,
          payload['sdpMid'] as String?,
          payload['sdpMLineIndex'] as int?,
        );
        await _peerConnection!.addCandidate(candidate);
        break;
    }
  }

  void _sendSignalingMessage(Map<String, dynamic> message) {
    message['to'] = hostDeviceId;
    _signaling?.sink.add(jsonEncode(message));
  }

  void _setupDataChannel() {
    _dataChannel?.onMessage = (message) {};
  }

  void _attachVideoChannel(RTCDataChannel channel) {
    _videoChannel = channel;
    channel.onMessage = (message) {
      if (message.isBinary) {
        _jpegFrameController.add(message.binary);
        _markConnected();
      }
    };
  }

  void _startStatsCollection() {
    _statsTimer = Timer.periodic(const Duration(seconds: 2), (_) async {
      if (_peerConnection == null) return;

      try {
        final stats = await _peerConnection!.getStats();
        var latency = 0;
        var packetLoss = 0;
        var bitrate = 0;

        for (final report in stats) {
          if (report.type == 'candidate-pair' &&
              report.values['state'] == 'succeeded') {
            final rtt = report.values['currentRoundTripTime'];
            if (rtt != null) latency = (rtt * 1000).round();
          }
          if (report.type == 'inbound-rtp' && report.values['kind'] == 'video') {
            packetLoss = report.values['packetsLost'] ?? 0;
            bitrate = (report.values['bytesReceived'] ?? 0) ~/ 1024;
          }
        }

        _qualityController.add(ConnectionQuality(
          latencyMs: latency,
          packetLoss: packetLoss,
          bitrate: bitrate,
          status: latency < 50 ? 'excellent' : (latency < 100 ? 'good' : 'poor'),
        ));
      } catch (_) {}
    });
  }

  void sendMouseMove(double x, double y, {bool relative = false}) {
    _sendInputEvent({
      'type': 'mouse_move',
      'x': x.toInt(),
      'y': y.toInt(),
      'relative': relative,
    });
  }

  void sendMouseClick(String button, bool down) {
    _sendInputEvent({
      'type': down ? 'mouse_down' : 'mouse_up',
      'button': button,
    });
  }

  void sendScroll(double deltaX, double deltaY) {
    _sendInputEvent({
      'type': 'mouse_scroll',
      'delta_x': deltaX.toInt(),
      'delta_y': deltaY.toInt(),
    });
  }

  void sendKeyEvent(
    String key,
    bool down, {
    bool ctrl = false,
    bool alt = false,
    bool shift = false,
    bool meta = false,
  }) {
    _sendInputEvent({
      'type': down ? 'key_down' : 'key_up',
      'key': key,
      'modifiers': {
        'ctrl': ctrl,
        'alt': alt,
        'shift': shift,
        'meta': meta,
      },
    });
  }

  void sendText(String text) {
    _sendInputEvent({'type': 'type_text', 'text': text});
  }

  void _sendInputEvent(Map<String, dynamic> event) {
    if (_dataChannel?.state == RTCDataChannelState.RTCDataChannelOpen) {
      _dataChannel!.send(RTCDataChannelMessage(jsonEncode(event)));
    }
  }

  Future<void> disconnect() async {
    _connectInProgress = false;
    _statsTimer?.cancel();
    _statsTimer = null;
    await _dataChannel?.close();
    await _videoChannel?.close();
    await _peerConnection?.close();
    await _signaling?.sink.close();

    _peerConnection = null;
    _dataChannel = null;
    _videoChannel = null;
    _signaling = null;

    _setState(SessionState.disconnected);
  }

  Future<void> disposeSession() async {
    await disconnect();
    await _remoteRenderer?.dispose();
    _remoteRenderer = null;
  }

  void dispose() {
    _stateController.close();
    _qualityController.close();
    _jpegFrameController.close();
    disposeSession();
  }
}

final webRTCSessionProvider =
    Provider.family<WebRTCSession, String>((ref, hostDeviceId) {
  final deviceService = ref.read(deviceServiceProvider);
  final session = WebRTCSession(
    hostDeviceId: hostDeviceId,
    deviceService: deviceService,
  );
  ref.onDispose(() => session.dispose());
  return session;
});

final sessionStateProvider =
    StreamProvider.family<SessionState, String>((ref, hostDeviceId) {
  final session = ref.watch(webRTCSessionProvider(hostDeviceId));
  return session.watchState();
});

final connectionQualityProvider =
    StreamProvider.family<ConnectionQuality, String>((ref, hostDeviceId) {
  final session = ref.watch(webRTCSessionProvider(hostDeviceId));
  return session.qualityStream;
});

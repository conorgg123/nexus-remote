// WebRTC service for remote sessions

import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';
import 'package:flutter/foundation.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:web_socket_channel/web_socket_channel.dart';
import 'device_service.dart' hide ServerConfig;
import '../providers/server_config_provider.dart';
import '../providers/theme_provider.dart';
import '../models/monitor.dart';
import '../models/remote_window.dart';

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

class SessionConnectOptions {
  final String preferredTransport;
  final bool useNearestRelay;
  final int targetFps;
  final String colorDepth;
  final bool adjustForNetwork;
  final int bandwidthLimitMbps;
  final String streamResolution;

  const SessionConnectOptions({
    this.preferredTransport = 'auto',
    this.useNearestRelay = true,
    this.targetFps = 60,
    this.colorDepth = 'high',
    this.adjustForNetwork = true,
    this.bandwidthLimitMbps = 20,
    this.streamResolution = 'balanced',
  });

  factory SessionConnectOptions.fromSettings(AppSettings settings) {
    return SessionConnectOptions(
      preferredTransport: settings.preferredTransport,
      useNearestRelay: settings.useNearestRelay,
      targetFps: settings.targetFps,
      colorDepth: settings.colorDepth,
      adjustForNetwork: settings.adjustForNetwork,
      bandwidthLimitMbps: settings.bandwidthLimitMbps,
      streamResolution: settings.streamResolution,
    );
  }
}

class WebRTCSession {
  final String hostDeviceId;
  final String clientId;
  final String signalingUrl;
  final DeviceService deviceService;
  SessionConnectOptions _connectOptions;

  RTCPeerConnection? _peerConnection;
  RTCVideoRenderer? _remoteRenderer;
  RTCDataChannel? _dataChannel;
  RTCDataChannel? _videoChannel;
  WebSocketChannel? _signaling;
  StreamSubscription? _signalingSub;

  SessionState _state = SessionState.disconnected;
  String? _failureReason;
  final _stateController = StreamController<SessionState>.broadcast();
  final _qualityController = StreamController<ConnectionQuality>.broadcast();
  final _jpegFrameController = StreamController<Uint8List>.broadcast();

  Timer? _statsTimer;
  Timer? _answerTimeout;
  Timer? _disconnectedRecoveryTimer;
  List<Map<String, dynamic>> _iceServers = _defaultIceServers();
  bool _connectInFlight = false;
  bool _useRelay = false;
  bool _manualDisconnect = false;
  int _reconnectAttempt = 0;
  int? _selectedMonitor;
  static const _maxReconnectAttempts = 10;
  final List<Map<String, dynamic>> _pendingInputEvents = [];
  final List<RTCIceCandidate> _pendingRemoteCandidates = [];
  bool _remoteDescriptionSet = false;

  final _reconnectController = StreamController<int>.broadcast();

  final _monitorsController = StreamController<List<RemoteMonitor>>.broadcast();
  final _hostClipboardController = StreamController<String>.broadcast();
  final _windowsController = StreamController<List<RemoteWindow>>.broadcast();
  final _hostErrorController = StreamController<String>.broadcast();
  final _debugLogController = StreamController<String>.broadcast();
  final List<String> _debugLogLines = [];
  static const _maxDebugLogLines = 80;

  WebRTCSession({
    required this.hostDeviceId,
    required this.clientId,
    required this.deviceService,
    SessionConnectOptions? connectOptions,
    String? signalingUrl,
  })  : _connectOptions = connectOptions ?? const SessionConnectOptions(),
        signalingUrl = signalingUrl ?? ServerConfig.signalingBaseUrl;

  static List<Map<String, dynamic>> _defaultIceServers() => [
        {'urls': 'stun:stun.l.google.com:19302'},
        {'urls': 'stun:stun1.l.google.com:19302'},
      ];

  Stream<SessionState> get stateStream => _stateController.stream;
  Stream<ConnectionQuality> get qualityStream => _qualityController.stream;
  Stream<Uint8List> get jpegFrameStream => _jpegFrameController.stream;
  Stream<List<RemoteMonitor>> get monitorsStream => _monitorsController.stream;
  Stream<String> get hostClipboardStream => _hostClipboardController.stream;
  Stream<List<RemoteWindow>> get windowsStream => _windowsController.stream;
  Stream<String> get hostErrorStream => _hostErrorController.stream;
  Stream<String> get debugLogStream => _debugLogController.stream;
  List<String> get debugLogLines => List.unmodifiable(_debugLogLines);
  Stream<int> get reconnectAttemptStream => _reconnectController.stream;
  SessionState get state => _state;
  int get reconnectAttempt => _reconnectAttempt;
  int get maxReconnectAttempts => _maxReconnectAttempts;
  int? get selectedMonitorIndex => _selectedMonitor;
  String? get failureReason => _failureReason;
  RTCVideoRenderer? get remoteRenderer => _remoteRenderer;

  void _setState(SessionState newState, {String? reason}) {
    _state = newState;
    if (reason != null) _failureReason = reason;
    _logDebug('state → ${newState.name}${reason != null ? ' ($reason)' : ''}');
    _stateController.add(newState);
  }

  void _logDebug(String message) {
    final stamp = DateTime.now().toIso8601String().substring(11, 19);
    final line = '$stamp $message';
    _debugLogLines.add(line);
    if (_debugLogLines.length > _maxDebugLogLines) {
      _debugLogLines.removeAt(0);
    }
    if (!_debugLogController.isClosed) {
      _debugLogController.add(line);
    }
    if (kDebugMode) {
      debugPrint('[nexus] $line');
    }
  }

  void _markPeerConnected() {
    if (_state == SessionState.connected) return;
    _answerTimeout?.cancel();
    _reconnectAttempt = 0;
    _setState(SessionState.connected);
    _startStatsCollection();
    _pushSessionPreferences();
  }

  Future<void> initialize() async {
    if (_remoteRenderer != null) return;
    _remoteRenderer = RTCVideoRenderer();
    await _remoteRenderer!.initialize();
  }

  Future<void> connect({
    bool afterRelay = false,
    SessionConnectOptions? options,
  }) async {
    if (_connectInFlight) return;
    if (clientId.isEmpty || clientId == 'mobile-pending') {
      throw StateError('Mobile client ID not ready');
    }
    if (options != null) {
      _connectOptions = options;
    }

    if (_connectOptions.preferredTransport == 'relay' &&
        !afterRelay &&
        !_useRelay) {
      final ok = await _tryRelayFallback();
      if (ok) return;
    }

    _connectInFlight = true;
    _failureReason = null;
    _remoteDescriptionSet = false;
    _pendingRemoteCandidates.clear();
    _setState(SessionState.connecting);
    await _tearDownPeer();

    try {
      _signaling = WebSocketChannel.connect(
        Uri.parse('$signalingUrl/$clientId'),
      );

      _setState(SessionState.signaling);

      _peerConnection = await createPeerConnection(<String, dynamic>{
        'iceServers': _iceServers,
        'sdpSemantics': 'unified-plan',
      });

      _peerConnection!.onIceCandidate = (candidate) {
        if (candidate.candidate == null || candidate.candidate!.isEmpty) return;
        _sendSignalingMessage({
          'type': 'ice-candidate',
          'payload': candidate.toMap(),
        });
      };

      _peerConnection!.onTrack = (event) {
        if (event.track.kind == 'video' && event.streams.isNotEmpty) {
          _remoteRenderer?.srcObject = event.streams[0];
        }
      };

      _peerConnection!.onDataChannel = (channel) {
        if (channel.label == 'input' || (channel.label?.isEmpty ?? true)) {
          _dataChannel = channel;
          _wireDataChannel(channel);
        } else if (channel.label == 'nexus-video') {
          _attachVideoChannel(channel);
        }
      };

      _peerConnection!.onIceConnectionState = (state) {
        if (state == RTCIceConnectionState.RTCIceConnectionStateConnected ||
            state == RTCIceConnectionState.RTCIceConnectionStateCompleted) {
          _markPeerConnected();
        }
      };

      _peerConnection!.onConnectionState = (state) {
        _logDebug('peerConnection → ${state.name}');
        switch (state) {
          case RTCPeerConnectionState.RTCPeerConnectionStateConnected:
            // Cancel any pending recovery — we're back.
            _disconnectedRecoveryTimer?.cancel();
            _disconnectedRecoveryTimer = null;
            _markPeerConnected();
            break;
          case RTCPeerConnectionState.RTCPeerConnectionStateDisconnected:
            // ICE Disconnected is often transient. While waiting for the host's
            // nexus-video data channel (delivered in the answer SDP), allow extra
            // time before tearing down and reconnecting.
            final waitingForVideo = _videoChannel == null;
            final graceSeconds = waitingForVideo ? 45 : 15;
            _logDebug(
              'ICE disconnected — waiting ${graceSeconds}s before reconnect',
            );
            _disconnectedRecoveryTimer?.cancel();
            _disconnectedRecoveryTimer = Timer(
              Duration(seconds: graceSeconds),
              () {
                if (_peerConnection?.connectionState ==
                    RTCPeerConnectionState.RTCPeerConnectionStateConnected) {
                  return;
                }
                unawaited(_scheduleReconnect());
              },
            );
            break;
          case RTCPeerConnectionState.RTCPeerConnectionStateFailed:
            // Failed often follows Disconnected on simulator↔LAN paths. If we
            // still haven't received nexus-video, don't tear down immediately —
            // that kills the session before the host's answer-embedded channel
            // can deliver frames (same 45s grace as Disconnected).
            _disconnectedRecoveryTimer?.cancel();
            _disconnectedRecoveryTimer = null;
            if (_videoChannel == null) {
              _logDebug(
                'ICE failed while waiting for video — grace 45s before reconnect',
              );
              _disconnectedRecoveryTimer = Timer(
                const Duration(seconds: 45),
                () {
                  if (_peerConnection?.connectionState ==
                      RTCPeerConnectionState.RTCPeerConnectionStateConnected) {
                    return;
                  }
                  if (_videoChannel != null) return;
                  unawaited(_handleConnectionFailure());
                },
              );
            } else {
              unawaited(_handleConnectionFailure());
            }
            break;
          default:
            break;
        }
      };

      _signalingSub = _signaling!.stream.listen(
        (message) {
          try {
            final decoded = jsonDecode(message as String);
            if (decoded is Map<String, dynamic>) {
              unawaited(_handleSignalingMessage(decoded));
            }
          } catch (_) {}
        },
        onError: (_) => _setState(
          SessionState.failed,
          reason: 'Signaling connection lost',
        ),
      );

      _dataChannel = await _peerConnection!.createDataChannel(
        'input',
        RTCDataChannelInit()..ordered = true,
      );
      _wireDataChannel(_dataChannel!);

      // nexus-video is created by the Windows host in its SDP answer — do not
      // create it here or SCTP in-band negotiation can miss the mobile reconnect
      // window and leave the session stuck on "Waiting for desktop video…".

      final offer = await _peerConnection!.createOffer({
        'offerToReceiveVideo': false,
        'offerToReceiveAudio': false,
      });

      await _peerConnection!.setLocalDescription(offer);

      _sendSignalingMessage({
        'type': 'offer',
        'payload': offer.toMap(),
      });

      _answerTimeout?.cancel();
      _answerTimeout = Timer(const Duration(seconds: 45), () {
        if (_state != SessionState.connected) {
          unawaited(_handleConnectionFailure(
            reason:
                'Host did not respond. Is the Windows host daemon running and online?',
          ));
        }
      });
    } catch (e) {
      _setState(SessionState.failed, reason: e.toString());
      rethrow;
    } finally {
      _connectInFlight = false;
    }
  }

  Future<void> _handleConnectionFailure({String? reason}) async {
    if (_manualDisconnect) return;

    if (!_useRelay &&
        _connectOptions.preferredTransport != 'p2p' &&
        _connectOptions.useNearestRelay) {
      final relayOk = await _tryRelayFallback();
      if (relayOk) return;
    }

    if (_reconnectAttempt < _maxReconnectAttempts) {
      await _scheduleReconnect();
      return;
    }

    _setState(
      SessionState.failed,
      reason: reason ??
          'Connection failed. Check network and rendezvous settings, then retry.',
    );
  }

  Future<bool> _tryRelayFallback() async {
    if (_useRelay || _connectOptions.preferredTransport == 'p2p') return false;

    final tokenData = await deviceService.requestRelayToken(hostDeviceId, clientId);
    if (tokenData == null) return false;

    final relayUrl = tokenData['relay_url'] as String?;
    final token = tokenData['token'] as String?;
      if (relayUrl != null && token != null) {
        final servers = [..._defaultIceServers()];
        if (relayUrl.startsWith('turn:') || relayUrl.startsWith('turns:')) {
          servers.add({
            'urls': relayUrl,
            'username': token,
            'credential': token,
          });
        }
        final stunUrls = tokenData['stun_urls'];
        if (stunUrls is List) {
          for (final url in stunUrls) {
            if (url is String && url.isNotEmpty) {
              servers.add({'urls': url});
            }
          }
        }
        _iceServers = servers;
      }

    _useRelay = true;
    _setState(SessionState.reconnecting, reason: 'Trying relay connection…');
    await connect(afterRelay: true);
    return true;
  }

  Future<void> _scheduleReconnect() async {
    if (_manualDisconnect) return;
    if (_reconnectAttempt >= _maxReconnectAttempts) {
      _setState(
        SessionState.failed,
        reason: 'Connection lost after $_maxReconnectAttempts retries',
      );
      return;
    }

    _reconnectAttempt++;
    _reconnectController.add(_reconnectAttempt);
    _setState(SessionState.reconnecting);
    final delaySeconds = (_reconnectAttempt * 2).clamp(2, 30);
    await Future<void>.delayed(Duration(seconds: delaySeconds));
    if (_manualDisconnect || _state != SessionState.reconnecting) return;
    await connect(afterRelay: _useRelay);
  }

  // NXVJ chunk reassembly buffer. Key = frame_id, value = chunks indexed by
  // chunk_index. We keep at most _maxPendingFrames in flight; older frames
  // are dropped if a chunk goes missing (single UDP-style loss is acceptable
  // for video).
  static const int _maxPendingFrames = 6;
  final Map<int, _PendingFrame> _pendingVideoFrames = {};

  void _attachVideoChannel(RTCDataChannel channel) {
    _videoChannel = channel;
    _logDebug('nexus-video channel attached (${channel.state?.name ?? 'unknown'})');
    var loggedFirstFrame = false;
    channel.onMessage = (message) {
      if (!message.isBinary) return;
      final frame = _handleVideoBinary(message.binary);
      if (frame == null) return;
      if (!loggedFirstFrame) {
        loggedFirstFrame = true;
        _logDebug('first JPEG frame (${frame.length} bytes)');
      }
      _jpegFrameController.add(frame);
      if (_state != SessionState.connected) {
        _setState(SessionState.connected);
        _startStatsCollection();
      }
    };
  }

  /// Returns a complete JPEG frame if [data] either is a legacy single-message
  /// frame or finishes assembly of a chunked NXVJ frame. Returns null when more
  /// chunks are still expected.
  Uint8List? _handleVideoBinary(Uint8List data) {
    // Legacy / single-shot path: anything not starting with NXVJ magic is
    // treated as a full JPEG (back-compat with hosts that haven't been updated).
    if (data.length < 16 ||
        data[0] != 0x4E || // 'N'
        data[1] != 0x58 || // 'X'
        data[2] != 0x56 || // 'V'
        data[3] != 0x4A) {
      // 'J'
      return data;
    }

    final frameId = (data[4] << 24) | (data[5] << 16) | (data[6] << 8) | data[7];
    final chunkIndex = (data[8] << 8) | data[9];
    final totalChunks = (data[10] << 8) | data[11];
    final payloadSize =
        (data[12] << 24) | (data[13] << 16) | (data[14] << 8) | data[15];

    if (totalChunks == 0 || payloadSize <= 0 || 16 + payloadSize > data.length) {
      return null;
    }

    // Fast path: single-chunk frame.
    if (totalChunks == 1) {
      return Uint8List.sublistView(data, 16, 16 + payloadSize);
    }

    final pending = _pendingVideoFrames.putIfAbsent(
      frameId,
      () => _PendingFrame(totalChunks),
    );
    if (chunkIndex >= pending.totalChunks ||
        pending.chunks[chunkIndex] != null) {
      return null;
    }
    pending.chunks[chunkIndex] = Uint8List.sublistView(
      data,
      16,
      16 + payloadSize,
    );
    pending.received++;

    if (pending.received != pending.totalChunks) {
      // Evict oldest pending frame if we're holding too many incomplete ones
      // (handles dropped chunks without growing memory).
      if (_pendingVideoFrames.length > _maxPendingFrames) {
        final oldest = _pendingVideoFrames.keys.reduce(
          (a, b) => a < b ? a : b,
        );
        _pendingVideoFrames.remove(oldest);
      }
      return null;
    }

    final total =
        pending.chunks.fold<int>(0, (acc, c) => acc + (c?.length ?? 0));
    final out = Uint8List(total);
    var offset = 0;
    for (var i = 0; i < pending.totalChunks; i++) {
      final c = pending.chunks[i]!;
      out.setRange(offset, offset + c.length, c);
      offset += c.length;
    }
    _pendingVideoFrames.remove(frameId);
    return out;
  }

  void _wireDataChannel(RTCDataChannel channel) {
    channel.onDataChannelState = (state) {
      if (state == RTCDataChannelState.RTCDataChannelOpen) {
        _flushPendingInputEvents();
        _pushSessionPreferences();
        requestMonitors();
        requestWindows();
      }
    };
    channel.onMessage = (message) {
      if (message.isBinary) return;
      try {
        final decoded = jsonDecode(message.text);
        if (decoded is! Map) return;
        final map = Map<String, dynamic>.from(decoded);
        final type = map['type'] as String?;
        if (type == 'monitors') {
          final raw = map['monitors'];
          if (raw is List) {
            final monitors = raw
                .whereType<Map>()
                .map((m) => RemoteMonitor.fromJson(Map<String, dynamic>.from(m)))
                .toList();
            _monitorsController.add(monitors);
            final selected = map['selected'];
            if (selected is int) _selectedMonitor = selected;
          }
        } else if (type == 'host_error') {
          final message = map['message'] as String?;
          if (message != null && message.isNotEmpty) {
            _logDebug('host_error: $message');
            _hostErrorController.add(message);
          }
        } else if (type == 'clipboard') {
          final text = map['text'] as String?;
          if (text != null) _hostClipboardController.add(text);
        } else if (type == 'windows') {
          final raw = map['windows'];
          if (raw is List) {
            final windows = raw
                .whereType<Map>()
                .map((w) => RemoteWindow.fromJson(Map<String, dynamic>.from(w)))
                .where((w) => w.hwnd != 0 && w.title.isNotEmpty)
                .toList();
            _windowsController.add(windows);
          }
        }
      } catch (_) {}
    };
  }

  void requestMonitors() {
    _sendInputEvent({'type': 'list_monitors'});
  }

  void selectMonitor(int index) {
    _selectedMonitor = index;
    _sendInputEvent({'type': 'select_monitor', 'index': index});
    _pushSessionPreferences();
  }

  void pullHostClipboard() {
    _sendInputEvent({'type': 'clipboard_get'});
  }

  void requestWindows() {
    _sendInputEvent({'type': 'list_windows'});
  }

  void focusWindow(int hwnd) {
    _sendInputEvent({'type': 'focus_window', 'hwnd': hwnd});
  }

  void sendKeyChord(
    String key, {
    bool ctrl = false,
    bool alt = false,
    bool shift = false,
    bool meta = false,
  }) {
    sendKeyEvent(key, true, ctrl: ctrl, alt: alt, shift: shift, meta: meta);
    sendKeyEvent(key, false, ctrl: ctrl, alt: alt, shift: shift, meta: meta);
  }

  void sendStartMenu() => sendKeyChord('LeftMeta');

  void sendAltTab() => sendKeyChord('Tab', alt: true);

  void sendTaskView() => sendKeyChord('Tab', meta: true);

  void sendRunDialog() => sendKeyChord('R', meta: true);

  void sendExplorer() => sendKeyChord('E', meta: true);

  void sendShowDesktop() => sendKeyChord('D', meta: true);

  void pushHostClipboard(String text) {
    _sendInputEvent({'type': 'clipboard_set', 'text': text});
  }

  void pushSessionPreferences() => _pushSessionPreferences();

  void _pushSessionPreferences() {
    final payload = <String, dynamic>{
      'type': 'session_config',
      'target_fps': _connectOptions.targetFps,
      'color_depth': _connectOptions.colorDepth,
      'bandwidth_mbps': _connectOptions.bandwidthLimitMbps,
      'adjust_for_network': _connectOptions.adjustForNetwork,
      'stream_resolution': _connectOptions.streamResolution,
      'transport': _useRelay ? 'relay' : _connectOptions.preferredTransport,
    };
    if (_selectedMonitor != null) {
      payload['monitor_index'] = _selectedMonitor;
    }
    _sendInputEvent(payload);
  }

  Future<void> _handleSignalingMessage(Map<String, dynamic> message) async {
    final type = message['type'] as String?;
    if (type == null || _peerConnection == null) return;

    final payload = _coercePayload(message['payload']);
    if (payload == null) return;

    switch (type) {
      case 'answer':
        final sdp = payload['sdp'] as String?;
        final sdpType = payload['type'] as String? ?? 'answer';
        if (sdp == null) return;
        _answerTimeout?.cancel();
        await _peerConnection!.setRemoteDescription(
          RTCSessionDescription(sdp, sdpType),
        );
        _remoteDescriptionSet = true;
        await _flushPendingRemoteCandidates();
        break;
      case 'ice-candidate':
        final candidate = payload['candidate'] as String?;
        if (candidate == null || candidate.isEmpty) return;
        final ice = RTCIceCandidate(
          candidate,
          payload['sdpMid'] as String?,
          payload['sdpMLineIndex'] as int?,
        );
        if (_remoteDescriptionSet) {
          await _peerConnection!.addCandidate(ice);
        } else {
          _pendingRemoteCandidates.add(ice);
        }
        break;
    }
  }

  Future<void> _flushPendingRemoteCandidates() async {
    if (_peerConnection == null) return;
    final pending = List<RTCIceCandidate>.from(_pendingRemoteCandidates);
    _pendingRemoteCandidates.clear();
    for (final ice in pending) {
      try {
        await _peerConnection!.addCandidate(ice);
      } catch (_) {}
    }
  }

  Map<String, dynamic>? _coercePayload(dynamic payload) {
    if (payload is Map<String, dynamic>) return payload;
    if (payload is Map) return Map<String, dynamic>.from(payload);
    if (payload is String) {
      try {
        final decoded = jsonDecode(payload);
        if (decoded is Map) return Map<String, dynamic>.from(decoded);
      } catch (_) {}
    }
    return null;
  }

  void _sendSignalingMessage(Map<String, dynamic> message) {
    message['to'] = hostDeviceId;
    _signaling?.sink.add(jsonEncode(message));
  }

  Future<void> _tearDownPeer() async {
    _answerTimeout?.cancel();
    _statsTimer?.cancel();
    _disconnectedRecoveryTimer?.cancel();
    _disconnectedRecoveryTimer = null;
    await _signalingSub?.cancel();
    _signalingSub = null;
    await _dataChannel?.close();
    await _videoChannel?.close();
    await _peerConnection?.close();
    try {
      await _signaling?.sink.close();
    } catch (_) {}
    _dataChannel = null;
    _videoChannel = null;
    _peerConnection = null;
    _signaling = null;
    _remoteDescriptionSet = false;
    _pendingRemoteCandidates.clear();
  }

  void _startStatsCollection() {
    _statsTimer?.cancel();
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

  void _flushPendingInputEvents() {
    if (_dataChannel?.state != RTCDataChannelState.RTCDataChannelOpen) {
      return;
    }
    final pending = List<Map<String, dynamic>>.from(_pendingInputEvents);
    _pendingInputEvents.clear();
    for (final event in pending) {
      _dataChannel!.send(RTCDataChannelMessage(jsonEncode(event)));
    }
  }

  void _sendInputEvent(Map<String, dynamic> event) {
    if (_dataChannel?.state == RTCDataChannelState.RTCDataChannelOpen) {
      _dataChannel!.send(RTCDataChannelMessage(jsonEncode(event)));
    } else {
      _pendingInputEvents.add(event);
    }
  }

  bool get isInputChannelOpen =>
      _dataChannel?.state == RTCDataChannelState.RTCDataChannelOpen;

  Future<void> disconnect() async {
    _manualDisconnect = true;
    await _tearDownPeer();
    if (_remoteRenderer != null) {
      await _remoteRenderer!.dispose();
      _remoteRenderer = null;
    }
    _setState(SessionState.disconnected);
  }

  void dispose() {
    _answerTimeout?.cancel();
    _statsTimer?.cancel();
    _disconnectedRecoveryTimer?.cancel();
    unawaited(_tearDownPeer());
    unawaited(_remoteRenderer?.dispose());
    _remoteRenderer = null;
    _stateController.close();
    _qualityController.close();
    _jpegFrameController.close();
    _monitorsController.close();
    _hostClipboardController.close();
    _windowsController.close();
    _hostErrorController.close();
    _debugLogController.close();
    _reconnectController.close();
    _pendingVideoFrames.clear();
  }
}

class _PendingFrame {
  _PendingFrame(this.totalChunks) : chunks = List.filled(totalChunks, null);

  final int totalChunks;
  final List<Uint8List?> chunks;
  int received = 0;
}

final webRTCSessionProvider =
    Provider.family<WebRTCSession, String>((ref, hostDeviceId) {
  final deviceService = ref.read(deviceServiceProvider);
  final clientId = ref.watch(mobileClientIdProvider).valueOrNull ?? 'mobile-pending';

  final session = WebRTCSession(
    hostDeviceId: hostDeviceId,
    clientId: clientId,
    deviceService: deviceService,
    signalingUrl: ref.read(serverEndpointsProvider).signalingBaseUrl,
  );
  ref.onDispose(() => session.dispose());
  return session;
});

final sessionStateProvider =
    StreamProvider.family<SessionState, String>((ref, hostDeviceId) {
  final session = ref.watch(webRTCSessionProvider(hostDeviceId));
  return session.stateStream;
});

final connectionQualityProvider =
    StreamProvider.family<ConnectionQuality, String>((ref, hostDeviceId) {
  final session = ref.watch(webRTCSessionProvider(hostDeviceId));
  return session.qualityStream;
});

final sessionFailureProvider = Provider.family<String?, String>((ref, hostDeviceId) {
  final session = ref.watch(webRTCSessionProvider(hostDeviceId));
  return session.failureReason;
});

final sessionReconnectAttemptProvider =
    StreamProvider.family<int, String>((ref, hostDeviceId) {
  final session = ref.watch(webRTCSessionProvider(hostDeviceId));
  return session.reconnectAttemptStream;
});

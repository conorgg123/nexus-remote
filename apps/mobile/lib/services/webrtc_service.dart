// WebRTC service for remote sessions

import 'dart:async';
import 'dart:convert';
import 'dart:ui' as ui;
import 'package:flutter/foundation.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:web_socket_channel/web_socket_channel.dart';
import 'device_service.dart';
import 'noise_service.dart';
import '../models/device.dart';
import '../models/host_frame.dart';
import '../providers/recent_devices_provider.dart';
import '../providers/server_config_provider.dart';
import '../providers/theme_provider.dart';
import '../models/monitor.dart';
import '../models/remote_window.dart';
import '../utils/adaptive_quality.dart';

String formatSasForDisplay(String sas) {
  if (sas.isEmpty) return '--';
  final sixDigits = RegExp(r'^\d{6}$');
  if (sixDigits.hasMatch(sas)) {
    return '${sas.substring(0, 3)} ${sas.substring(3)}';
  }
  return sas;
}

class ConnectionQuality {
  final int latencyMs;
  final int packetLoss;
  final int bitrate;
  final int decodedFps;
  final String resolution;
  final String renderMode;
  final String adaptiveProfile;
  final String reason;
  final String status;

  const ConnectionQuality({
    this.latencyMs = 0,
    this.packetLoss = 0,
    this.bitrate = 0,
    this.decodedFps = 0,
    this.resolution = '',
    this.renderMode = 'unknown',
    this.adaptiveProfile = 'ultra',
    this.reason = '',
    this.status = 'unknown',
  });

  bool get hasDecodedFps => decodedFps > 0;
  bool get isGood =>
      latencyMs < 50 && packetLoss < 2 && (!hasDecodedFps || decodedFps >= 50);
  bool get isFair =>
      latencyMs < 100 && packetLoss < 5 && (!hasDecodedFps || decodedFps >= 24);
  bool get isPoor => !isGood && !isFair;
}

class SessionDiagnostics {
  final SessionState sessionState;
  final String peerConnectionState;
  final String iceConnectionState;
  final String dataChannelState;
  final bool remoteTrackAttached;
  final bool renderVideo;
  final int rendererWidth;
  final int rendererHeight;
  final int inboundBytes;
  final int inboundBitrateKbps;
  final int decodedFps;
  final int latencyMs;
  final int framesDecoded;
  final int framesReceived;
  final int keyFramesDecoded;
  final int packetsLost;
  final int hostSamplesSent;
  final int hostBytesSent;
  final int hostLastSampleBytes;
  final int hostRtpPacketsSent;
  final int hostRtpBytesSent;
  final int hostRawFramesSubmitted;
  final int hostRawFramesDropped;
  final int hostRepeatedInputFrames;
  final int hostSampleFps;
  final int hostRawFps;
  final int hostDropFps;
  final int hostRepeatFps;
  final int hostEncodeBitrateKbps;
  final String hostIcePath;
  final int hostIceRttMs;
  final String hostLocalCandidate;
  final String hostRemoteCandidate;
  final int capturedFrameBytes;
  final int capturedFrameMean;
  final String capturedFrameError;
  final int fallbackFrameSequence;
  final int fallbackFrameBytes;
  final int fallbackFrameWidth;
  final int fallbackFrameHeight;
  final int dataMessagesReceived;
  final int hostFrameMessagesReceived;
  final int hostDebugMessagesReceived;
  final String lastDataMessageType;
  final String hostPipelineState;
  final String videoRenderMode;
  final String hostError;
  final bool e2eeActive;
  final String e2eeSas;
  final String e2eeState;
  final bool e2eeSasConfirmationRequired;
  final bool e2eeHostIdentityChanged;

  const SessionDiagnostics({
    this.sessionState = SessionState.disconnected,
    this.peerConnectionState = 'new',
    this.iceConnectionState = 'new',
    this.dataChannelState = 'new',
    this.remoteTrackAttached = false,
    this.renderVideo = false,
    this.rendererWidth = 0,
    this.rendererHeight = 0,
    this.inboundBytes = 0,
    this.inboundBitrateKbps = 0,
    this.decodedFps = 0,
    this.latencyMs = 0,
    this.framesDecoded = 0,
    this.framesReceived = 0,
    this.keyFramesDecoded = 0,
    this.packetsLost = 0,
    this.hostSamplesSent = 0,
    this.hostBytesSent = 0,
    this.hostLastSampleBytes = 0,
    this.hostRtpPacketsSent = 0,
    this.hostRtpBytesSent = 0,
    this.hostRawFramesSubmitted = 0,
    this.hostRawFramesDropped = 0,
    this.hostRepeatedInputFrames = 0,
    this.hostSampleFps = 0,
    this.hostRawFps = 0,
    this.hostDropFps = 0,
    this.hostRepeatFps = 0,
    this.hostEncodeBitrateKbps = 0,
    this.hostIcePath = '',
    this.hostIceRttMs = 0,
    this.hostLocalCandidate = '',
    this.hostRemoteCandidate = '',
    this.capturedFrameBytes = 0,
    this.capturedFrameMean = 0,
    this.capturedFrameError = '',
    this.fallbackFrameSequence = 0,
    this.fallbackFrameBytes = 0,
    this.fallbackFrameWidth = 0,
    this.fallbackFrameHeight = 0,
    this.dataMessagesReceived = 0,
    this.hostFrameMessagesReceived = 0,
    this.hostDebugMessagesReceived = 0,
    this.lastDataMessageType = '',
    this.hostPipelineState = '',
    this.videoRenderMode = 'placeholder',
    this.hostError = '',
    this.e2eeActive = false,
    this.e2eeSas = '',
    this.e2eeState = 'demo',
    this.e2eeSasConfirmationRequired = false,
    this.e2eeHostIdentityChanged = false,
  });

  SessionDiagnostics copyWith({
    SessionState? sessionState,
    String? peerConnectionState,
    String? iceConnectionState,
    String? dataChannelState,
    bool? remoteTrackAttached,
    bool? renderVideo,
    int? rendererWidth,
    int? rendererHeight,
    int? inboundBytes,
    int? inboundBitrateKbps,
    int? decodedFps,
    int? latencyMs,
    int? framesDecoded,
    int? framesReceived,
    int? keyFramesDecoded,
    int? packetsLost,
    int? hostSamplesSent,
    int? hostBytesSent,
    int? hostLastSampleBytes,
    int? hostRtpPacketsSent,
    int? hostRtpBytesSent,
    int? hostRawFramesSubmitted,
    int? hostRawFramesDropped,
    int? hostRepeatedInputFrames,
    int? hostSampleFps,
    int? hostRawFps,
    int? hostDropFps,
    int? hostRepeatFps,
    int? hostEncodeBitrateKbps,
    String? hostIcePath,
    int? hostIceRttMs,
    String? hostLocalCandidate,
    String? hostRemoteCandidate,
    int? capturedFrameBytes,
    int? capturedFrameMean,
    String? capturedFrameError,
    int? fallbackFrameSequence,
    int? fallbackFrameBytes,
    int? fallbackFrameWidth,
    int? fallbackFrameHeight,
    int? dataMessagesReceived,
    int? hostFrameMessagesReceived,
    int? hostDebugMessagesReceived,
    String? lastDataMessageType,
    String? hostPipelineState,
    String? videoRenderMode,
    String? hostError,
    bool? e2eeActive,
    String? e2eeSas,
    String? e2eeState,
    bool? e2eeSasConfirmationRequired,
    bool? e2eeHostIdentityChanged,
  }) {
    return SessionDiagnostics(
      sessionState: sessionState ?? this.sessionState,
      peerConnectionState: peerConnectionState ?? this.peerConnectionState,
      iceConnectionState: iceConnectionState ?? this.iceConnectionState,
      dataChannelState: dataChannelState ?? this.dataChannelState,
      remoteTrackAttached: remoteTrackAttached ?? this.remoteTrackAttached,
      renderVideo: renderVideo ?? this.renderVideo,
      rendererWidth: rendererWidth ?? this.rendererWidth,
      rendererHeight: rendererHeight ?? this.rendererHeight,
      inboundBytes: inboundBytes ?? this.inboundBytes,
      inboundBitrateKbps: inboundBitrateKbps ?? this.inboundBitrateKbps,
      decodedFps: decodedFps ?? this.decodedFps,
      latencyMs: latencyMs ?? this.latencyMs,
      framesDecoded: framesDecoded ?? this.framesDecoded,
      framesReceived: framesReceived ?? this.framesReceived,
      keyFramesDecoded: keyFramesDecoded ?? this.keyFramesDecoded,
      packetsLost: packetsLost ?? this.packetsLost,
      hostSamplesSent: hostSamplesSent ?? this.hostSamplesSent,
      hostBytesSent: hostBytesSent ?? this.hostBytesSent,
      hostLastSampleBytes: hostLastSampleBytes ?? this.hostLastSampleBytes,
      hostRtpPacketsSent: hostRtpPacketsSent ?? this.hostRtpPacketsSent,
      hostRtpBytesSent: hostRtpBytesSent ?? this.hostRtpBytesSent,
      hostRawFramesSubmitted:
          hostRawFramesSubmitted ?? this.hostRawFramesSubmitted,
      hostRawFramesDropped: hostRawFramesDropped ?? this.hostRawFramesDropped,
      hostRepeatedInputFrames:
          hostRepeatedInputFrames ?? this.hostRepeatedInputFrames,
      hostSampleFps: hostSampleFps ?? this.hostSampleFps,
      hostRawFps: hostRawFps ?? this.hostRawFps,
      hostDropFps: hostDropFps ?? this.hostDropFps,
      hostRepeatFps: hostRepeatFps ?? this.hostRepeatFps,
      hostEncodeBitrateKbps:
          hostEncodeBitrateKbps ?? this.hostEncodeBitrateKbps,
      hostIcePath: hostIcePath ?? this.hostIcePath,
      hostIceRttMs: hostIceRttMs ?? this.hostIceRttMs,
      hostLocalCandidate: hostLocalCandidate ?? this.hostLocalCandidate,
      hostRemoteCandidate: hostRemoteCandidate ?? this.hostRemoteCandidate,
      capturedFrameBytes: capturedFrameBytes ?? this.capturedFrameBytes,
      capturedFrameMean: capturedFrameMean ?? this.capturedFrameMean,
      capturedFrameError: capturedFrameError ?? this.capturedFrameError,
      fallbackFrameSequence:
          fallbackFrameSequence ?? this.fallbackFrameSequence,
      fallbackFrameBytes: fallbackFrameBytes ?? this.fallbackFrameBytes,
      fallbackFrameWidth: fallbackFrameWidth ?? this.fallbackFrameWidth,
      fallbackFrameHeight: fallbackFrameHeight ?? this.fallbackFrameHeight,
      dataMessagesReceived: dataMessagesReceived ?? this.dataMessagesReceived,
      hostFrameMessagesReceived:
          hostFrameMessagesReceived ?? this.hostFrameMessagesReceived,
      hostDebugMessagesReceived:
          hostDebugMessagesReceived ?? this.hostDebugMessagesReceived,
      lastDataMessageType: lastDataMessageType ?? this.lastDataMessageType,
      hostPipelineState: hostPipelineState ?? this.hostPipelineState,
      videoRenderMode: videoRenderMode ?? this.videoRenderMode,
      hostError: hostError ?? this.hostError,
      e2eeActive: e2eeActive ?? this.e2eeActive,
      e2eeSas: e2eeSas ?? this.e2eeSas,
      e2eeState: e2eeState ?? this.e2eeState,
      e2eeSasConfirmationRequired:
          e2eeSasConfirmationRequired ?? this.e2eeSasConfirmationRequired,
      e2eeHostIdentityChanged:
          e2eeHostIdentityChanged ?? this.e2eeHostIdentityChanged,
    );
  }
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
    this.adjustForNetwork = false,
    this.bandwidthLimitMbps = 40,
    this.streamResolution = 'high',
  });

  factory SessionConnectOptions.fromSettings(AppSettings settings) {
    return SessionConnectOptions(
      preferredTransport: settings.preferredTransport,
      useNearestRelay: settings.useNearestRelay,
      targetFps: settings.targetFps < 60 ? 60 : settings.targetFps,
      colorDepth: settings.colorDepth,
      adjustForNetwork: false,
      bandwidthLimitMbps: settings.bandwidthLimitMbps < 40
          ? 40
          : settings.bandwidthLimitMbps,
      streamResolution: 'high',
    );
  }

  SessionConnectOptions copyWith({
    int? targetFps,
    int? bandwidthLimitMbps,
    String? streamResolution,
  }) {
    return SessionConnectOptions(
      preferredTransport: preferredTransport,
      useNearestRelay: useNearestRelay,
      targetFps: targetFps ?? this.targetFps,
      colorDepth: colorDepth,
      adjustForNetwork: adjustForNetwork,
      bandwidthLimitMbps: bandwidthLimitMbps ?? this.bandwidthLimitMbps,
      streamResolution: streamResolution ?? this.streamResolution,
    );
  }
}

@visibleForTesting
List<Map<String, dynamic>>? iceServersFromRelayTokenForTest(
  Map<String, dynamic> tokenData,
) => _iceServersFromRelayToken(tokenData);

@visibleForTesting
Map<String, dynamic> peerConnectionConfigForTest({
  required List<Map<String, dynamic>> iceServers,
  required bool forceRelayOnly,
}) => _peerConnectionConfig(
  iceServers: iceServers,
  forceRelayOnly: forceRelayOnly,
);

@visibleForTesting
Uri buildSignalingUriForTest({
  required String signalingBaseUrl,
  required String clientId,
  required String? signalingToken,
}) => _buildSignalingUri(
  signalingBaseUrl: signalingBaseUrl,
  clientId: clientId,
  signalingToken: signalingToken,
);

Uri _buildSignalingUri({
  required String signalingBaseUrl,
  required String clientId,
  required String? signalingToken,
}) {
  final uri = Uri.parse('$signalingBaseUrl/$clientId');
  if (signalingToken == null || signalingToken.isEmpty) return uri;
  return uri.replace(
    queryParameters: {...uri.queryParameters, 'token': signalingToken},
  );
}

@visibleForTesting
String connectionRecoveryActionForTest({
  required bool hasPeerConnection,
  required bool manualDisconnect,
}) => _connectionRecoveryAction(
  hasPeerConnection: hasPeerConnection,
  manualDisconnect: manualDisconnect,
);

String _connectionRecoveryAction({
  required bool hasPeerConnection,
  required bool manualDisconnect,
}) {
  if (manualDisconnect) return 'none';
  return hasPeerConnection ? 'ice-restart' : 'full-reconnect';
}

Map<String, dynamic> _peerConnectionConfig({
  required List<Map<String, dynamic>> iceServers,
  required bool forceRelayOnly,
}) {
  final config = <String, dynamic>{
    'iceServers': iceServers,
    'sdpSemantics': 'unified-plan',
  };
  if (forceRelayOnly) {
    config['iceTransportPolicy'] = 'relay';
  }
  return config;
}

List<Map<String, dynamic>>? _iceServersFromRelayToken(
  Map<String, dynamic> tokenData,
) {
  final turnUrls = _relayTurnUrls(tokenData);
  final username = _stringFromFirst(tokenData, const [
    'username',
    'turn_username',
  ]);
  final credential = _stringFromFirst(tokenData, const [
    'credential',
    'turn_credential',
    'turn_password',
    'password',
  ]);

  if (turnUrls.isEmpty || username == null || credential == null) return null;

  return [
    ...WebRTCSession._defaultIceServers(),
    {'urls': turnUrls, 'username': username, 'credential': credential},
  ];
}

List<String> _relayTurnUrls(Map<String, dynamic> tokenData) {
  final urls = <String>[];
  void addUrl(Object? value) {
    if (value is String) {
      final trimmed = value.trim();
      if (trimmed.startsWith('turn:') || trimmed.startsWith('turns:')) {
        urls.add(trimmed);
      }
    } else if (value is Iterable) {
      for (final item in value) {
        addUrl(item);
      }
    }
  }

  addUrl(tokenData['urls']);
  addUrl(tokenData['turn_urls']);
  for (final key in const [
    'turn_url',
    'turn_udp_url',
    'turn_tcp_url',
    'turn_tls_url',
    'turns_url',
  ]) {
    addUrl(tokenData[key]);
  }

  return urls.toSet().toList(growable: false);
}

String? _stringFromFirst(Map<String, dynamic> data, List<String> keys) {
  for (final key in keys) {
    final value = data[key];
    if (value is String && value.trim().isNotEmpty) {
      return value.trim();
    }
  }
  return null;
}

class WebRTCSession {
  final String hostDeviceId;
  final String clientId;
  final String signalingUrl;
  final DeviceService deviceService;
  final HostTrustStore trustStore;
  SessionConnectOptions _connectOptions;

  RTCPeerConnection? _peerConnection;
  RTCVideoRenderer? _remoteRenderer;
  MediaStream? _remoteStream;
  MediaStreamTrack? _remoteVideoTrack;
  bool _ownsRemoteStream = false;
  RTCDataChannel? _dataChannel;
  RTCDataChannel? _secureChannel;
  WebSocketChannel? _signaling;
  StreamSubscription? _signalingSub;

  SessionState _state = SessionState.disconnected;
  String? _failureReason;
  final _stateController = StreamController<SessionState>.broadcast();
  final _qualityController = StreamController<ConnectionQuality>.broadcast();
  final _diagnosticsController =
      StreamController<SessionDiagnostics>.broadcast();

  Timer? _statsTimer;
  Timer? _frameProbeTimer;
  Timer? _answerTimeout;
  Timer? _disconnectedRecoveryTimer;
  List<Map<String, dynamic>> _iceServers = _defaultIceServers();
  bool _connectInFlight = false;
  bool _useRelay = false;
  bool _manualDisconnect = false;
  bool _frameProbeInFlight = false;
  int _reconnectAttempt = 0;
  int? _selectedMonitor;
  int _lastStatsBytes = 0;
  int _lastStatsFramesDecoded = 0;
  DateTime? _lastStatsAt;
  final AdaptiveQualityController _adaptiveQuality =
      AdaptiveQualityController();
  static const _maxReconnectAttempts = 10;
  final List<Map<String, dynamic>> _pendingInputEvents = [];
  final List<RTCIceCandidate> _pendingRemoteCandidates = [];
  bool _remoteDescriptionSet = false;
  int? _secureHandle;
  bool _secureHandshakeStarted = false;
  bool _secureTransportReady = false;
  bool _secureActive = false;
  bool _sasConfirmationRequired = false;
  String? _e2eeSas;
  String? _pinnedHostPublicKey;
  String? _trustedHostPublicKey;
  String? _confirmedHostPublicKey;
  HostTrustDecision _hostTrustDecision = HostTrustDecision.firstUse;
  String? _pairingCode;
  String? _signalingToken;
  SessionDiagnostics _diagnostics = const SessionDiagnostics();

  final _reconnectController = StreamController<int>.broadcast();

  final _monitorsController = StreamController<List<RemoteMonitor>>.broadcast();
  final _hostClipboardController = StreamController<String>.broadcast();
  final _windowsController = StreamController<List<RemoteWindow>>.broadcast();
  final _hostErrorController = StreamController<String>.broadcast();
  final _debugLogController = StreamController<String>.broadcast();
  final _hostFrameController = StreamController<HostFrame>.broadcast();
  HostFrame? _latestHostFrame;
  final List<String> _debugLogLines = [];
  static const _maxDebugLogLines = 80;

  WebRTCSession({
    required this.hostDeviceId,
    required this.clientId,
    required this.deviceService,
    required this.trustStore,
    SessionConnectOptions? connectOptions,
    String? signalingUrl,
  }) : _connectOptions = connectOptions ?? const SessionConnectOptions(),
       signalingUrl = signalingUrl ?? ServerConfig.signalingBaseUrl;

  static List<Map<String, dynamic>> _defaultIceServers() => [
    {'urls': 'stun:stun.l.google.com:19302'},
    {'urls': 'stun:stun1.l.google.com:19302'},
  ];

  Stream<SessionState> get stateStream => _stateController.stream;
  Stream<ConnectionQuality> get qualityStream => _qualityController.stream;
  Stream<SessionDiagnostics> get diagnosticsStream =>
      _diagnosticsController.stream;
  Stream<List<RemoteMonitor>> get monitorsStream => _monitorsController.stream;
  Stream<String> get hostClipboardStream => _hostClipboardController.stream;
  Stream<List<RemoteWindow>> get windowsStream => _windowsController.stream;
  Stream<String> get hostErrorStream => _hostErrorController.stream;
  Stream<String> get debugLogStream => _debugLogController.stream;
  Stream<HostFrame> get hostFrameStream => _hostFrameController.stream;
  HostFrame? get latestHostFrame => _latestHostFrame;
  List<String> get debugLogLines => List.unmodifiable(_debugLogLines);
  Stream<int> get reconnectAttemptStream => _reconnectController.stream;
  SessionState get state => _state;
  int get reconnectAttempt => _reconnectAttempt;
  int get maxReconnectAttempts => _maxReconnectAttempts;
  int? get selectedMonitorIndex => _selectedMonitor;
  String? get failureReason => _failureReason;
  RTCVideoRenderer? get remoteRenderer => _remoteRenderer;
  SessionDiagnostics get diagnostics => _diagnostics;

  void setVideoRenderMode(String mode) {
    if (_diagnostics.videoRenderMode == mode) return;
    _updateDiagnostics(videoRenderMode: mode);
    _logDebug('view mode -> $mode');
  }

  void _setState(SessionState newState, {String? reason}) {
    _state = newState;
    if (reason != null) _failureReason = reason;
    _logDebug('state → ${newState.name}${reason != null ? ' ($reason)' : ''}');
    _updateDiagnostics(sessionState: newState);
    _stateController.add(newState);
  }

  void _updateDiagnostics({
    SessionState? sessionState,
    String? peerConnectionState,
    String? iceConnectionState,
    String? dataChannelState,
    bool? remoteTrackAttached,
    bool? renderVideo,
    int? rendererWidth,
    int? rendererHeight,
    int? inboundBytes,
    int? inboundBitrateKbps,
    int? decodedFps,
    int? latencyMs,
    int? framesDecoded,
    int? framesReceived,
    int? keyFramesDecoded,
    int? packetsLost,
    int? hostSamplesSent,
    int? hostBytesSent,
    int? hostLastSampleBytes,
    int? hostRtpPacketsSent,
    int? hostRtpBytesSent,
    int? hostRawFramesSubmitted,
    int? hostRawFramesDropped,
    int? hostRepeatedInputFrames,
    int? hostSampleFps,
    int? hostRawFps,
    int? hostDropFps,
    int? hostRepeatFps,
    int? hostEncodeBitrateKbps,
    String? hostIcePath,
    int? hostIceRttMs,
    String? hostLocalCandidate,
    String? hostRemoteCandidate,
    int? capturedFrameBytes,
    int? capturedFrameMean,
    String? capturedFrameError,
    int? fallbackFrameSequence,
    int? fallbackFrameBytes,
    int? fallbackFrameWidth,
    int? fallbackFrameHeight,
    int? dataMessagesReceived,
    int? hostFrameMessagesReceived,
    int? hostDebugMessagesReceived,
    String? lastDataMessageType,
    String? hostPipelineState,
    String? videoRenderMode,
    String? hostError,
    bool? e2eeActive,
    String? e2eeSas,
    String? e2eeState,
    bool? e2eeSasConfirmationRequired,
    bool? e2eeHostIdentityChanged,
  }) {
    _diagnostics = _diagnostics.copyWith(
      sessionState: sessionState,
      peerConnectionState: peerConnectionState,
      iceConnectionState: iceConnectionState,
      dataChannelState: dataChannelState,
      remoteTrackAttached: remoteTrackAttached,
      renderVideo: renderVideo,
      rendererWidth: rendererWidth,
      rendererHeight: rendererHeight,
      inboundBytes: inboundBytes,
      inboundBitrateKbps: inboundBitrateKbps,
      decodedFps: decodedFps,
      latencyMs: latencyMs,
      framesDecoded: framesDecoded,
      framesReceived: framesReceived,
      keyFramesDecoded: keyFramesDecoded,
      packetsLost: packetsLost,
      hostSamplesSent: hostSamplesSent,
      hostBytesSent: hostBytesSent,
      hostLastSampleBytes: hostLastSampleBytes,
      hostRtpPacketsSent: hostRtpPacketsSent,
      hostRtpBytesSent: hostRtpBytesSent,
      hostRawFramesSubmitted: hostRawFramesSubmitted,
      hostRawFramesDropped: hostRawFramesDropped,
      hostRepeatedInputFrames: hostRepeatedInputFrames,
      hostSampleFps: hostSampleFps,
      hostRawFps: hostRawFps,
      hostDropFps: hostDropFps,
      hostRepeatFps: hostRepeatFps,
      hostEncodeBitrateKbps: hostEncodeBitrateKbps,
      hostIcePath: hostIcePath,
      hostIceRttMs: hostIceRttMs,
      hostLocalCandidate: hostLocalCandidate,
      hostRemoteCandidate: hostRemoteCandidate,
      capturedFrameBytes: capturedFrameBytes,
      capturedFrameMean: capturedFrameMean,
      capturedFrameError: capturedFrameError,
      fallbackFrameSequence: fallbackFrameSequence,
      fallbackFrameBytes: fallbackFrameBytes,
      fallbackFrameWidth: fallbackFrameWidth,
      fallbackFrameHeight: fallbackFrameHeight,
      dataMessagesReceived: dataMessagesReceived,
      hostFrameMessagesReceived: hostFrameMessagesReceived,
      hostDebugMessagesReceived: hostDebugMessagesReceived,
      lastDataMessageType: lastDataMessageType,
      hostPipelineState: hostPipelineState,
      videoRenderMode: videoRenderMode,
      hostError: hostError,
      e2eeActive: e2eeActive,
      e2eeSas: e2eeSas,
      e2eeState: e2eeState,
      e2eeSasConfirmationRequired: e2eeSasConfirmationRequired,
      e2eeHostIdentityChanged: e2eeHostIdentityChanged,
    );
    if (!_diagnosticsController.isClosed) {
      _diagnosticsController.add(_diagnostics);
    }
  }

  void _updateRendererDiagnostics() {
    final renderer = _remoteRenderer;
    if (renderer == null) return;
    _updateDiagnostics(
      renderVideo: renderer.renderVideo,
      rendererWidth: renderer.videoWidth,
      rendererHeight: renderer.videoHeight,
    );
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
    _startFrameProbe();
    _pushSessionPreferences();
  }

  Future<void> initialize() async {
    if (_remoteRenderer != null) return;
    _remoteRenderer = RTCVideoRenderer();
    await _remoteRenderer!.initialize();
    _updateRendererDiagnostics();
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
    await _loadPairingMaterial();
    _updateDiagnostics(
      e2eeState: NoiseService.isEnforced ? 'required' : 'demo',
      e2eeActive: false,
      e2eeSas: '',
      e2eeSasConfirmationRequired: false,
      e2eeHostIdentityChanged: false,
    );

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
      _iceServers = await _iceServersWithTurn();

      _signaling = WebSocketChannel.connect(
        _buildSignalingUri(
          signalingBaseUrl: signalingUrl,
          clientId: clientId,
          signalingToken: _signalingToken,
        ),
      );

      _setState(SessionState.signaling);

      _peerConnection = await createPeerConnection(
        _peerConnectionConfig(
          iceServers: _iceServers,
          forceRelayOnly: _forceRelayOnly,
        ),
      );

      _peerConnection!.onIceCandidate = (candidate) {
        if (candidate.candidate == null || candidate.candidate!.isEmpty) return;
        _sendSignalingMessage({
          'type': 'ice-candidate',
          'payload': candidate.toMap(),
        });
      };

      _peerConnection!.onTrack = (event) {
        unawaited(_attachRemoteTrack(event));
      };

      _peerConnection!.onDataChannel = (channel) {
        if (channel.label == 'nexus-secure') {
          _secureChannel = channel;
          _wireSecureChannel(channel);
        } else if (channel.label == 'input' ||
            (channel.label?.isEmpty ?? true)) {
          _dataChannel = channel;
          _wireDataChannel(channel);
        }
      };

      _peerConnection!.onIceConnectionState = (state) {
        _updateDiagnostics(iceConnectionState: state.name);
        if (state == RTCIceConnectionState.RTCIceConnectionStateConnected ||
            state == RTCIceConnectionState.RTCIceConnectionStateCompleted) {
          _markPeerConnected();
        }
      };

      _peerConnection!.onConnectionState = (state) {
        _logDebug('peerConnection → ${state.name}');
        _updateDiagnostics(peerConnectionState: state.name);
        switch (state) {
          case RTCPeerConnectionState.RTCPeerConnectionStateConnected:
            // Cancel any pending recovery — we're back.
            _disconnectedRecoveryTimer?.cancel();
            _disconnectedRecoveryTimer = null;
            _markPeerConnected();
            break;
          case RTCPeerConnectionState.RTCPeerConnectionStateDisconnected:
            const graceSeconds = 15;
            _logDebug(
              'ICE disconnected — attempting restart, then waiting ${graceSeconds}s',
            );
            _disconnectedRecoveryTimer?.cancel();
            unawaited(_attemptIceRestart(graceSeconds: graceSeconds));
            break;
          case RTCPeerConnectionState.RTCPeerConnectionStateFailed:
            _disconnectedRecoveryTimer?.cancel();
            _disconnectedRecoveryTimer = null;
            unawaited(_handleConnectionFailure());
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
        onError: (_) =>
            _setState(SessionState.failed, reason: 'Signaling connection lost'),
      );

      _dataChannel = await _peerConnection!.createDataChannel(
        'input',
        RTCDataChannelInit()..ordered = true,
      );
      _wireDataChannel(_dataChannel!);

      await _peerConnection!.addTransceiver(
        kind: RTCRtpMediaType.RTCRtpMediaTypeVideo,
        init: RTCRtpTransceiverInit(direction: TransceiverDirection.RecvOnly),
      );

      final offer = await _peerConnection!.createOffer({});

      await _peerConnection!.setLocalDescription(offer);

      _sendSignalingMessage({'type': 'offer', 'payload': offer.toMap()});

      _answerTimeout?.cancel();
      _answerTimeout = Timer(const Duration(seconds: 45), () {
        if (_state != SessionState.connected) {
          unawaited(
            _handleConnectionFailure(
              reason:
                  'Host did not respond. Is the host daemon running and online?',
            ),
          );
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
      reason:
          reason ??
          'Connection failed. Check network and rendezvous settings, then retry.',
    );
  }

  Future<void> _attemptIceRestart({required int graceSeconds}) async {
    if (_connectionRecoveryAction(
          hasPeerConnection: _peerConnection != null,
          manualDisconnect: _manualDisconnect,
        ) !=
        'ice-restart') {
      await _scheduleReconnect();
      return;
    }

    try {
      _setState(SessionState.reconnecting, reason: 'Restarting ICE…');
      await _peerConnection!.restartIce();
      final offer = await _peerConnection!.createOffer({'iceRestart': true});
      await _peerConnection!.setLocalDescription(offer);
      _sendSignalingMessage({
        'type': 'ice-restart-offer',
        'payload': offer.toMap(),
      });
    } catch (_) {
      await _scheduleReconnect();
      return;
    }

    _disconnectedRecoveryTimer = Timer(Duration(seconds: graceSeconds), () {
      if (_peerConnection?.connectionState ==
          RTCPeerConnectionState.RTCPeerConnectionStateConnected) {
        return;
      }
      unawaited(_handleConnectionFailure(reason: 'ICE restart timed out'));
    });
  }

  Future<void> _attachRemoteTrack(RTCTrackEvent event) async {
    _logDebug(
      'remote track → kind=${event.track.kind} id=${event.track.id} streams=${event.streams.length}',
    );

    if (event.track.kind != 'video') return;
    final renderer = _remoteRenderer;
    if (renderer == null) return;
    _remoteVideoTrack = event.track;

    if (event.streams.isNotEmpty) {
      if (_ownsRemoteStream) {
        await _remoteStream?.dispose();
      }
      _remoteStream = event.streams.first;
      _ownsRemoteStream = false;
    } else {
      if (_remoteStream == null || !_ownsRemoteStream) {
        _remoteStream = await createLocalMediaStream('nexus-remote-video');
        _ownsRemoteStream = true;
      }
      final trackId = event.track.id;
      final alreadyAttached =
          trackId != null && _remoteStream!.getTrackById(trackId) != null;
      if (!alreadyAttached) {
        await _remoteStream!.addTrack(event.track);
      }
    }

    await renderer.setSrcObject(stream: _remoteStream, trackId: event.track.id);
    _updateDiagnostics(remoteTrackAttached: true);
    _updateRendererDiagnostics();
    _logDebug(
      'remote video attached → renderVideo=${renderer.renderVideo} '
      'size=${renderer.videoWidth}x${renderer.videoHeight} '
      'track=${event.track.id}',
    );
    _markPeerConnected();
  }

  Future<List<Map<String, dynamic>>> _iceServersWithTurn() async {
    final tokenData = await deviceService.requestRelayToken(
      hostDeviceId,
      clientId,
    );
    final fromRelay = tokenData == null
        ? null
        : _iceServersFromRelayToken(tokenData);
    if (fromRelay != null) return fromRelay;
    return _defaultIceServers();
  }

  Future<void> _loadPairingMaterial() async {
    Device? saved;
    try {
      final devices = await deviceService.loadSavedDevices();
      for (final device in devices) {
        if (device.id == hostDeviceId) {
          saved = device;
          break;
        }
      }
    } catch (_) {}

    Device? refreshed;
    try {
      refreshed = await deviceService.getDevice(hostDeviceId);
    } catch (_) {}

    final refreshedKey = refreshed?.publicKey;
    final savedKey = saved?.publicKey;
    _pinnedHostPublicKey = (refreshedKey?.isNotEmpty ?? false)
        ? refreshedKey
        : savedKey;
    _pairingCode = saved?.pairingCode;
    _signalingToken = saved?.signalingToken;
    _trustedHostPublicKey = await trustStore.trustedHostStaticKey(hostDeviceId);
    _hostTrustDecision = decideHostTrust(
      storedHostStaticPublicKey: _trustedHostPublicKey,
      currentHostStaticPublicKey: _pinnedHostPublicKey,
    );

    if (!NoiseService.isEnforced) return;
    if (_pinnedHostPublicKey == null || _pinnedHostPublicKey!.isEmpty) {
      throw StateError('Host identity missing for E2EE');
    }
    if (_pairingCode == null || _pairingCode!.isEmpty) {
      throw StateError('Pairing code required for E2EE auth');
    }
  }

  Future<bool> _tryRelayFallback() async {
    if (_useRelay || _connectOptions.preferredTransport == 'p2p') return false;

    final tokenData = await deviceService.requestRelayToken(
      hostDeviceId,
      clientId,
    );
    if (tokenData == null) return false;
    final servers = _iceServersFromRelayToken(tokenData);
    if (servers == null) return false;
    _iceServers = servers;

    _useRelay = true;
    _setState(SessionState.reconnecting, reason: 'Trying relay connection…');
    await connect(afterRelay: true);
    return true;
  }

  bool get _forceRelayOnly =>
      _useRelay || _connectOptions.preferredTransport == 'relay';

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

  void _wireDataChannel(RTCDataChannel channel) {
    channel.onDataChannelState = (state) {
      _updateDiagnostics(dataChannelState: state.name);
      if (state == RTCDataChannelState.RTCDataChannelOpen) {
        if (NoiseService.isEnforced && !_secureActive) {
          _logDebug('input channel open; waiting for E2EE auth');
        } else {
          _onInputTransportReady();
        }
      }
    };
    channel.onMessage = (message) {
      if (NoiseService.isEnforced) {
        unawaited(_handleEncryptedDataChannelMessage(message));
        return;
      }
      if (message.isBinary) return;
      try {
        final decoded = jsonDecode(message.text);
        if (decoded is! Map) return;
        final map = Map<String, dynamic>.from(decoded);
        final type = map['type'] as String?;
        _updateDiagnostics(
          dataMessagesReceived: _diagnostics.dataMessagesReceived + 1,
          lastDataMessageType: type ?? '<missing>',
        );
        final hostFrame = HostFrame.tryParse(map);
        if (hostFrame != null) {
          _latestHostFrame = hostFrame;
          _updateDiagnostics(
            fallbackFrameSequence: hostFrame.sequence,
            fallbackFrameBytes: hostFrame.bytes.length,
            fallbackFrameWidth: hostFrame.width,
            fallbackFrameHeight: hostFrame.height,
            hostFrameMessagesReceived:
                _diagnostics.hostFrameMessagesReceived + 1,
          );
          _hostFrameController.add(hostFrame);
          if (hostFrame.sequence == 1 || hostFrame.sequence % 30 == 0) {
            _logDebug(
              'host fallback frame → #${hostFrame.sequence} '
              '${hostFrame.width}x${hostFrame.height} '
              '${hostFrame.bytes.length}B ${hostFrame.format}',
            );
          }
        } else if (type == 'monitors') {
          final raw = map['monitors'];
          if (raw is List) {
            final monitors = raw
                .whereType<Map>()
                .map(
                  (m) => RemoteMonitor.fromJson(Map<String, dynamic>.from(m)),
                )
                .toList();
            _monitorsController.add(monitors);
            final selected = map['selected'];
            if (selected is int) _selectedMonitor = selected;
          }
        } else if (type == 'host_error') {
          final message = map['message'] as String?;
          if (message != null && message.isNotEmpty) {
            _logDebug('host_error: $message');
            _updateDiagnostics(hostError: message);
            _hostErrorController.add(message);
          }
        } else if (type == 'host_debug') {
          final message = map['message'] as String?;
          if (message != null && message.isNotEmpty) {
            _updateDiagnostics(
              hostDebugMessagesReceived:
                  _diagnostics.hostDebugMessagesReceived + 1,
            );
            _logDebug('host: $message');
          }
        } else if (type == 'host_pipeline_state') {
          final summary = _hostPipelineSummary(map);
          _updateDiagnostics(hostPipelineState: summary);
          _logDebug('host pipeline → $summary');
        } else if (type == 'host_video_stats') {
          final samples = _coerceInt(map['samples_sent']);
          final bytes = _coerceInt(map['bytes_sent']);
          final lastSample = _coerceInt(map['last_sample_bytes']);
          final rawSubmitted = _coerceInt(map['raw_frames_submitted']);
          final rawDropped = _coerceInt(map['raw_frames_dropped']);
          final repeatedInput = _coerceInt(map['repeated_input_frames']);
          final hostSampleFps = _coerceInt(map['host_sample_fps']);
          final hostRawFps = _coerceInt(map['host_raw_fps']);
          final hostDropFps = _coerceInt(map['host_drop_fps']);
          final hostRepeatFps = _coerceInt(map['host_repeat_fps']);
          final hostEncodeBitrate = _coerceInt(map['host_bitrate_kbps']);
          final rtpPackets = _coerceInt(map['rtp_packets_sent']);
          final rtpBytes = _coerceInt(map['rtp_bytes_sent']);
          final icePath = map['ice_path'] as String?;
          final iceRttMs = _coerceInt(map['ice_rtt_ms']);
          final localCandidate = map['local_candidate'] as String?;
          final remoteCandidate = map['remote_candidate'] as String?;
          _updateDiagnostics(
            hostSamplesSent: samples,
            hostBytesSent: bytes,
            hostLastSampleBytes: lastSample,
            hostRawFramesSubmitted: rawSubmitted,
            hostRawFramesDropped: rawDropped,
            hostRepeatedInputFrames: repeatedInput,
            hostSampleFps: hostSampleFps,
            hostRawFps: hostRawFps,
            hostDropFps: hostDropFps,
            hostRepeatFps: hostRepeatFps,
            hostEncodeBitrateKbps: hostEncodeBitrate,
            hostRtpPacketsSent: rtpPackets,
            hostRtpBytesSent: rtpBytes,
            hostIcePath: icePath,
            hostIceRttMs: iceRttMs,
            hostLocalCandidate: localCandidate,
            hostRemoteCandidate: remoteCandidate,
          );
          _logDebug(
            'host video → samples=${samples ?? 0} '
            'bytes=${bytes ?? 0} last=${lastSample ?? 0} '
            'raw=${rawSubmitted ?? 0}/${rawDropped ?? 0} '
            'repeat=${repeatedInput ?? 0} '
            'fps sample=${hostSampleFps ?? 0} raw=${hostRawFps ?? 0} '
            'drop=${hostDropFps ?? 0} repeat=${hostRepeatFps ?? 0} '
            'kbps=${hostEncodeBitrate ?? 0} '
            'rtp=${rtpPackets ?? 0}/${rtpBytes ?? 0}B '
            'path=${icePath ?? '?'} rtt=${iceRttMs ?? 0}ms',
          );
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

  void _wireSecureChannel(RTCDataChannel channel) {
    channel.onDataChannelState = (state) {
      _logDebug('nexus-secure → ${state.name}');
      if (state == RTCDataChannelState.RTCDataChannelOpen) {
        unawaited(_startSecureHandshake());
      }
    };
    channel.onMessage = (message) {
      unawaited(_handleSecureChannelMessage(message));
    };
    if (channel.state == RTCDataChannelState.RTCDataChannelOpen) {
      unawaited(_startSecureHandshake());
    }
  }

  Future<void> _startSecureHandshake() async {
    if (_secureHandshakeStarted) return;
    _secureHandshakeStarted = true;
    if (_pairingCode == null || _pairingCode!.isEmpty) {
      if (NoiseService.isEnforced) {
        _abortSecureSession('Pairing code required for E2EE auth');
      } else {
        _logDebug('nexus-secure skipped: no pairing code cached');
      }
      return;
    }
    if (_pinnedHostPublicKey == null || _pinnedHostPublicKey!.isEmpty) {
      if (NoiseService.isEnforced) {
        _abortSecureSession('Host identity missing for E2EE');
      } else {
        _logDebug('nexus-secure skipped: no host public key cached');
      }
      return;
    }

    try {
      await NoiseService.ensureInitialized();
      final start = NoiseService.startMobileInitiator();
      _secureHandle = start.handle;
      _updateDiagnostics(e2eeState: 'handshake');
      _sendSecureFrame(NexusSecureFrameType.handshake, start.firstMessage);
    } catch (e) {
      _abortSecureSession('E2EE handshake failed: $e');
    }
  }

  Future<void> _handleSecureChannelMessage(
    RTCDataChannelMessage message,
  ) async {
    if (!message.isBinary) {
      if (NoiseService.isEnforced) {
        _abortSecureSession('Plaintext nexus-secure message rejected');
      }
      return;
    }

    try {
      final frame = NoiseService.decodeSecureFrame(message.binary);
      switch (frame.type) {
        case NexusSecureFrameType.handshake:
          await _handleSecureHandshakeFrame(frame.payload);
          break;
        case NexusSecureFrameType.control:
          _handleSecureControlFrame(frame.payload);
          break;
        case NexusSecureFrameType.error:
          _handleSecureErrorFrame(frame.payload);
          break;
        case NexusSecureFrameType.auth:
          _logDebug('unexpected auth frame from host');
          break;
      }
    } catch (e) {
      _abortSecureSession('E2EE frame rejected: $e');
    }
  }

  Future<void> _handleSecureHandshakeFrame(Uint8List payload) async {
    final handle = _secureHandle;
    if (handle == null) {
      throw StateError('Noise responder message before initiator started');
    }

    final ready = NoiseService.processResponderMessage(
      handle: handle,
      responderMessage: payload,
    );
    final pinned = _pinnedHostPublicKey;
    if (pinned == null) {
      _sendSecureError('Host identity missing for E2EE');
      _abortSecureSession('Host identity missing for E2EE');
      return;
    }
    try {
      NoiseService.requireMatchingHostStatic(
        pinnedHostPublicKey: pinned,
        remoteHostStatic: ready.hostStaticPublicKey,
      );
    } on HostIdentityMismatchException catch (e) {
      _sendSecureError(e.message);
      _abortSecureSession(e.message);
      return;
    }

    _e2eeSas = ready.sas;
    _updateDiagnostics(e2eeSas: ready.sas, e2eeState: 'authenticating');
    _sendSecureFrame(NexusSecureFrameType.handshake, ready.thirdMessage);

    final pairingCode = _pairingCode;
    if (pairingCode == null || pairingCode.isEmpty) {
      if (NoiseService.isEnforced) {
        _abortSecureSession('Pairing code required for E2EE auth');
      }
      return;
    }
    final authCiphertext = NoiseService.encryptAuth(
      handle: handle,
      deviceId: clientId,
      pairingCode: pairingCode,
    );
    _sendSecureFrame(NexusSecureFrameType.auth, authCiphertext);
  }

  void _handleSecureControlFrame(Uint8List ciphertext) {
    final handle = _secureHandle;
    if (handle == null) {
      throw StateError('secure control before Noise transport');
    }
    final plaintext = NoiseService.decrypt(
      handle: handle,
      ciphertext: ciphertext,
    );
    final decoded = jsonDecode(utf8.decode(plaintext));
    if (decoded is! Map) return;
    final map = Map<String, dynamic>.from(decoded);
    if (map['type'] == 'e2ee_ready') {
      final hostSas = map['sas'] as String?;
      if (hostSas != null && _e2eeSas != null && hostSas != _e2eeSas) {
        _abortSecureSession('E2EE SAS mismatch');
        return;
      }
      final sas = hostSas ?? _e2eeSas ?? '';
      _secureTransportReady = true;
      if (_requiresSasConfirmationForCurrentHost()) {
        _secureActive = false;
        _sasConfirmationRequired = true;
        final identityChanged = _hostTrustDecision == HostTrustDecision.changed;
        _updateDiagnostics(
          e2eeActive: false,
          e2eeSas: sas,
          e2eeState: identityChanged ? 'identity_changed' : 'verify_sas',
          e2eeSasConfirmationRequired: true,
          e2eeHostIdentityChanged: identityChanged,
        );
        final reason = identityChanged
            ? 'host identity changed'
            : 'SAS verification required';
        _logDebug('E2EE $reason sas=${formatSasForDisplay(sas)}');
        return;
      }
      _activateSecureInput(sas);
    }
  }

  bool _requiresSasConfirmationForCurrentHost() {
    if (!NoiseService.isEnforced) return false;
    if (!_hostTrustDecision.requiresSasConfirmation) return false;
    final pinned = _pinnedHostPublicKey;
    return pinned == null ||
        pinned.isEmpty ||
        _confirmedHostPublicKey == null ||
        _confirmedHostPublicKey != pinned;
  }

  Future<void> confirmSasMatches() async {
    if (!_sasConfirmationRequired) return;
    final sas = _e2eeSas ?? _diagnostics.e2eeSas;
    final pinned = _pinnedHostPublicKey;
    if (pinned != null && pinned.isNotEmpty) {
      try {
        await trustStore.trustHost(hostDeviceId, pinned);
        _trustedHostPublicKey = pinned;
        _hostTrustDecision = HostTrustDecision.trusted;
      } catch (e) {
        _logDebug('host trust persistence failed: $e');
      }
    }
    _confirmedHostPublicKey = pinned;
    _activateSecureInput(sas);
  }

  void _activateSecureInput(String sas) {
    _sasConfirmationRequired = false;
    _secureActive = true;
    _updateDiagnostics(
      e2eeActive: true,
      e2eeSas: sas,
      e2eeState: 'active',
      e2eeSasConfirmationRequired: false,
      e2eeHostIdentityChanged: false,
    );
    _logDebug('E2EE active sas=${formatSasForDisplay(sas)}');
    _onInputTransportReady();
  }

  void _handleSecureErrorFrame(Uint8List payload) {
    var reason = 'E2EE error from host';
    try {
      final decoded = jsonDecode(utf8.decode(payload));
      if (decoded is Map && decoded['error'] is String) {
        reason = decoded['error'] as String;
      }
    } catch (_) {}
    _abortSecureSession(reason);
  }

  Future<void> _handleEncryptedDataChannelMessage(
    RTCDataChannelMessage message,
  ) async {
    if (!message.isBinary) {
      _abortSecureSession('Plaintext app-data rejected in E2EE mode');
      return;
    }
    final handle = _secureHandle;
    if (!_secureTransportReady || handle == null) {
      _abortSecureSession('Encrypted app-data before E2EE ready');
      return;
    }

    try {
      final frame = NoiseService.decodeAppDataFrame(message.binary);
      if (frame.kind != NexusAppDataKind.hostEventJson &&
          frame.kind != NexusAppDataKind.videoFrame) {
        _logDebug('ignored encrypted app-data kind ${frame.kind.name}');
        return;
      }
      final plaintext = NoiseService.decrypt(
        handle: handle,
        ciphertext: frame.ciphertext,
      );
      final decoded = jsonDecode(utf8.decode(plaintext));
      if (decoded is! Map) return;
      final map = Map<String, dynamic>.from(decoded);
      _handleEncryptedHostMap(map);
    } catch (e) {
      _abortSecureSession('Encrypted app-data rejected: $e');
    }
  }

  void _handleEncryptedHostMap(Map<String, dynamic> map) {
    final type = map['type'] as String?;
    _updateDiagnostics(
      dataMessagesReceived: _diagnostics.dataMessagesReceived + 1,
      lastDataMessageType: type ?? '<missing>',
    );
    final hostFrame = HostFrame.tryParse(map);
    if (hostFrame != null) {
      _latestHostFrame = hostFrame;
      _updateDiagnostics(
        fallbackFrameSequence: hostFrame.sequence,
        fallbackFrameBytes: hostFrame.bytes.length,
        fallbackFrameWidth: hostFrame.width,
        fallbackFrameHeight: hostFrame.height,
        hostFrameMessagesReceived: _diagnostics.hostFrameMessagesReceived + 1,
      );
      _hostFrameController.add(hostFrame);
      return;
    }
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
        _updateDiagnostics(hostError: message);
        _hostErrorController.add(message);
      }
    } else if (type == 'host_debug') {
      final message = map['message'] as String?;
      if (message != null && message.isNotEmpty) {
        _updateDiagnostics(
          hostDebugMessagesReceived: _diagnostics.hostDebugMessagesReceived + 1,
        );
        _logDebug('host: $message');
      }
    } else if (type == 'host_pipeline_state') {
      final summary = _hostPipelineSummary(map);
      _updateDiagnostics(hostPipelineState: summary);
      _logDebug('host pipeline → $summary');
    } else if (type == 'host_video_stats') {
      _handleEncryptedHostVideoStats(map);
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
  }

  void _handleEncryptedHostVideoStats(Map<String, dynamic> map) {
    final samples = _coerceInt(map['samples_sent']);
    final bytes = _coerceInt(map['bytes_sent']);
    final lastSample = _coerceInt(map['last_sample_bytes']);
    final rawSubmitted = _coerceInt(map['raw_frames_submitted']);
    final rawDropped = _coerceInt(map['raw_frames_dropped']);
    final repeatedInput = _coerceInt(map['repeated_input_frames']);
    final hostSampleFps = _coerceInt(map['host_sample_fps']);
    final hostRawFps = _coerceInt(map['host_raw_fps']);
    final hostDropFps = _coerceInt(map['host_drop_fps']);
    final hostRepeatFps = _coerceInt(map['host_repeat_fps']);
    final hostEncodeBitrate = _coerceInt(map['host_bitrate_kbps']);
    final rtpPackets = _coerceInt(map['rtp_packets_sent']);
    final rtpBytes = _coerceInt(map['rtp_bytes_sent']);
    final icePath = map['ice_path'] as String?;
    final iceRttMs = _coerceInt(map['ice_rtt_ms']);
    final localCandidate = map['local_candidate'] as String?;
    final remoteCandidate = map['remote_candidate'] as String?;
    _updateDiagnostics(
      hostSamplesSent: samples,
      hostBytesSent: bytes,
      hostLastSampleBytes: lastSample,
      hostRawFramesSubmitted: rawSubmitted,
      hostRawFramesDropped: rawDropped,
      hostRepeatedInputFrames: repeatedInput,
      hostSampleFps: hostSampleFps,
      hostRawFps: hostRawFps,
      hostDropFps: hostDropFps,
      hostRepeatFps: hostRepeatFps,
      hostEncodeBitrateKbps: hostEncodeBitrate,
      hostRtpPacketsSent: rtpPackets,
      hostRtpBytesSent: rtpBytes,
      hostIcePath: icePath,
      hostIceRttMs: iceRttMs,
      hostLocalCandidate: localCandidate,
      hostRemoteCandidate: remoteCandidate,
    );
  }

  void _sendSecureFrame(NexusSecureFrameType type, List<int> payload) {
    final channel = _secureChannel;
    if (channel?.state != RTCDataChannelState.RTCDataChannelOpen) return;
    unawaited(
      channel!.send(
        RTCDataChannelMessage.fromBinary(
          NoiseService.encodeSecureFrame(type, payload),
        ),
      ),
    );
  }

  void _sendSecureError(String reason) {
    final payload = jsonEncode({
      'version': 1,
      'type': 'error',
      'error': reason,
    });
    _sendSecureFrame(NexusSecureFrameType.error, utf8.encode(payload));
  }

  void _abortSecureSession(String reason) {
    _logDebug(reason);
    _secureTransportReady = false;
    _secureActive = false;
    _sasConfirmationRequired = false;
    _updateDiagnostics(
      e2eeActive: false,
      e2eeState: 'failed',
      hostError: reason,
      e2eeSasConfirmationRequired: false,
      e2eeHostIdentityChanged: false,
    );
    if (NoiseService.isEnforced) {
      _setState(SessionState.failed, reason: reason);
      unawaited(_tearDownPeer());
    }
  }

  void _onInputTransportReady() {
    if (_dataChannel?.state != RTCDataChannelState.RTCDataChannelOpen) {
      return;
    }
    _flushPendingInputEvents();
    _pushSessionPreferences();
    requestMonitors();
    requestWindows();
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

  void setStreamCrop(ui.Rect region) {
    _sendInputEvent({
      'type': 'session_config',
      'stream_crop': {
        'x': region.left.round(),
        'y': region.top.round(),
        'width': region.width.round(),
        'height': region.height.round(),
      },
    });
    _pushSessionPreferences();
  }

  void clearStreamCrop() {
    _sendInputEvent({'type': 'session_config', 'clear_stream_crop': true});
    _pushSessionPreferences();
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

  void sendSystemCommand(String command) {
    _sendInputEvent({'type': 'system_command', 'command': command});
  }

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

  int? _coerceInt(dynamic value) {
    if (value is int) return value;
    if (value is num) return value.round();
    if (value is String) return int.tryParse(value);
    return null;
  }

  void _sendSignalingMessage(Map<String, dynamic> message) {
    message['to'] = hostDeviceId;
    _signaling?.sink.add(jsonEncode(message));
  }

  Future<void> _tearDownPeer() async {
    _answerTimeout?.cancel();
    _statsTimer?.cancel();
    _frameProbeTimer?.cancel();
    _disconnectedRecoveryTimer?.cancel();
    _disconnectedRecoveryTimer = null;
    await _signalingSub?.cancel();
    _signalingSub = null;
    await _dataChannel?.close();
    await _secureChannel?.close();
    await _peerConnection?.close();
    try {
      await _signaling?.sink.close();
    } catch (_) {}
    _dataChannel = null;
    _secureChannel = null;
    _peerConnection = null;
    _signaling = null;
    if (_secureHandle != null) {
      NoiseService.free(handle: _secureHandle!);
    }
    _secureHandle = null;
    _secureHandshakeStarted = false;
    _secureTransportReady = false;
    _secureActive = false;
    _sasConfirmationRequired = false;
    _e2eeSas = null;
    _trustedHostPublicKey = null;
    _hostTrustDecision = HostTrustDecision.firstUse;
    if (_remoteRenderer != null) {
      _remoteRenderer!.srcObject = null;
    }
    if (_ownsRemoteStream) {
      await _remoteStream?.dispose();
    }
    _remoteStream = null;
    _remoteVideoTrack = null;
    _latestHostFrame = null;
    _lastStatsAt = null;
    _lastStatsBytes = 0;
    _lastStatsFramesDecoded = 0;
    _frameProbeInFlight = false;
    _ownsRemoteStream = false;
    _remoteDescriptionSet = false;
    _pendingRemoteCandidates.clear();
    _updateDiagnostics(
      peerConnectionState: 'closed',
      iceConnectionState: 'closed',
      dataChannelState: 'closed',
      remoteTrackAttached: false,
      renderVideo: false,
      rendererWidth: 0,
      rendererHeight: 0,
      capturedFrameBytes: 0,
      capturedFrameMean: 0,
      capturedFrameError: '',
      fallbackFrameSequence: 0,
      fallbackFrameBytes: 0,
      fallbackFrameWidth: 0,
      fallbackFrameHeight: 0,
      hostRawFramesSubmitted: 0,
      hostRawFramesDropped: 0,
      hostRepeatedInputFrames: 0,
      hostIcePath: '',
      hostIceRttMs: 0,
      hostLocalCandidate: '',
      hostRemoteCandidate: '',
      dataMessagesReceived: 0,
      hostFrameMessagesReceived: 0,
      hostDebugMessagesReceived: 0,
      lastDataMessageType: '',
      hostPipelineState: '',
      videoRenderMode: 'placeholder',
      e2eeActive: false,
      e2eeSas: '',
      e2eeState: NoiseService.isEnforced ? 'required' : 'demo',
      e2eeSasConfirmationRequired: false,
      e2eeHostIdentityChanged: false,
    );
  }

  String _hostPipelineSummary(Map<String, dynamic> map) {
    final codec = map['codec'] ?? '?';
    final pc = map['pc'] ?? '?';
    final ice = map['ice'] ?? '?';
    final sourceWidth = _coerceInt(map['source_width']) ?? 0;
    final sourceHeight = _coerceInt(map['source_height']) ?? 0;
    final sourceBytes = _coerceInt(map['source_bytes']) ?? 0;
    final sourceMean = _coerceInt(map['source_mean']) ?? 0;
    final encoderWidth = _coerceInt(map['encoder_width']) ?? 0;
    final encoderHeight = _coerceInt(map['encoder_height']) ?? 0;
    final encoderBytes = _coerceInt(map['encoder_bytes']) ?? 0;
    final cropWidth = _coerceInt(map['crop_width']) ?? 0;
    final cropHeight = _coerceInt(map['crop_height']) ?? 0;
    final fallbackSeq = _coerceInt(map['fallback_seq']) ?? 0;
    final fallbackWidth = _coerceInt(map['fallback_width']) ?? 0;
    final fallbackHeight = _coerceInt(map['fallback_height']) ?? 0;
    final fallbackBytes = _coerceInt(map['fallback_bytes']) ?? 0;
    final samples = _coerceInt(map['samples_sent']) ?? 0;
    final rawSubmitted = _coerceInt(map['raw_frames_submitted']) ?? 0;
    final rawDropped = _coerceInt(map['raw_frames_dropped']) ?? 0;
    final repeatedInput = _coerceInt(map['repeated_input_frames']) ?? 0;
    final hostSampleFps = _coerceInt(map['host_sample_fps']) ?? 0;
    final hostRawFps = _coerceInt(map['host_raw_fps']) ?? 0;
    final hostDropFps = _coerceInt(map['host_drop_fps']) ?? 0;
    final hostRepeatFps = _coerceInt(map['host_repeat_fps']) ?? 0;
    final hostEncodeBitrate = _coerceInt(map['host_bitrate_kbps']) ?? 0;
    final packets = _coerceInt(map['rtp_packets_sent']) ?? 0;
    final rtpBytes = _coerceInt(map['rtp_bytes_sent']) ?? 0;
    final icePath = map['ice_path'] ?? '?';
    final iceRtt = _coerceInt(map['ice_rtt_ms']) ?? 0;
    final crop = cropWidth > 0 && cropHeight > 0
        ? ' crop=${cropWidth}x$cropHeight'
        : '';
    return 'codec=$codec path=$icePath rtt=${iceRtt}ms pc=$pc ice=$ice '
        'src=${sourceWidth}x$sourceHeight ${sourceBytes}B mean=$sourceMean '
        'enc=${encoderWidth}x$encoderHeight ${encoderBytes}B '
        '$crop '
        'fb=#$fallbackSeq ${fallbackWidth}x$fallbackHeight ${fallbackBytes}B '
        'encoded=$samples raw=$rawSubmitted drop=$rawDropped repeat=$repeatedInput '
        'rates sample=${hostSampleFps}fps raw=${hostRawFps}fps drop=${hostDropFps}fps repeat=${hostRepeatFps}fps host=${hostEncodeBitrate}kbps '
        'rtp=$packets/${rtpBytes}B';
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
        var decodedFps = 0;

        for (final report in stats) {
          if (report.type == 'candidate-pair' &&
              report.values['state'] == 'succeeded') {
            final rtt = report.values['currentRoundTripTime'];
            if (rtt != null) latency = (rtt * 1000).round();
          }
          if (report.type == 'inbound-rtp' &&
              report.values['kind'] == 'video') {
            packetLoss = report.values['packetsLost'] ?? 0;
            final bytesReceived = report.values['bytesReceived'] ?? 0;
            final framesDecoded = report.values['framesDecoded'] ?? 0;
            final framesReceived = report.values['framesReceived'] ?? 0;
            final keyFramesDecoded = report.values['keyFramesDecoded'] ?? 0;
            final now = DateTime.now();
            final previousAt = _lastStatsAt;
            if (previousAt != null) {
              final seconds =
                  now.difference(previousAt).inMilliseconds / 1000.0;
              if (seconds > 0) {
                final byteDelta = bytesReceived - _lastStatsBytes;
                final frameDelta = framesDecoded - _lastStatsFramesDecoded;
                bitrate = ((byteDelta * 8) / 1000 / seconds).round();
                decodedFps = (frameDelta / seconds).round();
              }
            }
            _lastStatsAt = now;
            _lastStatsBytes = bytesReceived;
            _lastStatsFramesDecoded = framesDecoded;
            _updateRendererDiagnostics();
            _updateDiagnostics(
              inboundBytes: bytesReceived,
              inboundBitrateKbps: bitrate,
              decodedFps: decodedFps,
              latencyMs: latency,
              framesDecoded: framesDecoded,
              framesReceived: framesReceived,
              keyFramesDecoded: keyFramesDecoded,
              packetsLost: packetLoss,
            );
            _maybeAdaptQuality(
              AdaptiveQualitySample(
                latencyMs: latency,
                packetsLost: packetLoss,
                decodedFps: decodedFps,
                framesDecoded: framesDecoded,
                framesReceived: framesReceived,
              ),
            );
            _logDebug(
              'inbound video → bytes=$bytesReceived '
              'framesDecoded=$framesDecoded '
              'framesReceived=$framesReceived '
              'keyFramesDecoded=$keyFramesDecoded '
              'renderer=${_diagnostics.rendererWidth}x${_diagnostics.rendererHeight}',
            );
          }
        }

        final status = decodedFps > 0 && decodedFps < 24
            ? 'low fps'
            : (latency < 50 ? 'excellent' : (latency < 100 ? 'good' : 'poor'));

        _qualityController.add(
          ConnectionQuality(
            latencyMs: latency,
            packetLoss: packetLoss,
            bitrate: bitrate,
            decodedFps: decodedFps,
            resolution:
                '${_diagnostics.rendererWidth}x${_diagnostics.rendererHeight}',
            renderMode: _diagnostics.videoRenderMode,
            adaptiveProfile: _connectOptions.streamResolution,
            reason: _adaptiveQuality.current.reason,
            status: status,
          ),
        );
      } catch (_) {}
    });
  }

  void _maybeAdaptQuality(AdaptiveQualitySample sample) {
    if (!_connectOptions.adjustForNetwork) return;
    final decision = _adaptiveQuality.observe(sample);
    if (decision.streamResolution == _connectOptions.streamResolution &&
        decision.targetFps == _connectOptions.targetFps &&
        decision.bandwidthMbps == _connectOptions.bandwidthLimitMbps) {
      return;
    }

    _connectOptions = _connectOptions.copyWith(
      streamResolution: decision.streamResolution,
      targetFps: decision.targetFps,
      bandwidthLimitMbps: decision.bandwidthMbps,
    );
    _logDebug(
      'adaptive quality → ${decision.streamResolution} '
      '${decision.targetFps}fps ${decision.bandwidthMbps}Mbps '
      '(${decision.reason})',
    );
    _pushSessionPreferences();
  }

  void _startFrameProbe() {
    _frameProbeTimer?.cancel();
    _frameProbeTimer = Timer.periodic(const Duration(seconds: 5), (_) {
      unawaited(_probeDecodedFrame());
    });
    unawaited(_probeDecodedFrame(delay: const Duration(seconds: 2)));
  }

  Future<void> _probeDecodedFrame({Duration delay = Duration.zero}) async {
    if (delay != Duration.zero) {
      await Future<void>.delayed(delay);
    }
    if (_frameProbeInFlight || _state != SessionState.connected) {
      return;
    }
    final track = _remoteVideoTrack;
    if (track == null) return;

    _frameProbeInFlight = true;
    try {
      final buffer = await track.captureFrame();
      final bytes = Uint8List.view(buffer);
      final mean = await _meanBrightnessFromEncodedImage(bytes);
      _updateDiagnostics(
        capturedFrameBytes: bytes.length,
        capturedFrameMean: mean,
        capturedFrameError: '',
      );
      _logDebug('decoded frame probe → bytes=${bytes.length} mean=$mean');
    } catch (e) {
      final message = e.toString();
      _updateDiagnostics(capturedFrameError: message);
      _logDebug('decoded frame probe failed → $message');
    } finally {
      _frameProbeInFlight = false;
    }
  }

  Future<int> _meanBrightnessFromEncodedImage(Uint8List bytes) async {
    final codec = await ui.instantiateImageCodec(bytes);
    final frame = await codec.getNextFrame();
    final image = frame.image;
    try {
      final data = await image.toByteData(format: ui.ImageByteFormat.rawRgba);
      if (data == null) return 0;
      final rgba = data.buffer.asUint8List();
      final pixels = image.width * image.height;
      if (pixels == 0) return 0;
      final sampleEvery = (pixels / 4096).ceil().clamp(1, pixels);
      var sum = 0;
      var count = 0;
      for (var pixel = 0; pixel < pixels; pixel += sampleEvery) {
        final offset = pixel * 4;
        final r = rgba[offset];
        final g = rgba[offset + 1];
        final b = rgba[offset + 2];
        sum += ((r * 299) + (g * 587) + (b * 114)) ~/ 1000;
        count += 1;
      }
      return count == 0 ? 0 : sum ~/ count;
    } finally {
      image.dispose();
    }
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
      'modifiers': {'ctrl': ctrl, 'alt': alt, 'shift': shift, 'meta': meta},
    });
  }

  void sendText(String text) {
    _sendInputEvent({'type': 'type_text', 'text': text});
  }

  void sendClientRenderState(Map<String, dynamic> state) {
    _sendInputEvent({
      'type': 'client_render_state',
      'sent_at': DateTime.now().toIso8601String(),
      ...state,
    });
  }

  void _flushPendingInputEvents() {
    if (_dataChannel?.state != RTCDataChannelState.RTCDataChannelOpen) {
      return;
    }
    if (NoiseService.isEnforced && !_secureActive) {
      return;
    }
    final pending = List<Map<String, dynamic>>.from(_pendingInputEvents);
    _pendingInputEvents.clear();
    for (final event in pending) {
      _sendInputEventNow(event);
    }
  }

  void _sendInputEvent(Map<String, dynamic> event) {
    if (_dataChannel?.state == RTCDataChannelState.RTCDataChannelOpen &&
        (!NoiseService.isEnforced || _secureActive)) {
      _sendInputEventNow(event);
    } else {
      _pendingInputEvents.add(event);
    }
  }

  void _sendInputEventNow(Map<String, dynamic> event) {
    final channel = _dataChannel;
    if (channel?.state != RTCDataChannelState.RTCDataChannelOpen) return;
    final text = jsonEncode(event);
    if (!NoiseService.isEnforced) {
      unawaited(channel!.send(RTCDataChannelMessage(text)));
      return;
    }
    final handle = _secureHandle;
    if (!_secureActive || handle == null) {
      _pendingInputEvents.add(event);
      return;
    }
    final ciphertext = NoiseService.encrypt(
      handle: handle,
      plaintext: utf8.encode(text),
    );
    final frame = NoiseService.encodeAppDataFrame(
      NexusAppDataKind.inputJson,
      ciphertext,
    );
    unawaited(channel!.send(RTCDataChannelMessage.fromBinary(frame)));
  }

  bool get isInputChannelOpen =>
      _dataChannel?.state == RTCDataChannelState.RTCDataChannelOpen &&
      (!NoiseService.isEnforced || _secureActive);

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
    _frameProbeTimer?.cancel();
    _disconnectedRecoveryTimer?.cancel();
    unawaited(_tearDownPeer());
    unawaited(_remoteRenderer?.dispose());
    _remoteRenderer = null;
    _stateController.close();
    _qualityController.close();
    _monitorsController.close();
    _hostClipboardController.close();
    _windowsController.close();
    _hostErrorController.close();
    _debugLogController.close();
    _hostFrameController.close();
    _reconnectController.close();
    _diagnosticsController.close();
  }
}

final webRTCSessionProvider = Provider.family<WebRTCSession, String>((
  ref,
  hostDeviceId,
) {
  final deviceService = ref.read(deviceServiceProvider);
  final clientId =
      ref.watch(mobileClientIdProvider).valueOrNull ?? 'mobile-pending';

  final session = WebRTCSession(
    hostDeviceId: hostDeviceId,
    clientId: clientId,
    deviceService: deviceService,
    trustStore: ref.read(hostTrustStoreProvider),
    signalingUrl: ref.read(serverEndpointsProvider).signalingBaseUrl,
  );
  ref.onDispose(() => session.dispose());
  return session;
});

final sessionStateProvider = StreamProvider.family<SessionState, String>((
  ref,
  hostDeviceId,
) {
  final session = ref.watch(webRTCSessionProvider(hostDeviceId));
  return session.stateStream;
});

final connectionQualityProvider =
    StreamProvider.family<ConnectionQuality, String>((ref, hostDeviceId) {
      final session = ref.watch(webRTCSessionProvider(hostDeviceId));
      return session.qualityStream;
    });

final sessionFailureProvider = Provider.family<String?, String>((
  ref,
  hostDeviceId,
) {
  final session = ref.watch(webRTCSessionProvider(hostDeviceId));
  return session.failureReason;
});

final sessionReconnectAttemptProvider = StreamProvider.family<int, String>((
  ref,
  hostDeviceId,
) {
  final session = ref.watch(webRTCSessionProvider(hostDeviceId));
  return session.reconnectAttemptStream;
});

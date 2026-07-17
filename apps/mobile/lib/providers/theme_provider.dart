import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:shared_preferences/shared_preferences.dart';

/// App settings persisted locally
class AppSettings {
  final bool hapticFeedback;
  final bool showLatency;
  final String scalingMode; // fit, readable, pixel
  final bool trackpadMode;
  final int targetFps;
  final bool autoConnect;
  final String colorDepth; // high, medium, low
  final bool adjustForNetwork;
  final int trackpadSensitivity; // 0-100
  final bool mapCtrlAltDel;
  final int bandwidthLimitMbps; // 0 = unlimited
  final bool useNearestRelay;
  final String preferredTransport; // auto, p2p, relay
  final bool biometricUnlock;
  final int sessionLockMinutes;
  final bool clipboardSync;
  final bool auditLogging;
  final bool hostViewOnly;
  final bool requireControlConfirmation;
  final bool fileTransferEnabled;
  final bool audioStreamingEnabled;
  final bool telemetryEnabled;
  final String copilotModelEndpoint;

  /// low | balanced | high | ultra — sent to host as stream_resolution
  final String streamResolution;

  const AppSettings({
    this.hapticFeedback = true,
    this.showLatency = true,
    this.scalingMode = 'fit',
    this.trackpadMode = false,
    this.targetFps = 60,
    this.autoConnect = false,
    this.colorDepth = 'high',
    this.adjustForNetwork = false,
    this.trackpadSensitivity = 50,
    this.mapCtrlAltDel = false,
    this.bandwidthLimitMbps = 40,
    this.useNearestRelay = true,
    this.preferredTransport = 'auto',
    this.biometricUnlock = false,
    this.sessionLockMinutes = 5,
    this.clipboardSync = true,
    this.auditLogging = false,
    this.hostViewOnly = false,
    this.requireControlConfirmation = false,
    this.fileTransferEnabled = true,
    this.audioStreamingEnabled = false,
    this.telemetryEnabled = false,
    this.copilotModelEndpoint = '',
    this.streamResolution = 'high',
  });

  AppSettings copyWith({
    bool? hapticFeedback,
    bool? showLatency,
    String? scalingMode,
    bool? trackpadMode,
    int? targetFps,
    bool? autoConnect,
    String? colorDepth,
    bool? adjustForNetwork,
    int? trackpadSensitivity,
    bool? mapCtrlAltDel,
    int? bandwidthLimitMbps,
    bool? useNearestRelay,
    String? preferredTransport,
    bool? biometricUnlock,
    int? sessionLockMinutes,
    bool? clipboardSync,
    bool? auditLogging,
    bool? hostViewOnly,
    bool? requireControlConfirmation,
    bool? fileTransferEnabled,
    bool? audioStreamingEnabled,
    bool? telemetryEnabled,
    String? copilotModelEndpoint,
    String? streamResolution,
  }) {
    return AppSettings(
      hapticFeedback: hapticFeedback ?? this.hapticFeedback,
      showLatency: showLatency ?? this.showLatency,
      scalingMode: scalingMode ?? this.scalingMode,
      trackpadMode: trackpadMode ?? this.trackpadMode,
      targetFps: targetFps ?? this.targetFps,
      autoConnect: autoConnect ?? this.autoConnect,
      colorDepth: colorDepth ?? this.colorDepth,
      adjustForNetwork: adjustForNetwork ?? this.adjustForNetwork,
      trackpadSensitivity: trackpadSensitivity ?? this.trackpadSensitivity,
      mapCtrlAltDel: mapCtrlAltDel ?? this.mapCtrlAltDel,
      bandwidthLimitMbps: bandwidthLimitMbps ?? this.bandwidthLimitMbps,
      useNearestRelay: useNearestRelay ?? this.useNearestRelay,
      preferredTransport: preferredTransport ?? this.preferredTransport,
      biometricUnlock: biometricUnlock ?? this.biometricUnlock,
      sessionLockMinutes: sessionLockMinutes ?? this.sessionLockMinutes,
      clipboardSync: clipboardSync ?? this.clipboardSync,
      auditLogging: auditLogging ?? this.auditLogging,
      hostViewOnly: hostViewOnly ?? this.hostViewOnly,
      requireControlConfirmation:
          requireControlConfirmation ?? this.requireControlConfirmation,
      fileTransferEnabled: fileTransferEnabled ?? this.fileTransferEnabled,
      audioStreamingEnabled:
          audioStreamingEnabled ?? this.audioStreamingEnabled,
      telemetryEnabled: telemetryEnabled ?? this.telemetryEnabled,
      copilotModelEndpoint: copilotModelEndpoint ?? this.copilotModelEndpoint,
      streamResolution: streamResolution ?? this.streamResolution,
    );
  }

  static AppSettings fromJson(Map<String, dynamic> json) {
    return AppSettings(
      hapticFeedback: json['hapticFeedback'] as bool? ?? true,
      showLatency: json['showLatency'] as bool? ?? true,
      scalingMode: json['scalingMode'] as String? ?? 'fit',
      trackpadMode: json['trackpadMode'] as bool? ?? false,
      targetFps: json['targetFps'] as int? ?? 60,
      autoConnect: json['autoConnect'] as bool? ?? false,
      colorDepth: json['colorDepth'] as String? ?? 'high',
      adjustForNetwork: json['adjustForNetwork'] as bool? ?? false,
      trackpadSensitivity: json['trackpadSensitivity'] as int? ?? 50,
      mapCtrlAltDel: json['mapCtrlAltDel'] as bool? ?? false,
      bandwidthLimitMbps: json['bandwidthLimitMbps'] as int? ?? 40,
      useNearestRelay: json['useNearestRelay'] as bool? ?? true,
      preferredTransport: json['preferredTransport'] as String? ?? 'auto',
      biometricUnlock: json['biometricUnlock'] as bool? ?? false,
      sessionLockMinutes: json['sessionLockMinutes'] as int? ?? 5,
      clipboardSync: json['clipboardSync'] as bool? ?? true,
      auditLogging: json['auditLogging'] as bool? ?? false,
      hostViewOnly: json['hostViewOnly'] as bool? ?? false,
      requireControlConfirmation:
          json['requireControlConfirmation'] as bool? ?? false,
      fileTransferEnabled: json['fileTransferEnabled'] as bool? ?? true,
      audioStreamingEnabled: json['audioStreamingEnabled'] as bool? ?? false,
      telemetryEnabled: json['telemetryEnabled'] as bool? ?? false,
      copilotModelEndpoint: json['copilotModelEndpoint'] as String? ?? '',
      streamResolution: json['streamResolution'] as String? ?? 'high',
    );
  }

  Map<String, dynamic> toJson() => {
        'hapticFeedback': hapticFeedback,
        'showLatency': showLatency,
        'scalingMode': scalingMode,
        'trackpadMode': trackpadMode,
        'targetFps': targetFps,
        'autoConnect': autoConnect,
        'colorDepth': colorDepth,
        'adjustForNetwork': adjustForNetwork,
        'trackpadSensitivity': trackpadSensitivity,
        'mapCtrlAltDel': mapCtrlAltDel,
        'bandwidthLimitMbps': bandwidthLimitMbps,
        'useNearestRelay': useNearestRelay,
        'preferredTransport': preferredTransport,
        'biometricUnlock': biometricUnlock,
        'sessionLockMinutes': sessionLockMinutes,
        'clipboardSync': clipboardSync,
        'auditLogging': auditLogging,
        'hostViewOnly': hostViewOnly,
        'requireControlConfirmation': requireControlConfirmation,
        'fileTransferEnabled': fileTransferEnabled,
        'audioStreamingEnabled': audioStreamingEnabled,
        'telemetryEnabled': telemetryEnabled,
        'copilotModelEndpoint': copilotModelEndpoint,
        'streamResolution': streamResolution,
      };
}

class SettingsNotifier extends StateNotifier<AppSettings> {
  SettingsNotifier() : super(const AppSettings()) {
    _load();
  }

  static const _key = 'nexus_app_settings';
  static const _firstSessionKey = 'nexus_first_session_scaling';

  /// On the very first remote session, force Fit scaling so taps map cleanly
  /// before the user discovers Fill/Pixel modes.
  Future<void> ensureFitForFirstSession() async {
    final prefs = await SharedPreferences.getInstance();
    if (prefs.getBool(_firstSessionKey) == true) return;
    await prefs.setBool(_firstSessionKey, true);
    if (state.scalingMode != 'fit') {
      await setScalingMode('fit');
    }
  }

  Future<void> _load() async {
    final prefs = await SharedPreferences.getInstance();
    final raw = prefs.getString(_key);
    if (raw != null) {
      try {
        final parts = raw.split('|');
        if (parts.length >= 5) {
          state = AppSettings(
            hapticFeedback: parts[0] == '1',
            showLatency: parts[1] == '1',
            scalingMode: parts[2],
            trackpadMode: parts[3] == '1',
            targetFps: int.tryParse(parts[4]) ?? 60,
            autoConnect: parts.length > 5 ? parts[5] == '1' : false,
            colorDepth: parts.length > 6 ? parts[6] : 'high',
            adjustForNetwork: parts.length > 7 ? parts[7] == '1' : false,
            trackpadSensitivity:
                parts.length > 8 ? int.tryParse(parts[8]) ?? 50 : 50,
            mapCtrlAltDel: parts.length > 9 ? parts[9] == '1' : false,
            bandwidthLimitMbps:
                parts.length > 10 ? int.tryParse(parts[10]) ?? 40 : 40,
            useNearestRelay: parts.length > 11 ? parts[11] == '1' : true,
            preferredTransport: parts.length > 12 ? parts[12] : 'auto',
            biometricUnlock: parts.length > 13 ? parts[13] == '1' : false,
            sessionLockMinutes:
                parts.length > 14 ? int.tryParse(parts[14]) ?? 5 : 5,
            clipboardSync: parts.length > 15 ? parts[15] == '1' : true,
            auditLogging: parts.length > 16 ? parts[16] == '1' : false,
            streamResolution: parts.length > 17 ? parts[17] : 'high',
            hostViewOnly: parts.length > 18 ? parts[18] == '1' : false,
            requireControlConfirmation:
                parts.length > 19 ? parts[19] == '1' : false,
            fileTransferEnabled: parts.length > 20 ? parts[20] == '1' : true,
            audioStreamingEnabled: parts.length > 21 ? parts[21] == '1' : false,
            telemetryEnabled: parts.length > 22 ? parts[22] == '1' : false,
            copilotModelEndpoint: parts.length > 23 ? parts[23] : '',
          );
          if (state.streamResolution != 'high' ||
              state.adjustForNetwork ||
              state.bandwidthLimitMbps < 40) {
            state = state.copyWith(
              streamResolution: 'high',
              adjustForNetwork: false,
              bandwidthLimitMbps:
                  state.bandwidthLimitMbps < 40 ? 40 : state.bandwidthLimitMbps,
            );
            await _save();
          }
        }
      } catch (_) {}
    }
  }

  Future<void> _save() async {
    final prefs = await SharedPreferences.getInstance();
    final s = state;
    await prefs.setString(
      _key,
      [
        s.hapticFeedback ? '1' : '0',
        s.showLatency ? '1' : '0',
        s.scalingMode,
        s.trackpadMode ? '1' : '0',
        '${s.targetFps}',
        s.autoConnect ? '1' : '0',
        s.colorDepth,
        s.adjustForNetwork ? '1' : '0',
        '${s.trackpadSensitivity}',
        s.mapCtrlAltDel ? '1' : '0',
        '${s.bandwidthLimitMbps}',
        s.useNearestRelay ? '1' : '0',
        s.preferredTransport,
        s.biometricUnlock ? '1' : '0',
        '${s.sessionLockMinutes}',
        s.clipboardSync ? '1' : '0',
        s.auditLogging ? '1' : '0',
        s.streamResolution,
        s.hostViewOnly ? '1' : '0',
        s.requireControlConfirmation ? '1' : '0',
        s.fileTransferEnabled ? '1' : '0',
        s.audioStreamingEnabled ? '1' : '0',
        s.telemetryEnabled ? '1' : '0',
        s.copilotModelEndpoint,
      ].join('|'),
    );
  }

  Future<void> update(AppSettings settings) async {
    state = settings;
    await _save();
  }

  Future<void> setHapticFeedback(bool v) async =>
      update(state.copyWith(hapticFeedback: v));

  Future<void> setShowLatency(bool v) async =>
      update(state.copyWith(showLatency: v));

  Future<void> setScalingMode(String v) async =>
      update(state.copyWith(scalingMode: v));

  Future<void> setTrackpadMode(bool v) async =>
      update(state.copyWith(trackpadMode: v));

  Future<void> setTargetFps(int v) async =>
      update(state.copyWith(targetFps: v));

  Future<void> setAutoConnect(bool v) async =>
      update(state.copyWith(autoConnect: v));

  Future<void> setColorDepth(String v) async =>
      update(state.copyWith(colorDepth: v));

  Future<void> setAdjustForNetwork(bool v) async =>
      update(state.copyWith(adjustForNetwork: v));

  Future<void> setTrackpadSensitivity(int v) async =>
      update(state.copyWith(trackpadSensitivity: v));

  Future<void> setMapCtrlAltDel(bool v) async =>
      update(state.copyWith(mapCtrlAltDel: v));

  Future<void> setBandwidthLimitMbps(int v) async =>
      update(state.copyWith(bandwidthLimitMbps: v));

  Future<void> setUseNearestRelay(bool v) async =>
      update(state.copyWith(useNearestRelay: v));

  Future<void> setPreferredTransport(String v) async =>
      update(state.copyWith(preferredTransport: v));

  Future<void> setBiometricUnlock(bool v) async =>
      update(state.copyWith(biometricUnlock: v));

  Future<void> setSessionLockMinutes(int v) async =>
      update(state.copyWith(sessionLockMinutes: v));

  Future<void> setClipboardSync(bool v) async =>
      update(state.copyWith(clipboardSync: v));

  Future<void> setAuditLogging(bool v) async =>
      update(state.copyWith(auditLogging: v));

  Future<void> setHostViewOnly(bool v) async =>
      update(state.copyWith(hostViewOnly: v));

  Future<void> setRequireControlConfirmation(bool v) async =>
      update(state.copyWith(requireControlConfirmation: v));

  Future<void> setFileTransferEnabled(bool v) async =>
      update(state.copyWith(fileTransferEnabled: v));

  Future<void> setAudioStreamingEnabled(bool v) async =>
      update(state.copyWith(audioStreamingEnabled: v));

  Future<void> setTelemetryEnabled(bool v) async =>
      update(state.copyWith(telemetryEnabled: v));

  Future<void> setCopilotModelEndpoint(String v) async =>
      update(state.copyWith(copilotModelEndpoint: v));

  Future<void> setStreamResolution(String v) async =>
      update(state.copyWith(streamResolution: v));
}

final settingsProvider =
    StateNotifierProvider<SettingsNotifier, AppSettings>((ref) {
  return SettingsNotifier();
});

/// Theme mode (light/dark/system)
class ThemeModeNotifier extends StateNotifier<ThemeMode> {
  ThemeModeNotifier() : super(ThemeMode.dark) {
    _load();
  }

  Future<void> _load() async {
    final prefs = await SharedPreferences.getInstance();
    final index = prefs.getInt('theme_mode') ?? 2;
    state = ThemeMode.values[index.clamp(0, 2)];
  }

  Future<void> setThemeMode(ThemeMode mode) async {
    state = mode;
    final prefs = await SharedPreferences.getInstance();
    await prefs.setInt('theme_mode', mode.index);
  }
}

final themeModeProvider =
    StateNotifierProvider<ThemeModeNotifier, ThemeMode>((ref) {
  return ThemeModeNotifier();
});

/// Simulated key fingerprint for E2EE display
final keyFingerprintProvider = Provider<String>((ref) {
  return '4A:7F:2B:9C:D1:E8:F3:05:6A:7B:8C:9D:AE:BF:C0:D1:E2:F3:04';
});

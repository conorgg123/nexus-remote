import 'dart:async';

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:go_router/go_router.dart';

import '../models/device.dart';
import '../models/host_frame.dart';
import '../models/monitor.dart';
import '../models/remote_window.dart';
import '../models/video_render_strategy.dart';
import '../providers/recent_devices_provider.dart';
import '../providers/theme_provider.dart';
import '../services/device_service.dart';
import '../services/webrtc_service.dart';
import '../theme/nexus_motion.dart';
import '../theme/nexus_theme.dart';
import '../utils/relative_move_accumulator.dart';
import '../utils/remote_coordinate_mapper.dart';
import '../widgets/app_picker_sheet.dart';
import '../widgets/fade_reveal.dart';
import '../widgets/fallback_frame_view.dart';
import '../widgets/nexus_sheet.dart';
import '../widgets/quality_indicator.dart';
import '../widgets/session_text_input_bar.dart';
import '../widgets/session_toolbar.dart';

class SessionScreen extends ConsumerStatefulWidget {
  final String deviceId;

  const SessionScreen({super.key, required this.deviceId});

  @override
  ConsumerState<SessionScreen> createState() => _SessionScreenState();
}

class _SessionScreenState extends ConsumerState<SessionScreen> {
  WebRTCSession? _session;
  bool _showToolbar = true;
  bool _showKeyboard = false;
  Device? _device;

  final Map<int, Offset> _pointers = {};
  Offset? _tapDownPosition;
  Offset? _lastKnownPosition;
  Offset? _lastTwoFingerCenter;
  bool _touchMoved = false;
  double _currentScale = 1.0;
  double _scaleStart = 1.0;
  Offset _panOffset = Offset.zero;
  Offset _panStart = Offset.zero;
  Offset _scaleFocalStart = Offset.zero;
  final RelativeMoveAccumulator _relativeAccumulator =
      RelativeMoveAccumulator();
  List<RemoteMonitor> _monitors = [];
  StreamSubscription<List<RemoteMonitor>>? _monitorsSub;
  StreamSubscription<String>? _clipboardSub;
  StreamSubscription<String>? _hostErrorSub;
  StreamSubscription<String>? _debugLogSub;
  StreamSubscription<SessionDiagnostics>? _diagnosticsSub;
  StreamSubscription<HostFrame>? _hostFrameSub;
  String? _hostError;
  HostFrame? _fallbackFrame;
  int _fallbackImageSequence = 0;
  String? _fallbackDecodeError;
  DateTime? _fallbackFrameReceivedAt;
  bool _showDebugLog = false;
  final List<String> _debugLines = [];
  SessionDiagnostics _diagnostics = const SessionDiagnostics();
  VoidCallback? _rendererListener;
  DateTime? _lastRenderTelemetryAt;
  Size _lastStageSize = Size.zero;
  Rect? _activeStreamCrop;
  String? _focusedWindowTitle;
  Offset? _remoteCursor;
  int? _focusedHwnd;
  bool _sasPromptShown = false;
  bool _trustedThisSession = false;
  Timer? _windowFollowTimer;
  Timer? _clipboardSyncTimer;
  StreamSubscription<List<RemoteWindow>>? _followWindowsSub;
  String? _lastLocalClipboardText;
  String? _lastHostClipboardText;

  bool get _isMacHost => _device?.platform == DevicePlatform.macos;

  @override
  void initState() {
    super.initState();
    SystemChrome.setEnabledSystemUIMode(SystemUiMode.immersiveSticky);
    WidgetsBinding.instance.addPostFrameCallback((_) => _bootstrap());
  }

  Future<void> _bootstrap() async {
    await ref.read(settingsProvider.notifier).ensureFitForFirstSession();
    await ref.read(mobileClientIdProvider.future);
    if (!mounted) return;

    ref.invalidate(webRTCSessionProvider(widget.deviceId));

    final devices = ref.read(devicesProvider).valueOrNull ?? [];
    for (final d in devices) {
      if (d.id == widget.deviceId) {
        _device = d;
        break;
      }
    }

    final session = ref.read(webRTCSessionProvider(widget.deviceId));
    _session = session;
    _diagnostics = session.diagnostics;

    _monitorsSub = session.monitorsStream.listen((monitors) {
      if (mounted) setState(() => _monitors = monitors);
    });

    _clipboardSub = session.hostClipboardStream.listen((text) async {
      if (!ref.read(settingsProvider).clipboardSync) return;
      _lastHostClipboardText = text;
      _lastLocalClipboardText = text;
      await Clipboard.setData(ClipboardData(text: text));
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(content: Text('Copied ${text.length} chars from host')),
      );
    });

    _hostErrorSub = session.hostErrorStream.listen((message) {
      if (mounted) setState(() => _hostError = message);
    });

    final latestFrame = session.latestHostFrame;
    if (latestFrame != null) {
      _handleHostFrame(latestFrame);
    }
    _hostFrameSub = session.hostFrameStream.listen(_handleHostFrame);

    _debugLines.addAll(session.debugLogLines);
    _debugLogSub = session.debugLogStream.listen((line) {
      if (!mounted) return;
      setState(() {
        _debugLines.add(line);
        if (_debugLines.length > 80) _debugLines.removeAt(0);
      });
    });
    _diagnosticsSub = session.diagnosticsStream.listen((diagnostics) {
      if (!mounted) return;
      setState(() => _diagnostics = diagnostics);
      if (diagnostics.e2eeActive && !_sasPromptShown && !_trustedThisSession) {
        _sasPromptShown = true;
        if (_isKnownTrustedDevice()) {
          _trustedThisSession = true;
        } else {
          unawaited(_confirmSasTrust(diagnostics.securitySas));
        }
      }
    });

    await session.initialize();
    final renderer = session.remoteRenderer;
    if (renderer != null) {
      _rendererListener = () {
        if (!mounted) return;
        setState(() {
          if (renderer.renderVideo) _hostError = null;
        });
      };
      renderer.addListener(_rendererListener!);
    }
    await session.connect(
      options: SessionConnectOptions.fromSettings(
        ref.read(settingsProvider),
      ),
    );
    _startPersistentClipboardSync(session);
  }

  void _startPersistentClipboardSync(WebRTCSession session) {
    _clipboardSyncTimer?.cancel();
    _clipboardSyncTimer = Timer.periodic(const Duration(seconds: 2), (_) async {
      if (!mounted || !ref.read(settingsProvider).clipboardSync) return;
      final data = await Clipboard.getData(Clipboard.kTextPlain);
      final text = data?.text;
      if (text == null || text.isEmpty || text == _lastLocalClipboardText) {
        session.pullHostClipboard();
        return;
      }
      if (text.length > 1024 * 1024) return;
      _lastLocalClipboardText = text;
      if (text != _lastHostClipboardText) {
        session.pushHostClipboard(text);
      }
      session.pullHostClipboard();
    });
  }

  bool _isKnownTrustedDevice() {
    final device = _device;
    if (device == null) return false;
    return ref
        .read(recentDevicesProvider)
        .any((entry) => entry.deviceId == device.id && entry.trustedAt != null);
  }

  Future<void> _confirmSasTrust(String sas) async {
    if (!mounted) return;
    final confirmed = await showDialog<bool>(
      context: context,
      barrierDismissible: false,
      builder: (context) => AlertDialog(
        title: const Text('Verify secure session'),
        content: Text('Confirm this code matches the host dashboard:\n\n$sas'),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Disconnect'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Confirm'),
          ),
        ],
      ),
    );
    if (!mounted) return;
    if (confirmed == true && _device != null) {
      _trustedThisSession = true;
      await ref.read(recentDevicesProvider.notifier).recordConnection(_device!);
    } else {
      await _session?.disconnect();
    }
  }

  @override
  void dispose() {
    _monitorsSub?.cancel();
    _clipboardSub?.cancel();
    _hostErrorSub?.cancel();
    _debugLogSub?.cancel();
    _diagnosticsSub?.cancel();
    _hostFrameSub?.cancel();
    _clipboardSyncTimer?.cancel();
    _stopWindowFollow();
    final renderer = _session?.remoteRenderer;
    final rendererListener = _rendererListener;
    if (renderer != null && rendererListener != null) {
      renderer.removeListener(rendererListener);
    }
    SystemChrome.setEnabledSystemUIMode(SystemUiMode.edgeToEdge);
    _session?.disconnect();
    super.dispose();
  }

  void _handleHostFrame(HostFrame frame) {
    if (!mounted) return;
    setState(() {
      _fallbackFrame = frame;
      _fallbackFrameReceivedAt = DateTime.now();
      _fallbackImageSequence = frame.sequence;
      _fallbackDecodeError = null;
    });
    _sendRenderTelemetry('host_frame');
  }

  void _clearFallbackFrame() {
    setState(() {
      _fallbackFrame = null;
      _fallbackFrameReceivedAt = null;
      _fallbackImageSequence = 0;
      _fallbackDecodeError = null;
    });
  }

  void _cycleScaling() {
    const modes = ['fit', 'fill', 'readable', 'pixel'];
    final current = ref.read(settingsProvider).scalingMode;
    final index = modes.indexOf(current);
    final next = modes[(index < 0 ? 0 : index + 1) % modes.length];
    ref.read(settingsProvider.notifier).setScalingMode(next);
    setState(() {
      if (next != 'pixel') {
        _currentScale = 1.0;
        _scaleStart = 1.0;
        _panOffset = Offset.zero;
        _panStart = Offset.zero;
        _scaleFocalStart = Offset.zero;
      }
    });
  }

  Future<void> _handleClipboard() async {
    final settings = ref.read(settingsProvider);
    if (!settings.clipboardSync) return;

    final action = await showNexusSheet<String>(
      context: context,
      builder: (ctx) => SafeArea(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            ListTile(
              leading: const Icon(Icons.upload),
              title: const Text('Paste to host'),
              onTap: () => Navigator.pop(ctx, 'paste'),
            ),
            ListTile(
              leading: const Icon(Icons.download),
              title: const Text('Copy from host'),
              onTap: () => Navigator.pop(ctx, 'pull'),
            ),
          ],
        ),
      ),
    );

    if (action == 'pull') {
      _session?.pullHostClipboard();
      return;
    }
    if (action != 'paste') return;

    final data = await Clipboard.getData(Clipboard.kTextPlain);
    final text = data?.text;
    if (text == null || text.isEmpty) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('Clipboard is empty')),
      );
      return;
    }

    _session?.sendText(text);
    if (!mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(content: Text('Pasted ${text.length} characters to host')),
    );
  }

  void _sendCtrlAltDel() {
    final session = _session;
    if (session == null) return;
    if (_isMacHost) return;
    session.sendKeyEvent('Delete', true, ctrl: true, alt: true);
    session.sendKeyEvent('Delete', false, ctrl: true, alt: true);
    if (ref.read(settingsProvider).hapticFeedback) {
      HapticFeedback.heavyImpact();
    }
  }

  void _sendAltTab() {
    final session = _session;
    if (session == null) return;
    if (_isMacHost) {
      session.sendSystemCommand('app_switcher');
    } else {
      session.sendAltTab();
    }
    if (ref.read(settingsProvider).hapticFeedback) {
      HapticFeedback.mediumImpact();
    }
  }

  void _sendStartMenu() {
    final session = _session;
    if (session == null) return;
    if (_isMacHost) {
      session.sendSystemCommand('spotlight');
    } else {
      session.sendStartMenu();
    }
    if (ref.read(settingsProvider).hapticFeedback) {
      HapticFeedback.mediumImpact();
    }
  }

  void _showAppPicker() {
    final session = _session;
    if (session == null) return;
    showNexusSheet<void>(
      context: context,
      isScrollControlled: true,
      builder: (ctx) => AppPickerSheet(
        session: session,
        platform: _device?.platform ?? DevicePlatform.windows,
        onFocusWindow: _focusWindowFromPicker,
      ),
    );
  }

  void _focusWindowFromPicker(RemoteWindow window) {
    if (window.bounds == null) {
      unawaited(ref.read(settingsProvider.notifier).setScalingMode('readable'));
      return;
    }

    final session = _session;
    final viewport = _lastStageSize;
    if (session == null || viewport.width <= 0 || viewport.height <= 0) {
      unawaited(ref.read(settingsProvider.notifier).setScalingMode('readable'));
      return;
    }

    final selectedMonitor = _selectedMonitor(session);
    final remoteSize = _fullRemoteDesktopSize(session);
    if (remoteSize.width <= 0 || remoteSize.height <= 0) return;

    final fullRemote = Offset.zero & remoteSize;
    final targetBounds = selectedMonitor == null
        ? window.bounds
        : window.boundsInRemotePixels(selectedMonitor);
    if (targetBounds == null) {
      unawaited(ref.read(settingsProvider.notifier).setScalingMode('readable'));
      return;
    }
    final target = targetBounds.inflate(4).intersect(fullRemote);
    if (target.width <= 20 || target.height <= 20) {
      unawaited(ref.read(settingsProvider.notifier).setScalingMode('readable'));
      return;
    }

    session.setStreamCrop(target);
    // The host now streams only this app/window region. Use contain-fit so the
    // full app stays visible on tall iPhone screens instead of cover-cropping
    // the app sides.
    unawaited(ref.read(settingsProvider.notifier).setScalingMode('fit'));
    setState(() {
      _activeStreamCrop = target;
      _focusedWindowTitle = window.title;
      _showToolbar = false;
      _showKeyboard = false;
      _currentScale = 1.0;
      _scaleStart = 1.0;
      _panOffset = Offset.zero;
      _panStart = Offset.zero;
      _scaleFocalStart = Offset.zero;
      _remoteCursor = null;
      _focusedHwnd = window.hwnd;
    });
    _startWindowFollow();
  }

  void _exitWindowFocusMode() {
    _stopWindowFollow();
    _session?.clearStreamCrop();
    unawaited(ref.read(settingsProvider.notifier).setScalingMode('fit'));
    setState(() {
      _activeStreamCrop = null;
      _focusedHwnd = null;
      _focusedWindowTitle = null;
      _showToolbar = true;
      _currentScale = 1.0;
      _scaleStart = 1.0;
      _panOffset = Offset.zero;
      _panStart = Offset.zero;
      _scaleFocalStart = Offset.zero;
      _remoteCursor = null;
    });
  }

  // --- Live window follow ---------------------------------------------------
  // While an app/window is focused, poll its bounds and re-crop so the stream
  // tracks the window as it moves or resizes. Cadence is conservative because
  // the macOS window list is AppleScript-backed; tune on device.
  static const Duration _windowFollowInterval = Duration(milliseconds: 700);

  void _startWindowFollow() {
    _stopWindowFollow();
    final session = _session;
    if (session == null) return;
    _followWindowsSub = session.windowsStream.listen(_onFollowWindows);
    _windowFollowTimer = Timer.periodic(
      _windowFollowInterval,
      (_) => _session?.requestWindows(),
    );
    session.requestWindows();
  }

  void _stopWindowFollow() {
    _windowFollowTimer?.cancel();
    _windowFollowTimer = null;
    _followWindowsSub?.cancel();
    _followWindowsSub = null;
  }

  void _onFollowWindows(List<RemoteWindow> windows) {
    final hwnd = _focusedHwnd;
    final session = _session;
    if (hwnd == null || session == null) return;
    RemoteWindow? match;
    for (final w in windows) {
      if (w.hwnd == hwnd) {
        match = w;
        break;
      }
    }
    if (match == null) return; // window absent from this poll; keep last crop
    final target = _cropTargetForWindow(match, session);
    if (target == null) return;
    final current = _activeStreamCrop;
    if (current != null && _rectApproxEquals(current, target, 2.0)) return;
    session.setStreamCrop(target);
    setState(() {
      _activeStreamCrop = target;
      _remoteCursor = null;
    });
  }

  /// Crop rect (full-desktop remote pixels) for [window], or null if it has no
  /// usable bounds. Mirrors the target math in [_focusWindowFromPicker].
  Rect? _cropTargetForWindow(RemoteWindow window, WebRTCSession session) {
    final remoteSize = _fullRemoteDesktopSize(session);
    if (remoteSize.width <= 0 || remoteSize.height <= 0) return null;
    final selectedMonitor = _selectedMonitor(session);
    final targetBounds = selectedMonitor == null
        ? window.bounds
        : window.boundsInRemotePixels(selectedMonitor);
    if (targetBounds == null) return null;
    final target = targetBounds.inflate(4).intersect(Offset.zero & remoteSize);
    if (target.width <= 20 || target.height <= 20) return null;
    return target;
  }

  bool _rectApproxEquals(Rect a, Rect b, double tol) {
    return (a.left - b.left).abs() <= tol &&
        (a.top - b.top).abs() <= tol &&
        (a.right - b.right).abs() <= tol &&
        (a.bottom - b.bottom).abs() <= tol;
  }

  @override
  Widget build(BuildContext context) {
    final sessionState = ref.watch(sessionStateProvider(widget.deviceId));
    final settings = ref.watch(settingsProvider);
    final session = _session;
    final scalingMode = settings.scalingMode;
    final isLandscape =
        MediaQuery.sizeOf(context).width > MediaQuery.sizeOf(context).height;

    ref.listen(sessionStateProvider(widget.deviceId), (previous, next) {
      next.whenData((state) {
        if (state != SessionState.connected && _fallbackFrame != null) {
          _clearFallbackFrame();
        }
        if (state == SessionState.connected &&
            previous?.valueOrNull != SessionState.connected &&
            settings.hapticFeedback) {
          HapticFeedback.mediumImpact();
        }
      });
    });

    ref.listen(settingsProvider, (previous, next) {
      if (session == null) return;
      if (previous?.streamResolution != next.streamResolution ||
          previous?.targetFps != next.targetFps ||
          previous?.colorDepth != next.colorDepth ||
          previous?.bandwidthLimitMbps != next.bandwidthLimitMbps) {
        session.pushSessionPreferences();
      }
    });

    if (!isLandscape && _showToolbar && session != null) {
      return Scaffold(
        backgroundColor: Colors.black,
        body: _buildPortraitSession(
          session,
          sessionState,
          settings,
          scalingMode,
        ),
      );
    }

    return Scaffold(
      backgroundColor: Colors.black,
      body: _buildFullscreenSession(
        session,
        sessionState,
        settings,
        scalingMode,
        isLandscape,
      ),
    );
  }

  Widget _buildPortraitSession(
    WebRTCSession session,
    AsyncValue<SessionState> sessionState,
    AppSettings settings,
    String scalingMode,
  ) {
    return Column(
      children: [
        _buildSessionHeader(settings),
        Expanded(
          child: Padding(
            padding: const EdgeInsets.fromLTRB(12, 4, 12, 10),
            child: ClipRRect(
              borderRadius: BorderRadius.circular(18),
              child: DecoratedBox(
                decoration: BoxDecoration(
                  color: Colors.black,
                  border: Border.all(
                    color: NexusTheme.border.withValues(alpha: 0.72),
                  ),
                ),
                child: SizedBox.expand(
                  child: _buildSessionStage(
                    session,
                    sessionState,
                    settings,
                    scalingMode,
                  ),
                ),
              ),
            ),
          ),
        ),
        if (_showDebugLog)
          Padding(
            padding: const EdgeInsets.fromLTRB(12, 0, 12, 10),
            child: _buildDebugLogPanelContent(maxHeight: 170),
          ),
        SessionToolbar(
          keyboardVisible: _showKeyboard,
          trackpadActive: settings.trackpadMode,
          scalingMode: scalingMode,
          onKeyboardToggle: () =>
              setState(() => _showKeyboard = !_showKeyboard),
          onTrackpadToggle: () => ref
              .read(settingsProvider.notifier)
              .setTrackpadMode(!settings.trackpadMode),
          onFitToggle: _cycleScaling,
          onClipboard: _handleClipboard,
          onMonitors: _monitors.isEmpty ? null : _showMonitorPicker,
          onStartMenu: _sendStartMenu,
          onAppPicker: _showAppPicker,
          onAltTab: _sendAltTab,
          onCtrlAltDel: _isMacHost ? null : _sendCtrlAltDel,
          onDisconnect: _handleDisconnect,
          startMenuLabel: _isMacHost ? 'Spotlight' : 'Start',
          appPickerLabel: _isMacHost ? 'Mac Apps' : 'Apps',
          altTabLabel: _isMacHost ? 'Cmd+Tab' : 'Alt+Tab',
        ),
        // Portrait keyboard is a hard show/hide on purpose: it participates
        // in Column layout, and animating layout (height) violates the
        // transform/opacity-only rule. The fullscreen overlay variant fades.
        if (_showKeyboard) ...[
          const SizedBox(height: 8),
          SessionTextInputBar(
            onText: session.sendText,
            onBackspace: () =>
                _sendVirtualKey(session, 'Backspace', const <String, bool>{}),
            onEnter: () =>
                _sendVirtualKey(session, 'Enter', const <String, bool>{}),
            onDismiss: () => setState(() => _showKeyboard = false),
          ),
        ],
        SizedBox(height: MediaQuery.paddingOf(context).bottom + 8),
      ],
    );
  }

  Widget _buildFullscreenSession(
    WebRTCSession? session,
    AsyncValue<SessionState> sessionState,
    AppSettings settings,
    String scalingMode,
    bool isLandscape,
  ) {
    final connected = sessionState.valueOrNull == SessionState.connected;
    final renderer = session?.remoteRenderer;
    final hasFallbackFrame = _fallbackFrame != null;
    final waitingForVideo = session != null &&
        connected &&
        !hasFallbackFrame &&
        (renderer == null || !renderer.renderVideo);

    return Stack(
      fit: StackFit.expand,
      children: [
        if (session != null)
          Positioned.fill(child: _buildVideoRenderer(session, scalingMode)),
        if (session != null)
          Positioned.fill(child: _buildGestureLayer(session, settings)),
        if (session != null)
          Positioned.fill(
            child: IgnorePointer(
              child: _buildCursorOverlay(session, scalingMode),
            ),
          ),
        Builder(builder: (context) {
          final SessionState? state = sessionState.valueOrNull;
          final bool connected = state == SessionState.connected;
          final bool failed = sessionState.hasError;
          return FadeReveal(
            visible: !connected && !failed,
            duration: NexusMotion.chromeIn,
            exitDuration: NexusMotion.reveal,
            child: _buildConnectingOverlay(state ?? SessionState.connecting),
          );
        }),
        if (sessionState.hasError)
          _buildErrorOverlay(sessionState.error.toString()),
        FadeReveal(
          visible: waitingForVideo,
          child: _buildWaitingForVideoOverlay(),
        ),
        Positioned(
          top: MediaQuery.paddingOf(context).top + 8,
          left: 12,
          child: _buildInputModeHint(settings),
        ),
        if (_focusedWindowTitle != null)
          Positioned(
            top: MediaQuery.paddingOf(context).top + 56,
            left: 12,
            right: 12,
            child: _buildWindowFocusChip(),
          ),
        Positioned(
          top: MediaQuery.paddingOf(context).top + 8,
          right: 12,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              IconButton(
                style: IconButton.styleFrom(
                  backgroundColor: NexusTheme.surface.withValues(alpha: 0.85),
                ),
                icon: Icon(
                  _showDebugLog ? Icons.bug_report : Icons.bug_report_outlined,
                  color: _showDebugLog
                      ? NexusTheme.primary
                      : NexusTheme.textPrimary,
                ),
                onPressed: () => setState(() => _showDebugLog = !_showDebugLog),
              ),
              IconButton(
                style: IconButton.styleFrom(
                  backgroundColor: NexusTheme.surface.withValues(alpha: 0.85),
                ),
                icon: Icon(
                    _showToolbar ? Icons.visibility_off : Icons.visibility),
                color: NexusTheme.textPrimary,
                onPressed: () => setState(() => _showToolbar = !_showToolbar),
              ),
            ],
          ),
        ),
        if (_showDebugLog) _buildDebugLogPanel(),
        Positioned(
          top: 0,
          left: 0,
          right: 0,
          child: FadeReveal(
            visible: _showToolbar,
            slideFrom: const Offset(0, -0.15),
            child: _buildSessionHeader(settings),
          ),
        ),
        Positioned(
          bottom: isLandscape ? 12 : 32,
          left: 0,
          right: 0,
          child: FadeReveal(
            visible: _showToolbar,
            slideFrom: const Offset(0, 0.25),
            child: SessionToolbar(
              keyboardVisible: _showKeyboard,
              trackpadActive: settings.trackpadMode,
              scalingMode: scalingMode,
              onKeyboardToggle: () =>
                  setState(() => _showKeyboard = !_showKeyboard),
              onTrackpadToggle: () => ref
                  .read(settingsProvider.notifier)
                  .setTrackpadMode(!settings.trackpadMode),
              onFitToggle: _cycleScaling,
              onClipboard: _handleClipboard,
              onMonitors: _monitors.isEmpty ? null : _showMonitorPicker,
              onStartMenu: _sendStartMenu,
              onAppPicker: _showAppPicker,
              onAltTab: _sendAltTab,
              onCtrlAltDel: _isMacHost ? null : _sendCtrlAltDel,
              onDisconnect: _handleDisconnect,
              startMenuLabel: _isMacHost ? 'Spotlight' : 'Start',
              appPickerLabel: _isMacHost ? 'Mac Apps' : 'Apps',
              altTabLabel: _isMacHost ? 'Cmd+Tab' : 'Alt+Tab',
            ),
          ),
        ),
        if (session != null) ...[
          Positioned(
            bottom: isLandscape ? 88 : 122,
            left: 0,
            right: 0,
            child: FadeReveal(
              visible: _showKeyboard,
              slideFrom: const Offset(0, 0.20),
              child: SessionTextInputBar(
                onText: session.sendText,
                onBackspace: () => _sendVirtualKey(
                    session, 'Backspace', const <String, bool>{}),
                onEnter: () =>
                    _sendVirtualKey(session, 'Enter', const <String, bool>{}),
                onDismiss: () => setState(() => _showKeyboard = false),
              ),
            ),
          ),
        ],
      ],
    );
  }

  Widget _buildSessionStage(
    WebRTCSession session,
    AsyncValue<SessionState> sessionState,
    AppSettings settings,
    String scalingMode,
  ) {
    final connected = sessionState.valueOrNull == SessionState.connected;
    final renderer = session.remoteRenderer;
    final waitingForVideo = connected &&
        _fallbackFrame == null &&
        (renderer == null || !renderer.renderVideo);

    return Stack(
      fit: StackFit.expand,
      children: [
        Positioned.fill(child: _buildVideoRenderer(session, scalingMode)),
        Positioned.fill(child: _buildGestureLayer(session, settings)),
        Positioned.fill(
          child: IgnorePointer(
            child: _buildCursorOverlay(session, scalingMode),
          ),
        ),
        Builder(builder: (context) {
          final SessionState? state = sessionState.valueOrNull;
          final bool connected = state == SessionState.connected;
          final bool failed = sessionState.hasError;
          return FadeReveal(
            visible: !connected && !failed,
            duration: NexusMotion.chromeIn,
            exitDuration: NexusMotion.reveal,
            child: _buildConnectingOverlay(state ?? SessionState.connecting),
          );
        }),
        if (sessionState.hasError)
          _buildErrorOverlay(sessionState.error.toString()),
        FadeReveal(
          visible: waitingForVideo,
          child: _buildWaitingForVideoOverlay(),
        ),
        Positioned(top: 10, left: 10, child: _buildInputModeHint(settings)),
        if (_focusedWindowTitle != null)
          Positioned(
            top: 52,
            left: 10,
            right: 10,
            child: _buildWindowFocusChip(),
          ),
      ],
    );
  }

  Widget _buildCursorOverlay(WebRTCSession session, String scalingMode) {
    final cursor = _remoteCursor;
    if (cursor == null) return const SizedBox.shrink();
    return LayoutBuilder(
      builder: (context, constraints) {
        final mapper = _mapperForViewport(
          session,
          Size(constraints.maxWidth, constraints.maxHeight),
          scalingMode,
        );
        final local = mapper.mapRemoteToLocal(cursor);
        if (local == null) return const SizedBox.shrink();
        return Stack(
          children: [
            Positioned(
              left: local.dx - 2,
              top: local.dy - 2,
              child: Transform.rotate(
                angle: -0.55,
                child: const Icon(
                  Icons.navigation,
                  color: Colors.white,
                  size: 22,
                  shadows: [
                    Shadow(color: Colors.black, blurRadius: 6),
                    Shadow(color: NexusTheme.primary, blurRadius: 10),
                  ],
                ),
              ),
            ),
          ],
        );
      },
    );
  }

  Widget _buildInputModeHint(AppSettings settings) {
    final text = settings.trackpadMode
        ? 'Tap clicks point · Drag moves cursor'
        : 'Tap clicks point · Drag follows finger';
    return DecoratedBox(
      decoration: BoxDecoration(
        color: Colors.black.withValues(alpha: 0.62),
        borderRadius: BorderRadius.circular(999),
        border: Border.all(color: NexusTheme.border.withValues(alpha: 0.72)),
      ),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            const Icon(Icons.ads_click, size: 14, color: NexusTheme.primary),
            const SizedBox(width: 6),
            Text(
              text,
              style: const TextStyle(
                color: NexusTheme.textPrimary,
                fontSize: 11,
                fontWeight: FontWeight.w700,
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildWindowFocusChip() {
    return Material(
      color: Colors.transparent,
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
        decoration: BoxDecoration(
          color: NexusTheme.surface.withValues(alpha: 0.88),
          borderRadius: BorderRadius.circular(14),
          border: Border.all(color: NexusTheme.primary.withValues(alpha: 0.35)),
        ),
        child: Row(
          children: [
            const Icon(Icons.filter_center_focus,
                size: 18, color: NexusTheme.primary),
            const SizedBox(width: 8),
            Expanded(
              child: Text(
                _focusedWindowTitle ?? 'Focused window',
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(
                  color: NexusTheme.textPrimary,
                  fontWeight: FontWeight.w800,
                ),
              ),
            ),
            TextButton.icon(
              onPressed: _exitWindowFocusMode,
              icon: const Icon(Icons.fullscreen_exit, size: 16),
              label: const Text('Exit'),
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildDebugLogPanelContent({double maxHeight = 180}) {
    return Material(
      color: Colors.black.withValues(alpha: 0.82),
      borderRadius: BorderRadius.circular(8),
      child: ConstrainedBox(
        constraints: BoxConstraints(maxHeight: maxHeight),
        child: Padding(
          padding: const EdgeInsets.all(8),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  const Expanded(
                    child: Text(
                      'Live diagnostics',
                      style: TextStyle(
                        color: Color(0xFFBB86FC),
                        fontSize: 12,
                        fontWeight: FontWeight.w600,
                      ),
                    ),
                  ),
                  Text(
                    _diagnostics.sessionState.name,
                    style: TextStyle(
                      color: _diagnostics.sessionState == SessionState.connected
                          ? NexusTheme.success
                          : NexusTheme.warning,
                      fontSize: 10,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 6),
              _buildDiagnosticsSummary(),
              const SizedBox(height: 8),
              Expanded(
                child: SingleChildScrollView(
                  reverse: true,
                  child: SelectableText(
                    _debugLines.isEmpty
                        ? 'Waiting for events…'
                        : _debugLines.join('\n'),
                    style: const TextStyle(
                      color: Color(0xFFB0BEC5),
                      fontSize: 10,
                      fontFamily: 'Menlo',
                      height: 1.35,
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildDiagnosticsSummary() {
    final d = _diagnostics;
    final rows = [
      'e2ee=${d.e2eeActive ? 'active' : 'pending'} sas=${d.securitySas.isEmpty ? '—' : d.securitySas}',
      'view=${d.videoRenderMode} last_msg=${d.lastDataMessageType} dc_rx=${d.dataMessagesReceived} frame_rx=${d.hostFrameMessagesReceived} dbg_rx=${d.hostDebugMessagesReceived}',
      'pc=${d.peerConnectionState} ice=${d.iceConnectionState} dc=${d.dataChannelState}',
      'track=${d.remoteTrackAttached ? 'yes' : 'no'} render=${d.renderVideo ? 'yes' : 'no'} renderer=${d.rendererWidth}x${d.rendererHeight}',
      'rtp=${d.inboundBytes}B ${d.inboundBitrateKbps}kbps fps=${d.decodedFps} frames=${d.framesDecoded}/${d.framesReceived} key=${d.keyFramesDecoded} lost=${d.packetsLost}',
      if (d.hostSamplesSent > 0)
        'host=${d.hostSamplesSent} samples ${d.hostBytesSent}B last=${d.hostLastSampleBytes}B',
      if (d.hostSampleFps > 0 || d.hostRawFps > 0)
        'host_fps sample=${d.hostSampleFps} raw=${d.hostRawFps} drop=${d.hostDropFps} repeat=${d.hostRepeatFps} kbps=${d.hostEncodeBitrateKbps}',
      if (d.hostRawFramesSubmitted > 0 || d.hostRawFramesDropped > 0)
        'host_raw=${d.hostRawFramesSubmitted} drop=${d.hostRawFramesDropped} repeat=${d.hostRepeatedInputFrames}',
      if (d.hostSamplesSent > 0)
        'host_rtp=${d.hostRtpPacketsSent} packets ${d.hostRtpBytesSent}B',
      if (d.hostIcePath.isNotEmpty)
        'host_ice=${d.hostIcePath} rtt=${d.hostIceRttMs}ms local=${d.hostLocalCandidate} remote=${d.hostRemoteCandidate}',
      if (d.capturedFrameBytes > 0)
        'capture=${d.capturedFrameBytes}B mean=${d.capturedFrameMean}',
      if (d.capturedFrameError.isNotEmpty)
        'capture_error=${d.capturedFrameError}',
      if (d.fallbackFrameSequence > 0)
        'fallback=#${d.fallbackFrameSequence} ${d.fallbackFrameWidth}x${d.fallbackFrameHeight} ${d.fallbackFrameBytes}B age=${_fallbackFrameAgeMs()}ms',
      if (_fallbackImageSequence > 0) 'fallback_view=#$_fallbackImageSequence',
      if (_fallbackDecodeError != null)
        'fallback_decode_error=$_fallbackDecodeError',
      if (d.hostPipelineState.isNotEmpty) 'mac=${d.hostPipelineState}',
      if (d.hostError.isNotEmpty) 'host_error=${d.hostError}',
    ];

    return DecoratedBox(
      decoration: BoxDecoration(
        color: NexusTheme.surface.withValues(alpha: 0.62),
        borderRadius: BorderRadius.circular(6),
        border: Border.all(color: NexusTheme.border.withValues(alpha: 0.7)),
      ),
      child: Padding(
        padding: const EdgeInsets.all(6),
        child: SelectableText(
          rows.join('\n'),
          style: const TextStyle(
            color: Color(0xFFE0E7FF),
            fontSize: 10,
            fontFamily: 'Menlo',
            height: 1.35,
          ),
        ),
      ),
    );
  }

  void _sendVirtualKey(
    WebRTCSession session,
    String key,
    Map<String, bool> modifiers,
  ) {
    session.sendKeyEvent(
      key,
      true,
      ctrl: modifiers['ctrl'] ?? false,
      alt: modifiers['alt'] ?? false,
      shift: modifiers['shift'] ?? false,
      meta: modifiers['meta'] ?? false,
    );
    session.sendKeyEvent(key, false);
  }

  Widget _buildSessionHeader(AppSettings settings) {
    return SafeArea(
      bottom: false,
      child: Container(
        margin: const EdgeInsets.fromLTRB(12, 8, 12, 8),
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 12),
        decoration: BoxDecoration(
          gradient: LinearGradient(
            colors: [
              NexusTheme.surfaceElevated.withValues(alpha: 0.95),
              Colors.black.withValues(alpha: 0.82),
            ],
            begin: Alignment.topLeft,
            end: Alignment.bottomRight,
          ),
          borderRadius: BorderRadius.circular(18),
          border: Border.all(color: NexusTheme.border.withValues(alpha: 0.8)),
        ),
        child: Row(
          children: [
            Container(
              width: 48,
              height: 48,
              decoration: BoxDecoration(
                gradient: LinearGradient(
                  colors: [
                    NexusTheme.primary.withValues(alpha: 0.22),
                    NexusTheme.surface,
                  ],
                  begin: Alignment.topLeft,
                  end: Alignment.bottomRight,
                ),
                borderRadius: BorderRadius.circular(14),
                border: Border.all(
                  color: NexusTheme.primary.withValues(alpha: 0.42),
                ),
              ),
              child: const Icon(
                Icons.desktop_windows_outlined,
                color: NexusTheme.primary,
              ),
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  const Text(
                    'Nexus Remote',
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontSize: 16,
                      fontWeight: FontWeight.w800,
                      color: NexusTheme.textPrimary,
                    ),
                  ),
                  Row(
                    children: [
                      _StatusDot(
                        connected: _session?.state == SessionState.connected,
                      ),
                      const SizedBox(width: 6),
                      Flexible(
                        child: Text(
                          _device?.name ?? 'Connecting to host',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: const TextStyle(
                            fontSize: 12,
                            color: NexusTheme.textSecondary,
                          ),
                        ),
                      ),
                    ],
                  ),
                ],
              ),
            ),
            if (settings.showLatency) ...[
              QualityIndicator(deviceId: widget.deviceId),
              const SizedBox(width: 8),
            ],
            const _SessionStatusChip(
              icon: Icons.lock_outline,
              label: 'WebRTC',
              color: NexusTheme.success,
            ),
            const SizedBox(width: 6),
            IconButton(
              icon: const Icon(Icons.keyboard_arrow_down),
              color: NexusTheme.textPrimary,
              style: IconButton.styleFrom(
                backgroundColor: Colors.white.withValues(alpha: 0.04),
                side: const BorderSide(color: NexusTheme.border),
              ),
              onPressed: _showSessionQuickMenu,
            ),
          ],
        ),
      ),
    );
  }

  void _showSessionQuickMenu() {
    showNexusSheet<void>(
      context: context,
      builder: (ctx) => SafeArea(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            ListTile(
              leading: Icon(
                _showToolbar ? Icons.visibility_off : Icons.visibility,
                color: NexusTheme.primary,
              ),
              title: Text(_showToolbar ? 'Hide controls' : 'Show controls'),
              onTap: () {
                Navigator.pop(ctx);
                setState(() => _showToolbar = !_showToolbar);
              },
            ),
            ListTile(
              leading: const Icon(Icons.fit_screen, color: NexusTheme.primary),
              title: const Text('Cycle scaling mode'),
              subtitle: Text(ref.read(settingsProvider).scalingMode),
              onTap: () {
                Navigator.pop(ctx);
                _cycleScaling();
              },
            ),
            ListTile(
              leading: Icon(
                _showDebugLog ? Icons.bug_report : Icons.bug_report_outlined,
                color: NexusTheme.primary,
              ),
              title: Text(
                _showDebugLog
                    ? 'Hide live diagnostics'
                    : 'Show live diagnostics',
              ),
              onTap: () {
                Navigator.pop(ctx);
                setState(() => _showDebugLog = !_showDebugLog);
              },
            ),
            ListTile(
              leading: const Icon(Icons.call_end, color: NexusTheme.error),
              title: const Text('Disconnect'),
              onTap: () {
                Navigator.pop(ctx);
                _handleDisconnect();
              },
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildVideoRenderer(WebRTCSession session, String scalingMode) {
    final renderer = session.remoteRenderer;
    final fallbackFrame = _fallbackFrame;
    final renderMode = chooseVideoRenderMode(
      hasRenderer: renderer != null,
      hasFallbackFrame: fallbackFrame != null,
    );
    if (_diagnostics.videoRenderMode != renderMode.name) {
      scheduleMicrotask(() {
        session.setVideoRenderMode(renderMode.name);
      });
    }

    Widget? content;
    if (renderMode == VideoRenderMode.fallback && fallbackFrame != null) {
      content = FallbackFrameView(
        sequence: fallbackFrame.sequence,
        bytes: fallbackFrame.bytes,
        fit: _getImageFit(scalingMode),
        onDecoded: (sequence) {
          if (!mounted || _fallbackFrame?.sequence != sequence) return;
          if (_fallbackImageSequence == sequence &&
              _fallbackDecodeError == null) {
            return;
          }
          setState(() {
            _fallbackImageSequence = sequence;
            _fallbackDecodeError = null;
          });
          _sendRenderTelemetry('decoded');
        },
        onDecodeError: (sequence, error) {
          if (!mounted || _fallbackFrame?.sequence != sequence) return;
          setState(() => _fallbackDecodeError = error);
          _sendRenderTelemetry('decode_error');
        },
      );
    } else if (renderMode == VideoRenderMode.native && renderer != null) {
      content = RTCVideoView(
        renderer,
        objectFit: _getObjectFit(scalingMode),
        mirror: false,
        filterQuality: FilterQuality.low,
        placeholderBuilder: (_) => const Center(
          child: Icon(Icons.desktop_windows_outlined,
              size: 72, color: Colors.white24),
        ),
      );
    }

    content ??= Center(
      child: fallbackFrame != null && _fallbackDecodeError != null
          ? Padding(
              padding: const EdgeInsets.all(24),
              child: Text(
                'Fallback decode failed\n$_fallbackDecodeError',
                textAlign: TextAlign.center,
                style: const TextStyle(color: NexusTheme.error),
              ),
            )
          : const Icon(
              Icons.desktop_windows_outlined,
              size: 72,
              color: Colors.white24,
            ),
    );

    if (scalingMode == 'readable') {
      content = Transform.scale(scale: 1.2, child: content);
    } else if (scalingMode == 'pixel') {
      content = Transform.translate(
        offset: _panOffset,
        child: Transform.scale(scale: _currentScale, child: content),
      );
    }

    return LayoutBuilder(
      builder: (context, constraints) {
        final stageSize = Size(constraints.maxWidth, constraints.maxHeight);
        _lastStageSize = stageSize;
        scheduleMicrotask(
          () => _sendRenderTelemetry('stage', stageSize: stageSize),
        );
        return ColoredBox(
          color: Colors.black,
          child: SizedBox.expand(child: content),
        );
      },
    );
  }

  int _fallbackFrameAgeMs() {
    final receivedAt = _fallbackFrameReceivedAt;
    if (receivedAt == null) return 0;
    return DateTime.now().difference(receivedAt).inMilliseconds;
  }

  void _sendRenderTelemetry(String event, {Size? stageSize}) {
    final session = _session;
    if (session == null || !session.isInputChannelOpen) return;

    final now = DateTime.now();
    final last = _lastRenderTelemetryAt;
    final important = event == 'decoded' || event == 'decode_error';
    if (!important &&
        last != null &&
        now.difference(last) < const Duration(seconds: 1)) {
      return;
    }
    _lastRenderTelemetryAt = now;

    final frame = _fallbackFrame;
    session.sendClientRenderState({
      'event': event,
      'view': _diagnostics.videoRenderMode,
      'frame_rx': _diagnostics.hostFrameMessagesReceived,
      'last_msg': _diagnostics.lastDataMessageType,
      'fallback_seq': frame?.sequence ?? 0,
      'fallback_bytes': frame?.bytes.length ?? 0,
      'fallback_width': frame?.width ?? 0,
      'fallback_height': frame?.height ?? 0,
      'fallback_age_ms': _fallbackFrameAgeMs(),
      'fallback_view_seq': _fallbackImageSequence,
      'fallback_decode_error': _fallbackDecodeError ?? '',
      'pc': _diagnostics.peerConnectionState,
      'ice': _diagnostics.iceConnectionState,
      'dc': _diagnostics.dataChannelState,
      'renderer':
          '${_diagnostics.rendererWidth}x${_diagnostics.rendererHeight}',
      'decoded_fps': _diagnostics.decodedFps,
      'bitrate_kbps': _diagnostics.inboundBitrateKbps,
      'latency_ms': _diagnostics.latencyMs,
      'frames_decoded': _diagnostics.framesDecoded,
      'frames_received': _diagnostics.framesReceived,
      'packets_lost': _diagnostics.packetsLost,
      'host_samples': _diagnostics.hostSamplesSent,
      'host_raw': _diagnostics.hostRawFramesSubmitted,
      'host_drop': _diagnostics.hostRawFramesDropped,
      'host_repeat': _diagnostics.hostRepeatedInputFrames,
      'host_sample_fps': _diagnostics.hostSampleFps,
      'host_raw_fps': _diagnostics.hostRawFps,
      'host_drop_fps': _diagnostics.hostDropFps,
      'host_repeat_fps': _diagnostics.hostRepeatFps,
      'host_bitrate_kbps': _diagnostics.hostEncodeBitrateKbps,
      'host_ice': _diagnostics.hostIcePath,
      'render_video': _diagnostics.renderVideo,
      'stream_crop': _activeStreamCrop == null
          ? ''
          : '${_activeStreamCrop!.left.round()},${_activeStreamCrop!.top.round()},${_activeStreamCrop!.width.round()}x${_activeStreamCrop!.height.round()}',
      'stage': stageSize == null
          ? ''
          : '${stageSize.width.toStringAsFixed(0)}x${stageSize.height.toStringAsFixed(0)}',
    });
  }

  RTCVideoViewObjectFit _getObjectFit(String scalingMode) {
    switch (scalingMode) {
      case 'fill':
        return RTCVideoViewObjectFit.RTCVideoViewObjectFitCover;
      default:
        return RTCVideoViewObjectFit.RTCVideoViewObjectFitContain;
    }
  }

  BoxFit _getImageFit(String scalingMode) {
    switch (scalingMode) {
      case 'fill':
        return BoxFit.cover;
      default:
        return BoxFit.contain;
    }
  }

  RemoteMonitor? _selectedMonitor(WebRTCSession session) {
    if (_monitors.isEmpty) return null;
    final idx = session.selectedMonitorIndex;
    RemoteMonitor? selected;
    if (idx != null) {
      for (final monitor in _monitors) {
        if (monitor.index == idx) {
          selected = monitor;
          break;
        }
      }
    }
    selected ??= _monitors.firstWhere(
      (m) => m.isPrimary,
      orElse: () => _monitors.first,
    );
    return selected;
  }

  Size _remoteDesktopSize(WebRTCSession session) {
    final crop = _activeStreamCrop;
    if (crop != null) return crop.size;
    return _fullRemoteDesktopSize(session);
  }

  Size _fullRemoteDesktopSize(WebRTCSession session) {
    final selected = _selectedMonitor(session);
    if (selected == null) return const Size(1920, 1080);
    return Size(selected.width.toDouble(), selected.height.toDouble());
  }

  Offset _streamPointToHostPoint(Offset point) {
    final crop = _activeStreamCrop;
    if (crop == null) return point;
    return point + crop.topLeft;
  }

  Offset _clampStreamPoint(Offset point, WebRTCSession session) {
    final size = _remoteDesktopSize(session);
    return Offset(
      point.dx.clamp(0.0, size.width),
      point.dy.clamp(0.0, size.height),
    );
  }

  RemoteCoordinateMapper _mapperForViewport(
    WebRTCSession session,
    Size viewport,
    String scalingMode,
  ) {
    return RemoteCoordinateMapper(
      viewportSize: viewport,
      remoteSize: _remoteDesktopSize(session),
      scalingMode: scalingMode,
      pixelScale: scalingMode == 'pixel' ? _currentScale : 1.0,
      contentOffset: scalingMode == 'pixel' ? _panOffset : Offset.zero,
    );
  }

  void _handlePixelScaleStart(ScaleStartDetails details) {
    _scaleStart = _currentScale;
    _panStart = _panOffset;
    _scaleFocalStart = details.localFocalPoint;
  }

  void _handlePixelScaleUpdate(ScaleUpdateDetails details, Size viewport) {
    final nextScale = (_scaleStart * details.scale).clamp(0.5, 6.0).toDouble();
    final viewportCenter = Offset(viewport.width / 2, viewport.height / 2);
    final focalVector =
        (_scaleFocalStart - viewportCenter - _panStart) / _scaleStart;
    final nextPan =
        details.localFocalPoint - viewportCenter - focalVector * nextScale;

    setState(() {
      _currentScale = nextScale;
      _panOffset = nextPan;
    });
  }

  void _sendRemoteClick(
    WebRTCSession session,
    RemoteCoordinateMapper mapper,
    Offset local,
    String button,
  ) {
    final remote = mapper.mapLocalToRemote(local);
    if (remote == null) {
      session.sendClientRenderState({
        'event': 'tap_miss',
        'tap_local':
            '${local.dx.toStringAsFixed(1)},${local.dy.toStringAsFixed(1)}',
        'tap_button': button,
      });
      return;
    }

    final streamPoint = _clampStreamPoint(remote, session);
    final hostPoint = _streamPointToHostPoint(streamPoint);
    session.sendMouseMove(hostPoint.dx, hostPoint.dy);
    setState(() => _remoteCursor = streamPoint);
    session.sendClientRenderState({
      'event': 'tap_click',
      'tap_local':
          '${local.dx.toStringAsFixed(1)},${local.dy.toStringAsFixed(1)}',
      'tap_stream':
          '${streamPoint.dx.toStringAsFixed(1)},${streamPoint.dy.toStringAsFixed(1)}',
      'tap_host':
          '${hostPoint.dx.toStringAsFixed(1)},${hostPoint.dy.toStringAsFixed(1)}',
      'tap_button': button,
      'stream_crop': _activeStreamCrop == null
          ? ''
          : '${_activeStreamCrop!.left.round()},${_activeStreamCrop!.top.round()},${_activeStreamCrop!.width.round()}x${_activeStreamCrop!.height.round()}',
    });
    session.sendMouseClick(button, true);
    unawaited(Future<void>.delayed(const Duration(milliseconds: 55), () {
      session.sendMouseClick(button, false);
    }));
  }

  Widget _buildGestureLayer(WebRTCSession session, AppSettings settings) {
    final sensitivity = settings.trackpadSensitivity / 50.0;
    final scalingMode = settings.scalingMode;

    return LayoutBuilder(
      builder: (context, constraints) {
        final viewport = Size(constraints.maxWidth, constraints.maxHeight);
        final mapper = _mapperForViewport(session, viewport, scalingMode);

        return Listener(
          onPointerDown: (event) {
            _pointers[event.pointer] = event.localPosition;
            _lastKnownPosition = event.localPosition;
            final remote = mapper.mapLocalToRemote(event.localPosition);
            if (remote != null) {
              setState(
                  () => _remoteCursor = _clampStreamPoint(remote, session));
            }
            if (_pointers.length == 1) {
              _tapDownPosition = event.localPosition;
              _touchMoved = false;
              _relativeAccumulator.reset();
            }
          },
          onPointerMove: (event) {
            _pointers[event.pointer] = event.localPosition;
            _lastKnownPosition = event.localPosition;

            if (_pointers.length >= 2) {
              final positions = _pointers.values.toList();
              final center = Offset(
                (positions[0].dx + positions[1].dx) / 2,
                (positions[0].dy + positions[1].dy) / 2,
              );
              if (_lastTwoFingerCenter != null) {
                final delta = center - _lastTwoFingerCenter!;
                session.sendScroll(delta.dx / 8, -delta.dy / 8);
              }
              _lastTwoFingerCenter = center;
              return;
            }

            final start = _tapDownPosition;
            if (start == null) return;
            final delta = event.localPosition - start;
            if (delta.distance > 22) _touchMoved = true;
            if (!_touchMoved) return;

            if (settings.trackpadMode) {
              final move = _relativeAccumulator.add(
                Offset(delta.dx * sensitivity, delta.dy * sensitivity),
              );
              if (move != Offset.zero) {
                session.sendMouseMove(move.dx, move.dy, relative: true);
                final cursor = _remoteCursor;
                if (cursor != null) {
                  setState(() {
                    _remoteCursor = _clampStreamPoint(cursor + move, session);
                  });
                }
              }
            } else {
              final remote = mapper.mapLocalToRemote(event.localPosition);
              if (remote != null) {
                final hostPoint = _streamPointToHostPoint(remote);
                session.sendMouseMove(hostPoint.dx, hostPoint.dy);
                setState(() => _remoteCursor = remote);
              }
            }
            _tapDownPosition = event.localPosition;
          },
          onPointerUp: (event) {
            if (_pointers.length == 1 && !_touchMoved) {
              _sendRemoteClick(
                session,
                mapper,
                event.localPosition,
                'left',
              );
              if (!_showKeyboard) {
                setState(() => _showKeyboard = true);
              }
              if (settings.hapticFeedback) HapticFeedback.selectionClick();
            }
            _pointers.remove(event.pointer);
            if (_pointers.length < 2) _lastTwoFingerCenter = null;
            if (_pointers.isEmpty) {
              _tapDownPosition = null;
              _touchMoved = false;
            }
          },
          onPointerSignal: (event) {
            if (event is PointerScrollEvent) {
              session.sendScroll(
                event.scrollDelta.dx / 10,
                -event.scrollDelta.dy / 10,
              );
            }
          },
          child: GestureDetector(
            behavior: HitTestBehavior.translucent,
            onLongPress: () {
              final pos = _lastKnownPosition;
              if (pos == null) return;
              _sendRemoteClick(
                session,
                mapper,
                pos,
                'right',
              );
              if (settings.hapticFeedback) HapticFeedback.mediumImpact();
            },
            onDoubleTap: () {
              final pos = _lastKnownPosition;
              if (pos == null) return;
              _sendRemoteClick(
                session,
                mapper,
                pos,
                'left',
              );
              _sendRemoteClick(
                session,
                mapper,
                pos,
                'left',
              );
              if (settings.hapticFeedback) HapticFeedback.lightImpact();
            },
            onScaleStart: scalingMode == 'pixel'
                ? (details) => _handlePixelScaleStart(details)
                : null,
            onScaleUpdate: scalingMode == 'pixel'
                ? (details) {
                    // Trackpad mode: one finger = relative cursor (handled by
                    // the Listener). Don't also pan the zoom with it — that
                    // fight made the trackpad feel broken. Two fingers still
                    // pan/zoom.
                    if (settings.trackpadMode && details.pointerCount < 2) {
                      return;
                    }
                    _handlePixelScaleUpdate(details, viewport);
                  }
                : null,
            child: const SizedBox.expand(),
          ),
        );
      },
    );
  }

  Widget _buildConnectingOverlay(SessionState state) {
    final reconnectAsync =
        ref.watch(sessionReconnectAttemptProvider(widget.deviceId));
    final attempt =
        reconnectAsync.valueOrNull ?? _session?.reconnectAttempt ?? 0;
    final maxAttempts = _session?.maxReconnectAttempts ?? 10;

    final message = switch (state) {
      SessionState.connecting => 'Connecting to host…',
      SessionState.signaling => 'Waiting for host to answer…',
      SessionState.reconnecting => attempt > 0
          ? 'Reconnecting… (attempt $attempt of $maxAttempts)'
          : 'Reconnecting via relay…',
      _ => 'Initializing…',
    };

    final detail = ref.watch(sessionFailureProvider(widget.deviceId));

    return Container(
      color: Colors.black87,
      child: Center(
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 32),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              const CircularProgressIndicator(color: NexusTheme.primary),
              const SizedBox(height: 24),
              AnimatedSwitcher(
                duration: NexusMotion.gentle(context, NexusMotion.swap),
                switchInCurve: NexusMotion.easeOut,
                switchOutCurve: NexusMotion.easeOut,
                child: Text(
                  message,
                  key: ValueKey<String>(message),
                  style: const TextStyle(color: Colors.white, fontSize: 18),
                  textAlign: TextAlign.center,
                ),
              ),
              if (detail != null && detail.isNotEmpty) ...[
                const SizedBox(height: 12),
                Text(
                  detail,
                  style: const TextStyle(
                      color: NexusTheme.textSecondary, fontSize: 14),
                  textAlign: TextAlign.center,
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildDebugLogPanel() {
    return Positioned(
      left: 8,
      right: 8,
      bottom: MediaQuery.paddingOf(context).bottom + 96,
      child: _buildDebugLogPanelContent(),
    );
  }

  Widget _buildWaitingForVideoOverlay() {
    final hostDetail = _hostError;
    return Container(
      color: Colors.black54,
      child: Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const CircularProgressIndicator(color: NexusTheme.primary),
            const SizedBox(height: 16),
            const Text(
              'Waiting for desktop video…',
              style: TextStyle(color: Colors.white, fontSize: 16),
            ),
            if (hostDetail != null && hostDetail.isNotEmpty) ...[
              const SizedBox(height: 12),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 28),
                child: Text(
                  'Host: $hostDetail',
                  style: const TextStyle(
                    color: Color(0xFFFFB74D),
                    fontSize: 13,
                  ),
                  textAlign: TextAlign.center,
                ),
              ),
            ] else ...[
              const SizedBox(height: 8),
              const Padding(
                padding: EdgeInsets.symmetric(horizontal: 28),
                child: Text(
                  'WebRTC is up, but no frames are rendering yet. Open live diagnostics and check inbound bytes, decoded frames, and host video samples.',
                  style:
                      TextStyle(color: NexusTheme.textSecondary, fontSize: 13),
                  textAlign: TextAlign.center,
                ),
              ),
            ],
          ],
        ),
      ),
    );
  }

  Widget _buildErrorOverlay(String error) {
    return Container(
      color: Colors.black87,
      child: Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const Icon(Icons.error_outline, color: NexusTheme.error, size: 64),
            const SizedBox(height: 24),
            const Text(
              'Connection Failed',
              style: TextStyle(
                  color: Colors.white,
                  fontSize: 20,
                  fontWeight: FontWeight.bold),
            ),
            Text(error,
                style: const TextStyle(color: Colors.grey),
                textAlign: TextAlign.center),
            if (ref.watch(sessionFailureProvider(widget.deviceId)) != null) ...[
              const SizedBox(height: 8),
              Text(
                ref.watch(sessionFailureProvider(widget.deviceId))!,
                style: const TextStyle(color: NexusTheme.warning, fontSize: 13),
                textAlign: TextAlign.center,
              ),
            ],
            const SizedBox(height: 24),
            Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                OutlinedButton(
                    onPressed: () => context.go('/'),
                    child: const Text('Back')),
                const SizedBox(width: 16),
                ElevatedButton(
                    onPressed: _bootstrap, child: const Text('Retry')),
              ],
            ),
          ],
        ),
      ),
    );
  }

  void _showMonitorPicker() {
    showNexusSheet<void>(
      context: context,
      builder: (ctx) => SafeArea(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const Padding(
              padding: EdgeInsets.all(16),
              child: Text(
                'Select display',
                style: TextStyle(
                  fontSize: 18,
                  fontWeight: FontWeight.bold,
                  color: NexusTheme.textPrimary,
                ),
              ),
            ),
            ..._monitors.map(
              (monitor) => ListTile(
                leading: Icon(
                  monitor.isPrimary ? Icons.star : Icons.monitor,
                  color: NexusTheme.primary,
                ),
                title: Text(monitor.name),
                subtitle: Text('${monitor.width}×${monitor.height}'),
                onTap: () {
                  _session?.selectMonitor(monitor.index);
                  Navigator.pop(ctx);
                },
              ),
            ),
          ],
        ),
      ),
    );
  }

  void _handleDisconnect() {
    showDialog(
      context: context,
      builder: (context) => AlertDialog(
        backgroundColor: NexusTheme.surface,
        title: const Text('Disconnect?'),
        content: const Text('End this remote session?'),
        actions: [
          TextButton(
              onPressed: () => Navigator.pop(context),
              child: const Text('Cancel')),
          FilledButton(
            onPressed: () {
              Navigator.pop(context);
              _session?.disconnect();
              context.go('/');
            },
            style: FilledButton.styleFrom(backgroundColor: NexusTheme.error),
            child: const Text('Disconnect'),
          ),
        ],
      ),
    );
  }
}

class _SessionStatusChip extends StatelessWidget {
  final IconData icon;
  final String label;
  final Color color;

  const _SessionStatusChip({
    required this.icon,
    required this.label,
    required this.color,
  });

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.12),
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: color.withValues(alpha: 0.35)),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(icon, color: color, size: 15),
          const SizedBox(width: 6),
          Text(
            label,
            style: TextStyle(
              color: color,
              fontSize: 12,
              fontWeight: FontWeight.w800,
            ),
          ),
        ],
      ),
    );
  }
}

class _StatusDot extends StatefulWidget {
  final bool connected;
  const _StatusDot({required this.connected});

  @override
  State<_StatusDot> createState() => _StatusDotState();
}

class _StatusDotState extends State<_StatusDot>
    with SingleTickerProviderStateMixin {
  late final AnimationController _pulse = AnimationController(
    vsync: this,
    duration: NexusMotion.pulse,
  );

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _syncPulse();
  }

  @override
  void didUpdateWidget(_StatusDot oldWidget) {
    super.didUpdateWidget(oldWidget);
    _syncPulse();
  }

  void _syncPulse() {
    final bool shouldPulse = !widget.connected && !NexusMotion.reduce(context);
    if (shouldPulse && !_pulse.isAnimating) {
      _pulse.repeat(reverse: true);
    } else if (!shouldPulse && _pulse.isAnimating) {
      _pulse.stop();
      _pulse.value = 0;
    }
  }

  @override
  void dispose() {
    _pulse.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return FadeTransition(
      opacity: _pulse.drive(
        Tween<double>(begin: 1.0, end: 0.45)
            .chain(CurveTween(curve: Curves.easeInOut)),
      ),
      child: AnimatedContainer(
        duration: NexusMotion.gentle(context, NexusMotion.color),
        curve: NexusMotion.colorEase,
        width: 10,
        height: 10,
        decoration: BoxDecoration(
          shape: BoxShape.circle,
          color: widget.connected ? NexusTheme.success : NexusTheme.warning,
        ),
      ),
    );
  }
}

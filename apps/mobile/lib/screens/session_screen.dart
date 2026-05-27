import 'dart:typed_data';

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:go_router/go_router.dart';

import '../models/device.dart';
import '../providers/recent_devices_provider.dart';
import '../providers/theme_provider.dart';
import '../services/device_service.dart';
import '../services/webrtc_service.dart';
import '../theme/nexus_theme.dart';
import '../widgets/quality_indicator.dart';
import '../widgets/session_toolbar.dart';
import '../widgets/virtual_keyboard.dart';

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
  Uint8List? _jpegFrame;
  Device? _device;

  Offset? _lastPanPosition;
  double _currentScale = 1.0;
  Offset _panOffset = Offset.zero;

  @override
  void initState() {
    super.initState();
    SystemChrome.setEnabledSystemUIMode(SystemUiMode.immersiveSticky);
    WidgetsBinding.instance.addPostFrameCallback((_) => _bootstrap());
  }

  Future<void> _bootstrap() async {
    await ref.read(mobileClientIdProvider.future);
    if (!mounted) return;

    final devices = ref.read(devicesProvider).valueOrNull ?? [];
    for (final d in devices) {
      if (d.id == widget.deviceId) {
        _device = d;
        break;
      }
    }

    final session = ref.read(webRTCSessionProvider(widget.deviceId));
    _session = session;

    session.jpegFrameStream.listen((frame) {
      if (mounted) {
        setState(() => _jpegFrame = frame);
      }
    });

    await session.initialize();
    await session.connect();

    if (_device != null) {
      await ref.read(recentDevicesProvider.notifier).recordConnection(_device!);
    }
  }

  @override
  void dispose() {
    SystemChrome.setEnabledSystemUIMode(SystemUiMode.edgeToEdge);
    _session?.disconnect();
    super.dispose();
  }

  String get _scalingMode => ref.read(settingsProvider).scalingMode;

  void _cycleScaling() {
    const modes = ['fit', 'readable', 'pixel'];
    final current = ref.read(settingsProvider).scalingMode;
    final next = modes[(modes.indexOf(current) + 1) % modes.length];
    ref.read(settingsProvider.notifier).setScalingMode(next);
    setState(() {});
  }

  Future<void> _handleClipboard() async {
    final settings = ref.read(settingsProvider);
    if (!settings.clipboardSync) return;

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
    session.sendKeyEvent('Delete', true, ctrl: true, alt: true);
    session.sendKeyEvent('Delete', false, ctrl: true, alt: true);
    if (ref.read(settingsProvider).hapticFeedback) {
      HapticFeedback.heavyImpact();
    }
  }

  @override
  Widget build(BuildContext context) {
    final sessionState = ref.watch(sessionStateProvider(widget.deviceId));
    final settings = ref.watch(settingsProvider);
    final session = _session;
    final scalingMode = settings.scalingMode;
    final sessionStateValue = sessionState.valueOrNull ?? session?.state;
    final hasVideo = _jpegFrame != null ||
        (session?.remoteRenderer?.srcObject != null);
    final showConnectingOverlay = sessionStateValue != SessionState.connected &&
        sessionStateValue != SessionState.failed &&
        !hasVideo;
    final showWaitingForVideo =
        sessionStateValue == SessionState.connected && !hasVideo;

    return Scaffold(
      backgroundColor: Colors.black,
      body: Stack(
        children: [
          if (session != null) _buildVideoRenderer(session, scalingMode),
          if (session != null) _buildGestureLayer(session, settings),
          sessionState.when(
            data: (state) => showConnectingOverlay
                ? _buildConnectingOverlay(state)
                : const SizedBox.shrink(),
            loading: () => showConnectingOverlay
                ? _buildConnectingOverlay(SessionState.connecting)
                : const SizedBox.shrink(),
            error: (e, _) => _buildErrorOverlay(e.toString()),
          ),
          if (showWaitingForVideo) _buildWaitingForVideoOverlay(),
          Positioned(
            top: 0,
            left: 0,
            right: 0,
            child: _buildSessionHeader(settings),
          ),
          if (_showToolbar)
            Positioned(
              bottom: 32,
              left: 0,
              right: 0,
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
                onCtrlAltDel: _sendCtrlAltDel,
                onDisconnect: _handleDisconnect,
              ),
            ),
          if (_showKeyboard && session != null)
            Positioned(
              bottom: 100,
              left: 0,
              right: 0,
              child: VirtualKeyboard(
                onKey: (key, modifiers) {
                  session.sendKeyEvent(
                    key,
                    true,
                    ctrl: modifiers['ctrl'] ?? false,
                    alt: modifiers['alt'] ?? false,
                    shift: modifiers['shift'] ?? false,
                    meta: modifiers['meta'] ?? false,
                  );
                  session.sendKeyEvent(key, false);
                },
                onText: session.sendText,
              ),
            ),
        ],
      ),
    );
  }

  Widget _buildSessionHeader(AppSettings settings) {
    return SafeArea(
      bottom: false,
      child: AnimatedOpacity(
        opacity: _showToolbar ? 1 : 0,
        duration: const Duration(milliseconds: 200),
        child: Container(
          margin: const EdgeInsets.all(12),
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
          decoration: BoxDecoration(
            color: NexusTheme.surface.withOpacity(0.9),
            borderRadius: BorderRadius.circular(14),
            border: Border.all(color: NexusTheme.border),
          ),
          child: Row(
            children: [
              IconButton(
                icon: const Icon(Icons.arrow_back, size: 20),
                color: NexusTheme.textPrimary,
                onPressed: _handleDisconnect,
                padding: EdgeInsets.zero,
                constraints: const BoxConstraints(),
              ),
              const SizedBox(width: 10),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      _device?.name ?? 'Remote session',
                      style: const TextStyle(
                        fontWeight: FontWeight.w600,
                        color: NexusTheme.textPrimary,
                      ),
                    ),
                    Row(
                      children: [
                        if (settings.showLatency) ...[
                          QualityIndicator(deviceId: widget.deviceId),
                          const SizedBox(width: 8),
                        ],
                        Icon(Icons.lock, size: 12, color: NexusTheme.success),
                        const SizedBox(width: 4),
                        Text(
                          'E2EE',
                          style: TextStyle(
                            fontSize: 11,
                            color: NexusTheme.success,
                          ),
                        ),
                      ],
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildVideoRenderer(WebRTCSession session, String scalingMode) {
    final renderer = session.remoteRenderer;

    Widget? content;
    if (_jpegFrame != null) {
      content = Image.memory(
        _jpegFrame!,
        fit: scalingMode == 'fill' ? BoxFit.cover : BoxFit.contain,
        gaplessPlayback: true,
        errorBuilder: (_, __, ___) => const Center(
          child: Icon(Icons.broken_image_outlined, color: Colors.white38, size: 48),
        ),
      );
    } else if (renderer != null) {
      content = RTCVideoView(renderer, objectFit: _getObjectFit(scalingMode), mirror: false);
    }

    if (content == null) return const SizedBox.shrink();

    if (scalingMode == 'pixel') {
      content = InteractiveViewer(minScale: 0.5, maxScale: 4.0, child: content);
    } else if (scalingMode == 'readable') {
      content = Transform.scale(scale: 1.2, child: content);
    }

    return Positioned.fill(
      child: Transform.translate(
        offset: _panOffset,
        child: Transform.scale(scale: _currentScale, child: content),
      ),
    );
  }

  RTCVideoViewObjectFit _getObjectFit(String scalingMode) {
    switch (scalingMode) {
      case 'fill':
        return RTCVideoViewObjectFit.RTCVideoViewObjectFitCover;
      default:
        return RTCVideoViewObjectFit.RTCVideoViewObjectFitContain;
    }
  }

  Widget _buildGestureLayer(WebRTCSession session, AppSettings settings) {
    final sensitivity = settings.trackpadSensitivity / 50.0;

    return GestureDetector(
      behavior: HitTestBehavior.translucent,
      onTap: () => setState(() => _showToolbar = !_showToolbar),
      onDoubleTap: () {
        if (_lastPanPosition != null) {
          session.sendMouseClick('left', true);
          session.sendMouseClick('left', false);
          if (settings.hapticFeedback) HapticFeedback.lightImpact();
        }
      },
      onLongPress: () {
        if (_lastPanPosition != null) {
          session.sendMouseClick('right', true);
          session.sendMouseClick('right', false);
          if (settings.hapticFeedback) HapticFeedback.mediumImpact();
        }
      },
      onPanStart: (details) => _lastPanPosition = details.localPosition,
      onPanUpdate: (details) {
        if (_lastPanPosition == null) return;
        if (settings.trackpadMode) {
          final delta = details.localPosition - _lastPanPosition!;
          session.sendMouseMove(
            delta.dx * sensitivity,
            delta.dy * sensitivity,
            relative: true,
          );
        } else {
          session.sendMouseMove(
            details.localPosition.dx,
            details.localPosition.dy,
            relative: false,
          );
        }
        _lastPanPosition = details.localPosition;
      },
      onPanEnd: (_) => _lastPanPosition = null,
      onScaleUpdate: (details) {
        setState(() {
          _currentScale = (_currentScale * details.scale).clamp(0.5, 4.0);
        });
      },
      child: Listener(
        onPointerSignal: (event) {
          if (event is PointerScrollEvent) {
            session.sendScroll(event.scrollDelta.dx / 10, -event.scrollDelta.dy / 10);
          }
        },
        child: const SizedBox.expand(),
      ),
    );
  }

  Widget _buildConnectingOverlay(SessionState state) {
    final message = switch (state) {
      SessionState.connecting => 'Connecting...',
      SessionState.signaling => 'Establishing secure connection...',
      SessionState.reconnecting => 'Reconnecting via relay...',
      _ => 'Initializing...',
    };

    return Container(
      color: Colors.black87,
      child: Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            const CircularProgressIndicator(color: NexusTheme.primary),
            const SizedBox(height: 24),
            Text(message, style: const TextStyle(color: Colors.white, fontSize: 18)),
          ],
        ),
      ),
    );
  }

  Widget _buildWaitingForVideoOverlay() {
    return Container(
      color: Colors.black54,
      child: const Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            CircularProgressIndicator(color: NexusTheme.primary),
            SizedBox(height: 24),
            Text(
              'Waiting for video…',
              style: TextStyle(color: Colors.white, fontSize: 18),
            ),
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
              style: TextStyle(color: Colors.white, fontSize: 20, fontWeight: FontWeight.bold),
            ),
            Text(error, style: const TextStyle(color: Colors.grey), textAlign: TextAlign.center),
            const SizedBox(height: 24),
            Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                OutlinedButton(onPressed: () => context.go('/'), child: const Text('Back')),
                const SizedBox(width: 16),
                ElevatedButton(onPressed: _bootstrap, child: const Text('Retry')),
              ],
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
          TextButton(onPressed: () => Navigator.pop(context), child: const Text('Cancel')),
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

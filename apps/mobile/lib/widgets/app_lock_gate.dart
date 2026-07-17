import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../providers/theme_provider.dart';
import '../services/biometric_service.dart';
import '../theme/nexus_motion.dart';
import '../theme/nexus_theme.dart';
import 'fade_reveal.dart';

final biometricServiceProvider = Provider((ref) => BiometricService());

/// Prompts for biometrics when enabled in settings and app returns to foreground
class AppLockGate extends ConsumerStatefulWidget {
  final Widget child;

  const AppLockGate({super.key, required this.child});

  @override
  ConsumerState<AppLockGate> createState() => _AppLockGateState();
}

class _AppLockGateState extends ConsumerState<AppLockGate>
    with WidgetsBindingObserver {
  bool _locked = false;
  bool _checking = false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    WidgetsBinding.instance.addPostFrameCallback((_) => _maybeLock());
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.paused ||
        state == AppLifecycleState.inactive) {
      if (!kDebugMode && ref.read(settingsProvider).biometricUnlock) {
        setState(() => _locked = true);
      }
    } else if (state == AppLifecycleState.resumed) {
      _maybeLock();
    }
  }

  Future<void> _maybeLock() async {
    if (_checking) return;
    if (kDebugMode || !ref.read(settingsProvider).biometricUnlock) {
      if (_locked) setState(() => _locked = false);
      return;
    }

    setState(() {
      _checking = true;
      _locked = true;
    });

    final ok = await ref.read(biometricServiceProvider).authenticate();
    if (!mounted) return;

    setState(() {
      _checking = false;
      _locked = !ok;
    });
  }

  @override
  Widget build(BuildContext context) {
    return Stack(
      children: [
        widget.child,
        Positioned.fill(
          child: FadeReveal(
            visible: _locked,
            duration: NexusMotion.chromeIn,
            exitDuration: NexusMotion.phase,
            child: ColoredBox(
              color: NexusTheme.background.withValues(alpha: 0.96),
              child: Center(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(Icons.fingerprint,
                        size: 64,
                        color: NexusTheme.primary.withValues(alpha: 0.8)),
                    const SizedBox(height: 16),
                    const Text(
                      'Nexus Remote is locked',
                      style: TextStyle(
                        fontSize: 18,
                        fontWeight: FontWeight.w600,
                        color: NexusTheme.textPrimary,
                      ),
                    ),
                    const SizedBox(height: 8),
                    const Text(
                      'Authenticate to continue',
                      style: TextStyle(color: NexusTheme.textSecondary),
                    ),
                    const SizedBox(height: 24),
                    if (_checking)
                      const CircularProgressIndicator(color: NexusTheme.primary)
                    else
                      FilledButton.icon(
                        onPressed: _maybeLock,
                        icon: const Icon(Icons.lock_open),
                        label: const Text('Unlock'),
                      ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }
}

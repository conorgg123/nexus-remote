import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import 'screens/devices_screen.dart';
import 'screens/session_screen.dart';
import 'screens/settings_screen.dart';
import 'screens/trust_center_screen.dart';
import 'screens/pairing_screen.dart';
import 'screens/recent_screen.dart';
import 'screens/onboarding_screen.dart';
import 'providers/theme_provider.dart';
import 'theme/nexus_theme.dart';
import 'widgets/app_lock_gate.dart';
import 'widgets/main_shell.dart';

void main() {
  runApp(const ProviderScope(child: NexusMobileApp()));
}

class NexusMobileApp extends ConsumerWidget {
  const NexusMobileApp({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final themeMode = ref.watch(themeModeProvider);

    return MaterialApp.router(
      title: 'Nexus Remote',
      debugShowCheckedModeBanner: false,
      theme: NexusTheme.dark().copyWith(brightness: Brightness.light),
      darkTheme: NexusTheme.dark(),
      themeMode: themeMode,
      routerConfig: _router,
      builder: (context, child) =>
          AppLockGate(child: child ?? const SizedBox.shrink()),
    );
  }

  static final _router = GoRouter(
    initialLocation: '/',
    routes: [
      ShellRoute(
        builder: (context, state, child) => MainShell(child: child),
        routes: [
          GoRoute(path: '/', builder: (_, __) => const DevicesScreen()),
          GoRoute(path: '/recent', builder: (_, __) => const RecentScreen()),
          GoRoute(
              path: '/settings', builder: (_, __) => const SettingsScreen()),
          GoRoute(
              path: '/trust', builder: (_, __) => const TrustCenterScreen()),
        ],
      ),
      GoRoute(
        path: '/session/:deviceId',
        builder: (context, state) {
          final deviceId = state.pathParameters['deviceId']!;
          return SessionScreen(deviceId: deviceId);
        },
      ),
      GoRoute(
          path: '/onboarding', builder: (_, __) => const OnboardingScreen()),
      GoRoute(path: '/pairing', builder: (_, __) => const PairingScreen()),
    ],
  );
}

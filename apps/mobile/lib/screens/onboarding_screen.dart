import 'package:flutter/material.dart';
import 'package:go_router/go_router.dart';

import '../theme/nexus_theme.dart';

class OnboardingScreen extends StatelessWidget {
  const OnboardingScreen({super.key});

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: SafeArea(
        child: ListView(
          padding: const EdgeInsets.all(20),
          children: [
            const Text(
              'Connect in 3 steps',
              style: TextStyle(
                fontSize: 30,
                fontWeight: FontWeight.bold,
                color: NexusTheme.textPrimary,
              ),
            ),
            const SizedBox(height: 24),
            _step(Icons.download, 'Install host', 'Run signed Nexus Host.'),
            _step(Icons.qr_code, 'Scan or enter code',
                'Pairing expires after 10 minutes.'),
            _step(
                Icons.touch_app, 'Connect', 'Control starts after E2EE trust.'),
            const SizedBox(height: 24),
            FilledButton.icon(
              onPressed: () => context.go('/pairing'),
              icon: const Icon(Icons.qr_code_scanner),
              label: const Text('Join Network'),
            ),
          ],
        ),
      ),
    );
  }

  Widget _step(IconData icon, String title, String subtitle) {
    return ListTile(
      leading: Icon(icon, color: NexusTheme.primary),
      title: Text(title,
          style: const TextStyle(
              color: NexusTheme.textPrimary, fontWeight: FontWeight.w600)),
      subtitle: Text(subtitle,
          style: const TextStyle(color: NexusTheme.textSecondary)),
    );
  }
}

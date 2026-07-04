import 'package:flutter/material.dart';

import '../theme/nexus_theme.dart';

class TrustCenterScreen extends StatelessWidget {
  const TrustCenterScreen({super.key});

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: SafeArea(
        child: ListView(
          padding: const EdgeInsets.all(16),
          children: const [
            Text(
              'Trust Center',
              style: TextStyle(
                fontSize: 28,
                fontWeight: FontWeight.bold,
                color: NexusTheme.textPrimary,
              ),
            ),
            SizedBox(height: 16),
            _TrustTile(
              icon: Icons.lock_outline,
              title: 'E2EE active',
              value: 'Noise-authenticated session payloads',
            ),
            _TrustTile(
              icon: Icons.pin_outlined,
              title: 'SAS verification',
              value: 'Six-digit host/mobile match gate',
            ),
            _TrustTile(
              icon: Icons.hub_outlined,
              title: 'Transport',
              value: 'P2P first, relay fallback',
            ),
            _TrustTile(
              icon: Icons.badge_outlined,
              title: 'Host identity',
              value: 'Pinned host static key with change warning',
            ),
            _TrustTile(
              icon: Icons.touch_app_outlined,
              title: 'Permissions',
              value: 'View-only, confirmation, rate, clipboard caps',
            ),
          ],
        ),
      ),
    );
  }
}

class _TrustTile extends StatelessWidget {
  final IconData icon;
  final String title;
  final String value;

  const _TrustTile({
    required this.icon,
    required this.title,
    required this.value,
  });

  @override
  Widget build(BuildContext context) {
    return Container(
      margin: const EdgeInsets.only(bottom: 10),
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: NexusTheme.surface,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: NexusTheme.border),
      ),
      child: Row(
        children: [
          Icon(icon, color: NexusTheme.primary),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  title,
                  style: const TextStyle(
                    fontWeight: FontWeight.w600,
                    color: NexusTheme.textPrimary,
                  ),
                ),
                const SizedBox(height: 4),
                Text(
                  value,
                  style: const TextStyle(
                    color: NexusTheme.textSecondary,
                    fontSize: 13,
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

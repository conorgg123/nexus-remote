import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../providers/theme_provider.dart';
import '../theme/nexus_theme.dart';

class TrustCenterScreen extends ConsumerWidget {
  const TrustCenterScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final settings = ref.watch(settingsProvider);
    final fingerprint = ref.watch(keyFingerprintProvider);
    return Scaffold(
      appBar: AppBar(title: const Text('Trust Center')),
      body: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          _statusTile(Icons.lock, 'E2EE', 'Noise XX active by default'),
          _statusTile(Icons.key, 'Host identity', fingerprint),
          _statusTile(
            Icons.route,
            'Transport',
            settings.preferredTransport == 'relay'
                ? 'Relay preferred'
                : 'P2P with relay fallback',
          ),
          _statusTile(
            Icons.visibility,
            'Control policy',
            settings.hostViewOnly
                ? 'View only'
                : settings.requireControlConfirmation
                    ? 'Confirm before control'
                    : 'Control allowed',
          ),
          _statusTile(
            Icons.analytics_outlined,
            'Telemetry',
            settings.telemetryEnabled ? 'Opt-in enabled' : 'Off',
          ),
        ],
      ),
    );
  }

  Widget _statusTile(IconData icon, String title, String value) {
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
                Text(title,
                    style: const TextStyle(
                        color: NexusTheme.textPrimary,
                        fontWeight: FontWeight.w600)),
                const SizedBox(height: 4),
                Text(value,
                    style: const TextStyle(color: NexusTheme.textSecondary)),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

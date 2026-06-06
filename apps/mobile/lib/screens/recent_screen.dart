import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../models/device.dart';
import '../providers/recent_devices_provider.dart';
import '../services/device_service.dart';
import '../theme/nexus_theme.dart';
import '../widgets/device_card_widget.dart';

/// Recent connections tab
class RecentScreen extends ConsumerWidget {
  const RecentScreen({super.key});

  String _formatRelative(DateTime dt) {
    final diff = DateTime.now().difference(dt);
    if (diff.inMinutes < 1) return 'Just now';
    if (diff.inMinutes < 60) return '${diff.inMinutes}m ago';
    if (diff.inHours < 24) return '${diff.inHours}h ago';
    return '${diff.inDays}d ago';
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final recent = ref.watch(recentDevicesProvider);
    final devicesAsync = ref.watch(devicesProvider);

    return Scaffold(
      body: SafeArea(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            const Padding(
              padding: EdgeInsets.fromLTRB(16, 16, 16, 8),
              child: Text(
                'Recent',
                style: TextStyle(
                  fontSize: 28,
                  fontWeight: FontWeight.bold,
                  color: NexusTheme.textPrimary,
                ),
              ),
            ),
            if (recent.isNotEmpty)
              Align(
                alignment: Alignment.centerRight,
                child: TextButton(
                  onPressed: () =>
                      ref.read(recentDevicesProvider.notifier).clear(),
                  child: const Text('Clear all'),
                ),
              ),
            Expanded(
              child: recent.isEmpty
                  ? Center(
                      child: Column(
                        mainAxisAlignment: MainAxisAlignment.center,
                        children: const [
                          Icon(Icons.history,
                              size: 64, color: NexusTheme.textSecondary),
                          SizedBox(height: 16),
                          Text(
                            'No recent connections',
                            style: TextStyle(
                              fontSize: 18,
                              color: NexusTheme.textPrimary,
                            ),
                          ),
                          SizedBox(height: 8),
                          Text(
                            'Devices you connect to appear here',
                            style: TextStyle(color: NexusTheme.textSecondary),
                          ),
                        ],
                      ),
                    )
                  : ListView.separated(
                      padding: const EdgeInsets.all(16),
                      itemCount: recent.length,
                      separatorBuilder: (_, __) => const SizedBox(height: 10),
                      itemBuilder: (context, index) {
                        final entry = recent[index];
                        final devices = devicesAsync.valueOrNull ?? [];
                        Device? device;
                        for (final d in devices) {
                          if (d.id == entry.deviceId) {
                            device = d;
                            break;
                          }
                        }
                        final online = device?.status == DeviceStatus.online;

                        return Dismissible(
                          key: ValueKey(entry.deviceId),
                          direction: DismissDirection.endToStart,
                          background: Container(
                            alignment: Alignment.centerRight,
                            padding: const EdgeInsets.only(right: 20),
                            decoration: BoxDecoration(
                              color: NexusTheme.error.withValues(alpha: 0.2),
                              borderRadius: BorderRadius.circular(16),
                            ),
                            child: const Icon(Icons.delete,
                                color: NexusTheme.error),
                          ),
                          onDismissed: (_) => ref
                              .read(recentDevicesProvider.notifier)
                              .remove(entry.deviceId),
                          child: device != null
                              ? DeviceCardWidget(
                                  device: device,
                                  latencyMs: online ? 24 : null,
                                  trustedReconnect: entry.trustedAt != null,
                                  onConnect: () => context
                                      .push('/session/${entry.deviceId}'),
                                )
                              : ListTile(
                                  title: Text(entry.deviceName),
                                  subtitle: Text(
                                    entry.trustedAt == null
                                        ? 'Last seen ${_formatRelative(entry.connectedAt)}'
                                        : 'Trusted reconnect · ${_formatRelative(entry.connectedAt)}',
                                  ),
                                  trailing: IconButton(
                                    icon: const Icon(Icons.link),
                                    onPressed: () => context
                                        .push('/session/${entry.deviceId}'),
                                  ),
                                ),
                        );
                      },
                    ),
            ),
          ],
        ),
      ),
    );
  }
}

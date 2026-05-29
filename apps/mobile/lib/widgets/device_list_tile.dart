import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../theme/nexus_theme.dart';

/// List-style device row matching the devices mockup
class DeviceListTile extends StatelessWidget {
  final String name;
  final String status;
  final bool isOnline;
  final int? latencyMs;
  final VoidCallback onConnect;
  final VoidCallback? onLongPress;

  const DeviceListTile({
    super.key,
    required this.name,
    required this.status,
    required this.isOnline,
    this.latencyMs,
    required this.onConnect,
    this.onLongPress,
  });

  @override
  Widget build(BuildContext context) {
    return Material(
      color: NexusTheme.surface,
      borderRadius: BorderRadius.circular(16),
      child: InkWell(
        onLongPress: onLongPress,
        borderRadius: BorderRadius.circular(16),
        child: Container(
          padding: const EdgeInsets.all(16),
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(16),
            border: Border.all(color: NexusTheme.border),
          ),
          child: Row(
            children: [
              Container(
                width: 48,
                height: 48,
                decoration: BoxDecoration(
                  color: NexusTheme.surfaceElevated,
                  borderRadius: BorderRadius.circular(12),
                  border: Border.all(
                    color: isOnline
                        ? NexusTheme.success.withValues(alpha: 0.4)
                        : NexusTheme.border,
                  ),
                ),
                child: Icon(
                  Icons.desktop_windows_outlined,
                  color:
                      isOnline ? NexusTheme.primary : NexusTheme.textSecondary,
                ),
              ),
              const SizedBox(width: 14),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      name,
                      style: const TextStyle(
                        fontWeight: FontWeight.w600,
                        fontSize: 16,
                        color: NexusTheme.textPrimary,
                      ),
                    ),
                    const SizedBox(height: 4),
                    Row(
                      children: [
                        Container(
                          width: 8,
                          height: 8,
                          decoration: BoxDecoration(
                            shape: BoxShape.circle,
                            color: isOnline
                                ? NexusTheme.success
                                : NexusTheme.textSecondary,
                          ),
                        ),
                        const SizedBox(width: 6),
                        Text(
                          status,
                          style: TextStyle(
                            fontSize: 13,
                            color: isOnline
                                ? NexusTheme.success
                                : NexusTheme.textSecondary,
                          ),
                        ),
                        if (latencyMs != null && isOnline) ...[
                          const SizedBox(width: 12),
                          Icon(Icons.speed,
                              size: 14, color: NexusTheme.textSecondary),
                          const SizedBox(width: 4),
                          Text(
                            '${latencyMs}ms',
                            style: const TextStyle(
                              fontSize: 12,
                              color: NexusTheme.textSecondary,
                            ),
                          ),
                        ],
                      ],
                    ),
                  ],
                ),
              ),
              FilledButton(
                onPressed: isOnline
                    ? () {
                        HapticFeedback.lightImpact();
                        onConnect();
                      }
                    : null,
                style: FilledButton.styleFrom(
                  backgroundColor: NexusTheme.primary,
                  disabledBackgroundColor: NexusTheme.border,
                  padding:
                      const EdgeInsets.symmetric(horizontal: 20, vertical: 10),
                  minimumSize: Size.zero,
                ),
                child: const Text('Connect'),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Infrastructure status bar for rendezvous / relay
class InfrastructureBar extends StatelessWidget {
  final bool rendezvousOnline;
  final bool relayOnline;
  final VoidCallback? onRefresh;

  const InfrastructureBar({
    super.key,
    required this.rendezvousOnline,
    required this.relayOnline,
    this.onRefresh,
  });

  @override
  Widget build(BuildContext context) {
    return Container(
      margin: const EdgeInsets.symmetric(horizontal: 16),
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
      decoration: BoxDecoration(
        color: NexusTheme.surface,
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: NexusTheme.border),
      ),
      child: Row(
        children: [
          Icon(Icons.hub_outlined, size: 18, color: NexusTheme.textSecondary),
          const SizedBox(width: 10),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const Text(
                  'Infrastructure',
                  style: TextStyle(
                    fontSize: 13,
                    fontWeight: FontWeight.w600,
                    color: NexusTheme.textPrimary,
                  ),
                ),
                const SizedBox(height: 4),
                Row(
                  children: [
                    _StatusDot(
                      label: 'Rendezvous',
                      online: rendezvousOnline,
                    ),
                    const SizedBox(width: 16),
                    _StatusDot(label: 'Relay', online: relayOnline),
                  ],
                ),
              ],
            ),
          ),
          if (onRefresh != null)
            IconButton(
              icon: const Icon(Icons.refresh, size: 20),
              color: NexusTheme.textSecondary,
              onPressed: onRefresh,
              tooltip: 'Refresh status',
            ),
        ],
      ),
    );
  }
}

class _StatusDot extends StatelessWidget {
  final String label;
  final bool online;

  const _StatusDot({required this.label, required this.online});

  @override
  Widget build(BuildContext context) {
    return Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        Container(
          width: 6,
          height: 6,
          decoration: BoxDecoration(
            shape: BoxShape.circle,
            color: online ? NexusTheme.success : NexusTheme.error,
          ),
        ),
        const SizedBox(width: 4),
        Text(
          label,
          style: TextStyle(
            fontSize: 11,
            color: online ? NexusTheme.success : NexusTheme.textSecondary,
          ),
        ),
      ],
    );
  }
}

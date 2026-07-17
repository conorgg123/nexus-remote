import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../models/device.dart';
import '../theme/nexus_motion.dart';
import '../theme/nexus_theme.dart';
import 'nexus_pressable.dart';

/// Rich device card matching the Nexus Remote devices mockup
class DeviceCardWidget extends StatelessWidget {
  final Device device;
  final int? latencyMs;
  final VoidCallback onConnect;
  final VoidCallback? onMenu;
  final bool trustedReconnect;

  const DeviceCardWidget({
    super.key,
    required this.device,
    this.latencyMs,
    required this.onConnect,
    this.onMenu,
    this.trustedReconnect = false,
  });

  bool get _isOnline => device.status == DeviceStatus.online;
  bool get _isAway => device.status == DeviceStatus.away;
  bool get _canConnect => device.id.isNotEmpty;

  void _handleConnect() {
    HapticFeedback.lightImpact();
    onConnect();
  }

  @override
  Widget build(BuildContext context) {
    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: _canConnect ? _handleConnect : null,
        borderRadius: BorderRadius.circular(16),
        child: Ink(
          decoration: BoxDecoration(
            color: NexusTheme.surface,
            borderRadius: BorderRadius.circular(16),
            border: Border.all(color: NexusTheme.border),
          ),
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    _deviceIcon(),
                    const Spacer(),
                    _statusBadge(context),
                  ],
                ),
                const SizedBox(height: 12),
                Text(
                  device.name,
                  style: const TextStyle(
                    fontSize: 17,
                    fontWeight: FontWeight.w700,
                    color: NexusTheme.textPrimary,
                  ),
                ),
                const SizedBox(height: 8),
                Wrap(
                  spacing: 8,
                  runSpacing: 6,
                  children: [
                    _chip('P2P MESH', Icons.hub_outlined, NexusTheme.primary),
                    _chip('AES-256', Icons.lock_outline, NexusTheme.success),
                    if (trustedReconnect)
                      _chip('TRUSTED', Icons.verified_user_outlined,
                          NexusTheme.success),
                    if (latencyMs != null && _isOnline)
                      _chip('${latencyMs}ms', Icons.speed,
                          NexusTheme.textSecondary),
                  ],
                ),
                const SizedBox(height: 10),
                Text(
                  _subtitleLine(),
                  style: const TextStyle(
                      fontSize: 12, color: NexusTheme.textSecondary),
                ),
                const SizedBox(height: 14),
                Row(
                  children: [
                    Expanded(
                      child: NexusPressable(
                        enabled: _canConnect,
                        child: DecoratedBox(
                          decoration: BoxDecoration(
                            gradient: NexusTheme.primaryGradient,
                            borderRadius: BorderRadius.circular(10),
                          ),
                          child: Material(
                            color: Colors.transparent,
                            child: Semantics(
                              button: true,
                              enabled: _canConnect,
                              label: 'Connect to ${device.name}',
                              child: InkWell(
                                onTap: _canConnect ? _handleConnect : null,
                                borderRadius: BorderRadius.circular(10),
                                child: Padding(
                                  padding:
                                      const EdgeInsets.symmetric(vertical: 12),
                                  child: Row(
                                    mainAxisAlignment: MainAxisAlignment.center,
                                    children: [
                                      Icon(
                                        Icons.bolt,
                                        size: 18,
                                        color: _canConnect
                                            ? Colors.white
                                            : Colors.white54,
                                      ),
                                      const SizedBox(width: 8),
                                      Text(
                                        'Connect',
                                        style: TextStyle(
                                          fontWeight: FontWeight.w700,
                                          color: _canConnect
                                              ? Colors.white
                                              : Colors.white54,
                                        ),
                                      ),
                                    ],
                                  ),
                                ),
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                    const SizedBox(width: 8),
                    NexusPressable(
                      enabled: onMenu != null,
                      child: IconButton(
                        onPressed: onMenu,
                        tooltip: 'Device options for ${device.name}',
                        icon: const Icon(Icons.more_vert),
                        color: NexusTheme.textSecondary,
                        style: IconButton.styleFrom(
                          backgroundColor: NexusTheme.surfaceElevated,
                          shape: RoundedRectangleBorder(
                            borderRadius: BorderRadius.circular(10),
                            side: const BorderSide(color: NexusTheme.border),
                          ),
                        ),
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _deviceIcon() {
    final icon = switch (device.platform) {
      DevicePlatform.windows => Icons.desktop_windows_outlined,
      DevicePlatform.macos => Icons.laptop_mac_outlined,
      DevicePlatform.linux => Icons.dns_outlined,
    };

    return Container(
      width: 48,
      height: 48,
      decoration: BoxDecoration(
        color: NexusTheme.surfaceElevated,
        borderRadius: BorderRadius.circular(12),
        border: Border.all(
          color: _isOnline
              ? NexusTheme.success.withValues(alpha: 0.35)
              : _isAway
                  ? NexusTheme.warning.withValues(alpha: 0.35)
                  : NexusTheme.border,
        ),
      ),
      child: Icon(
        icon,
        color: _isOnline || _isAway
            ? NexusTheme.primary
            : NexusTheme.textSecondary,
      ),
    );
  }

  Widget _statusBadge(BuildContext context) {
    final (label, color, bg) = switch (device.status) {
      DeviceStatus.online => (
          'ONLINE',
          NexusTheme.success,
          NexusTheme.success.withValues(alpha: 0.15)
        ),
      DeviceStatus.away => (
          'AWAY',
          NexusTheme.warning,
          NexusTheme.warning.withValues(alpha: 0.15)
        ),
      DeviceStatus.offline => (
          'OFFLINE',
          NexusTheme.textSecondary,
          NexusTheme.border.withValues(alpha: 0.4)
        ),
    };

    return AnimatedSwitcher(
      duration: NexusMotion.swap,
      switchInCurve: NexusMotion.easeOut,
      switchOutCurve: NexusMotion.easeOut,
      transitionBuilder: (child, animation) => FadeTransition(
        opacity: animation,
        child: NexusMotion.reduce(context)
            ? child
            : ScaleTransition(
                scale: Tween<double>(
                  begin: NexusMotion.enterScale,
                  end: 1.0,
                ).animate(animation),
                child: child,
              ),
      ),
      child: Container(
        key: ValueKey<DeviceStatus>(device.status),
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
        decoration: BoxDecoration(
          color: bg,
          borderRadius: BorderRadius.circular(20),
          border: Border.all(color: color.withValues(alpha: 0.35)),
        ),
        child: Text(
          label,
          style: TextStyle(
            fontSize: 11,
            fontWeight: FontWeight.bold,
            color: color,
            letterSpacing: 0.5,
          ),
        ),
      ),
    );
  }

  Widget _chip(String label, IconData icon, Color color) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.1),
        borderRadius: BorderRadius.circular(6),
        border: Border.all(color: color.withValues(alpha: 0.25)),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(icon, size: 12, color: color),
          const SizedBox(width: 4),
          Text(
            label,
            style: TextStyle(
                fontSize: 10, fontWeight: FontWeight.w600, color: color),
          ),
        ],
      ),
    );
  }

  String _subtitleLine() {
    final ip = device.localIp.isNotEmpty ? device.localIp : '—';
    final seen = _formatLastSeen(device.lastSeen);
    final platform = device.platform.name.toUpperCase();
    return '$platform · $ip · $seen';
  }

  static String _formatLastSeen(DateTime lastSeen) {
    final diff = DateTime.now().difference(lastSeen);
    if (diff.inSeconds < 60) return 'JUST NOW';
    if (diff.inMinutes < 60) return '${diff.inMinutes}M AGO';
    if (diff.inHours < 24) return '${diff.inHours}H AGO';
    return '${diff.inDays}D AGO';
  }
}

/// Infrastructure strip: Relays · STUN · Security
class InfrastructureBar extends StatelessWidget {
  final bool relayActive;
  final bool stunConnected;
  final bool securitySecure;
  final VoidCallback? onRefresh;

  const InfrastructureBar({
    super.key,
    required this.relayActive,
    required this.stunConnected,
    required this.securitySecure,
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
          Icon(Icons.public, size: 18, color: NexusTheme.textSecondary),
          const SizedBox(width: 10),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const Text(
                  'Infrastructure Status',
                  style: TextStyle(
                    fontSize: 12,
                    fontWeight: FontWeight.w600,
                    color: NexusTheme.textSecondary,
                    letterSpacing: 0.5,
                  ),
                ),
                const SizedBox(height: 6),
                Row(
                  children: [
                    _InfraPill(
                      label: 'Relays',
                      value: relayActive ? 'Active' : 'Offline',
                      ok: relayActive,
                    ),
                    const SizedBox(width: 12),
                    _InfraPill(
                      label: 'STUN',
                      value: stunConnected ? 'Connected' : 'Offline',
                      ok: stunConnected,
                    ),
                    const SizedBox(width: 12),
                    _InfraPill(
                      label: 'Security',
                      value: securitySecure ? 'Secure' : 'Pending',
                      ok: securitySecure,
                    ),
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
            ),
        ],
      ),
    );
  }
}

class _InfraPill extends StatelessWidget {
  final String label;
  final String value;
  final bool ok;

  const _InfraPill({
    required this.label,
    required this.value,
    required this.ok,
  });

  @override
  Widget build(BuildContext context) {
    final color = ok ? NexusTheme.success : NexusTheme.textSecondary;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(label,
            style:
                const TextStyle(fontSize: 10, color: NexusTheme.textSecondary)),
        Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            AnimatedContainer(
              duration: NexusMotion.color,
              curve: NexusMotion.colorEase,
              width: 6,
              height: 6,
              decoration: BoxDecoration(shape: BoxShape.circle, color: color),
            ),
            const SizedBox(width: 4),
            Text(
              value,
              style: TextStyle(
                  fontSize: 11, fontWeight: FontWeight.w600, color: color),
            ),
          ],
        ),
      ],
    );
  }
}

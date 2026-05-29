import 'package:flutter/material.dart';
import '../models/device.dart';

/// Device card widget for displaying device status
class DeviceCard extends StatelessWidget {
  final Device device;
  final VoidCallback onTap;

  const DeviceCard({
    super.key,
    required this.device,
    required this.onTap,
  });

  @override
  Widget build(BuildContext context) {
    return Card(
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(12),
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              // Header: Icon + Status
              Row(
                children: [
                  _buildPlatformIcon(),
                  const Spacer(),
                  _buildStatusBadge(),
                ],
              ),
              const SizedBox(height: 8),

              // Last seen
              Text(
                _formatLastSeen(),
                style: TextStyle(
                  fontSize: 10,
                  color: Colors.grey[600],
                  fontWeight: FontWeight.w500,
                ),
              ),
              const SizedBox(height: 12),

              // Device name
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      device.name,
                      style: const TextStyle(
                        fontWeight: FontWeight.bold,
                        fontSize: 14,
                      ),
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                    ),
                    const SizedBox(height: 4),
                    _buildPlatformBadge(),
                  ],
                ),
              ),

              // Connection info
              Row(
                children: [
                  _buildInfoChip('P2P MESH'),
                  const SizedBox(width: 4),
                  _buildInfoChip('AES-256'),
                ],
              ),
              const SizedBox(height: 8),

              // IP Address
              Text(
                device.localIp,
                style: TextStyle(
                  fontSize: 11,
                  color: Colors.grey[500],
                  fontFamily: 'monospace',
                ),
              ),
              const SizedBox(height: 12),

              // Access button
              SizedBox(
                width: double.infinity,
                child: FilledButton.icon(
                  onPressed:
                      device.status != DeviceStatus.offline ? onTap : null,
                  icon: const Icon(Icons.bolt, size: 16),
                  label: const Text('ACCESS'),
                  style: FilledButton.styleFrom(
                    backgroundColor: const Color(0xFF00D9FF),
                    foregroundColor: Colors.black,
                    disabledBackgroundColor: Colors.grey[800],
                    disabledForegroundColor: Colors.grey[600],
                    padding: const EdgeInsets.symmetric(vertical: 8),
                    shape: RoundedRectangleBorder(
                      borderRadius: BorderRadius.circular(8),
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

  Widget _buildPlatformIcon() {
    IconData icon;
    switch (device.platform) {
      case DevicePlatform.windows:
        icon = Icons.desktop_windows;
        break;
      case DevicePlatform.macos:
        icon = Icons.laptop_mac;
        break;
      case DevicePlatform.linux:
        icon = Icons.terminal;
        break;
    }
    return Container(
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(
        color: const Color(0xFF30363D),
        borderRadius: BorderRadius.circular(10),
      ),
      child: Icon(icon, color: Colors.white, size: 24),
    );
  }

  Widget _buildStatusBadge() {
    Color color;
    String text;
    switch (device.status) {
      case DeviceStatus.online:
        color = Colors.green;
        text = 'ONLINE';
        break;
      case DeviceStatus.away:
        color = Colors.amber;
        text = 'AWAY';
        break;
      case DeviceStatus.offline:
        color = Colors.grey;
        text = 'OFFLINE';
        break;
    }
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 3),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.1),
        borderRadius: BorderRadius.circular(4),
        border: Border.all(color: color.withValues(alpha: 0.3)),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Container(
            width: 6,
            height: 6,
            decoration: BoxDecoration(
              color: color,
              shape: BoxShape.circle,
            ),
          ),
          const SizedBox(width: 4),
          Text(
            text,
            style: TextStyle(
              fontSize: 9,
              color: color,
              fontWeight: FontWeight.bold,
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildPlatformBadge() {
    String text;
    switch (device.platform) {
      case DevicePlatform.windows:
        text = 'WIN';
        break;
      case DevicePlatform.macos:
        text = 'MAC';
        break;
      case DevicePlatform.linux:
        text = 'LNX';
        break;
    }
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
      decoration: BoxDecoration(
        color: const Color(0xFF30363D),
        borderRadius: BorderRadius.circular(4),
      ),
      child: Text(
        text,
        style: const TextStyle(
          fontSize: 10,
          fontWeight: FontWeight.bold,
        ),
      ),
    );
  }

  Widget _buildInfoChip(String text) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
      decoration: BoxDecoration(
        border: Border.all(color: const Color(0xFF30363D)),
        borderRadius: BorderRadius.circular(4),
      ),
      child: Text(
        text,
        style: const TextStyle(
          fontSize: 8,
          fontWeight: FontWeight.w500,
        ),
      ),
    );
  }

  String _formatLastSeen() {
    final now = DateTime.now();
    final diff = now.difference(device.lastSeen);

    if (diff.inMinutes < 1) {
      return 'JUST NOW';
    } else if (diff.inHours < 1) {
      return '${diff.inMinutes}M AGO';
    } else if (diff.inDays < 1) {
      return '${diff.inHours}H AGO';
    } else {
      return '${diff.inDays}D AGO';
    }
  }
}

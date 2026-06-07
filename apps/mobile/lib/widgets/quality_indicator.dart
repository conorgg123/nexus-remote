// Quality indicator widget
// Task 099: Session quality indicator

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import '../services/webrtc_service.dart';
import '../theme/nexus_theme.dart';

class QualityIndicator extends ConsumerWidget {
  final String deviceId;

  const QualityIndicator({super.key, required this.deviceId});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final quality = ref.watch(connectionQualityProvider(deviceId));

    return quality.when(
      data: (q) => _buildIndicator(q),
      loading: () => _buildIndicator(const ConnectionQuality()),
      error: (_, __) =>
          _buildIndicator(const ConnectionQuality(status: 'error')),
    );
  }

  Widget _buildIndicator(ConnectionQuality quality) {
    final color = _getColor(quality);
    final icon = _getIcon(quality);

    final resolution = quality.resolution.isEmpty || quality.resolution == '0x0'
        ? 'waiting'
        : quality.resolution;
    final fps = quality.decodedFps > 0 ? '${quality.decodedFps}fps' : '--fps';
    final loss =
        quality.packetLoss > 0 ? 'lost ${quality.packetLoss}' : '0% loss';
    final reason = quality.reason.isEmpty ? quality.status : quality.reason;

    return Tooltip(
      message:
          '$resolution · $fps · ${quality.bitrate}kbps · $loss · ${quality.renderMode} · ${quality.adaptiveProfile} · $reason',
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
        decoration: BoxDecoration(
          color: Colors.black.withValues(alpha: 0.7),
          borderRadius: BorderRadius.circular(20),
          border: Border.all(color: color.withValues(alpha: 0.5)),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(icon, color: color, size: 16),
            const SizedBox(width: 6),
            Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  '${quality.latencyMs}ms · $fps',
                  style: TextStyle(
                    color: color,
                    fontSize: 11,
                    fontWeight: FontWeight.bold,
                  ),
                ),
                Text(
                  '${quality.adaptiveProfile.toUpperCase()} · $resolution',
                  style: const TextStyle(
                    color: NexusTheme.textSecondary,
                    fontSize: 9,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }

  Color _getColor(ConnectionQuality quality) {
    if (quality.isGood) return Colors.green;
    if (quality.isFair) return Colors.orange;
    return Colors.red;
  }

  IconData _getIcon(ConnectionQuality quality) {
    if (quality.isGood) return Icons.signal_wifi_4_bar;
    if (quality.isFair) {
      return Icons.signal_wifi_statusbar_connected_no_internet_4;
    }
    return Icons.signal_wifi_bad;
  }
}

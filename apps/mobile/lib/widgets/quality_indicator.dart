// Quality indicator widget
// Task 099: Session quality indicator

import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../services/webrtc_service.dart';
import '../theme/nexus_motion.dart';
import '../theme/nexus_theme.dart';

class QualityIndicator extends ConsumerWidget {
  final String deviceId;

  const QualityIndicator({super.key, required this.deviceId});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final quality = ref.watch(connectionQualityProvider(deviceId));

    return quality.when(
      data: (q) => _buildIndicator(context, q),
      loading: () => _buildIndicator(context, const ConnectionQuality()),
      error: (_, __) =>
          _buildIndicator(context, const ConnectionQuality(status: 'error')),
    );
  }

  Widget _buildIndicator(BuildContext context, ConnectionQuality quality) {
    final color = _getColor(quality);
    final icon = _getIcon(quality);

    final resolution = quality.resolution.isEmpty || quality.resolution == '0x0'
        ? 'waiting'
        : quality.resolution;
    final fps = quality.decodedFps > 0 ? '${quality.decodedFps}fps' : '--fps';
    final latency = quality.latencyMs >= 0 ? '${quality.latencyMs}ms' : '--ms';
    final loss =
        quality.packetLoss > 0 ? 'lost ${quality.packetLoss}' : '0% loss';
    final reason = quality.reason.isEmpty ? quality.status : quality.reason;

    return Tooltip(
      message:
          '$resolution · $fps · ${quality.bitrate}kbps · jitter ${quality.jitterMs}ms · decode ${quality.decodeMs}ms · $loss · ${quality.transport} · ${quality.renderMode} · ${quality.adaptiveProfile} · $reason',
      child: AnimatedContainer(
        duration: NexusMotion.gentle(context, NexusMotion.color),
        curve: NexusMotion.colorEase,
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
        decoration: BoxDecoration(
          color: Colors.black.withValues(alpha: 0.7),
          borderRadius: BorderRadius.circular(20),
          border: Border.all(color: color.withValues(alpha: 0.5)),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            AnimatedSwitcher(
              duration: NexusMotion.gentle(context, NexusMotion.swap),
              switchInCurve: NexusMotion.easeOut,
              switchOutCurve: NexusMotion.easeOut,
              child: Icon(
                icon,
                key: ValueKey<int>(icon.codePoint),
                color: color,
                size: 16,
              ),
            ),
            const SizedBox(width: 6),
            Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  '$latency · $fps',
                  style: TextStyle(
                    color: color,
                    fontSize: 11,
                    fontWeight: FontWeight.bold,
                    fontFeatures: const [FontFeature.tabularFigures()],
                  ),
                ),
                Text(
                  '${quality.transport.toUpperCase()} · $resolution',
                  style: const TextStyle(
                    color: NexusTheme.textSecondary,
                    fontSize: 9,
                    fontWeight: FontWeight.w700,
                    fontFeatures: [FontFeature.tabularFigures()],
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
    if (quality.isGood) return NexusTheme.success;
    if (quality.isFair) return NexusTheme.warning;
    return NexusTheme.error;
  }

  IconData _getIcon(ConnectionQuality quality) {
    if (quality.isGood) return Icons.signal_wifi_4_bar;
    if (quality.isFair) {
      return Icons.signal_wifi_statusbar_connected_no_internet_4;
    }
    return Icons.signal_wifi_bad;
  }
}

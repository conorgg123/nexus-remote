import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/utils/adaptive_quality.dart';

void main() {
  group('AdaptiveQualityController', () {
    test('drops to low under severe pressure', () {
      final controller = AdaptiveQualityController();

      final decision = controller.observe(
        const AdaptiveQualitySample(
          latencyMs: 220,
          packetsLost: 25,
          decodedFps: 12,
          framesDecoded: 10,
          framesReceived: 80,
        ),
      );

      expect(decision.streamResolution, 'low');
      expect(decision.targetFps, 30);
      expect(decision.bandwidthMbps, 6);
    });

    test('drops to balanced under moderate pressure', () {
      final controller = AdaptiveQualityController();

      final decision = controller.observe(
        const AdaptiveQualitySample(
          latencyMs: 95,
          packetsLost: 6,
          decodedFps: 50,
          framesDecoded: 90,
          framesReceived: 90,
        ),
      );

      expect(decision.streamResolution, 'balanced');
      expect(decision.targetFps, 45);
    });

    test('requires sustained healthy samples before returning to ultra', () {
      final controller = AdaptiveQualityController();
      controller.observe(
        const AdaptiveQualitySample(
          latencyMs: 220,
          packetsLost: 25,
          decodedFps: 12,
          framesDecoded: 10,
          framesReceived: 80,
        ),
      );

      for (var i = 0; i < 2; i++) {
        final decision = controller.observe(
          const AdaptiveQualitySample(
            latencyMs: 12,
            packetsLost: 0,
            decodedFps: 60,
            framesDecoded: 180,
            framesReceived: 180,
          ),
        );
        expect(decision.streamResolution, 'low');
      }

      final recovered = controller.observe(
        const AdaptiveQualitySample(
          latencyMs: 12,
          packetsLost: 0,
          decodedFps: 60,
          framesDecoded: 180,
          framesReceived: 180,
        ),
      );
      expect(recovered.streamResolution, 'ultra');
    });
  });
}

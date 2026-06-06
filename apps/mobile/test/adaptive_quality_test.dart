import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/utils/adaptive_quality.dart';

void main() {
  group('AdaptiveQualityController', () {
    test('holds quality until severe pressure is sustained', () {
      final controller = AdaptiveQualityController();

      for (var i = 0; i < 5; i++) {
        final decision = controller.observe(
          const AdaptiveQualitySample(
            latencyMs: 220,
            packetsLost: 25,
            decodedFps: 12,
            framesDecoded: 10,
            framesReceived: 80,
          ),
        );
        expect(decision.streamResolution, 'ultra');
      }

      final degraded = controller.observe(
        const AdaptiveQualitySample(
          latencyMs: 220,
          packetsLost: 25,
          decodedFps: 12,
          framesDecoded: 10,
          framesReceived: 80,
        ),
      );

      expect(degraded.streamResolution, 'high');
      expect(degraded.targetFps, 60);
      expect(degraded.bandwidthMbps, 20);
    });

    test('drops one step under sustained moderate pressure', () {
      final controller = AdaptiveQualityController();

      AdaptiveQualityDecision decision = controller.current;
      for (var i = 0; i < 6; i++) {
        decision = controller.observe(
          const AdaptiveQualitySample(
            latencyMs: 95,
            packetsLost: 6,
            decodedFps: 50,
            framesDecoded: 90,
            framesReceived: 90,
          ),
        );
      }

      expect(decision.streamResolution, 'high');
      expect(decision.targetFps, 60);
    });

    test('requires sustained healthy samples before stepping back up', () {
      final controller = AdaptiveQualityController();
      for (var i = 0; i < 6; i++) {
        controller.observe(
          const AdaptiveQualitySample(
            latencyMs: 220,
            packetsLost: 25,
            decodedFps: 12,
            framesDecoded: 10,
            framesReceived: 80,
          ),
        );
      }
      expect(controller.current.streamResolution, 'high');

      for (var i = 0; i < 9; i++) {
        final decision = controller.observe(
          const AdaptiveQualitySample(
            latencyMs: 12,
            packetsLost: 0,
            decodedFps: 60,
            framesDecoded: 180,
            framesReceived: 180,
          ),
        );
        expect(decision.streamResolution, 'high');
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

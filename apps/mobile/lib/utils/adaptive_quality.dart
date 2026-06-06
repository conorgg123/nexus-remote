class AdaptiveQualitySample {
  final int latencyMs;
  final int packetsLost;
  final int decodedFps;
  final int framesDecoded;
  final int framesReceived;

  const AdaptiveQualitySample({
    required this.latencyMs,
    required this.packetsLost,
    required this.decodedFps,
    required this.framesDecoded,
    required this.framesReceived,
  });
}

class AdaptiveQualityDecision {
  final String streamResolution;
  final int targetFps;
  final int bandwidthMbps;
  final String reason;

  const AdaptiveQualityDecision({
    required this.streamResolution,
    required this.targetFps,
    required this.bandwidthMbps,
    required this.reason,
  });

  static const ultra = AdaptiveQualityDecision(
    streamResolution: 'ultra',
    targetFps: 60,
    bandwidthMbps: 40,
    reason: 'healthy',
  );

  static const high = AdaptiveQualityDecision(
    streamResolution: 'high',
    targetFps: 60,
    bandwidthMbps: 20,
    reason: 'minor pressure',
  );

  static const balanced = AdaptiveQualityDecision(
    streamResolution: 'balanced',
    targetFps: 45,
    bandwidthMbps: 12,
    reason: 'network pressure',
  );

  static const low = AdaptiveQualityDecision(
    streamResolution: 'low',
    targetFps: 30,
    bandwidthMbps: 6,
    reason: 'severe pressure',
  );
}

class AdaptiveQualityController {
  AdaptiveQualityDecision _current;
  int _healthyWindows = 0;

  AdaptiveQualityController({
    AdaptiveQualityDecision initial = AdaptiveQualityDecision.ultra,
  }) : _current = initial;

  AdaptiveQualityDecision get current => _current;

  AdaptiveQualityDecision observe(AdaptiveQualitySample sample) {
    final pressure = _pressure(sample);
    if (pressure >= 3) {
      _healthyWindows = 0;
      return _current = AdaptiveQualityDecision.low;
    }
    if (pressure == 2) {
      _healthyWindows = 0;
      return _current = AdaptiveQualityDecision.balanced;
    }
    if (pressure == 1) {
      _healthyWindows = 0;
      return _current = AdaptiveQualityDecision.high;
    }

    _healthyWindows += 1;
    if (_healthyWindows < 3) return _current;
    return _current = AdaptiveQualityDecision.ultra;
  }

  int _pressure(AdaptiveQualitySample sample) {
    var score = 0;
    if (sample.latencyMs >= 180) {
      score += 2;
    } else if (sample.latencyMs >= 90) {
      score += 1;
    }
    if (sample.packetsLost >= 20) {
      score += 2;
    } else if (sample.packetsLost >= 5) {
      score += 1;
    }
    if (sample.decodedFps > 0 && sample.decodedFps < 20) {
      score += 2;
    } else if (sample.decodedFps > 0 && sample.decodedFps < 45) {
      score += 1;
    }
    final frameGap = sample.framesReceived - sample.framesDecoded;
    if (frameGap >= 45) {
      score += 2;
    } else if (frameGap >= 15) {
      score += 1;
    }
    return score;
  }
}

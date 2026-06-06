import 'dart:ui';

/// Accumulates fractional relative-trackpad deltas so that slow finger
/// movements (and trackpad sensitivities below 1.0) are not silently lost to
/// integer truncation when sent to the host.
///
/// The host's relative `mouse_move` only accepts whole pixels, and the client
/// truncates with `toInt()`. Without accumulation, a steady slow drag that
/// produces e.g. 0.4px per frame would always truncate to 0 and the cursor
/// would never move. This carries the sub-pixel remainder between frames.
class RelativeMoveAccumulator {
  double _remainderX = 0;
  double _remainderY = 0;

  /// Adds [scaledDelta] (a per-frame delta already multiplied by sensitivity)
  /// and returns the whole-pixel offset to send to the host. The leftover
  /// fraction is carried into the next call.
  ///
  /// Returns [Offset.zero] when the accumulated movement is still below one
  /// pixel, so callers can skip sending a no-op event.
  Offset add(Offset scaledDelta) {
    final totalX = scaledDelta.dx + _remainderX;
    final totalY = scaledDelta.dy + _remainderY;

    final wholeX = totalX.truncateToDouble();
    final wholeY = totalY.truncateToDouble();

    _remainderX = totalX - wholeX;
    _remainderY = totalY - wholeY;

    return Offset(wholeX, wholeY);
  }

  /// Clears any carried remainder. Call at the start of a new drag so a fresh
  /// gesture does not inherit sub-pixel state from the previous one.
  void reset() {
    _remainderX = 0;
    _remainderY = 0;
  }
}

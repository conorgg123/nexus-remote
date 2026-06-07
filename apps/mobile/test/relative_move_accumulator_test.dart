import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/utils/relative_move_accumulator.dart';

void main() {
  group('RelativeMoveAccumulator', () {
    test('passes through whole-pixel deltas unchanged', () {
      final acc = RelativeMoveAccumulator();
      expect(acc.add(const Offset(5, -3)), const Offset(5, -3));
    });

    test('truncates toward zero and carries the remainder', () {
      final acc = RelativeMoveAccumulator();
      expect(acc.add(const Offset(2.7, -2.7)), const Offset(2, -2));
      // remainder 0.7 / -0.7 carried: next 0.5 push -> 1.2 / -1.2 -> 1 / -1
      expect(acc.add(const Offset(0.5, -0.5)), const Offset(1, -1));
    });

    test('slow sub-pixel drags accumulate instead of vanishing (H3)', () {
      final acc = RelativeMoveAccumulator();
      // Five 0.4px frames sum to 2.0px. Naive toInt() would emit 0 every frame.
      var totalX = 0.0;
      for (var i = 0; i < 5; i++) {
        totalX += acc.add(const Offset(0.4, 0)).dx;
      }
      expect(totalX, 2.0);
    });

    test('reset clears carried remainder', () {
      final acc = RelativeMoveAccumulator();
      acc.add(const Offset(0.9, 0.9)); // remainder 0.9, 0.9
      acc.reset();
      // Without reset this 0.2 push would become 1 (0.2 + 0.9). After reset: 0.
      expect(acc.add(const Offset(0.2, 0.2)), Offset.zero);
    });
  });
}

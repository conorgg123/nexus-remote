import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/utils/remote_click_planner.dart';

void main() {
  group('planRemoteClick', () {
    test('trackpad mode taps still move to the mapped remote pixel', () {
      final ops = planRemoteClick(
        remoteAbsolute: const Offset(123, 456),
        button: 'left',
      );

      // Regression: a screen tap must target the visible Mac pixel under the
      // finger even when drag movement is in trackpad/relative mode.
      expect(ops.map((op) => op.type), ['move', 'down', 'up']);
      expect(ops.first.x, 123);
      expect(ops.first.y, 456);
      expect(ops[1].button, 'left');
      expect(ops[2].button, 'left');
    });

    test('absolute mode moves to the mapped pixel, then clicks', () {
      final ops = planRemoteClick(
        remoteAbsolute: const Offset(123, 456),
        button: 'right',
      );

      expect(ops.map((op) => op.type), ['move', 'down', 'up']);
      expect(ops.first.x, 123);
      expect(ops.first.y, 456);
      expect(ops[1].button, 'right');
      expect(ops[2].button, 'right');
    });

    test('absolute mode with no mapped target emits nothing', () {
      final ops = planRemoteClick(
        remoteAbsolute: null,
        button: 'left',
      );
      expect(ops, isEmpty);
    });
  });
}

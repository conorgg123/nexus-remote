import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/models/remote_window.dart';

void main() {
  group('RemoteWindow', () {
    test('parses macOS app/window metadata and usable bounds', () {
      final window = RemoteWindow.fromJson({
        'hwnd': 7,
        'title': 'Code - Work',
        'app': 'Code',
        'kind': 'window',
        'x': 120,
        'y': 80,
        'width': 900,
        'height': 600,
      });

      expect(window.hwnd, 7);
      expect(window.app, 'Code');
      expect(window.kind, 'window');
      expect(window.bounds, const Rect.fromLTWH(120, 80, 900, 600));
      expect(window.isAppOnly, isFalse);
    });

    test('treats app-only rows as focusable but not zoomable', () {
      final window = RemoteWindow.fromJson({
        'hwnd': 3,
        'title': 'Preview',
        'app': 'Preview',
        'kind': 'app',
      });

      expect(window.isAppOnly, isTrue);
      expect(window.bounds, isNull);
    });
  });
}

import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/models/video_render_strategy.dart';

void main() {
  group('chooseVideoRenderMode', () {
    test('prefers native renderer over fallback frames', () {
      expect(
        chooseVideoRenderMode(hasRenderer: true, hasFallbackFrame: true),
        VideoRenderMode.native,
      );
    });

    test('uses native renderer when no fallback frame has arrived', () {
      expect(
        chooseVideoRenderMode(hasRenderer: true, hasFallbackFrame: false),
        VideoRenderMode.native,
      );
    });

    test('uses placeholder when no video source exists', () {
      expect(
        chooseVideoRenderMode(hasRenderer: false, hasFallbackFrame: false),
        VideoRenderMode.placeholder,
      );
    });
  });
}

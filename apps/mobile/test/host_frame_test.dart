import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/models/host_frame.dart';

void main() {
  group('HostFrame', () {
    test('parses fallback frame data-channel payload', () {
      final jpegBytes = Uint8List.fromList([0xFF, 0xD8, 0xFF, 0xD9]);
      final payload = {
        'type': 'host_frame',
        'seq': 42,
        'width': 960,
        'height': 540,
        'crop_x': 120,
        'crop_y': 80,
        'crop_width': 960,
        'crop_height': 540,
        'format': 'jpeg',
        'bytes': jpegBytes.length,
        'data': base64Encode(jpegBytes),
      };

      final frame = HostFrame.tryParse(payload);

      expect(frame, isNotNull);
      expect(frame!.sequence, 42);
      expect(frame.width, 960);
      expect(frame.height, 540);
      expect(frame.cropX, 120);
      expect(frame.cropY, 80);
      expect(frame.cropWidth, 960);
      expect(frame.cropHeight, 540);
      expect(frame.format, 'jpeg');
      expect(frame.bytes, jpegBytes);
    });

    test('rejects non-frame or invalid frame payloads', () {
      expect(HostFrame.tryParse({'type': 'host_debug'}), isNull);
      expect(
        HostFrame.tryParse({
          'type': 'host_frame',
          'seq': 1,
          'width': 0,
          'height': 540,
          'format': 'jpeg',
          'data': '',
        }),
        isNull,
      );
      expect(
        HostFrame.tryParse({
          'type': 'host_frame',
          'seq': 1,
          'width': 960,
          'height': 540,
          'format': 'jpeg',
          'data': 'not-base64',
        }),
        isNull,
      );
    });
  });
}

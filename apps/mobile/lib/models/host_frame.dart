import 'dart:convert';
import 'dart:typed_data';

class HostFrame {
  final int sequence;
  final int width;
  final int height;
  final int cropX;
  final int cropY;
  final int cropWidth;
  final int cropHeight;
  final String format;
  final Uint8List bytes;

  const HostFrame({
    required this.sequence,
    required this.width,
    required this.height,
    this.cropX = 0,
    this.cropY = 0,
    this.cropWidth = 0,
    this.cropHeight = 0,
    required this.format,
    required this.bytes,
  });

  static HostFrame? tryParse(Map<String, dynamic> payload) {
    if (payload['type'] != 'host_frame') return null;

    final sequence = _intValue(payload['seq']);
    final width = _intValue(payload['width']);
    final height = _intValue(payload['height']);
    final format = payload['format'];
    final data = payload['data'];
    if (sequence == null ||
        width == null ||
        height == null ||
        width <= 0 ||
        height <= 0 ||
        format is! String ||
        data is! String ||
        data.isEmpty) {
      return null;
    }

    try {
      return HostFrame(
        sequence: sequence,
        width: width,
        height: height,
        cropX: _intValue(payload['crop_x']) ?? 0,
        cropY: _intValue(payload['crop_y']) ?? 0,
        cropWidth: _intValue(payload['crop_width']) ?? 0,
        cropHeight: _intValue(payload['crop_height']) ?? 0,
        format: format,
        bytes: base64Decode(data),
      );
    } on FormatException {
      return null;
    }
  }

  static int? _intValue(Object? value) {
    if (value is int) return value;
    if (value is num) return value.toInt();
    if (value is String) return int.tryParse(value);
    return null;
  }
}

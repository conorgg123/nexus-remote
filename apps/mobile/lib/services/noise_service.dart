import 'dart:convert';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';

const nexusSecureChannel = 'nexus-secure';
const secureFrameHandshake = 0x01;
const secureFrameAuth = 0x02;
const secureFrameControl = 0x03;
const secureFrameError = 0x7f;
const appFrameVersion = 1;
const appFrameInputJson = 0x10;
const appFrameVideo = 0x20;
const appFrameVideoControl = 0x21;
const appFrameFile = 0x30;
const appFrameAudio = 0x40;

class SecureFrame {
  final int type;
  final Uint8List payload;

  const SecureFrame(this.type, this.payload);

  Uint8List encode() {
    if (!_isKnownType(type)) {
      throw ArgumentError.value(type, 'type', 'unknown secure frame type');
    }
    final data = ByteData(5 + payload.length);
    data.setUint8(0, type);
    data.setUint32(1, payload.length, Endian.big);
    final out = data.buffer.asUint8List();
    out.setRange(5, out.length, payload);
    return out;
  }

  static SecureFrame decode(Uint8List bytes) {
    if (bytes.length < 5) {
      throw const FormatException('secure frame too short');
    }
    final data = ByteData.sublistView(bytes);
    final type = data.getUint8(0);
    if (!_isKnownType(type)) {
      throw FormatException('unknown secure frame type: $type');
    }
    final length = data.getUint32(1, Endian.big);
    if (bytes.length != 5 + length) {
      throw FormatException(
        'secure frame length mismatch: declared=$length actual=${bytes.length - 5}',
      );
    }
    return SecureFrame(type, Uint8List.sublistView(bytes, 5));
  }

  static bool _isKnownType(int type) {
    return type == secureFrameHandshake ||
        type == secureFrameAuth ||
        type == secureFrameControl ||
        type == secureFrameError;
  }
}

class AppDataFrame {
  final int contentType;
  final Uint8List ciphertext;

  const AppDataFrame(this.contentType, this.ciphertext);

  Uint8List encode() {
    if (!_isKnownContentType(contentType)) {
      throw ArgumentError.value(
          contentType, 'contentType', 'unknown app frame content type');
    }
    final data = ByteData(6 + ciphertext.length);
    data.setUint8(0, appFrameVersion);
    data.setUint8(1, contentType);
    data.setUint32(2, ciphertext.length, Endian.big);
    final out = data.buffer.asUint8List();
    out.setRange(6, out.length, ciphertext);
    return out;
  }

  static AppDataFrame decode(Uint8List bytes) {
    if (bytes.length < 6) {
      throw const FormatException('app frame too short');
    }
    final data = ByteData.sublistView(bytes);
    final version = data.getUint8(0);
    if (version != appFrameVersion) {
      throw FormatException('unsupported app frame version: $version');
    }
    final contentType = data.getUint8(1);
    if (!_isKnownContentType(contentType)) {
      throw FormatException('unknown app frame content type: $contentType');
    }
    final length = data.getUint32(2, Endian.big);
    if (bytes.length != 6 + length) {
      throw FormatException(
        'app frame length mismatch: declared=$length actual=${bytes.length - 6}',
      );
    }
    return AppDataFrame(contentType, Uint8List.sublistView(bytes, 6));
  }

  static bool _isKnownContentType(int contentType) {
    return contentType == appFrameInputJson ||
        contentType == appFrameVideo ||
        contentType == appFrameVideoControl ||
        contentType == appFrameFile ||
        contentType == appFrameAudio;
  }
}

class NoiseService {
  const NoiseService();

  static String deriveSas(Uint8List handshakeHash) {
    final buffer = Uint8List(8);
    final copy = handshakeHash.length < 8 ? handshakeHash.length : 8;
    buffer.setRange(0, copy, handshakeHash);
    final value =
        ByteData.sublistView(buffer).getUint64(0, Endian.big) % 1000000;
    final left = (value ~/ 1000).toString().padLeft(3, '0');
    final right = (value % 1000).toString().padLeft(3, '0');
    return '$left $right';
  }

  static Uint8List pairingProof(String pairingCode, Uint8List handshakeHash) {
    final hmac = Hmac(sha256, utf8.encode(pairingCode));
    return Uint8List.fromList(hmac.convert(handshakeHash).bytes);
  }

  static bool constantTimeEquals(List<int> a, List<int> b) {
    if (a.length != b.length) return false;
    var diff = 0;
    for (var i = 0; i < a.length; i++) {
      diff |= a[i] ^ b[i];
    }
    return diff == 0;
  }

  static bool hostKeyMatchesPinned({
    required String? pinnedHostPublicKey,
    required Uint8List noiseRemoteStatic,
  }) {
    if (pinnedHostPublicKey == null || pinnedHostPublicKey.isEmpty) {
      return false;
    }
    try {
      final pinned = base64Decode(pinnedHostPublicKey);
      return constantTimeEquals(pinned, noiseRemoteStatic);
    } on FormatException {
      return false;
    }
  }
}

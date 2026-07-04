import 'dart:convert';

import 'package:flutter/foundation.dart';

import '../src/rust/api/noise.dart' as rust;
import '../src/rust/frb_generated.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart'
    show ExternalLibrary;

enum MobileSecurityMode {
  demo,
  enforced;

  static MobileSecurityMode fromEnvironment() {
    return fromValues(
      mode: const String.fromEnvironment('NEXUS_SECURITY_MODE'),
      legacyDemoMode: const String.fromEnvironment('NEXUS_DEMO_MODE'),
      releaseMode: kReleaseMode,
    );
  }

  static MobileSecurityMode fromValues({
    required String? mode,
    required String? legacyDemoMode,
    required bool releaseMode,
  }) {
    if (releaseMode) return MobileSecurityMode.enforced;
    final normalizedMode = (mode ?? '').toLowerCase();
    final normalizedLegacy = (legacyDemoMode ?? '').toLowerCase();
    if (normalizedMode == 'demo' ||
        normalizedLegacy == '1' ||
        normalizedLegacy == 'true') {
      return MobileSecurityMode.demo;
    }
    if (normalizedMode == 'enforced' ||
        normalizedLegacy == '0' ||
        normalizedLegacy == 'false') {
      return MobileSecurityMode.enforced;
    }
    return MobileSecurityMode.enforced;
  }
}

enum NexusSecureFrameType {
  handshake(0x01),
  auth(0x02),
  control(0x03),
  error(0x04);

  const NexusSecureFrameType(this.value);

  final int value;

  static NexusSecureFrameType fromByte(int value) {
    for (final type in values) {
      if (type.value == value) return type;
    }
    throw FormatException(
      'unknown nexus-secure frame type 0x${value.toRadixString(16)}',
    );
  }
}

enum NexusAppDataKind {
  inputJson(0x01),
  hostEventJson(0x02),
  videoFrame(0x03),
  videoControl(0x04);

  const NexusAppDataKind(this.value);

  final int value;

  static NexusAppDataKind fromByte(int value) {
    for (final kind in values) {
      if (kind.value == value) return kind;
    }
    throw FormatException(
      'unknown encrypted app-data kind 0x${value.toRadixString(16)}',
    );
  }
}

class NexusSecureFrame {
  final NexusSecureFrameType type;
  final Uint8List payload;

  const NexusSecureFrame({required this.type, required this.payload});
}

class NexusAppDataFrame {
  final NexusAppDataKind kind;
  final Uint8List ciphertext;

  const NexusAppDataFrame({required this.kind, required this.ciphertext});
}

class HostIdentityMismatchException implements Exception {
  final String message;

  const HostIdentityMismatchException([
    this.message = 'Host identity mismatch',
  ]);

  @override
  String toString() => message;
}

class NoiseService {
  NoiseService._();

  static Future<void>? _initFuture;

  static MobileSecurityMode get mode => MobileSecurityMode.fromEnvironment();
  static bool get isEnforced => mode == MobileSecurityMode.enforced;

  static Future<void> ensureInitialized({ExternalLibrary? externalLibrary}) {
    return _initFuture ??= RustLib.init(externalLibrary: externalLibrary);
  }

  static rust.MobileNoiseStart startMobileInitiator() {
    return rust.mobileNoiseStart();
  }

  static rust.MobileNoiseReady processResponderMessage({
    required int handle,
    required List<int> responderMessage,
  }) {
    return rust.mobileNoiseProcessResponder(
      handle: handle,
      responderMessage: responderMessage,
    );
  }

  static Uint8List encryptAuth({
    required int handle,
    required String deviceId,
    required String pairingCode,
  }) {
    return rust.mobileNoiseEncryptAuth(
      handle: handle,
      deviceId: deviceId,
      pairingCode: pairingCode.toUpperCase(),
    );
  }

  static Uint8List encrypt({
    required int handle,
    required List<int> plaintext,
  }) {
    return rust.mobileNoiseEncrypt(handle: handle, plaintext: plaintext);
  }

  static Uint8List decrypt({
    required int handle,
    required List<int> ciphertext,
  }) {
    return rust.mobileNoiseDecrypt(handle: handle, ciphertext: ciphertext);
  }

  static void free({required int handle}) {
    rust.mobileNoiseFree(handle: handle);
  }

  static Uint8List encodeSecureFrame(
    NexusSecureFrameType type,
    List<int> payload,
  ) {
    final out = Uint8List(5 + payload.length);
    final data = ByteData.view(out.buffer);
    data.setUint8(0, type.value);
    data.setUint32(1, payload.length, Endian.big);
    out.setRange(5, out.length, payload);
    return out;
  }

  static NexusSecureFrame decodeSecureFrame(List<int> frame) {
    if (frame.length < 5) {
      throw const FormatException('nexus-secure frame too short');
    }
    final bytes = Uint8List.fromList(frame);
    final data = ByteData.view(bytes.buffer);
    final length = data.getUint32(1, Endian.big);
    if (frame.length != 5 + length) {
      throw const FormatException('nexus-secure frame length mismatch');
    }
    return NexusSecureFrame(
      type: NexusSecureFrameType.fromByte(data.getUint8(0)),
      payload: Uint8List.sublistView(bytes, 5),
    );
  }

  static Uint8List encodeAppDataFrame(
    NexusAppDataKind kind,
    List<int> ciphertext,
  ) {
    final out = Uint8List(6 + ciphertext.length);
    final data = ByteData.view(out.buffer);
    data.setUint8(0, 0x01);
    data.setUint8(1, kind.value);
    data.setUint32(2, ciphertext.length, Endian.big);
    out.setRange(6, out.length, ciphertext);
    return out;
  }

  static NexusAppDataFrame decodeAppDataFrame(List<int> frame) {
    if (frame.length < 6) {
      throw const FormatException('encrypted app-data frame too short');
    }
    final bytes = Uint8List.fromList(frame);
    final data = ByteData.view(bytes.buffer);
    if (data.getUint8(0) != 0x01) {
      throw const FormatException('unsupported encrypted app-data version');
    }
    final length = data.getUint32(2, Endian.big);
    if (frame.length != 6 + length) {
      throw const FormatException('encrypted app-data frame length mismatch');
    }
    return NexusAppDataFrame(
      kind: NexusAppDataKind.fromByte(data.getUint8(1)),
      ciphertext: Uint8List.sublistView(bytes, 6),
    );
  }

  static bool hostStaticMatches({
    required String pinnedHostPublicKey,
    required List<int> remoteHostStatic,
  }) {
    final pinned = base64Decode(pinnedHostPublicKey);
    return listEquals(pinned, remoteHostStatic);
  }

  static void requireMatchingHostStatic({
    required String pinnedHostPublicKey,
    required List<int> remoteHostStatic,
  }) {
    try {
      if (hostStaticMatches(
        pinnedHostPublicKey: pinnedHostPublicKey,
        remoteHostStatic: remoteHostStatic,
      )) {
        return;
      }
    } catch (_) {}
    throw const HostIdentityMismatchException();
  }

  @visibleForTesting
  static Uint8List pairingProofForTest({
    required String pairingCode,
    required List<int> handshakeHash,
  }) {
    return rust.pairingProofForTest(
      pairingCode: pairingCode,
      handshakeHash: handshakeHash,
    );
  }

  @visibleForTesting
  static String deriveSasForTest(List<int> handshakeHash) {
    return rust.deriveSasForTest(handshakeHash: handshakeHash);
  }
}

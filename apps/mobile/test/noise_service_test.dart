import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart'
    show ExternalLibrary;
import 'package:nexus_mobile/services/noise_service.dart';
import 'package:nexus_mobile/services/webrtc_service.dart'
    show SessionDiagnostics, formatSasForDisplay;

void main() {
  group('Nexus secure frame contract', () {
    test('mobile security mode defaults to enforced after P1.8', () {
      expect(
        MobileSecurityMode.fromValues(
          mode: null,
          legacyDemoMode: null,
          releaseMode: false,
        ),
        MobileSecurityMode.enforced,
      );
    });

    test('mobile demo mode is local dev only', () {
      expect(
        MobileSecurityMode.fromValues(
          mode: 'demo',
          legacyDemoMode: '1',
          releaseMode: false,
        ),
        MobileSecurityMode.demo,
      );
      expect(
        MobileSecurityMode.fromValues(
          mode: 'demo',
          legacyDemoMode: '1',
          releaseMode: true,
        ),
        MobileSecurityMode.enforced,
      );
    });

    test('encodes and decodes secure frames with big-endian length', () {
      final frame = NoiseService.encodeSecureFrame(
        NexusSecureFrameType.handshake,
        [0xAA, 0xBB, 0xCC],
      );

      expect(frame, [0x01, 0x00, 0x00, 0x00, 0x03, 0xAA, 0xBB, 0xCC]);

      final decoded = NoiseService.decodeSecureFrame(frame);
      expect(decoded.type, NexusSecureFrameType.handshake);
      expect(decoded.payload, [0xAA, 0xBB, 0xCC]);
    });

    test('rejects truncated secure frames', () {
      expect(
        () => NoiseService.decodeSecureFrame([0x01, 0x00, 0x00, 0x00, 0x04]),
        throwsFormatException,
      );
    });

    test('encodes and decodes encrypted app-data frames', () {
      final frame = NoiseService.encodeAppDataFrame(
        NexusAppDataKind.videoFrame,
        [1, 2, 3, 4],
      );

      expect(frame, [0x01, 0x03, 0x00, 0x00, 0x00, 0x04, 1, 2, 3, 4]);

      final decoded = NoiseService.decodeAppDataFrame(frame);
      expect(decoded.kind, NexusAppDataKind.videoFrame);
      expect(decoded.ciphertext, [1, 2, 3, 4]);
    });

    test('rejects swapped host static key with user-visible reason', () {
      final pinnedHostKey = base64Encode(
        Uint8List.fromList(List.filled(32, 1)),
      );
      final attackerStatic = Uint8List.fromList(List.filled(32, 2));

      expect(
        () => NoiseService.requireMatchingHostStatic(
          pinnedHostPublicKey: pinnedHostKey,
          remoteHostStatic: attackerStatic,
        ),
        throwsA(
          isA<HostIdentityMismatchException>().having(
            (e) => e.message,
            'message',
            'Host identity mismatch',
          ),
        ),
      );
    });
  });

  group('SAS UX', () {
    test('renders six-digit SAS in host-matching groups', () {
      expect(formatSasForDisplay('605254'), '605 254');
      expect(formatSasForDisplay('123456'), '123 456');
      expect(formatSasForDisplay(''), '--');
    });

    test('diagnostics carries SAS confirmation gate', () {
      final diagnostics = const SessionDiagnostics().copyWith(
        e2eeSas: '605254',
        e2eeSasConfirmationRequired: true,
        e2eeHostIdentityChanged: true,
      );

      expect(diagnostics.e2eeSas, '605254');
      expect(diagnostics.e2eeSasConfirmationRequired, isTrue);
      expect(diagnostics.e2eeHostIdentityChanged, isTrue);
      expect(
        diagnostics.copyWith(e2eeSas: '123456').e2eeSasConfirmationRequired,
        isTrue,
      );
    });
  });

  group('Noise native helpers', () {
    setUpAll(() async {
      await NoiseService.ensureInitialized(
        externalLibrary: ExternalLibrary.open(_nativeNoiseDylib().path),
      );
    });

    test('derives documented SAS fixture', () {
      expect(NoiseService.deriveSasForTest(Uint8List(32)), '605254');
    });

    test('computes HMAC pairing proof bound to handshake hash', () {
      final proof = NoiseService.pairingProofForTest(
        pairingCode: 'ABC123',
        handshakeHash: utf8.encode('handshake-hash-fixture'),
      );

      expect(
        base64Encode(proof),
        'R1u5mtK16JCaH/RPaDE2MgRnXelrpnUufjZ6JQsvp+M=',
      );
    });
  });
}

File _nativeNoiseDylib() {
  final buildRoot = Directory(
    '.dart_tool/hooks_runner/shared/nexus_mobile/build',
  );
  final matches = buildRoot
      .listSync(recursive: true)
      .whereType<File>()
      .where(
        (file) =>
            file.path.endsWith('/libnexus_noise.dylib') ||
            file.path.endsWith('/libnexus_noise.so') ||
            file.path.endsWith('/nexus_noise.dll'),
      )
      .toList();
  if (matches.isEmpty) {
    throw StateError('native nexus_noise library was not built');
  }
  matches.sort((a, b) => b.lastModifiedSync().compareTo(a.lastModifiedSync()));
  return matches.first;
}

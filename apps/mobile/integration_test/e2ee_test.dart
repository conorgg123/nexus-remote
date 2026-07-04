import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart'
    show ExternalLibrary;
import 'package:integration_test/integration_test.dart';
import 'package:nexus_mobile/providers/recent_devices_provider.dart';
import 'package:nexus_mobile/services/noise_service.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  group('E2EE regression guarantees', () {
    setUpAll(() async {
      await NoiseService.ensureInitialized(
        externalLibrary: ExternalLibrary.open(_nativeNoiseDylib().path),
      );
    });

    test('mobile defaults to enforced and cannot downgrade in release', () {
      expect(
        MobileSecurityMode.fromValues(
          mode: null,
          legacyDemoMode: null,
          releaseMode: false,
        ),
        MobileSecurityMode.enforced,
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

    test('encrypted app-data frames are not legacy plaintext JSON', () {
      final legacyInput = utf8.encode('{"type":"mouse_move","x":1,"y":2}');
      final frame = NoiseService.encodeAppDataFrame(
        NexusAppDataKind.inputJson,
        Uint8List.fromList(List<int>.generate(32, (i) => i + 1)),
      );

      expect(() => jsonDecode(utf8.decode(frame)), throwsFormatException);
      expect(frame.first, isNot(legacyInput.first));
      final decoded = NoiseService.decodeAppDataFrame(frame);
      expect(decoded.kind, NexusAppDataKind.inputJson);
      expect(decoded.ciphertext, isNot(legacyInput));
    });

    test('swapped host static key and trust downgrade require re-confirm', () {
      final pinnedHostKey = base64Encode(
        Uint8List.fromList(List.filled(32, 1)),
      );
      final attackerStatic = Uint8List.fromList(List.filled(32, 2));

      expect(
        () => NoiseService.requireMatchingHostStatic(
          pinnedHostPublicKey: pinnedHostKey,
          remoteHostStatic: attackerStatic,
        ),
        throwsA(isA<HostIdentityMismatchException>()),
      );
      expect(
        decideHostTrust(
          storedHostStaticPublicKey: pinnedHostKey,
          currentHostStaticPublicKey: base64Encode(attackerStatic),
        ),
        HostTrustDecision.changed,
      );
    });

    test('SAS and pairing proof vectors stay deterministic', () {
      expect(NoiseService.deriveSasForTest(Uint8List(32)), '605254');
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

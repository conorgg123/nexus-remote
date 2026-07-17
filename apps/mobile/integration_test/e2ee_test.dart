import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:nexus_mobile/services/noise_service.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  test('E2EE envelope rejects plaintext downgrade bytes', () {
    final plaintextInput =
        Uint8List.fromList(utf8.encode('{"type":"mouse_move","x":1,"y":2}'));
    final legacyJpeg = Uint8List.fromList([0xff, 0xd8, 0xff, 0xd9]);

    expect(() => AppDataFrame.decode(plaintextInput), throwsFormatException);
    expect(() => AppDataFrame.decode(legacyJpeg), throwsFormatException);
  });

  test('E2EE identity pinning rejects swapped host static key', () {
    final hostKey = Uint8List.fromList(List<int>.generate(32, (i) => i));
    final swappedKey = Uint8List.fromList(List<int>.generate(32, (i) => i + 1));
    final pinned = base64Encode(hostKey);

    expect(
      NoiseService.hostKeyMatchesPinned(
        pinnedHostPublicKey: pinned,
        noiseRemoteStatic: hostKey,
      ),
      isTrue,
    );
    expect(
      NoiseService.hostKeyMatchesPinned(
        pinnedHostPublicKey: pinned,
        noiseRemoteStatic: swappedKey,
      ),
      isFalse,
    );
  });

  test('E2EE pairing proof and SAS are deterministic', () {
    final hash = Uint8List.fromList([0, 0, 0, 0, 0, 0, 0x12, 0x34]);

    expect(NoiseService.deriveSas(hash), '004 660');
    expect(
      NoiseService.constantTimeEquals(
        NoiseService.pairingProof('ABC234', hash),
        NoiseService.pairingProof('ABC234', hash),
      ),
      isTrue,
    );
    expect(
      NoiseService.constantTimeEquals(
        NoiseService.pairingProof('ABC234', hash),
        NoiseService.pairingProof('XYZ789', hash),
      ),
      isFalse,
    );
  });
}

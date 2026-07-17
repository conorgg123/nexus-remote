import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/services/noise_service.dart';

void main() {
  test('SecureFrame uses typed length-prefixed binary framing', () {
    final frame = SecureFrame(secureFrameAuth, Uint8List.fromList([1, 2, 3]));
    final encoded = frame.encode();

    expect(encoded, [secureFrameAuth, 0, 0, 0, 3, 1, 2, 3]);

    final decoded = SecureFrame.decode(encoded);
    expect(decoded.type, secureFrameAuth);
    expect(decoded.payload, [1, 2, 3]);
    expect(
      () =>
          SecureFrame.decode(Uint8List.fromList([secureFrameAuth, 0, 0, 0, 9])),
      throwsFormatException,
    );
  });

  test('NoiseService derives SAS and pairing proof from handshake hash', () {
    final hash = Uint8List.fromList([0, 0, 0, 0, 0, 0, 0x12, 0x34]);

    expect(NoiseService.deriveSas(hash), '004 660');

    final proof = NoiseService.pairingProof('ABC234', hash);
    expect(proof.length, 32);
    expect(
      NoiseService.constantTimeEquals(
        proof,
        NoiseService.pairingProof('ABC234', hash),
      ),
      isTrue,
    );
    expect(
      NoiseService.constantTimeEquals(
        proof,
        NoiseService.pairingProof('XYZ789', hash),
      ),
      isFalse,
    );
  });

  test('AppDataFrame uses versioned ciphertext envelope', () {
    final frame =
        AppDataFrame(appFrameInputJson, Uint8List.fromList([9, 8, 7]));
    final encoded = frame.encode();

    expect(encoded, [appFrameVersion, appFrameInputJson, 0, 0, 0, 3, 9, 8, 7]);

    final decoded = AppDataFrame.decode(encoded);
    expect(decoded.contentType, appFrameInputJson);
    expect(decoded.ciphertext, [9, 8, 7]);
    expect(
      () => AppDataFrame.decode(
          Uint8List.fromList([2, appFrameInputJson, 0, 0, 0, 0])),
      throwsFormatException,
    );
  });

  test('NoiseService compares host static key to pairing lookup pin', () {
    final hostKey = Uint8List.fromList(List<int>.generate(32, (i) => i));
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
        noiseRemoteStatic: Uint8List.fromList(List<int>.filled(32, 9)),
      ),
      isFalse,
    );
  });
}

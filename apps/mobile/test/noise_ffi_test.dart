import 'dart:ffi';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/services/noise_ffi.dart';

void main() {
  test('NexusNoiseFfi selects packaged native library name', () {
    final name = NexusNoiseFfi.defaultLibraryName();

    expect(
      name,
      anyOf(
        'nexus_noise.framework/nexus_noise',
        'libnexus_noise.dylib',
        'libnexus_noise.so',
        'nexus_noise.dll',
      ),
    );
  });

  final ffiLibraryPath = Platform.environment['NEXUS_NOISE_LIBRARY_PATH'];
  test(
    'NexusNoiseFfi completes XX handshake and rejects tampered ciphertext',
    () {
      final ffi = NexusNoiseFfi(
        library: DynamicLibrary.open(ffiLibraryPath!),
      );
      final initiator = ffi.createInitiator(
        Uint8List.fromList(List<int>.generate(32, (i) => i + 1)),
      );
      final responder = ffi.createResponder(
        Uint8List.fromList(List<int>.generate(32, (i) => 100 + i)),
      );
      addTearDown(initiator.dispose);
      addTearDown(responder.dispose);

      final msg1 = initiator.writeHandshake();
      responder.readHandshake(msg1);
      final msg2 = responder.writeHandshake();
      initiator.readHandshake(msg2);

      final hash = initiator.handshakeHash();
      final remoteStatic = initiator.remoteStatic();
      expect(hash.length, 32);
      expect(remoteStatic.length, 32);

      final msg3 = initiator.writeHandshake();
      responder.readHandshake(msg3);
      expect(initiator.isTransport, isTrue);
      expect(responder.isTransport, isTrue);

      final plaintext = Uint8List.fromList('session_config'.codeUnits);
      final ciphertext = initiator.encrypt(plaintext);
      expect(ciphertext, isNot(plaintext));
      expect(responder.decrypt(ciphertext), plaintext);

      ciphertext[ciphertext.length - 1] ^= 1;
      expect(() => responder.decrypt(ciphertext), throwsStateError);
    },
    skip: ffiLibraryPath == null || !File(ffiLibraryPath).existsSync()
        ? 'Set NEXUS_NOISE_LIBRARY_PATH to built libnexus_noise'
        : false,
  );
}

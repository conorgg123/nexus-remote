import 'dart:ffi';
import 'dart:io';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import 'noise_service.dart';

typedef _Buffer = NexusNoiseBuffer;

final class NexusNoiseBuffer extends Struct {
  external Pointer<Uint8> ptr;

  @Size()
  external int len;
}

typedef _NewNative = Pointer<Void> Function(Pointer<Uint8>, Size);
typedef _NewDart = Pointer<Void> Function(Pointer<Uint8>, int);
typedef _FreeNative = Void Function(Pointer<Void>);
typedef _FreeDart = void Function(Pointer<Void>);
typedef _BufferFreeNative = Void Function(_Buffer);
typedef _BufferFreeDart = void Function(_Buffer);
typedef _WriteNative = _Buffer Function(Pointer<Void>);
typedef _WriteDart = _Buffer Function(Pointer<Void>);
typedef _ReadNative = Bool Function(Pointer<Void>, Pointer<Uint8>, Size);
typedef _ReadDart = bool Function(Pointer<Void>, Pointer<Uint8>, int);
typedef _IsTransportNative = Bool Function(Pointer<Void>);
typedef _IsTransportDart = bool Function(Pointer<Void>);
typedef _CryptNative = _Buffer Function(Pointer<Void>, Pointer<Uint8>, Size);
typedef _CryptDart = _Buffer Function(Pointer<Void>, Pointer<Uint8>, int);

class NexusNoiseFfi {
  NexusNoiseFfi({DynamicLibrary? library})
      : _library = library ?? _openDefaultLibrary() {
    _initiatorNew = _library
        .lookupFunction<_NewNative, _NewDart>('nexus_noise_initiator_new');
    _responderNew = _library
        .lookupFunction<_NewNative, _NewDart>('nexus_noise_responder_new');
    _free = _library.lookupFunction<_FreeNative, _FreeDart>('nexus_noise_free');
    _bufferFree = _library.lookupFunction<_BufferFreeNative, _BufferFreeDart>(
      'nexus_noise_buffer_free',
    );
    _writeHandshake = _library.lookupFunction<_WriteNative, _WriteDart>(
      'nexus_noise_write_handshake',
    );
    _readHandshake = _library.lookupFunction<_ReadNative, _ReadDart>(
      'nexus_noise_read_handshake',
    );
    _handshakeHash = _library.lookupFunction<_WriteNative, _WriteDart>(
      'nexus_noise_handshake_hash',
    );
    _remoteStatic = _library.lookupFunction<_WriteNative, _WriteDart>(
      'nexus_noise_remote_static',
    );
    _isTransport =
        _library.lookupFunction<_IsTransportNative, _IsTransportDart>(
      'nexus_noise_is_transport',
    );
    _encrypt = _library
        .lookupFunction<_CryptNative, _CryptDart>('nexus_noise_encrypt');
    _decrypt = _library
        .lookupFunction<_CryptNative, _CryptDart>('nexus_noise_decrypt');
  }

  final DynamicLibrary _library;

  late final _NewDart _initiatorNew;
  late final _NewDart _responderNew;
  late final _FreeDart _free;
  late final _BufferFreeDart _bufferFree;
  late final _WriteDart _writeHandshake;
  late final _ReadDart _readHandshake;
  late final _WriteDart _handshakeHash;
  late final _WriteDart _remoteStatic;
  late final _IsTransportDart _isTransport;
  late final _CryptDart _encrypt;
  late final _CryptDart _decrypt;

  NexusNoiseInitiator createInitiator(Uint8List privateKey) {
    final handle =
        _withBytes(privateKey, (ptr, len) => _initiatorNew(ptr, len));
    if (handle == nullptr) {
      throw StateError('failed to create Noise XX initiator');
    }
    return NexusNoiseInitiator._(this, handle);
  }

  NexusNoiseInitiator createResponder(Uint8List privateKey) {
    final handle =
        _withBytes(privateKey, (ptr, len) => _responderNew(ptr, len));
    if (handle == nullptr) {
      throw StateError('failed to create Noise XX responder');
    }
    return NexusNoiseInitiator._(this, handle);
  }

  static String defaultLibraryName() {
    if (Platform.isIOS) return 'nexus_noise.framework/nexus_noise';
    if (Platform.isMacOS) return 'libnexus_noise.dylib';
    if (Platform.isAndroid || Platform.isLinux) return 'libnexus_noise.so';
    if (Platform.isWindows) return 'nexus_noise.dll';
    throw UnsupportedError('unsupported platform for nexus-noise FFI');
  }

  static DynamicLibrary _openDefaultLibrary() {
    if (Platform.isIOS) {
      return DynamicLibrary.open(defaultLibraryName());
    }
    return DynamicLibrary.open(defaultLibraryName());
  }
}

class NexusNoiseInitiator {
  NexusNoiseInitiator._(this._ffi, this._handle);

  final NexusNoiseFfi _ffi;
  Pointer<Void> _handle;

  bool get isDisposed => _handle == nullptr;

  bool get isTransport {
    _checkLive();
    return _ffi._isTransport(_handle);
  }

  Uint8List writeHandshake() {
    _checkLive();
    return _ffi._copyAndFree(_ffi._writeHandshake(_handle));
  }

  void readHandshake(Uint8List message) {
    _checkLive();
    final ok = _withBytes(message, (ptr, len) {
      return _ffi._readHandshake(_handle, ptr, len);
    });
    if (!ok) throw StateError('Noise handshake read failed');
  }

  Uint8List handshakeHash() {
    _checkLive();
    return _ffi._copyAndFree(_ffi._handshakeHash(_handle));
  }

  Uint8List remoteStatic() {
    _checkLive();
    return _ffi._copyAndFree(_ffi._remoteStatic(_handle));
  }

  SecureFrame pairingProofFrame(String pairingCode) {
    final proof = NoiseService.pairingProof(pairingCode, handshakeHash());
    return SecureFrame(secureFrameAuth, proof);
  }

  bool remoteStaticMatchesPin(String? pinnedHostPublicKey) {
    return NoiseService.hostKeyMatchesPinned(
      pinnedHostPublicKey: pinnedHostPublicKey,
      noiseRemoteStatic: remoteStatic(),
    );
  }

  Uint8List encrypt(Uint8List plaintext) {
    _checkLive();
    return _withBytes(plaintext, (ptr, len) {
      return _ffi._copyAndFree(_ffi._encrypt(_handle, ptr, len));
    });
  }

  Uint8List decrypt(Uint8List ciphertext) {
    _checkLive();
    return _withBytes(ciphertext, (ptr, len) {
      return _ffi._copyAndFree(_ffi._decrypt(_handle, ptr, len));
    });
  }

  void dispose() {
    if (_handle == nullptr) return;
    _ffi._free(_handle);
    _handle = nullptr;
  }

  void _checkLive() {
    if (_handle == nullptr) {
      throw StateError('Noise handle disposed');
    }
  }
}

extension on NexusNoiseFfi {
  Uint8List _copyAndFree(NexusNoiseBuffer buffer) {
    if (buffer.ptr == nullptr) {
      throw StateError('nexus-noise operation failed');
    }
    final out = Uint8List.fromList(buffer.ptr.asTypedList(buffer.len));
    _bufferFree(buffer);
    return out;
  }
}

T _withBytes<T>(
  Uint8List bytes,
  T Function(Pointer<Uint8> ptr, int len) callback,
) {
  final ptr = calloc<Uint8>(bytes.length);
  try {
    ptr.asTypedList(bytes.length).setAll(0, bytes);
    return callback(ptr, bytes.length);
  } finally {
    calloc.free(ptr);
  }
}

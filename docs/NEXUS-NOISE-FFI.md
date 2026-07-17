# Nexus Noise FFI

Phase 1 mobile crypto approach: Option A from `prompts/phase1-e2ee-prompts.md`.

`shared/nexus-noise` is the shared Rust `snow` bridge crate for mobile FFI. It
uses the same `Noise_XX_25519_ChaChaPoly_BLAKE2s` pattern as the host daemon so
handshake, remote static keys, handshake hash, and transport encryption stay
byte-compatible with host `security.rs`.

Current scope:

- Rust initiator and responder wrappers.
- Handshake message read/write.
- Handshake hash access before transport split.
- Remote static access before transport split.
- Transport encrypt/decrypt.
- C ABI for initiator/responder creation, handshake read/write, remote static,
  handshake hash, transport encrypt/decrypt, and secure buffer free.
- Dart `ffi` wrapper in `apps/mobile/lib/services/noise_ffi.dart`.
- Mobile build helper: `scripts/build-nexus-noise-mobile.sh`.

Packaging:

```bash
./scripts/build-nexus-noise-mobile.sh android
./scripts/build-nexus-noise-mobile.sh ios-sim
./scripts/build-nexus-noise-mobile.sh ios-device
```

The Android path copies `libnexus_noise.so` into
`apps/mobile/android/app/src/main/jniLibs/arm64-v8a/`. The iOS simulator path
creates `apps/mobile/ios/Frameworks/nexus_noise.framework` for local simulator
interop. The iOS device path creates the framework used by
`flutter build ios --release --no-codesign`.

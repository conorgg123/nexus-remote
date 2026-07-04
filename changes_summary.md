# Changes Summary

## 2026-07-03 19:49 CDT - P1.3 Mobile Noise initiator + encrypted envelope

- Implemented mobile Noise XX initiator with a Rust `nexus_noise` crate using `snow` and `flutter_rust_bridge` native-assets.
- Added Dart `NoiseService` frame codecs, native bridge initialization, SAS derivation access, pairing proof generation, encryption, and decryption wrappers.
- Wired `webrtc_service.dart` to handle host-created `nexus-secure`, pin the host static key against pairing lookup `public_key`, abort on identity mismatch, send encrypted auth proof, gate enforced-mode input until E2EE is active, encrypt outbound input JSON, and decrypt inbound host/video frames.
- Stored pairing code with the saved device record and preserved cached pairing/public-key material across rendezvous refreshes so session auth can compute `HMAC-SHA256(pairing_code, handshake_hash)` and identity pinning survives mixed server responses.
- Declared iOS and Android Rust std targets for the native-assets build; iOS compiles locally, Android is blocked by missing local SDK.
- Surfaced E2EE state, active flag, and SAS through session diagnostics and the session debug summary.
- Added Flutter tests for secure frame/app-data framing and Rust helper proof/SAS behavior; added Rust interop/unit tests for mobile initiator against a `snow` responder.

Verification:

- `cd apps/mobile && flutter pub get`
- `cd apps/mobile && flutter analyze` -> passed, no issues.
- `cd apps/mobile && flutter test` -> passed, 44 tests.
- `cd apps/mobile/rust && cargo test` -> passed, 2 tests.
- `cd apps/mobile && flutter build ios --debug --no-codesign` -> passed, produced `build/ios/iphoneos/Runner.app`.
- `cd apps/mobile && flutter build apk --debug` -> blocked locally: `No Android SDK found. Try setting the ANDROID_HOME environment variable.`
- Manual P1.2 host + P1.3 mobile interop was not run here because this workspace does not have a live paired host/device session attached.

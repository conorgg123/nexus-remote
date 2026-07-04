# Changes Summary

## 2026-07-04 02:55 CDT - P7.4 Mobile Fabric roster mapping

- Added mobile Fabric roster/device models and service.
- Mapped non-revoked named Fabric devices into regular mobile `Device` entries for code-free owned-device lists.
- Added test coverage for signed roster parsing, revocation filtering, platform mapping, and public-key preservation.

Verification:

- `cd apps/mobile && flutter test test/fabric_service_test.dart` -> passed, 1 test.
- `cd apps/mobile && flutter analyze --no-fatal-infos --no-fatal-warnings` -> passed.
- `cd apps/mobile && flutter test` -> passed, 59 tests.

## 2026-07-04 02:25 CDT - Phase 9/10 UX polish and launch readiness

- Added mobile Trust Center route/tab showing E2EE, SAS, transport, host identity, and permissions.
- Added launch checklist.
- Added release smoke script that runs security invariants, docs verifier, connectivity matrix, and packaging/signing script syntax checks.

Verification:

- `cd apps/mobile && flutter analyze --no-fatal-infos --no-fatal-warnings` -> passed.
- `cd apps/mobile && flutter test` -> passed, 58 tests.
- `scripts/release-smoke.sh` -> passed.

## 2026-07-04 02:05 CDT - Phase 8 Copilot foundation

- Added host Copilot action model for focus, click, type, command, and read-screen-region actions.
- Added preview plan structure with confirmation requirement.
- Added read-only policy, command allowlist, destructive action classifier, and audit event authorization.
- Added simple screen summary from visible window titles.

Verification:

- `cd apps/host-daemon && cargo test copilot` -> passed, 4 tests.
- `cd apps/host-daemon && cargo test` -> passed, 86 unit tests + 7 benchmark tests + 14 E2EE integration tests + 7 pairing integration tests.
- `cd apps/host-daemon && cargo clippy -- -D warnings -A dead_code -A clippy::all` -> passed.

## 2026-07-04 01:45 CDT - Phase 7 Fabric mesh foundation

- Added `servers/fabric` self-hostable Go service for device enrollment, signed roster distribution, and revocation.
- Added Fabric Dockerfile, `docker-compose.fabric.yml`, and self-host guide.
- Added host path-selection helper for direct vs relay candidate choice.

Verification:

- `cd servers/fabric && go test ./...` -> passed.
- `cd apps/host-daemon && cargo test path_selection` -> passed, 2 tests.
- `cd apps/host-daemon && cargo test` -> passed, 82 unit tests + 7 benchmark tests + 14 E2EE integration tests + 7 pairing integration tests.
- `cd apps/host-daemon && cargo clippy -- -D warnings -A dead_code -A clippy::all` -> passed.

## 2026-07-04 01:20 CDT - Phase 6 QA, observability, and docs truth

- Added CI security-invariants checker for enforced defaults, mobile enforced default, release downgrade test presence, and integration regression wiring.
- Added simulated connectivity matrix job for P2P/open and relay fallback NAT cases.
- Added opt-in host telemetry module that is off by default and excludes session content.
- Added docs-vs-code verifier for security claims.
- Added external penetration test scope document.

Verification:

- `cd apps/host-daemon && cargo test telemetry` -> passed, 2 tests.
- `cd apps/host-daemon && cargo test` -> passed, 80 unit tests + 7 benchmark tests + 14 E2EE integration tests + 7 pairing integration tests.
- `cd apps/host-daemon && cargo clippy -- -D warnings -A dead_code -A clippy::all` -> passed.
- `scripts/verify-security-invariants.sh` -> passed.
- `scripts/connectivity-matrix.sh` -> passed.
- `scripts/verify-claims.sh` -> passed.
- CI YAML parsed successfully.

## 2026-07-04 00:55 CDT - P5.7 Persistent bi-directional clipboard

- Added host clipboard sync state with monotonic versions, duplicate suppression, and 1 MiB payload guard.
- Changed host clipboard-get replies to structured `clipboard` messages with text and version.
- Persisted remote clipboard-set updates through the same sync state.

Verification:

- `cd apps/host-daemon && cargo test clipboard_sync` -> passed, 2 tests.
- `cd apps/host-daemon && cargo test` -> passed, 78 unit tests + 7 benchmark tests + 14 E2EE integration tests + 7 pairing integration tests.
- `cd apps/host-daemon && cargo clippy -- -D warnings -A dead_code -A clippy::all` -> passed.

## 2026-07-04 00:40 CDT - P5.6 Audio streaming scaffolding

- Added host audio module with platform backend selection for WASAPI/CoreAudio/PipeWire.
- Added Opus-ready stream configuration validation and encoded audio frame packaging.
- Added tests for default audio config, invalid config rejection, and non-empty Opus frame packaging.

Verification:

- `cd apps/host-daemon && cargo test audio` -> passed, 3 tests.
- `cd apps/host-daemon && cargo test` -> passed, 76 unit tests + 7 benchmark tests + 14 E2EE integration tests + 7 pairing integration tests.
- `cd apps/host-daemon && cargo clippy -- -D warnings -A dead_code -A clippy::all` -> passed.

## 2026-07-04 00:25 CDT - P5.5 File transfer channel

- Added host chunked file-transfer manager with safe file names, offset writes, finalization, and progress responses.
- Added `file_chunk` input-channel JSON route so encrypted sessions can carry file chunks over the existing secure app-data path.
- Added tests for successful chunked finalize and overflow rejection.

Verification:

- `cd apps/host-daemon && cargo test file_transfer` -> passed, 2 tests.
- `cd apps/host-daemon && cargo test` -> passed, 73 unit tests + 7 benchmark tests + 14 E2EE integration tests + 7 pairing integration tests.
- `cd apps/host-daemon && cargo clippy -- -D warnings -A dead_code -A clippy::all` -> passed.

## 2026-07-04 00:10 CDT - P5.4 Signed + hashed update verifier

- Added `apps/host-daemon/src/update.rs` with update manifest verification.
- Verifier rejects artifact SHA-256 mismatch and signature mismatch before accepting an update candidate.
- Added tests for valid update, tampered bytes, and bad signature.

Verification:

- `cd apps/host-daemon && cargo test update` -> passed, 3 tests.
- `cd apps/host-daemon && cargo test` -> passed, 71 unit tests + 7 benchmark tests + 14 E2EE integration tests + 7 pairing integration tests.
- `cd apps/host-daemon && cargo clippy -- -D warnings -A dead_code -A clippy::all` -> passed.

## 2026-07-03 23:55 CDT - P5.3 Code signing + notarization hooks

- Added `scripts/sign-host.sh` for optional Windows Authenticode signing and macOS Developer ID signing/notarization/stapling.
- Wired CI to sign the Windows host binary and macOS package artifacts when signing secrets are present.
- Documented required signing/notarization secret names in `docs/SIGNING-NOTARIZATION.md`.

Verification:

- `bash -n scripts/sign-host.sh` -> passed.
- `scripts/sign-host.sh macos /tmp/nexus-host-package-test/NexusHost-macOS.pkg` -> passed unsigned skip path.
- CI YAML parsed successfully.

## 2026-07-03 23:40 CDT - P5.2 Session policy modes

- Added host policy fields for view-only mode, require-control-confirmation, idle timeout, and absolute session timeout.
- Applied host policy to input-channel processing so control input is rejected when the host is view-only, awaiting confirmation, idle-expired, or absolute-timeout expired.
- Added a `confirm_control` system command path for host approval flows.
- Surfaced view-only and require-confirmation toggles in mobile Settings persistence/UI.

Verification:

- `cd apps/host-daemon && cargo test session_policy` -> passed.
- `cd apps/host-daemon && cargo test view_only_policy` -> passed.
- `cd apps/host-daemon && cargo test require_confirmation_blocks` -> passed.
- `cd apps/host-daemon && cargo test` -> passed, 68 unit tests + 7 benchmark tests + 14 E2EE integration tests + 7 pairing integration tests.
- `cd apps/host-daemon && cargo clippy -- -D warnings -A dead_code -A clippy::all` -> passed.
- `cd apps/mobile && flutter analyze --no-fatal-infos --no-fatal-warnings` -> passed.
- `cd apps/mobile && flutter test` -> passed, 58 tests.

## 2026-07-03 23:20 CDT - P5.1 Input rate-limiting + clipboard caps

- Added a per-session token bucket to the host input handler: 240-event burst, 120-event/sec refill.
- Dropped and logged excess input events before OS injection so flood traffic does not pin the host.
- Added a 1 MiB host-side cap for clipboard set payloads.
- Added deterministic tests for burst exhaustion, refill, and clipboard size enforcement.

Verification:

- `cd apps/host-daemon && cargo test input_rate_limiter` -> passed, 2 tests.
- `cd apps/host-daemon && cargo test clipboard_payloads` -> passed, 1 test.
- `cd apps/host-daemon && cargo test` -> passed, 63 unit tests + 7 benchmark tests + 13 E2EE integration tests + 7 pairing integration tests.
- `cd apps/host-daemon && cargo clippy -- -D warnings -A dead_code -A clippy::all` -> passed.

## 2026-07-03 23:05 CDT - P4 platform host + CI/package matrix

- Added plan-named macOS capture/input modules with ScreenCaptureKit target validation, Screen Recording/Accessibility permission diagnostics, and CGEvent key-code mapping/posting.
- Added Linux capture/input modules that select PipeWire portal vs X11 and uinput vs XTest paths, parse XRandR monitor geometry, and select wl-clipboard/xclip clipboard commands.
- Wired Linux capture initialization to select the Linux backend instead of returning fake black frames.
- Expanded CI host Rust checks/builds to Windows, macOS, and Ubuntu.
- Added `scripts/package-host.sh` for macOS `.pkg`/`.dmg` and Linux `.deb`/AppDir/Flatpak-manifest packaging artifacts.

Verification:

- `cd apps/host-daemon && cargo test linux` -> passed, 7 filtered platform tests.
- `cd apps/host-daemon && cargo test macos` -> passed, 7 filtered platform tests.
- `cd apps/host-daemon && cargo test` -> passed, 60 unit tests + 7 benchmark tests + 13 E2EE integration tests + 7 pairing integration tests.
- `cd apps/host-daemon && cargo clippy -- -D warnings -A dead_code -A clippy::all` -> passed.
- `bash -n scripts/package-host.sh` -> passed.
- CI YAML parsed successfully.
- `scripts/package-host.sh macos /tmp/nexus-host-package-test` -> passed, produced `NexusHost-macOS.pkg` and `NexusHost-macOS.dmg`.

## 2026-07-03 22:35 CDT - P4.5 Tray / auto-start abstraction

- Added an `AutoStartBackend` trait so the public auto-start API is platform-neutral.
- Preserved Windows registry Run-key behavior behind a Windows backend.
- Added macOS launchd LaunchAgent generation for `~/Library/LaunchAgents/com.nexus.remote.plist`.
- Added Linux systemd user service generation for `XDG_CONFIG_HOME/systemd/user/nexus-remote.service` or `~/.config/systemd/user/nexus-remote.service`.

Verification:

- `cd apps/host-daemon && cargo test tray` -> passed, 4 tray/auto-start tests.
- `cd apps/host-daemon && cargo test` -> passed, 48 unit tests + 7 benchmark tests + 13 E2EE integration tests + 7 pairing integration tests.

## 2026-07-03 22:20 CDT - P3 media hardening: static frames + ICE restart

- Changed mobile reconnect behavior to attempt `restartIce()` and send an `ice-restart-offer` before falling back to a full reconnect.
- Added host handling for `ice-restart-offer` that answers on the existing peer connection instead of closing/replacing the session.
- Suppressed repeated host video encoder submissions for unchanged capture generations, with a periodic static refresh, to reduce static-desktop bandwidth.
- Updated `docs/WINDOWS-COMPAT.md` with automated performance benchmark guards and explicit pending live Windows measurements.

Verification:

- `cd apps/host-daemon && cargo test` -> passed, 46 unit tests + 7 benchmark tests + 13 E2EE integration tests + 7 pairing integration tests.
- `cd apps/mobile && flutter analyze --no-fatal-infos --no-fatal-warnings` -> passed, no issues.
- `cd apps/mobile && flutter test` -> passed, 58 tests.

## 2026-07-03 21:50 CDT - P2.8 Signaling authorization

- Added HMAC-SHA256 signaling tokens to rendezvous registration and pairing lookup responses; tokens bind `device_id` + expiry to `NEXUS_SIGNALING_SECRET`.
- Changed rendezvous signaling WebSocket to reject bare/invalid `device_id` connections with 401 before upgrade.
- Plumbed host registration `signaling_token` into the host signaling WebSocket URL.
- Plumbed mobile pairing lookup `client_id`, persisted `signaling_token` in saved devices, and appended it to mobile signaling WebSocket URLs.

Verification:

- `cd servers/rendezvous && go test ./...` -> passed.
- `cd apps/host-daemon && cargo test` -> passed, 44 unit tests + 7 benchmark tests + 13 E2EE integration tests + 7 pairing integration tests.
- `cd apps/mobile && flutter analyze --no-fatal-infos --no-fatal-warnings` -> passed, no issues.
- `cd apps/mobile && flutter test` -> passed, 57 tests.

## 2026-07-03 21:25 CDT - P2.3 Client relay ICE / force-relay QA

- Added mobile relay ICE parser coverage for standard `urls` TURN responses and `turn_*` token fields (`turn_udp_url`, `turn_tcp_url`, `turns_url`, `turn_username`, `turn_credential`).
- Filtered relay token data to `turn:` / `turns:` URLs only and require non-empty username + credential before adding relay ICE.
- Added peer connection config helper that sets `iceTransportPolicy: relay` when the session is in relay-only / forced-relay QA mode.

Verification:

- `cd apps/mobile && flutter test test/relay_ice_config_test.dart` -> passed, 4 tests.
- `cd apps/mobile && flutter analyze --no-fatal-infos --no-fatal-warnings` -> passed, no issues.
- `cd apps/mobile && flutter test` -> passed, 55 tests.
- Live forced-relay connectivity proof was not run locally; it requires host/phone network conditions or QA relay blocking.

## 2026-07-03 21:05 CDT - P1.9 Security regression suite / Phase 1 exit gate

- Added host E2EE integration tests for encrypted input/video app-data frames, wrong and expired pairing-code rejection, swapped static-key detection, deterministic SAS vectors, and release-mode downgrade blocking.
- Added mobile integration regression tests for enforced defaults, ciphertext app-data framing, host static-key mismatch handling, persisted-trust changed-key decisions, and shared SAS/proof vectors through the Rust FFI helpers.
- Updated mobile native-library test lookup to work with macOS `.dylib`, Linux `.so`, and Windows `.dll` outputs.
- Wired CI to run `cargo test --test e2ee_session --verbose` and `flutter test integration_test -d flutter-tester` so security downgrades break the build.
- Phase 1 exit gate now holds in automated checks: fresh install defaults to encrypted + pairing-authenticated + SAS-verified + key-pinned behavior, with downgrade paths covered by CI.

Verification:

- `cd apps/host-daemon && cargo test --test e2ee_session` -> passed, 13 tests.
- `cd apps/host-daemon && cargo fmt --check && cargo test` -> passed, 43 unit tests + 7 benchmark tests + 13 E2EE integration tests + 7 pairing integration tests.
- `cd apps/mobile && flutter analyze --no-fatal-infos --no-fatal-warnings` -> passed, no issues.
- `cd apps/mobile && flutter test` -> passed, 51 tests.
- `cd apps/mobile && flutter test integration_test -d flutter-tester` -> passed, 4 tests.
- `cd apps/mobile && flutter test integration_test` -> blocked locally by no supported device target; `flutter-tester` headless target above runs the same integration file.

## 2026-07-03 20:30 CDT - P1.8 Enforced default / release plaintext hard-disable

- Flipped host `SecurityMode` default to `Enforced`; plaintext `Demo` is now local-debug only and coerced to `Enforced` in release builds.
- Flipped mobile security default to `Enforced`; demo mode is accepted only for local debug builds and is hard-disabled in release.
- Updated dashboard security UI from demo-mode wording to `E2EE pending` / `E2EE active`, current SAS, and transport (`P2P` / `Relay`).
- Mobile continues refusing outbound input until secure transport is active in Enforced mode.
- Added tests for Enforced defaults, release demo hard-disable, and dashboard E2EE/transport status.

Verification:

- `cd apps/host-daemon && cargo test config::tests` -> passed, 3 tests.
- `cd apps/host-daemon && cargo test dashboard::tests::dashboard_security_status_tracks_e2ee_session_state` -> passed, 1 test.
- `cd apps/mobile && flutter test test/noise_service_test.dart --plain-name "mobile security mode"` -> passed, 1 test.
- `cd apps/mobile && flutter test test/noise_service_test.dart --plain-name "mobile demo mode"` -> passed, 1 test.
- `cd apps/host-daemon && cargo build --release` -> passed.
- `cd apps/host-daemon && cargo test` -> passed, 43 unit tests + 7 benchmark tests + 7 pairing integration tests.
- `cd apps/mobile && flutter test` -> passed, 51 tests.
- `cd apps/mobile && flutter build ios --debug --no-codesign` -> passed, produced `build/ios/iphoneos/Runner.app`.
- Fresh-install live encrypted session was not run locally because no live paired device session is attached; user said to disregard human checks for now.

## 2026-07-03 20:20 CDT - P1.7 Persistent trust store (TOFU / known devices)

- Added a mobile `HostTrustStore` backed by `SharedPreferences`, storing `{hostDeviceId -> hostStaticPublicKey, trustedAt}` after SAS confirmation.
- Changed mobile E2EE setup to fetch the freshest host public key when available, compare it against the stored TOFU key, and skip SAS confirmation only when the stored key matches the current pinned key.
- Added changed-key handling: if a previously trusted host key differs, mobile blocks input, marks diagnostics as `identity_changed`, and shows a prominent "Host identity changed" SAS re-confirm prompt before trusting the new key.
- Persisted trust back into recent-device metadata and stopped marking every connection as trusted before SAS confirmation.
- Added tests for trust persistence, known-key skip, changed-key re-prompt, and diagnostics propagation.
- Host-side known-client reconnect remains deferred because the prompt marks it optional and the current product has no "remember this device" control yet.

Verification:

- `cd apps/mobile && flutter test test/host_trust_store_test.dart` -> passed, 2 tests.
- `cd apps/mobile && flutter test test/noise_service_test.dart --plain-name "SAS UX diagnostics carries SAS confirmation gate"` -> passed, 1 test.
- `cd apps/mobile && flutter analyze` -> passed, no issues.
- `cd apps/mobile && flutter test` -> passed, 49 tests.
- `cd apps/host-daemon && cargo build` -> passed.
- `cd apps/host-daemon && cargo test` -> passed, 41 unit tests + 7 benchmark tests + 7 pairing integration tests.

## 2026-07-03 20:12 CDT - P1.6 SAS UX on host dashboard + mobile session

- Added host dashboard session SAS state, API snapshot field, security-page/dashboard rendering, and deduped activity-log entry `E2EE SAS ### ###`.
- Logged the same formatted SAS from the host daemon after E2EE auth succeeds.
- Added mobile SAS formatting, diagnostics flag for required user confirmation, and an in-session trust gate that keeps input disabled until `These match` is tapped on first connection to the pinned host key.
- Allowed encrypted host app-data to decrypt while SAS confirmation is pending, while outbound input stays queued until confirmation.
- Added visible mobile SAS chip and confirmation overlay on the session screen.
- Added host/mobile tests for six-digit SAS rendering and dashboard/session diagnostics behavior.

Verification:

- `cd apps/host-daemon && cargo test dashboard::tests` -> passed, 2 tests.
- `cd apps/mobile && flutter test test/noise_service_test.dart --plain-name "SAS UX"` -> passed, 2 tests.
- `cd apps/host-daemon && cargo build` -> passed.
- `cd apps/host-daemon && cargo test` -> passed, 41 unit tests + 7 benchmark tests + 7 pairing integration tests.
- `cd apps/mobile && flutter analyze` -> passed, no issues.
- `cd apps/mobile && flutter test` -> passed, 47 tests.
- Live phone/dashboard SAS visual match was not run locally because no live paired device session is attached; user explicitly said to disregard the human check for now.

## 2026-07-03 20:04 CDT - P1.5 Pairing proof data-path gate

- Added Enforced-mode `nexus-secure` auth timeout: sessions that do not present a valid proof before `SECURE_AUTH_TIMEOUT` receive an error frame and the peer connection closes before capture/input readiness.
- Changed secure-channel auth errors to close the peer in Enforced mode after sending a structured error frame, preventing capture/input from starting on invalid proof.
- Added tests for valid proof readiness, wrong proof rejection, expired pairing-code proof rejection, and missing-proof timeout gating.
- Cleaned existing pairing integration warnings so `cargo clippy -- -D warnings` passes.

Verification:

- `cd apps/host-daemon && cargo build && cargo test && cargo clippy -- -D warnings` -> passed. Host tests: 39 unit, 7 benchmark, 7 pairing integration.

## 2026-07-03 20:00 CDT - P1.4 Static key binding / anti-MITM

- Added rendezvous regression coverage proving pairing-code lookup returns the host `public_key` and does not leak `pairing_code`.
- Added host-side `require_noise_remote_static` guard so Enforced-mode Noise auth rejects missing or empty remote static keys before transport readiness.
- Added host negative test for swapped mobile static key: valid pairing proof plus attacker static claim is rejected and the secure state stays unauthenticated.
- Added mobile `HostIdentityMismatchException` and `NoiseService.requireMatchingHostStatic`; `webrtc_service.dart` now uses it to abort with exact user-visible `Host identity mismatch`.
- Added mobile negative test for swapped host static key pinning.

Verification:

- `cd apps/host-daemon && cargo build && cargo test` -> passed. Existing warnings remain in `tests/pairing_integration.rs` (`unused variable: code`, unused `name` field) plus upstream `block v0.1.6` future-incompat warning.
- `cd apps/mobile && flutter analyze && flutter test` -> passed, no analyzer issues, 45 tests.
- `cd servers/rendezvous && go test ./...` -> passed.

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

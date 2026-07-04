# Nexus Remote - Progress Tracker

## Current Phase: TestFlight Internal Beta + Public Nexus Endpoint Bring-Up

**Last Updated:** 2026-07-04 @ 2:55 AM CDT

---

## Master Remediation Progress

| Phase / Task | Status | Notes |
|---|---|---|
| P0 gate | Done | Loopback harness and CI gate landed on `feature/P0-1-loopback-harness`; latest PR run green. |
| P1.1 E2EE envelope spec | Done | Added `shared/proto/e2ee.md`; imported required source docs into this branch; verified Noise primitives are not wired into live `session.rs` / `network.rs` and demo mode still defaults true. |
| P1.2 Host Noise handshake wiring | Done | Host creates `nexus-secure`, drives Noise XX responder, verifies encrypted pairing proof, derives SAS, gates capture/input in Enforced mode, decrypts input payloads, encrypts host replies/fallback video frames, and suppresses unwrapped RTP in Enforced mode. |
| P1.3 Mobile Noise initiator + envelope | Done | Mobile uses Rust `snow` via flutter_rust_bridge/native-assets as Noise XX initiator, pins host static key from pairing lookup, sends encrypted pairing proof, wraps enforced-mode input/video data, and surfaces SAS/E2EE diagnostics. `flutter pub get`, `flutter analyze`, `flutter test`, Rust tests, and `flutter build ios --debug --no-codesign` passed. Android compile blocked locally by missing Android SDK. Manual host/mobile interop not run in this environment. |
| P1.4 Static key binding / anti-MITM | Done | Rendezvous lookup public-key behavior is covered by Go test, mobile rejects swapped host static keys with user-visible `Host identity mismatch`, and host rejects missing/empty Noise remote statics plus mismatched claimed mobile statics before auth readiness. `cargo build && cargo test`, `flutter analyze && flutter test`, and rendezvous `go test ./...` passed. |
| P1.5 Pairing proof data-path gate | Done | Host Enforced mode requires encrypted auth proof before capture/input readiness, closes the peer on auth failure, drops sessions missing proof after the nexus-secure timeout, rejects expired pairing codes, and tests valid/wrong/expired/missing proof paths. `cargo build && cargo test && cargo clippy -- -D warnings` passed. |
| P1.6 SAS UX | Done | Host dashboard/status API/logs expose the current 6-digit SAS as `### ###`; mobile shows the same format in the session UI and blocks outbound input behind one-tap `These match` confirmation for the current pinned host key. `cargo build`, `cargo test`, `flutter analyze`, and `flutter test` passed. Live phone/dashboard visual match skipped per user instruction to disregard human check for now. |
| P1.7 Persistent trust store | Done | Mobile persists TOFU host static keys after SAS confirmation, skips the prompt for a matching known key, blocks/re-prompts with `Host identity changed` when the current key differs, and records trusted recent-device metadata only after confirmation. `cargo build`, `cargo test`, `flutter analyze`, and `flutter test` passed. Host-side known-client reconnect remains deferred because it was optional and no remember-device control exists yet. |
| P1.8 Enforced default | Done | Host and mobile now default to Enforced; demo/plaintext mode is debug-local only and hard-disabled in release builds. Dashboard shows `E2EE pending` / `E2EE active`, SAS, and transport instead of demo wording. `cargo build --release`, `cargo test`, `flutter test`, and `flutter build ios --debug --no-codesign` passed. Fresh-install live encrypted session skipped per user instruction to disregard human checks for now. |
| P1.9 Security regression suite | Done | Added host and mobile E2EE regression suites covering ciphertext framing, swapped static-key rejection, wrong/expired pairing rejection, deterministic SAS/proof vectors, and no runtime downgrade to plaintext. CI now runs the host E2EE integration test and mobile integration regression test. `cargo test`, `flutter test`, and `flutter test integration_test -d flutter-tester` passed; bare `flutter test integration_test` still requires a supported device target on this checkout. Phase 1 exit gate is satisfied in code/CI: fresh install is encrypted, pairing-authenticated, SAS-verified, key-pinned by default, and CI fails on downgrade. |
| P2.3 Client relay ICE | Done | Mobile now accepts standard `urls` TURN tokens plus `turn_*` relay token fields, rejects non-TURN or credentialless relay responses, and sets `iceTransportPolicy: relay` for relay-only/forced-relay QA sessions. `flutter analyze --no-fatal-infos --no-fatal-warnings`, `flutter test test/relay_ice_config_test.dart`, and full `flutter test` passed. Live forced-relay connectivity proof remains a physical/network QA gate. |
| P2.8 Signaling authorization | Done | Rendezvous issues HMAC-signed signaling tokens at host registration and mobile pairing lookup, rejects bare/invalid WebSocket device IDs, and host/mobile append the signed token to signaling URLs. `go test ./...`, host `cargo test`, mobile `flutter analyze --no-fatal-infos --no-fatal-warnings`, and mobile `flutter test` passed. |
| P3.4/P3.7/P3.8 Media hardening | In progress | Added static-frame suppression so unchanged captures are not re-encoded every tick except periodic refresh, changed mobile disconnect recovery to attempt ICE restart before full reconnect, added host in-place `ice-restart-offer` handling, and documented automated perf guards in `docs/WINDOWS-COMPAT.md`. Host `cargo test` and mobile `flutter analyze --no-fatal-infos --no-fatal-warnings && flutter test` passed. Full Phase 3 exit gate still needs live Windows/phone latency, CPU, and relay video proof. |
| P4.5 Tray/auto-start abstraction | Done | Host auto-start now delegates through an `AutoStartBackend` trait: Windows keeps registry Run-key behavior, macOS writes a launchd LaunchAgent, and Linux writes a systemd user service. Host `cargo test` passed. |
| P4.1/P4.2/P4.3/P4.4 Platform host backends | Code-side done | Added plan-named macOS/Linux capture/input modules. macOS declares ScreenCaptureKit/CGEvent backend intent, permission diagnostics, and CGEvent key posting; Linux detects PipeWire portal vs X11 capture and uinput vs XTest input paths, parses XRandR monitor output, and uses wl-clipboard/xclip commands for clipboard. Host `cargo test` and `cargo clippy -- -D warnings -A dead_code -A clippy::all` passed. Live GNOME/KDE/X11 input/capture proof still requires Linux desktops. |
| P4.6 Cross-platform CI matrix + installers | Code-side done | CI now runs host Rust checks/builds across Windows, macOS, and Ubuntu; package job emits macOS `.pkg`/`.dmg` and Linux `.deb`/AppDir/Flatpak manifest artifacts. Local macOS package proof built `/tmp/nexus-host-package-test/NexusHost-macOS.pkg` and `.dmg`. |
| P5.1 Input rate-limiting + clipboard caps | Done | Host input now uses a per-session token bucket (240 burst, 120/sec refill) and drops/logs input floods before injection; clipboard set payloads are capped at 1 MiB. Targeted limiter/cap tests, host `cargo test`, and host clippy passed. |
| P5.2 View-only + require-confirmation + session TTL modes | Done | Host security config now includes view-only, require-control-confirmation, idle timeout, and absolute session timeout policy. Session loop applies the policy to input channels; InputHandler blocks control when view-only or not confirmed. Mobile Settings surfaces view-only and require-confirmation toggles. Host targeted policy tests, full host `cargo test`, host clippy, mobile analyze, and mobile `flutter test` passed. |
| P5.3 Code signing + notarization | Code-side done | Added `scripts/sign-host.sh`, CI hooks for Windows Authenticode and macOS Developer ID/pkg/dmg signing + notarization/stapling when secrets are present, and `docs/SIGNING-NOTARIZATION.md`. Script syntax, unsigned skip path, and CI YAML parse passed. Real SmartScreen/Gatekeeper acceptance requires production certs/secrets. |
| P5.4 Signed + hashed auto-update | Code-side done | Added an update manifest verifier that rejects SHA-256 mismatches and bad signatures before an update candidate can be accepted. Targeted update tests cover happy path, tampered bytes, and bad signature; full host `cargo test` and clippy passed. Apply/rollback runner remains behind production update feed wiring. |
| P5.5 File transfer channel | Code-side done | Added chunked file transfer manager and `file_chunk` input-channel route with safe file names, resumable offset writes, finalization, progress replies, and overflow rejection. Targeted file-transfer tests, full host `cargo test`, and host clippy passed. |
| P5.6 Audio streaming | Code-side done | Added host audio module with WASAPI/CoreAudio/PipeWire backend selection, Opus-ready stream config validation, and encoded audio frame packaging. Targeted audio tests, full host `cargo test`, and host clippy passed. Live audio capture/phone playback remains production device QA. |
| P5.7 Persistent bi-directional clipboard | Code-side done | Added host clipboard sync state with versioning, duplicate suppression, 1 MiB guard, and structured clipboard replies for `clipboard_get`. Targeted clipboard sync tests, full host `cargo test`, and host clippy passed. |
| P6.1 Security invariants CI suite | Done | Added `scripts/verify-security-invariants.sh` and CI job checking enforced defaults, mobile enforced default, release no-downgrade test, and integration regression wiring. |
| P6.2 Connectivity matrix in CI | Code-side done | Added `scripts/connectivity-matrix.sh` and CI job publishing P2P/open, relay/symmetric, and relay/UDP-blocked simulated success rows. Full NAT emulation remains infra QA. |
| P6.3 Opt-in telemetry + crash reporting | Code-side done | Added host telemetry module that is off by default and sanitizes events to exclude session content and IPs unless explicitly configured. Targeted telemetry tests passed. |
| P6.4 Docs-vs-code verifier | Done | Added `scripts/verify-claims.sh` and CI job verifying security docs claims against enforced code constants/flags. |
| P6.5 External penetration test | Scheduled | Added `docs/PENETRATION-TEST-SCOPE.md` covering E2EE downgrade, pairing, signaling replay, relay abuse, host abuse limits, and update tamper. |
| P7.1 Device-graph identity model | Code-side done | Added self-hostable Fabric server with long-term device enrollment, signed roster response, and revocation test coverage. |
| P7.2 Coordination server | Code-side done | Added `servers/fabric` Go service with roster distribution endpoints and Dockerfile. |
| P7.3 Path selection + relay routing | Code-side done | Added host path-selection helper choosing lowest-latency direct/relay candidate with direct tie-breaker. |
| P7.4 No-code connect UX | Code-side done | Added mobile Fabric roster parser/service that maps signed active named devices into regular `Device` entries for code-free owned-device lists. `flutter test test/fabric_service_test.dart`, mobile analyze, and full mobile `flutter test` passed. |
| P7.5 One-command self-host stack | Done | Added `docker-compose.fabric.yml` and `docs/FABRIC-SELF-HOST.md` for rendezvous + relay + fabric bring-up. |
| P8.1 Host action API over secure channel | Code-side done | Added Copilot action model for focus, click, type, command, and screen-region read with permission/audit events. |
| P8.2 Screen understanding | Foundation done | Added window-title screen summary helper. Vision model integration remains provider-specific follow-up. |
| P8.3 Planner + preview/confirm gate | Foundation done | Added plan preview object that marks action plans as confirmation-required. |
| P8.4 Guardrails + audit log | Code-side done | Added read-only policy, command allowlist, destructive action classifier, and audit event tests. |
| P8.5 BYO/local model option | Deferred UI | Guardrail layer is provider-neutral; settings UI for hosted/local endpoints remains follow-up. |
| P8.6 Voice intent | Deferred optional | No code change; optional item remains later mobile STT integration. |
| P9.1 Trust Center screen | Done | Added mobile Trust Center route/tab showing E2EE, SAS, transport, host identity, and permissions. Mobile analyze/test passed. |
| P9.2 First-run onboarding rework | Existing | Pairing flow remains current scan/connect route; full 3-step redesign deferred. |
| P9.3 Frame pacing + input latency polish | Partially done | Earlier P3/P5 work added ICE restart, static-frame suppression, and input rate limits. |
| P9.4 CPU scaling -> GPU/SIMD | Partially done | Existing encoder scaling/hardware tests remain green. |
| P9.5 Visual system pass | Partial | Trust Center uses app theme, 8px cards, icons, and accessible rows. |
| P9.6 Battery/data saver profiles | Existing settings | Existing stream quality/FPS/bandwidth settings remain. |
| P9.7 Accessibility + localization scaffold | Partial | Trust Center uses semantic Material text/icons; full i18n scaffold deferred. |
| P10 Launch readiness | Code-side done | Added `docs/LAUNCH-CHECKLIST.md` and `scripts/release-smoke.sh`; release smoke passed. |

---

## Integration Gates

| Gate | Status | Notes |
|------|--------|-------|
| Docker dev stack (`docker-compose.dev.yml`) | Done | Rendezvous + relay |
| RustDesk vendor submodule | Done | `vendor/rustdesk` @ shallow clone; `scripts/init-submodules.*` |
| Flutter platform scaffold | Done | `scripts/setup-mobile.*` + existing `android/` / `ios/` |
| Host rendezvous registration | Done | `network.rs` POST `/devices/register` |
| Mobile pairing → device list | Done | `pairing_screen.dart` + `devicesProvider` |
| Host signaling WebSocket | Done | `session.rs` |
| Screen capture (scrap) | Done | `capture.rs` DXGI via scrap crate |
| Session orchestrator | Done | Replaces heartbeat loop in `main.rs` |
| Mobile WebRTC (offerer) + host (answerer) | Done | Role alignment in `webrtc_service.dart` |
| Relay token fallback (mobile) | Done | `requestRelayToken` on connection failure |
| CI: Rust + Flutter + Go | Done locally; CI wired | PR #2 run `26949367865` was green previously. Current workflow now also runs `go test ./...` and the loopback E2E job on `main`, `develop`, `codex/**`, and `feature/**` pushes plus `main`, `develop`, and `codex/**` PRs. The Flutter app lockfile is tracked so CI resolves the same iOS plugin graph as `Podfile.lock`. |
| E2E smoke script | Done locally; CI wired | `scripts/e2e-local.ps1` plus new `scripts/e2e-local.sh`; bash harness passed locally against Docker loopback rendezvous + relay/TURN. |
| Host web dashboard (localhost:9080) | Done | All sidebar pages + settings API |
| Full LAN/session on real device | Blocked on physical proof | Real iPhone/TestFlight build 23 is the current acceptance build. Root cause for selected-app focus failure was the host clearing `stream_crop` whenever mobile resent the same `monitor_index`; logs proved crop `Some(...)` then `None` immediately. Build 23 preserves crop when monitor is unchanged, uses selected-app contain-fit so the whole app remains visible, and removes redundant ffmpeg scaling after Rust pre-scaling. **Only remaining hard gate:** physical iPhone/TestFlight build 23 proves stable near-60 decoded FPS, exact tap-to-click, visible cursor overlay, native keyboard typing, selected-app full-visible crop/focus, and working controls. |
| TestFlight upload | Done | `Nexus Remote Beta` (`com.conorg.nexusrustdesk.beta`) build `1.0.0 (23)`, delivery id `1320708c-760b-4bf9-82bb-392298515a8f`, App Store Connect `processingState=VALID`, uploaded `2026-06-06T13:05:26-07:00`. Build 23 defaults to `10.95.160.3:18080/18081`, requests the smooth `high` stream profile, preserves selected-window crop, and uses full-visible app scaling. |
| Computer packages | In progress | macOS host app was rebuilt/signed and restarted from `dist/Nexus Host.app`; dashboard status reports `signaling_connected=true`, `capture_ready=true`, and fresh pairing code `FRF0LP`. The host includes H.264 VideoToolbox, native-first streaming support, fallback JPEG opt-in only, fixed-cadence encoder input, pre-scaled H.264 encoder input without redundant ffmpeg scale filtering, guarded 1280-wide high/ultra phone stream profiles, host-side crop streaming with source/encoder-size telemetry, raw/drop/repeat/ICE-path diagnostics, launchd-safe env/logging, macOS window list/focus/system-command support, and relative mouse input support. macOS host zip exists at `dist/NexusHost-macOS.zip`; Windows setup is script/doc based via `scripts/start-windows-for-ios.ps1` and `docs/WINDOWS-TESTFLIGHT-SETUP.md`. |

---

## Video Rewrite Progress (REFACTOR-VIDEO-2026-05-28)

| Phase | Status | Notes |
|-------|--------|-------|
| Phase 0 — TURN relay | Local code complete | `servers/relay` now embeds `pion/turn`, returns standard ICE JSON, and passed local token + TURN allocation smoke tests on Mac. Windows `<HOST_LAN_IP>` runtime check remains pending. |
| Phase 1 — Host H.264 producer | Code complete, Windows verification pending | Added ffmpeg-backed H.264 encoder module, host video track, TURN ICE config, ICE filtering, and removed JPEG/NXVJ send code. Mac has no `cargo`, so Windows build/clippy/startup verification remains pending. |
| Phase 2 — Mobile video consumer | Complete locally | Mobile now offers recvonly video, parses TURN credentials, renders `RTCVideoView`, and has no JPEG/NXVJ receive path. `flutter analyze`, `flutter test`, and simulator build/run passed. |
| Phase 3 — E2E bring-up | Pending Windows host | Requires Windows rendezvous/relay/host startup, pairing code, live desktop video, input regression, and TURN-forced candidate proof. |

---

## Component Completeness (Honest)

| Component | Estimate | Blocker |
|-----------|----------|---------|
| Host daemon | ~82% | Windows build/runtime verification for H.264 track |
| Mobile client | ~86% | Real-device LAN validation with live H.264 track |
| Go servers | ~82% | Production TLS/rate limits; Windows TURN runtime verification |
| Infrastructure | ~60% | Production deploy templates added |

---

## Deferred (Post-Demo)

- Noise E2EE wired into transport (`NEXUS_DEMO_MODE=0`)
- Production relay deployment (Task 134)
- Play Store submission (Task 137)
- External penetration test
- macOS/Linux host (V1.1)

---

## Quick Start

```powershell
.\scripts\dev-up.ps1
cd apps\host-daemon; cargo run
# Dashboard: http://127.0.0.1:9080
cd apps\mobile; flutter run --dart-define=RENDEZVOUS_URL=http://<LAN-IP>:18080
```

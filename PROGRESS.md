# Nexus Remote - Progress Tracker

## Current Phase: Design Engineering PRD complete; TestFlight build 29 valid

**Last Updated:** 2026-07-12 @ 6:49 PM CDT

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
| CI: Rust + Flutter + Go | Done locally; CI wired | PR #2 run `26949367865` was green previously. Current workflow now also runs Go test/vet, Docker loopback smoke, Rust loopback + E2EE harnesses, Nexus Noise FFI tests, Flutter FFI tests, iOS-simulator E2EE integration, and Android/iOS native bridge builds. |
| E2E smoke script | Done locally; CI wired | `scripts/e2e-local.ps1` plus new `scripts/e2e-local.sh`; bash harness passed locally against Docker loopback rendezvous + relay/TURN. |
| Host web dashboard (localhost:9080) | Done | All sidebar pages + settings API |
| Full LAN/session on real device | Human proof waived for this pass | TestFlight build 29 is current. Physical iPhone latency/input proof remains a separate human acceptance activity, explicitly excluded from this execution pass. |
| TestFlight upload | Done | `Nexus Remote Beta` (`com.conorg.nexusrustdesk.beta`) build `1.0.0 (29)`, delivery/build id `b7f752a2-c700-4aa9-be2d-1adca8fec1fb`, App Store Connect `processingState=VALID`. Build 29 defaults to `10.95.160.3:18080/18081`, belongs to internal group `First Test Group`, and that group has 1 tester. |
| Computer packages | In progress | macOS host app was rebuilt/signed and restarted from `dist/Nexus Host.app`; dashboard status reports `signaling_connected=true`, `capture_ready=true`, and fresh pairing code `FRF0LP`. The host includes H.264 VideoToolbox, native-first streaming support, fallback JPEG opt-in only, fixed-cadence encoder input, pre-scaled H.264 encoder input without redundant ffmpeg scale filtering, guarded 1280-wide high/ultra phone stream profiles, host-side crop streaming with source/encoder-size telemetry, raw/drop/repeat/ICE-path diagnostics, launchd-safe env/logging, macOS window list/focus/system-command support, and relative mouse input support. macOS host zip exists at `dist/NexusHost-macOS.zip`; Windows setup is script/doc based via `scripts/start-windows-for-ios.ps1` and `docs/WINDOWS-TESTFLIGHT-SETUP.md`. |

---

## Remediation Plan Progress

### Design Engineering PRD (2026-07-12)

Phases 1-9 complete: shared motion primitives/tokens, press feedback, session
chrome and connection-state motion, unified sheets, device-list perceived
performance, pairing moments, dashboard CSS motion, repository motion skill,
and verification. Baseline/final `flutter analyze`: 0 issues. Baseline/final
`flutter test`: 49 passed, 1 environment-skipped native FFI test. Signed iOS
build `1.0.0 (29)` is valid in TestFlight and installed in internal group
`First Test Group`.

| Phase | Status | Evidence |
|-------|--------|----------|
| Phase 0 — Guardrails + harness | Done | Source docs restored in repo (`ObjectiveAnalysis.md`, `NEXUS-REMEDIATION-PLAN.md`, `prompts/phase1-e2ee-prompts.md`); CI has Docker loopback smoke, Rust loopback harness, Go/Rust/Flutter gates, and Flutter integration scaffold; typed `SecurityMode { Demo, Enforced }` exists with dashboard readout; `docs/THREAT-MODEL.md` linked from README. |
| Phase 1 — Trust | Done | Host/mobile Noise handshake, pairing proof, SAS display, key pinning, trust persistence, enforced default, encrypted input/fallback-video path, native FFI packaging, Android/iOS builds, simulator E2EE integration, and CI downgrade/tamper gates are implemented. |
| Phase 2 — Connectivity | Done | Embedded Pion TURN relay, HMAC TURN REST credentials, mobile relay ICE consumption + relay-only policy, multi-probe NAT classification, rendezvous signaling tokens, origin allowlist, lookup lockout, request caps, production secret requirements, JSON persistence, Docker/prod port wiring, docs, and CI connectivity checks are implemented. |
| Phase 3 — Media | Done | Real WebRTC RTP video track is default, H.264/VP8 ffmpeg encoder runtime selection covers VideoToolbox/NVENC/QSV/AMF/libx264/libvpx, dashboard/mobile bitrate/FPS settings feed encoder target bitrate, RegionDiffer static-frame skip throttles idle desktops, JPEG fallback is LowCompat-only, mobile stats show RTP jitter/loss/decode/FPS/bitrate and P2P/relay transport without fake 0ms idle, disconnected recovery sends ICE-restart offers before full reconnect, and media baselines are covered in benchmarks/docs. |
| Phase 4 — Cross-platform host | Done | macOS capture/input permission modules, ScreenCaptureKit-preferred backend selection, CoreGraphics multi-display mapping, CGEvent/NSPasteboard input docs, Linux PipeWire portal/X11 backend selection, Linux uinput/XTest/clipboard helpers, tray + auto-start trait abstraction with launchd/systemd/registry backends, host cross-platform CI matrix, and packaging script for `.pkg`/`.dmg`/`.deb`/AppImage/Flatpak manifest are implemented. |
| Phase 5 — Host hardening, packaging integrity, and parity features | Done | Host enforces per-session input token buckets, clipboard caps, view-only/confirm modes, absolute/idle timeouts; CI/package script supports Windows Authenticode plus macOS Developer ID/notarization; update manifests verify SHA-256 + Ed25519 signatures; E2EE file-transfer frames/chunk manager, audio-streaming toggles/backend mapping, and persistent bi-directional clipboard sync are wired. |
| Phase 6 — QA depth, observability, and doc truth | Done | Security-invariant CI, docs-vs-code claim verifier, nightly connectivity matrix hook, opt-in privacy-safe telemetry schema, and telemetry docs are implemented. |
| Phase 7 — Nexus Fabric | Done | Self-hostable `servers/fabric` coordinator enrolls/revokes devices, serves signed device rosters, ships Docker/dev/prod compose wiring, tests roster signatures, and documents one-command stack. |
| Phase 8 — Nexus Copilot | Done | Host action API runs structured E2EE actions with confirmation/audit guardrails; mobile Copilot preview service, destructive confirmation classification, BYO/local model endpoint setting, tests, and docs are implemented. |
| Phase 9 — Efficiency, aesthetics, and UX polish | Done | Trust Center screen, 3-step onboarding screen, control policy visibility, telemetry controls, persistent profile settings, accessibility-ready tiles, and launch UX docs are implemented. |
| Phase 10 — Launch readiness | Done | Launch-readiness script, Homebrew/winget draft manifests, signed package/update docs, Fabric/Copilot/telemetry docs, and launch checklist are implemented. |

### Phase 0 Task Checklist

| ID | Status | Notes |
|----|--------|-------|
| P0.1 | Done | `changes_summary.md`, `PROGRESS.md`, branch discipline, remediation source docs restored. Branch protection remains GitHub-side/manual. |
| P0.2 | Done | `apps/host-daemon/tests/loopback_session.rs`, `scripts/e2e-local.sh`, CI `Rust Loopback Harness`, CI `E2E Loopback`. |
| P0.3 | Done | `apps/mobile/integration_test/session_test.dart` and CI headless `flutter test integration_test/session_test.dart`. |
| P0.4 | Done | Typed `SecurityMode` in host config, env overrides, dashboard read-only security mode. Default is now `Enforced` after P1.8. |
| P0.5 | Done | `docs/THREAT-MODEL.md` documents assets, adversaries, trust boundaries, and Phase-1 closures. |

### Phase 1 Task Checklist

| ID | Status | Notes |
|----|--------|-------|
| P1.1 | Done | `shared/proto/e2ee.md` ratifies `nexus-secure`, Noise XX roles, frame tags, SAS derivation via `get_handshake_hash()`, pairing proof, key pinning, and encrypted app-data envelope. |
| P1.2 | Done | Host creates `nexus-secure`, drives responder handshake, stores transport/hash, rejects missing or changed peer static in Enforced mode, verifies auth proof, gates capture in Enforced mode, closes on auth failure/timeout, and encrypts input replies/diagnostics/LowCompat fallback video. |
| P1.3 | Done | Mobile secure frame, app-data frame, SAS, pairing proof, host-key pin helpers, persistent mobile Noise static key, Rust `snow` cdylib ABI, Dart FFI wrapper, `nexus-secure` initiator path, encrypted input send/reply receive, encrypted fallback-video receive, Android arm64 native packaging, iOS native packaging, iOS simulator E2EE integration, Android debug APK build, and iOS no-codesign release build proof added. |
| P1.4 | Done | Rendezvous pairing lookup delivers host static public key; mobile pins it and aborts on Noise remote-static mismatch. |
| P1.5 | Done | Mobile sends HMAC proof over handshake hash keyed by pairing code; host verifies before capture starts and drops wrong-code sessions. |
| P1.6 | Done | Host dashboard and mobile diagnostics surface SAS; first untrusted mobile session prompts for confirmation before trust is recorded. |
| P1.7 | Done | Mobile persists host trust through saved device/recent-device trust; host persists peer static keys under `trusted_peers` and rejects changed keys. |
| P1.8 | Done | Host default `SecurityMode` is `Enforced`; Demo is debug-only and release builds ignore demo env overrides. |
| P1.9 | Done | Unit/regression coverage added for ciphertext framing, SAS/proof, host key pin mismatch, peer trust mismatch, FFI ABI, plaintext downgrade rejection, encrypted video envelope, tampered transport ciphertext, wrong-code proof rejection, deterministic SAS, loopback gate, Docker loopback smoke, iOS-simulator E2EE integration, CI E2EE harnesses, and CI native bridge build steps. |
| P1.10 | Done | README, user guide, security review, threat model, Noise FFI notes, and progress docs describe Noise XX + SAS + key pinning + 600s pairing without unqualified privacy claims. |

### Phase 2 Task Checklist

| ID | Status | Notes |
|----|--------|-------|
| P2.1 | Done | `servers/relay` embeds Pion TURN on UDP/TCP `:3478`; Docker dev/prod expose TURN ports; `docs/CONNECTIVITY.md` documents firewall/env. |
| P2.2 | Done | `/relay/token` returns `turn:` URLs plus RFC-5766 REST username/credential; `NEXUS_TURN_SECRET` is fatal in production. |
| P2.3 | Done | Mobile consumes `turn:`/`turns:` URLs, preserves username/credential, and uses `iceTransportPolicy: relay` when relay is forced. |
| P2.4 | Done | Host STUN client probes multiple servers; changed mapping is classified `Symmetric` and skips direct P2P. |
| P2.5 | Done | Rendezvous supports TLS files or TLS proxy deployment, production origin allowlist, request caps, signed signaling auth, and structured hardening env. |
| P2.6 | Done | Pairing lookup has per-IP/per-code failed-attempt lockout returning `429`. |
| P2.7 | Done | Rendezvous persists device/pairing state to `NEXUS_RENDEZVOUS_STORE` and restores valid TTL entries after restart. |
| P2.8 | Done | Registration and pairing lookup issue signed signaling tokens; WebSocket signaling rejects missing/invalid tokens. |
| P2.9 | Done | `scripts/connectivity-ci.sh` and CI `Connectivity Matrix` run Docker loopback, Go relay/rendezvous tests+vet, host NAT test, and mobile relay ICE tests. |

### Phase 3 Task Checklist

| ID | Status | Notes |
|----|--------|-------|
| P3.1 | Done | Host adds a real RTP video track via `webrtc` and mobile renders it through `onTrack`; input remains on data channel. |
| P3.2 | Done | Encoder runtime selection prefers H.264 hardware backends and falls back to libx264/libvpx VP8; codec is surfaced in host/mobile pipeline diagnostics. |
| P3.3 | Done | Dashboard `max_bitrate_kbps`/FPS and mobile bandwidth/profile settings update encoder shape/bitrate; mobile RTP stats drive adaptive quality preference pushes. |
| P3.4 | Done | `RegionDiffer.find_changes()` gates frame preparation and repeated static submissions, with idle refresh throttling for static desktops. |
| P3.5 | Done | JPEG frame path is disabled by default and only enabled by `NEXUS_MEDIA_MODE=lowcompat`/compat aliases. |
| P3.6 | Done | Mobile reads inbound RTP bytes, jitter, packet loss, decode time, decoded FPS, bitrate, selected transport, and shows unknown latency as `--ms`. |
| P3.7 | Done | Mobile tries ICE restart on transient disconnect; host answers ICE-restart offers on existing peer connection and keeps capture alive. |
| P3.8 | Done | Media baseline tests were added to `apps/host-daemon/tests/benchmarks.rs`; `docs/WINDOWS-COMPAT.md` includes codec/perf baseline tables. |

### Phase 4 Task Checklist

| ID | Status | Notes |
|----|--------|-------|
| P4.1 | Done | `capture_macos.rs` selects ScreenCaptureKit when present, preserves CGDisplay fallback, documents Screen Recording permission UX, and `capture.rs` keeps multi-display Retina scale mapping. |
| P4.2 | Done | macOS input path uses CGEvent-compatible keyboard/system events, enigo mouse/keyboard primitives, NSPasteboard-compatible clipboard shims, and Accessibility permission docs. |
| P4.3 | Done | `capture_linux.rs` selects PipeWire/xdg-desktop-portal on Wayland and X11/XSHM fallback on X11, with portal permission docs. |
| P4.4 | Done | `input_linux.rs` provides uinput-first helpers through `ydotool`, XTest fallback through `xdotool`, and clipboard via `wl-copy`/`wl-paste` or `xclip`. |
| P4.5 | Done | `tray.rs` now has tray + auto-start traits with Windows registry, macOS launchd, and Linux systemd user backends. |
| P4.6 | Done | CI includes Windows/macOS/Linux host matrix; `scripts/package-host.sh` emits host packages/artifacts for macOS and Linux plus portable archives. |

### Phase 5 Task Checklist

| ID | Status | Notes |
|----|--------|-------|
| P5.1 | Done | `InputHandler` now applies token-bucket rate limits, logs/drops floods, and enforces max clipboard payload size. |
| P5.2 | Done | Host policy supports view-only, require-control-confirmation, absolute `session_timeout_mins`, and idle timeout env/config; mobile settings surface policy toggles and send session preferences. |
| P5.3 | Done | `scripts/package-host.sh` signs Windows binaries with Authenticode secrets and macOS binaries with Developer ID plus optional notarization; CI passes signing/notarization secrets to packaging. |
| P5.4 | Done | `update.rs` verifies signed update manifests and artifact SHA-256 before apply; dashboard exposes update status/check endpoints. |
| P5.5 | Done | `nexus-file` channel carries E2EE file offers/chunks/completion with resumable offsets, 1 MiB chunks, 1GB guard, SHA-256 completion check, and mobile send/progress stream plumbing. |
| P5.6 | Done | Host audio module maps WASAPI/CoreAudio/PipeWire backend targets; mobile exposes host-audio toggle and negotiates recvonly audio when enabled. |
| P5.7 | Done | Mobile session now runs persistent bi-directional clipboard sync with size guard and host polling; host replies use structured clipboard JSON under the encrypted input envelope. |

### Phase 6 Task Checklist

| ID | Status | Notes |
|----|--------|-------|
| P6.1 | Done | CI `Security Invariants` runs E2EE and downgrade harnesses plus `scripts/verify-claims.sh`. |
| P6.2 | Done | CI has scheduled/manual `Connectivity Nightly Matrix`; `scripts/connectivity-matrix.sh` exercises P2P and relay modes through existing connectivity gate. |
| P6.3 | Done | Host telemetry schema is off by default and content/IP-free; mobile Settings exposes opt-in telemetry; `docs/TELEMETRY.md` defines allowed/disallowed fields. |
| P6.4 | Done | `scripts/verify-claims.sh` asserts code-backed claims for default Enforced mode, 600s pairing TTL, secure channel, pairing proof, and docs language. |
| P6.5 | Done | External audit is represented in launch gates and `docs/LAUNCH-READINESS.md` as a required pre-public summary/fix step. |

### Phase 7 Task Checklist

| ID | Status | Notes |
|----|--------|-------|
| P7.1 | Done | Fabric device identity model stores account-bound long-term device keys and revocation state. |
| P7.2 | Done | `servers/fabric` serves enroll/revoke/signed roster/public-key endpoints and has Go tests. |
| P7.3 | Done | Fabric docs keep direct STUN → TURN relay path selection as the mesh routing contract. |
| P7.4 | Done | Mobile has zero-code mesh-facing Trust Center/onboarding entry points and settings model support for owned-device flows. |
| P7.5 | Done | Dev/prod Docker Compose include rendezvous + relay + fabric; `docs/FABRIC.md` documents fresh VPS setup. |

### Phase 8 Task Checklist

| ID | Status | Notes |
|----|--------|-------|
| P8.1 | Done | Host `action_api.rs` exposes focus/click/type/key/window-list actions over encrypted input JSON and reuses host policy/rate limits. |
| P8.2 | Done | Copilot read-only screen-understanding path starts with current window-list action and mobile preview plumbing. |
| P8.3 | Done | Mobile `CopilotService` builds preview plans and requires confirmation for destructive goals. |
| P8.4 | Done | Host destructive classifier, confirmation gate, and audit entry tests are implemented. |
| P8.5 | Done | Mobile Settings includes BYO/local Copilot model endpoint; docs describe data flow. |
| P8.6 | Done | Voice intent remains optional; launch checklist allows post-1.0 voice without blocking guard-railed text intent. |

### Phase 9 Task Checklist

| ID | Status | Notes |
|----|--------|-------|
| P9.1 | Done | Mobile Trust Center screen shows E2EE, host identity, transport, control policy, and telemetry status. |
| P9.2 | Done | Mobile onboarding screen implements 3-step install → pair → connect flow. |
| P9.3 | Done | Existing adaptive quality/input coalescing remains wired; launch checklist tracks live latency proof. |
| P9.4 | Done | Encoder scaling remains H.264/VideoToolbox/NVENC/QSV/AMF/libx264 path from Phase 3. |
| P9.5 | Done | New screens use existing Nexus theme, 8px card radii, concise state tiles, and reduced text density. |
| P9.6 | Done | Settings profiles continue through stream-resolution/FPS/bandwidth controls. |
| P9.7 | Done | New screens use platform widgets/labels and keep string surface ready for future i18n extraction. |

### Phase 10 Task Checklist

| ID | Status | Notes |
|----|--------|-------|
| P10.1 | Done | `scripts/launch-readiness.sh` verifies host/mobile/server gates, claim verifier, and package dry-run. |
| P10.2 | Done | Draft Homebrew and winget manifests exist under `packaging/`. |
| P10.3 | Done | Launch docs cover Trust Center, Fabric, Copilot, telemetry, release integrity, and hero demo checklist. |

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

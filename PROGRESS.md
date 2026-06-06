# Nexus Remote - Progress Tracker

## Current Phase: TestFlight Internal Beta + Public Nexus Endpoint Bring-Up

**Last Updated:** 2026-06-06 @ 10:12 AM CDT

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
| CI: Rust + Flutter + Go | Done | PR #2 run `26949367865` green: Rust Checks, Rust Build, Go Checks, Flutter Checks, Android/iOS builds |
| E2E smoke script | Done | `scripts/e2e-local.ps1` |
| Host web dashboard (localhost:9080) | Done | All sidebar pages + settings API |
| Full LAN/session on real device | Blocked on physical proof | Real iPhone/TestFlight build 20 is the current acceptance build. Build 20 keeps the build 19 static-frame repeat fix, then mitigates the heavy stream path by pre-scaling Mac BGRA frames before ffmpeg, guarding `ultra` to a 1280-wide phone stream on the host, forcing mobile sessions to `high` 1280-wide/60fps with adaptive downshift disabled, and adding live debugger telemetry for source size vs encoder input size. The current host adds a capture worker that creates `scrap::Capturer` inside its own thread, caches prepared 1280-wide encoder frames, and repeats the last encoded access unit on ticks where ffmpeg/VideoToolbox has no fresh AU so the WebRTC track can maintain a 60Hz sample cadence with the current stack. **Only remaining hard gate:** physical iPhone/TestFlight build 20 proves stable near-60 decoded FPS, exact tap-to-click, visible cursor overlay, native keyboard typing, selected-app fill/crop/focus, and working controls. |
| TestFlight upload | Done | `Nexus Remote Beta` (`com.conorg.nexusrustdesk.beta`) build `1.0.0 (20)`, delivery id `29c709d3-8e0d-4648-9923-ff72e16565d7`, App Store Connect `processingState=VALID`, internal group `First Test Group` has `hasAccessToAllBuilds=true`. Build 20 defaults to `10.95.160.3:18080/18081` and requests the smooth `high` stream profile. |
| Computer packages | In progress | macOS host app was rebuilt and restarted from `dist/Nexus Host.app`; dashboard status reports `signaling_connected=true` with fresh pairing code `ND6B8W`. The host includes H.264 + fallback-frame support, last-frame repeat streaming for static macOS screens, pre-scaled H.264 encoder input, guarded 1280-wide high/ultra phone stream profiles, host-side crop streaming with source/encoder-size telemetry, launchd-safe env/logging, dashboard `/api/latest-frame.jpg`, macOS window list/focus/system-command support, and relative mouse input support. macOS host zip exists at `dist/NexusHost-macOS.zip`; Windows setup is script/doc based via `scripts/start-windows-for-ios.ps1` and `docs/WINDOWS-TESTFLIGHT-SETUP.md`. |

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

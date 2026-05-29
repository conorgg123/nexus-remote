# Nexus Remote - Progress Tracker

## Current Phase: H.264 Video Track + TURN Rewrite (Honest Status)

**Last Updated:** 2026-05-28 @ 7:25 PM CDT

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
| CI: Rust + Flutter + Go | Done | `.github/workflows/ci.yml` |
| E2E smoke script | Done | `scripts/e2e-local.ps1` |
| Host web dashboard (localhost:9080) | Done | All sidebar pages + settings API |
| Full LAN session on real device | In progress | Replaced the JPEG-over-DataChannel design with TURN + H.264 WebRTC track code in the Mac workspace. Local relay TURN allocation, `flutter analyze`, `flutter test`, and iPhone 13 Pro Max simulator launch pass. **Pending:** Windows host `cargo build --release`, `cargo clippy`, firewall rules, Windows service startup, and full Gate 3 live desktop verification. |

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

# Nexus Remote - Progress Tracker

## Current Phase: E2E Integration (Honest Status)

**Last Updated:** 2026-05-27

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
| Full LAN session on real device | In progress | Video black-screen root-caused + fixed: host-owned `nexus-video` channel in answer SDP + dedupe guard + monitor-switch capturer reinit + 45s mobile reconnect grace. Committed `d546b2a`, merged `1b1ae44`. **Pending:** `git push` → Mac `flutter clean` rebuild → on-device verify. See `docs/FIX-VIDEO-CHANNEL-2026-05-28.md`. |

---

## Component Completeness (Honest)

| Component | Estimate | Blocker |
|-----------|----------|---------|
| Host daemon | ~75% | VP8/H264 encoder for production video track |
| Mobile client | ~80% | Real-device LAN validation |
| Go servers | ~75% | Persistence, TLS, rate limits |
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

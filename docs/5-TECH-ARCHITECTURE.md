# Nexus Remote — Technical Architecture

## RustDesk fork boundary

| Layer | Source | Notes |
|-------|--------|-------|
| Screen capture | `scrap` crate (RustDesk-compatible) | `apps/host-daemon/src/capture.rs` |
| Session reference | `vendor/rustdesk` submodule | Capture/encode patterns only |
| Signaling | Nexus Go rendezvous | WebSocket `/api/v1/signaling/{id}` |
| Transport (demo) | WebRTC + JPEG fallback | Migrate to VP8/H264 in production |

## Connection flow

1. Host registers with rendezvous → pairing code
2. Mobile looks up code → saves device locally
3. Mobile opens WebSocket as `mobile-{uuid}`, sends WebRTC offer to host ID
4. Host answers on signaling WebSocket, streams capture, receives input on data channel

## Environment variables

| Variable | Default | Used by |
|----------|---------|---------|
| `NEXUS_RENDEZVOUS_URL` | `http://127.0.0.1:18080` | Host, mobile (`--dart-define`) |
| `NEXUS_RELAY_URL` | `http://127.0.0.1:18081` | Host, mobile |
| `NEXUS_SIGNALING_URL` | derived | Mobile |
| `NEXUS_DEMO_MODE` | `1` | Host — skips Noise until post-demo |

## Security layering

- **Demo:** DTLS-SRTP (WebRTC default), pairing code TTL on rendezvous
- **Post-demo:** Noise XX over data channel + relay passthrough E2EE

See [`shared/openapi/nexus-api.yaml`](../shared/openapi/nexus-api.yaml) for API contract.

## Host dashboard

| Item | Value |
|------|--------|
| URL | http://127.0.0.1:9080 (localhost only) |
| API | `GET /api/status`, `GET /api/infra`, `POST /api/settings`, `POST /api/updates/check` |

Pages: Host Daemon, Security, Network, Sessions, Logs, Settings, Updates. Sidebar CPU/RAM are live; network shows Idle until a session is active. See [HOST-DASHBOARD.md](HOST-DASHBOARD.md).

# Nexus Remote — Ongoing Incident Report

**Document ID:** INC-VIDEO-2026-05-28  
**Project:** Nexus Remote (conorgg123/nexus-remote)  
**Date:** 28 May 2026  
**Status:** Open — fix partially deployed (host only)  
**Environment:** Windows 10 host + iOS Simulator (Mac) over LAN  
**Host LAN IP:** 10.95.16.165  
**Current pairing code (host):** TU39I2  

---

## 1. Executive Summary

Nexus Remote sessions **appear to connect successfully** from the iPhone simulator — the UI shows **WebRTC**, **Connected**, and **0ms latency** — but **no desktop video is ever displayed**. The user sees a black screen with the message **"Waiting for desktop video…"**.

This is **not** a pairing failure, rendezvous failure, or ICE connectivity failure. Signaling and WebRTC peer connectivity are working. The failure occurs one layer higher: the **`nexus-video` WebRTC data channel** that carries JPEG screen frames either **never opens in time** or **is torn down by reconnect logic** before the host can send the first frame.

A **local fix has been implemented and built on the Windows host** (host now creates the video channel in its SDP answer). The **iPhone simulator is likely still running older mobile code** that creates the channel in the offer and reconnects aggressively after ICE disconnects. Until both sides run the coordinated fix, sessions continue to **start, stall, end, and restart** in a loop without video.

---

## 2. System Context

| Component | Role | Port / URL |
|-----------|------|------------|
| **Rendezvous server** (Go) | Device registration, pairing codes, signaling relay | `http://127.0.0.1:18080` |
| **Relay server** (Go) | TURN fallback when P2P fails | `http://127.0.0.1:18081` |
| **Host daemon** (Rust) | Screen capture, WebRTC answerer, input injection | Dashboard: `http://127.0.0.1:9080` |
| **Mobile app** (Flutter) | WebRTC offerer, JPEG display, touch/keyboard input | iOS Simulator → host at `10.95.16.165` |

**Host device ID:** `3a242ae1-6b16-41b5-b9d5-3c3026ad881f`  
**Host monitors:** DISPLAY1 (2560×1440, primary), DISPLAY2 (3440×1440)  
**Host config:** 60 FPS target, 20000 kbps max bitrate (dashboard setting)

---

## 3. Observed Symptoms

### 3.1 iPhone Simulator UI

- Top bar shows **Connected** (green dot), **WebRTC** badge, **0ms** latency.
- Main area is **black** with a purple spinner.
- Text: **"Waiting for desktop video…"**
- Subtext instructs checking host logs for `Video channel negotiated` and `first frame sent`.

The app correctly distinguishes **"WebRTC is up"** from **"video frames received"**. Connection state transitions to `connected` when ICE/peer connection succeeds, **before** any JPEG arrives.

### 3.2 Windows Host Logs (representative session, 2026-05-28)

**Startup — healthy:**

```
INFO  nexus_host_daemon: Host daemon ready — pairing code: DHDB4C
INFO  nexus_host_daemon::session: Connecting signaling WebSocket: ws://127.0.0.1:18080/api/v1/signaling/3a242ae1-...
DEBUG nexus_host_daemon::network: Heartbeat sent   (every 30s)
```

**Session connect — ICE succeeds, video does not:**

```
INFO  nexus_host_daemon::session: WebRTC offer from mobile-9
INFO  webrtc::peer_connection: signaling state changed to have-remote-offer
INFO  webrtc::peer_connection: ICE connection state changed: checking
INFO  webrtc::peer_connection: signaling state changed to stable
INFO  webrtc_ice::agent::agent_internal: Setting new connection state: Connected
INFO  webrtc::peer_connection: ICE connection state changed: connected
INFO  webrtc::peer_connection: peer connection state changed: connected
```

**Notably absent after ICE connected:**

```
Video channel negotiated — starting capture stream
Video stream active — first frame sent (… bytes, …px max)
```

**Harmless warnings (not root cause):**

```
WARN  webrtc_ice::agent::agent_gather: could not listen udp 169.254.x.x (os error 10049)
WARN  webrtc_ice::agent::agent_gather: failed to resolve stun host: stun.l.google.com:19302: No available ipv6 IP address found!
```

These reflect stale link-local adapters and missing IPv6 for STUN. ICE still reached **connected** on the LAN path.

### 3.3 Host Dashboard Session History

After the host rebuild (pairing code **TU39I2**), sessions still cycle without staying active:

| Time | Event |
|------|-------|
| 03:18:59 | Session started with mobile-94cfd… |
| 03:19:54 | Session ended (×3 duplicate log entries) |
| 03:19:55 | Session started again |
| 03:20:50 | Session ended again |

Cycle interval: **~55 seconds** (consistent with ICE disconnect grace period + reconnect delay).

---

## 4. How Video Is Supposed to Work

Nexus Remote does **not** stream video via a standard WebRTC `MediaStream` / H.264 track. The demo pipeline is:

```
┌─────────────┐    DXGI capture     ┌──────────────┐    JPEG encode    ┌─────────────┐
│   Windows   │ ──────────────────► │ ScreenCapturer│ ───────────────► │  nexus-video │
│   Desktop   │                     │  (Rust/scrap) │                   │ data channel │
└─────────────┘                     └──────────────┘                   └──────┬──────┘
                                                                              │
                     WebRTC (SCTP over DTLS over ICE)                         │
                                                                              ▼
┌─────────────┐    JPEG decode      ┌──────────────┐    NXVJ reassembly ┌─────────────┐
│  iPhone UI  │ ◄────────────────── │ Image widget │ ◄────────────────── │ flutter_webrtc│
│  (Flutter)  │                     │              │                     │  onMessage   │
└─────────────┘                     └──────────────┘                   └─────────────┘
```

**Data channels in use:**

| Label | Creator (original design) | Direction | Purpose |
|-------|---------------------------|-----------|---------|
| `input` | Mobile (offerer) | Mobile → Host | Touch, keyboard, session config JSON |
| `nexus-video` | Mobile (offerer) | Host → Mobile | Binary JPEG frames (optionally NXVJ-chunked) |

**Separate channel for input events:** Host can push monitor list, clipboard, and `host_error` JSON back on `input`.

**Critical milestone sequence on host:**

1. `WebRTC offer from mobile-…`
2. `Remote data channel received: input` (when SCTP opens input channel)
3. `Video channel negotiated — starting capture stream`
4. `Video stream active — first frame sent (N bytes, Wpx max)`

Step 3–4 never occurred in failing sessions.

---

## 5. Root Cause Analysis

### 5.1 Primary Cause — Video Data Channel Timing

In the **original design**, the mobile client (WebRTC **offerer**) created **both** `input` and `nexus-video` data channels **before** `createOffer()`:

```dart
// apps/mobile/lib/services/webrtc_service.dart (original)
_dataChannel = await _peerConnection!.createDataChannel('input', ...);
_videoChannel = await _peerConnection!.createDataChannel('nexus-video', ...);
final offer = await _peerConnection!.createOffer(...);
```

When the offerer creates data channels, they are negotiated **in-band over SCTP** after the DTLS session is established — i.e., **after** ICE reaches `connected`. This is asynchronous and can take seconds, especially with:

- Multiple network adapters on Windows (2 monitors, several link-local interfaces)
- Simulator networking quirks
- No SCTP traffic until a channel opens (chicken-and-egg with idle desktop)

The host (WebRTC **answerer**) receives offerer-created channels via `on_data_channel` when SCTP completes in-band negotiation — **not** at `setRemoteDescription(offer)` time.

**Result:** UI shows "Connected" (ICE up) while `nexus-video` is still pending. Host capture loop never starts because `on_data_channel` for `nexus-video` never fires before the session is destroyed.

### 5.2 Secondary Cause — Aggressive Mobile Reconnect Loop

The mobile client treats `RTCPeerConnectionStateDisconnected` as a trigger to reconnect:

```dart
// Original behavior
case RTCPeerConnectionStateDisconnected:
  // Wait 15 seconds, then tear down and reconnect
  Timer(const Duration(seconds: 15), () => _scheduleReconnect());
```

ICE **Disconnected** is often **transient** (idle screen, brief packet loss, simulator networking). The peer connection may still recover, but the mobile app **schedules a full reconnect** after 15 seconds.

Each reconnect:

1. Mobile sends a **new WebRTC offer**
2. Host **closes the previous peer connection** (`video_cancel = true`, DXGI released)
3. New session starts from scratch
4. Video channel negotiation resets

This produced the observed **~15–55 second session cycles** in dashboard logs. Video never survives long enough to open.

### 5.3 Why the UI Is Misleading (By Design)

| UI element | What user infers | What it actually means |
|------------|------------------|------------------------|
| **WebRTC** badge | Full remote desktop working | WebRTC peer connection object exists |
| **Connected** | Streaming video | ICE/peer state is `connected` |
| **0ms** latency | Great performance | No video packets to measure yet (stats idle) |
| Black + spinner | Host offline | Host is online; **video channel not delivering frames** |

The session screen intentionally shows this state (`connected && _jpegFrame == null`) with the "Waiting for desktop video…" message.

### 5.4 Ruled-Out Causes

| Suspected cause | Verdict | Evidence |
|-----------------|---------|----------|
| Pairing / rendezvous failure | **Ruled out** | Host registers, pairing codes work, signaling WebSocket connected |
| ICE / P2P failure | **Ruled out** | Logs show `ICE connection state changed: connected` |
| DXGI capture broken at startup | **Ruled out** | `Screen capturer initialized: 2 monitors` at daemon start |
| STUN IPv6 warnings | **Ruled out** | Warnings appear but ICE still connects on LAN |
| Host not running | **Ruled out** | Dashboard `daemon_running: true`, heartbeats every 30s |
| Wrong pairing code | **Ruled out** | Sessions start (`WebRTC offer from mobile-9`) |

### 5.5 Contributing Factors (Not Primary, But Relevant)

1. **Split deployment:** Fixes exist locally on Windows; Mac simulator may run stale mobile build.
2. **Unmerged branches:** Additional fixes (monitor-switch capture, quality defaults) live in local working tree / cloud-agent branch, not on `main`.
3. **Previous monitor-switch bug:** `select_monitor()` could leave capturer uninitialized (`Capturer not initialized` ×30). Fixed locally but separate from this channel-timing issue.
4. **Dashboard `max_bitrate_kbps`:** Not wired to JPEG encoder; stream quality comes from mobile `stream_resolution` preset — affects quality, not the black-screen failure.

---

## 6. Fix Implemented (Local, 28 May 2026)

### 6.1 Host — Create Video Channel in SDP Answer

**File:** `apps/host-daemon/src/session.rs`

**Change:** After `set_remote_description(offer)`, the host now calls `create_data_channel("nexus-video")` **before** `create_answer()`. This embeds the video channel in the **answer SDP**, so the mobile client receives it via `onDataChannel` immediately when applying the answer — without waiting for a second in-band SCTP negotiation from the offerer.

**Additional:** `start_video_stream()` helper with `AtomicBool` guard prevents duplicate video loops if legacy mobile still offers `nexus-video`.

**Expected new host log lines:**

```
INFO  Remote data channel received: input
INFO  Host nexus-video data channel created (answer SDP)
INFO  Video channel negotiated — starting capture stream
INFO  Video stream active — first frame sent (… bytes, …px max)
```

**Status:** Built and deployed locally (`cargo build --release`). Host restarted with pairing code **TU39I2**.

### 6.2 Mobile — Stop Creating Video Channel; Extend Reconnect Grace

**File:** `apps/mobile/lib/services/webrtc_service.dart`

**Changes:**

1. **Removed** mobile-side `createDataChannel('nexus-video')` — host owns video channel creation.
2. **Extended** ICE disconnect grace from **15s → 45s** while `_videoChannel == null` (still waiting for first video).

**Status:** Code changed in repo on Windows machine. **Requires Mac `git pull` + full simulator restart (`R`)** to take effect.

---

## 7. Current Deployment State

| Layer | Version / state | Has fix? |
|-------|-----------------|----------|
| Rendezvous + relay | Running on 18080/18081 | N/A |
| Windows host daemon | Rebuilt 28 May 2026, code TU39I2 | **Yes** |
| iPhone Simulator app | Unknown — likely pre-fix build | **Probably no** |
| Git `main` branch | Fix not merged/pushed | **No** |

**Observed after host-only deploy:** Sessions still end and restart (~55s cycle). This is consistent with **mobile still using old reconnect + offer-side video channel logic**.

---

## 8. Resolution Steps

### 8.1 Mac — Deploy Mobile Fix

```bash
cd nexus-remote
git pull   # or sync the branch containing webrtc_service.dart changes
./scripts/run-ios-simulator.sh 10.95.16.165
```

In the simulator: press **`R`** (capital R — full restart, not hot reload `r`).

### 8.2 Connect With Current Pairing Code

1. Disconnect any existing session on the sim.
2. Enter pairing code from host dashboard: **`TU39I2`** (expires; refresh at `http://127.0.0.1:9080` if needed).
3. Connect and wait 5–10 seconds.

### 8.3 Verify Success

**Host console must show:**

```
Host nexus-video data channel created (answer SDP)
Video channel negotiated — starting capture stream
Video stream active — first frame sent
```

**Simulator must show:** Desktop image replaces black screen; latency/FPS update; input responds.

### 8.4 If Still Failing

Capture host logs from `WebRTC offer from mobile-…` through the next 30 seconds. Check for:

- `Capture frame failed` — DXGI contention (close OBS, Game Bar, ShadowPlay)
- `Capturer not initialized` — monitor-switch bug (local fix required)
- `Video frame send failed` — SCTP message size issue
- Repeated `Session ended` — reconnect loop still active on mobile

---

## 9. Success Criteria (Close Incident When All Met)

- [ ] Host logs `first frame sent` within 5s of ICE connected
- [ ] iPhone simulator displays live desktop (not black)
- [ ] Session remains active > 2 minutes without reconnect loop
- [ ] Touch/mouse input works on host desktop
- [ ] Fix merged to `main` and both platforms deploy from same commit

---

## 10. Related Open Items (Separate From This Incident)

| Item | Impact |
|------|--------|
| Monitor-switch capturer re-init | Video stops after monitor change until fixed |
| Quality defaults (Ultra 1920px / q88) | Clarity, not connectivity |
| `max_bitrate_kbps` not wired to encoder | Dashboard setting cosmetic for JPEG path |
| Windows compile fixes (`Send` for SessionControl) | Required to build on Windows |
| cloud-agent branch fixes not merged | Branch drift between machines |

---

## 11. Timeline

| Time (UTC) | Event |
|------------|-------|
| 2026-05-28 03:11 | Host started, pairing DHDB4C, signaling OK |
| 2026-05-28 03:14 | Mobile connects, ICE connected, no video logs |
| 2026-05-28 03:14–03:15 | Session reconnect cycles (~17s apart) |
| 2026-05-28 03:18 | Host rebuilt with video-channel fix, pairing TU39I2 |
| 2026-05-28 03:18–03:20 | Sessions still cycle (~55s); mobile fix not on sim |

---

## 12. One-Sentence Summary

**WebRTC connects successfully, but the JPEG video data channel (`nexus-video`) never opens before the mobile client reconnects and kills the session — a timing/design bug fixed locally on the host but requiring a matching mobile rebuild on the Mac simulator to fully resolve.**

---

*Generated for Nexus Remote development — 28 May 2026*

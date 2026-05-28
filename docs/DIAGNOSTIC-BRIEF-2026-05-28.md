# Nexus Remote — Diagnostic Brief

**Document ID:** DIAG-2026-05-28  
**Project:** Nexus Remote (`conorgg123/nexus-remote`)  
**Date:** 28 May 2026  
**Status:** Open — E2E session unstable, no video  
**Branch in use:** `cursor/cloud-agent-1779903497182-tu0dl` (**not** `main`)

---

## 1. What we're trying to do

Connect an **iOS Simulator on Mac** to a **Windows 10 host** over LAN and display a live remote desktop.

| Machine | Role | IP / ports |
|---------|------|------------|
| **Windows** | Host daemon (Rust), rendezvous + relay (Go) | LAN `10.95.16.165`, rendezvous `:18080`, relay `:18081`, dashboard `:9080` |
| **Mac** | Flutter mobile client (iOS Simulator) | Points at `http://10.95.16.165:18080` |

**Repo paths:**

- Windows: `D:\nexus-remote-main\nexus-remote-main`
- Mac: `~/nexus-remote-main`

---

## 2. What works ✅

- **Rendezvous + relay** on Windows (`18080` / `18081`) — Mac health probe succeeds
- **Host daemon registers** — dashboard shows Running, Signaling Connected, Capture Ready
- **Pairing** — codes work (latest seen on dashboard: **`QC4FU8`**)
- **Mac app builds and launches** on iOS Simulator (after fixing SPM → CocoaPods for `flutter_webrtc`)
- **WebRTC signaling completes** — Mac UI shows **Connected**, **WebRTC** badge, **0ms** latency
- **Host receives offers** — dashboard Recent Sessions shows `mobile-f6b7c…` sessions starting

---

## 3. What's broken ❌

### Primary symptom

Mac shows **black screen** + **"Waiting for desktop video…"**  
WebRTC is up, but **no JPEG frames ever arrive**.

### Secondary symptom

Sessions **start and end in a loop** every ~15–55 seconds on both sides:

- **Windows dashboard:** Recent Sessions flip **Active → Ended** repeatedly
- **Mac `flutter run` console:**

```
peerConnection → RTCPeerConnectionStateConnected
state → connected
peerConnection → RTCPeerConnectionStateDisconnected
ICE disconnected — waiting 45s before reconnect
peerConnection → RTCPeerConnectionStateFailed
state → reconnecting
peerConnection → RTCPeerConnectionStateClosed
… (cycle repeats)
```

### What we never see (critical)

**On Mac console** — no log line:

```
nexus-video channel attached
first JPEG frame (N bytes)
```

**On Windows host** (when logging to terminal) — expected but unconfirmed in latest run:

```
Host nexus-video data channel created (answer SDP)
Video channel negotiated — starting capture stream
Video stream active — first frame sent (… bytes, …px max)
```

Windows user currently has **no open terminal** — only the dashboard at `http://127.0.0.1:9080`, which shows session churn but not video-pipeline logs.

---

## 4. Architecture (how video is supposed to work)

Video is **NOT** a standard WebRTC `MediaStream` / H.264 track.

```
Windows DXGI capture → JPEG encode → nexus-video WebRTC DataChannel (binary, NXVJ-chunked)
                                              ↓ SCTP/DTLS/ICE
Mac Flutter app → reassemble NXVJ → Image.memory widget
```

**Data channels:**

| Label | Creator (current design) | Purpose |
|-------|--------------------------|---------|
| `input` | Mobile (offerer) | Touch/keyboard JSON to host |
| `nexus-video` | **Host (answerer)** — fix in commit `d546b2a` | JPEG frames host → mobile |

**Critical milestone sequence on host:**

1. `WebRTC offer from mobile-…`
2. `Host nexus-video data channel created (answer SDP)`
3. `Video channel negotiated — starting capture stream`
4. `Video stream active — first frame sent`

Steps 2–4 are **not confirmed** in the latest failing session.

---

## 5. Root cause analysis (best current theory)

From `docs/INCIDENT-VIDEO-CHANNEL-2026-05-28.md` + live logs.

### 5.1 Video channel never opens before reconnect kills the session

**Original bug:** Mobile created `nexus-video` in the **offer** (before SCTP was ready). Host waited for `on_data_channel`, which fired too late or never before reconnect.

**Fix deployed (`d546b2a`):** Host creates `nexus-video` in the **answer SDP** before `create_answer()`. Mobile removed offer-side `createDataChannel('nexus-video')` and receives channel via `onDataChannel`.

**Still failing** — suggests either:

- Host binary on Windows **not rebuilt** with `d546b2a`, OR
- ICE/session dies **before** SCTP opens the host-created channel, OR
- Channel opens but frames never send (capture/SCTP issue)

### 5.2 Aggressive reconnect loop on Mac

Mobile treats ICE **Disconnected** → **Failed** as reconnect triggers. Even with **45s grace** while `_videoChannel == null`, logs show **Failed → reconnecting ~10s later**, which may mean:

- Grace fix not on Mac build yet (needs `git pull` + **`R`** hot restart), OR
- `_handleConnectionFailure()` / `_scheduleReconnect()` still fires from another path (answer timeout, signaling error), OR
- Each reconnect sends a **new WebRTC offer**, host **closes previous PC**, resetting video negotiation from scratch

### 5.3 Misleading UI

| UI shows | Reality |
|----------|---------|
| Connected + WebRTC + 0ms | ICE/peer state is `connected` |
| Black + "Waiting for desktop video…" | `connected && _jpegFrame == null` — no frames on `nexus-video` |

---

## 6. Git / deployment state (important)

Two branches **diverged** after commit `7013c5f`:

| Branch | Has video-channel fix (`d546b2a`)? | Has other fixes |
|--------|-------------------------------------|-----------------|
| `cursor/cloud-agent-1779903497182-tu0dl` | **Yes** | iOS SPM fix, mac-connect.sh, incident docs |
| `main` | **No** | Port 18080 defaults, send-timeout, build fixes, gaplessPlayback |

**Windows and Mac must both stay on `cursor/...` branch.** Do not switch to `main`.

---

## 7. Fixes already applied this session

| Fix | Commit / location | Status |
|-----|-------------------|--------|
| Host creates `nexus-video` in answer SDP | `d546b2a` `session.rs` | In branch; Windows `cargo run` on cursor branch |
| Mobile stops creating `nexus-video` in offer | `d546b2a` `webrtc_service.dart` | Mac pulled |
| 45s ICE disconnect grace while waiting for video | cursor branch | Mac logs show this firing |
| 45s ICE **Failed** grace while waiting for video | cursor branch | May need Mac `git pull` + `R` restart |
| Disable SPM, use CocoaPods for `flutter_webrtc` | `4587904` | Mac build works |
| Standardize ports 18080/18081 | `821631a` on `main` only | Windows uses persisted `config.toml` anyway |
| mac-connect.sh one-shot Mac launcher | `c11bbe0` | Available on cursor branch |

---

## 8. Current environment snapshot

**Windows host (from dashboard):**

- Device ID: `3a242ae1-6b16-41b5-b9d5-3c3026ad881f`
- LAN IP: `10.95.16.165`
- Pairing code: **`QC4FU8`** (refresh at `http://127.0.0.1:9080` if expired)
- Monitor: DISPLAY1 2560×1440
- Signaling: Connected | Relay: Active
- Sessions: rapid start/end with `mobile-f6b7c…`

**Mac:**

- Simulator: iPhone 13 Pro Max (`86A82B97-7B68-4190-B422-ECE8AE952BC9`)
- `flutter run` with dart-defines pointing at `10.95.16.165:18080`
- App reaches Connected state, stuck on video wait

**Mac launch command:**

```bash
cd ~/nexus-remote-main/apps/mobile
flutter run -d "iPhone 13 Pro Max" \
  --dart-define=RENDEZVOUS_URL=http://10.95.16.165:18080 \
  --dart-define=SIGNALING_URL=ws://10.95.16.165:18080/api/v1/signaling \
  --dart-define=RELAY_URL=http://10.95.16.165:18081
```

---

## 9. What to investigate next

### A. Confirm host is running fixed code

On Windows, open a log window:

```powershell
cd D:\nexus-remote-main\nexus-remote-main
.\scripts\restart-host-daemon.bat
```

After Mac connects, check for:

- `Host nexus-video data channel created (answer SDP)`
- `Video stream active — first frame sent`

| Observation | Likely cause |
|-------------|--------------|
| Offer received, no video lines | Host-side channel/SCTP issue |
| No offer at all | Signaling/routing issue |

### B. Confirm Mac receives data channel

In Mac `flutter run` console, filter for:

- `nexus-video channel attached` ← must appear before frames
- `first JPEG frame`

If Connected but never `nexus-video channel attached` → SCTP never opened the channel (ICE churn or SDP mismatch).

### C. Stop reconnect long enough to test

On Mac after `git pull`:

1. Press **`R`** (full restart, not `r`)
2. Connect with fresh pairing code from dashboard
3. **Wait 60+ seconds** on black screen without navigating away

| Result | Meaning |
|--------|---------|
| Session Active on Windows >60s, still no video | Channel may open but no frames |
| Session Ended within ~20s | Reconnect loop still killing negotiation |

### D. ICE / network

- iOS Simulator ↔ Windows LAN WebRTC is flaky (UDP, multiple Windows adapters)
- Check Windows firewall allows **UDP** for WebRTC (not just TCP 18080/18081)
- STUN IPv6 warnings in host logs are usually harmless on LAN

### E. Ruled out

- Pairing/rendezvous failure
- Mac build failure (SPM fixed)
- Wrong git branch on Mac (on cursor branch with `d546b2a`)
- Wrong simulator device name (using iPhone 13 Pro Max)

---

## 10. One-sentence summary

**WebRTC peer connection succeeds and the UI shows Connected, but the `nexus-video` data channel either never opens or never delivers JPEG frames before the mobile client's ICE failure/reconnect loop tears down the session — the host dashboard confirms repeated session start/end cycles matching this churn.**

---

## 11. Key files to read

```
apps/host-daemon/src/session.rs
apps/mobile/lib/services/webrtc_service.dart
apps/mobile/lib/screens/session_screen.dart
docs/INCIDENT-VIDEO-CHANNEL-2026-05-28.md
docs/FIX-VIDEO-CHANNEL-2026-05-28.md
scripts/restart-host-daemon.bat
scripts/mac-connect.sh
```

---

## 12. Success criteria

- [ ] Host log: `first frame sent` within 5s of ICE connected
- [ ] Mac log: `nexus-video channel attached` + `first JPEG frame`
- [ ] Simulator shows live Windows desktop (not black)
- [ ] Dashboard session stays **Active** >2 minutes without Ended cycle
- [ ] Touch input moves Windows cursor

---

## 13. Related docs

- [INCIDENT-VIDEO-CHANNEL-2026-05-28.md](./INCIDENT-VIDEO-CHANNEL-2026-05-28.md)
- [FIX-VIDEO-CHANNEL-2026-05-28.md](./FIX-VIDEO-CHANNEL-2026-05-28.md)
- [IOS-BUILD.md](./IOS-BUILD.md)
- [HOST-DASHBOARD.md](./HOST-DASHBOARD.md)

---

*Generated for handoff to Claude / next debugging session — 28 May 2026*

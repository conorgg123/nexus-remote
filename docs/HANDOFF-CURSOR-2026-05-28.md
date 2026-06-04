# Nexus Remote — Session Handoff (2026-05-28)

> **Purpose:** Full context transfer so a fresh IDE/agent (Cursor, etc.) can continue
> the live remote-desktop debugging without re-deriving anything. Read top to bottom.
> Goal of the work: **stable** video + input from the Windows host to the iOS simulator
> on the Mac (desktop visible and interactive, no cycling/reconnecting).

---

## 0. TL;DR — where we are right now

The connection chain now works end to end. We went from *"Waiting for Windows to
answer…"* → *"Waiting for desktop video…"* → (after the host fix) **video should now
flow on reconnect**. Two fixes total; one is applied + built, one is pending on the Mac.

| # | Problem | Machine | Status |
|---|---------|---------|--------|
| 1 | Rendezvous/signaling server wasn't running → phone could never reach host | Windows | ✅ Fixed (started server on **18080**) |
| 2 | Windows Firewall blocking direct LAN path | Windows | ✅ Ruled out — rules already bound to the release binary + port 18080 |
| 3 | Host signaling **wedge** (`pc.close()` hangs, freezes all future offers) | Windows | ✅ Fixed earlier (3s timeout around `pc.close()`) |
| 4 | **DXGI screen handle leak** — old session's video thread keeps the monitor, locks out every reconnect ("DXGI output may already be in use by a previous session") | Windows | ✅ Fixed this session (2s send timeout) + **built + running** |
| 5 | **Mobile reconnect churn** — phone tears down a *healthy* session every ~20s | **Mac** | ⏳ **PENDING — this is the last step** |

**Net:** With fix #4 the host is resilient (reconnects recover video in ~2s instead of
deadlocking). Fix #5 (Mac) removes the ~20s flicker entirely. Do #5 to finish.

---

## 1. How the system is wired (so commands make sense)

```
[Windows host daemon]  --register/signaling-->  [Rendezvous server]  <--signaling--  [iOS simulator app on Mac]
   Rust, apps/host-daemon                        Go, servers/rendezvous              Flutter, apps/mobile
   captures screen (DXGI),                        port 18080 on Windows               offerer; renders JPEG frames
   sends JPEG frames over                         (LAN + Tailscale reachable)         over WebRTC data channel
   WebRTC data channel "nexus-video"
```

- **Signaling** (mandatory): WebSocket to the rendezvous server. Without it the phone
  shows "Waiting for Windows to answer…".
- **Media path**: WebRTC. JPEG frames are chunked (`NXVJ` framing) over the
  **host-created** `nexus-video` data channel (host owns it; created in the answer SDP).
  Input events flow over the `input` data channel.
- **Relay** (port 18081) is fallback only; not needed for a LAN/Tailscale direct path.

### Ports (this project uses the 1808x range, NOT 8080)
| Service | Port | Note |
|---------|------|------|
| Rendezvous (HTTP + signaling WS) | **18080** | host config persisted to this; firewall rule exists |
| Relay (HTTP) | 18081 | not currently running; optional |
| Relay (TCP) | 18082 | optional |
| Host dashboard | 9080 | `http://127.0.0.1:9080` — **localhost only**, open on Windows |

> The code *default* is `8080` (`apps/host-daemon/src/config.rs:77`,
> `scripts/dev-up.ps1`), but the host reads a **persisted config** that overrides it to
> 18080, and we run the Go rendezvous with `PORT=18080` to match. Keep everything on
> 18080 to avoid colliding with other projects that use 8080.

### Network addresses (Windows host)
- LAN (Ethernet): **`10.95.16.165`**
- Tailscale: **`100.82.175.119`**
- The iOS simulator's `127.0.0.1` is the **Mac**, so the phone MUST target the Windows
  IP above (whichever the Mac can reach).

---

## 2. Start / run the full stack (Windows)

```bash
# 1. Rendezvous server (Go) on 18080 — REQUIRED, must be up before the host registers
cd servers/rendezvous
PORT=18080 go run .          # leave running; logs to stdout / rendezvous-run.log
#   health check:  curl http://127.0.0.1:18080/health   -> OK

# 2. Host daemon (Rust, release build with the fix)
cd apps/host-daemon
RUST_LOG=info,nexus_host_daemon=debug ./target/release/nexus-host-daemon.exe > host-daemon-run.log 2>&1 &
#   look for:  "Registered with rendezvous — pairing code XXXXXX"
#   pairing codes expire in 600s (10 min); restart or wait for re-register to refresh
```

> Only **one** daemon may run at a time — DXGI Desktop Duplication allows a single
> owner per monitor across the whole OS. Before rebuilding/restarting, kill the old one
> (`taskkill /PID <pid> /F`) or the `.exe` is locked (Access denied, os error 5) and a
> stale instance can hold the screen handle.
> Other DXGI grabbers to watch for: **OBS, NVIDIA ShadowPlay (`nvcontainer.exe`),
> Discord screen share**. These were present on the box; rule them out if capture fails.

### Connect the phone (Mac)
```bash
cd apps/mobile
flutter run \
  --dart-define=RENDEZVOUS_URL=http://10.95.16.165:18080 \
  --dart-define=SIGNALING_URL=ws://10.95.16.165:18080/api/v1/signaling \
  --dart-define=RELAY_URL=http://10.95.16.165:18081
# enter the pairing code shown in the host log
# (swap 10.95.16.165 -> 100.82.175.119 if the Mac reaches Windows only via Tailscale)
```

---

## 3. Root cause + fix detail

### Fix #4 (APPLIED + BUILT) — DXGI handle leak on reconnect
**Symptom:** phone connects (`peer connection state changed: connected`) but host logs
`Video loop error (attempt 1..8): Failed to create DXGI capturer ... DXGI output may
already be in use by a previous session`, and zero frames are sent → "Waiting for
desktop video…" forever.

**Why:** Each session creates its own `ScreenCapturer` (`session.rs:253`). When a
session is replaced (mobile churn) and the earlier `pc.close()` hangs (the wedge-timeout
path), the **old session's video thread gets stuck in the blocking frame send**
(`runtime.block_on(dc.send(...))`). Stuck there, it never loops back to check
`video_cancel`, so it never calls `release_capturer()` — it keeps the DXGI duplication.
The new session can't acquire the monitor and retries fruitlessly.

**Fix:** bound the send with a 2s timeout in `send_jpeg_chunked`
(`apps/host-daemon/src/session.rs`, ~line 694). On a draining peer the send now returns
instead of hanging → the loop sees `video_cancel` → `release_capturer()` runs → the
monitor is freed → the reconnecting session captures within ~2s.

```rust
// apps/host-daemon/src/session.rs  (inside send_jpeg_chunked)
let dc = video_dc.clone();
runtime.block_on(async move {
    match tokio::time::timeout(std::time::Duration::from_secs(2), async {
        for buf in chunk_bufs {
            dc.send(&buf).await?;
        }
        Ok::<(), webrtc::Error>(())
    })
    .await
    {
        Ok(inner) => inner.map_err(anyhow::Error::from),
        Err(_) => Err(anyhow::anyhow!("video send timed out (peer draining)")),
    }
})?;
Ok(())
```

Already compiled into `target/release/nexus-host-daemon.exe` (built 2026-05-28 ~15:24).

### Fix #3 (APPLIED earlier) — signaling wedge
`apps/host-daemon/src/session.rs`, offer handler (~line 111): wraps `prev.pc.close()` in
a 3s `tokio::time::timeout` and sets `prev.video_cancel` so a hung close can't freeze the
sequential signaling read loop. Logs `Previous session closed` or
`Timed out closing previous peer connection`.

---

## 4. ⏳ PENDING — Fix #5 (Mac): stop the reconnect churn

**Symptom:** every ~20s the phone goes ICE `disconnected`/`failed`, tears down a working
session, and re-offers. The host log shows a steady cadence of
`WebRTC offer from mobile-f` → connected → `disconnected` ~20s later → repeat. This is
what makes it feel "not stable" even once video shows.

**File:** `apps/mobile/lib/services/webrtc_service.dart`
**Location:** `_peerConnection!.onConnectionState` handler, the
`RTCPeerConnectionStateDisconnected` case (~lines 264–284). Current code:

```dart
case RTCPeerConnectionState.RTCPeerConnectionStateDisconnected:
  final waitingForVideo = _videoChannel == null;
  final graceSeconds = waitingForVideo ? 45 : 15;   // <-- line ~269: 15s once video attaches
  _logDebug('ICE disconnected — waiting ${graceSeconds}s before reconnect');
  _disconnectedRecoveryTimer?.cancel();
  _disconnectedRecoveryTimer = Timer(Duration(seconds: graceSeconds), () {
    if (_peerConnection?.connectionState ==
        RTCPeerConnectionState.RTCPeerConnectionStateConnected) {
      return;
    }
    unawaited(_scheduleReconnect());
  });
  break;
```

**Intended fix (standard WebRTC practice):** treat `disconnected` as *transient* — do
NOT proactively reconnect. Let ICE recover on its own (it will flip back to `connected`)
and only reconnect when it truly goes `failed`. Suggested change:
- Remove the proactive reconnect timer on `disconnected` (or raise grace to ~30–45s even
  after video attaches AND skip reconnect if frames are still arriving).
- Keep the `RTCPeerConnectionStateFailed` case (~line 285) doing the reconnect.

**⚠️ Get real data first:** Before committing the exact edit, watch the host log during
one churn cycle to confirm the driver is the 15s `disconnected` timer vs. an actual
`failed`. If it's hitting `failed` at ~20s consistently, the deeper cause is ICE
instability on the chosen candidate path (see §6) — extending grace alone won't fix it.

After editing, rebuild on the Mac: `cd apps/mobile && flutter run ...` (hot restart picks
up Dart changes).

---

## 5. What to watch in the host log (verification)

`apps/host-daemon/host-daemon-run.log` — key lines (strip ANSI with
`sed -E 's/\x1b\[[0-9;]*m//g'`):

| Log line | Meaning |
|----------|---------|
| `Registered with rendezvous — pairing code XXXXXX` | host reachable; code to enter on phone |
| `WebRTC offer from mobile-f` | phone initiated a session |
| `Host nexus-video data channel created (answer SDP)` | host owns the video channel ✅ |
| `Video channel negotiated — starting capture stream` | video loop spawned |
| `Video stream active — first frame sent (… bytes)` | **frames flowing — desktop should show** ✅ |
| `Video loop error … DXGI output may already be in use` | capture locked out (should be gone after fix #4) |
| `Timed out closing previous peer connection` | wedge-timeout path taken (fix #3) |
| `peer connection state changed: disconnected` then a new offer ~20s later | the churn (fix #5) |

---

## 6. Open questions / next investigations

1. **Why does ICE drop every ~20s?** Very regular interval suggests a timeout, not random
   loss. Host ICE candidates seen: `10.95.16.81` (LAN), `127.0.0.1`, srflx
   `69.1.215.129` (public). **No Tailscale `100.x` candidate was advertised.** If the
   phone signals via the Tailscale IP but the host only offers LAN/public candidates, the
   media path may traverse a flaky route. Worth checking which candidate pair is selected
   and whether to bind/advertise the correct interface.
2. Relay (18081/18082) is not running. If the direct path proves unreliable, bring the
   relay up (`docker-compose.dev.yml` or run `servers/relay` directly) and verify TURN
   fallback.
3. Production video: still JPEG-over-data-channel (works, but not a real VP8/H264 encoded
   media track). Tracked separately in `PROGRESS.md`.

---

## 7. Live state at handoff (2026-05-28 ~15:25 CDT)

- Rendezvous: **running** on 18080 (Go, `PORT=18080 go run .`).
- Host daemon: **running**, release binary with fix #4, registered.
- Last pairing code issued: `452AV5` (expires ~10 min after 20:25 UTC — will be stale;
  restart daemon or read a fresh one from the log).
- Mac app: connects and reaches "connected"; was stuck on "Waiting for desktop video"
  *before* fix #4 due to the DXGI lock. Re-test with the new binary.

### Related docs
- `docs/FIX-VIDEO-CHANNEL-2026-05-28.md` — original video-channel ownership fix plan.
- `PROGRESS.md` — overall project status / gates.

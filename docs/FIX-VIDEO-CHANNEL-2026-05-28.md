# Nexus Remote — Video Channel Black-Screen: Complete Fix Plan

> **For agentic workers / IDEs:** This document is a self-contained runbook. Apply the code exactly as written, on the exact file paths given, then run the Windows and Mac sections in order. Every code block shows the **final** state of the region (what the file should look like *after* the fix). Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the iPhone/Android client display live desktop video instead of a permanent "Waiting for desktop video…" black screen, and keep the session alive past the reconnect window.

**Architecture:** Move ownership of the `nexus-video` WebRTC data channel from the **mobile offerer** to the **Windows host answerer**. The host creates the channel *before* `create_answer()`, so it is embedded in the SDP **answer** and delivered to mobile via `onDataChannel` the instant the answer is applied — eliminating the slow, race-prone in-band SCTP negotiation that previously missed the mobile reconnect window. Supporting changes keep the DXGI capturer alive across monitor switches and make the Windows build compile.

**Tech Stack:** Rust (`webrtc` crate) host daemon · Flutter (`flutter_webrtc`) mobile client · Go rendezvous/relay (unchanged) · JPEG-over-SCTP frame transport with optional `NXVJ` chunking.

**Companion document:** [`docs/INCIDENT-VIDEO-CHANNEL-2026-05-28.md`](INCIDENT-VIDEO-CHANNEL-2026-05-28.md) (root-cause analysis).

---

## 0. CRITICAL: Current Repository State — Read This First

> **✅ DONE (2026-05-28): Local reconciliation complete.** The complete fix is committed as **`d546b2a`** and merged with origin's partial commit as merge commit **`1b1ae44`** on branch `cursor/cloud-agent-1779903497182-tu0dl`. Conflicts in `session.rs` and `webrtc_service.dart` were resolved by keeping the local superset (`--ours`); no conflict markers remain. **`git push` is still PENDING** (awaiting confirmation) — until pushed, the Mac cannot pull this. See Section 5 for status of each step.

The fix was originally **written in the Windows working tree but uncommitted**, while `origin` had a **weaker, partial** version of the same fix. A blind `git pull` would have conflicted with (and risked discarding) the more complete local work — which is why it was committed first, then merged.

| Location | Commit | Has the fix? | Notes |
|----------|--------|--------------|-------|
| Local branch `HEAD` (after reconcile) | `1b1ae44` (merge) → `d546b2a` (fix) | **YES — complete** | All 6 files. This is the source of truth. **Not yet pushed.** |
| `origin/cursor/cloud-agent-1779903497182-tu0dl` | `9e1eadb` | **Partial only** | Host video channel (no dup-guard, no monitor-switch reinit) + mobile channel removal (no 45s grace). Superseded by the merge. |
| Previous local `HEAD` (pre-reconcile) | `d33c8c8` | No | Common merge base. |
| `origin/main` | — | No | Fix not yet merged to main (see Step 5.6). |

**The fix commit `d546b2a` is a strict superset of `origin`'s commit `9e1eadb`.** The merge kept the local superset for both overlapping files, so nothing from origin was lost (origin's content was already contained in the superset).

### Files changed by the complete fix (6 total)

| # | File | Layer | Purpose |
|---|------|-------|---------|
| 1 | `apps/host-daemon/src/session.rs` | Windows host | Create `nexus-video` in answer SDP; dedupe guard; monitor-switch capturer reinit |
| 2 | `apps/mobile/lib/services/webrtc_service.dart` | Mac/mobile | Stop creating `nexus-video`; extend reconnect grace 15s→45s while awaiting video |
| 3 | `apps/host-daemon/src/capture.rs` | Windows host | `select_monitor` re-opens DXGI instead of nulling it; add `is_capturer_initialized()` |
| 4 | `apps/host-daemon/src/session_control.rs` | Windows host | `unsafe impl Send/Sync` so the capturer can move into the video thread |
| 5 | `apps/host-daemon/src/input.rs` | Windows host | `HWND` arg as `isize` (windows-rs type fix) |
| 6 | `apps/host-daemon/src/window_list.rs` | Windows host | `HWND(hwnd)` constructor (windows-rs type fix) |

---

## 1. Why This Works (One Paragraph)

In the original design the **mobile offerer** created both `input` and `nexus-video` data channels before `createOffer()`. Offerer-created channels are negotiated **in-band over SCTP**, which only happens *after* DTLS/ICE is fully up — asynchronously, often several seconds late on Windows hosts with multiple NICs and on the iOS Simulator. The host's `on_data_channel` for `nexus-video` therefore fired late or never, so the capture loop never started, and the mobile client's 15-second ICE-disconnect timer tore the session down first → endless reconnect loop, permanent black screen. **The fix:** the host (answerer) creates `nexus-video` itself, *before* building the answer. The channel is then carried in the **answer SDP** and the mobile client receives it via `onDataChannel` immediately on `setRemoteDescription(answer)` — no second SCTP round trip, no race. The mobile client only needs to *receive* the channel (which it already does at [`webrtc_service.dart:239`](../apps/mobile/lib/services/webrtc_service.dart)).

---

## 2. The Complete Fix — File by File

> If you are on the **Windows machine that already has these changes** in its working tree, skip to **Section 3** (build & verify). The blocks below are for applying to a **clean checkout** or the **Mac**, and for review.

### Task 1 — `apps/host-daemon/src/session.rs` (Windows host, core)

**File:** `apps/host-daemon/src/session.rs`

#### Step 1.1 — Ensure the `RTCDataChannelInit` import exists

- [ ] Confirm this line is present in the `use webrtc::...` block (~line 17). Add it if missing:

```rust
use webrtc::data_channel::data_channel_init::RTCDataChannelInit;
```

All other symbols used below (`anyhow::Context`, `std::sync::atomic::Ordering`, `tracing::{debug, info, warn}`) are already imported at the top of the file.

#### Step 1.2 — Add a "video loop started" guard flag

Inside `async fn start_session(...)` (starts ~line 155), find the existing line:

```rust
    let video_cancel = Arc::new(AtomicBool::new(false));
```

- [ ] Add the guard immediately after it:

```rust
    let video_cancel = Arc::new(AtomicBool::new(false));
    let video_loop_started = Arc::new(AtomicBool::new(false));
```

#### Step 1.3 — Clone the guard + cancel handles for the data-channel closure

Find the block that clones handles before `pc.on_data_channel(...)`:

```rust
    let session_control_video = session_control.clone();
    let runtime = tokio::runtime::Handle::current();
    let pc_for_dc = pc.clone();
```

- [ ] Add two clones after `let pc_for_dc = pc.clone();`:

```rust
    let session_control_video = session_control.clone();
    let runtime = tokio::runtime::Handle::current();
    let pc_for_dc = pc.clone();
    let video_cancel_for_dc = video_cancel.clone();
    let video_loop_started_for_dc = video_loop_started.clone();
```

#### Step 1.4 — Inside the `on_data_channel` closure, log the label and re-clone guards per event

Find the start of the closure body:

```rust
    pc.on_data_channel(Box::new(move |dc| {
        let label = dc.label().to_string();
        let input_for_dc = input_for_dc.clone();
```

- [ ] Make it read (adds the log line + two clones):

```rust
    pc.on_data_channel(Box::new(move |dc| {
        let label = dc.label().to_string();
        info!("Remote data channel received: {label}");
        let video_cancel_loop = video_cancel_for_dc.clone();
        let input_for_dc = input_for_dc.clone();
        let dc_for_reply = dc.clone();
        let session_control_video = session_control_video.clone();
        let pc_for_video = pc_for_dc.clone();
        let runtime = runtime.clone();
        let video_loop_started = video_loop_started_for_dc.clone();
        Box::pin(async move {
```

#### Step 1.5 — Replace the legacy `nexus-video` branch with the guarded helper call

Find the `else if label == "nexus-video"` branch (it currently inlines `std::thread::spawn(...)`). Replace the **entire** branch body with the guarded helper:

```rust
            } else if label == "nexus-video" {
                // Legacy mobile clients created this channel in the offer; prefer the
                // host-created channel in the answer when both exist.
                start_video_stream(
                    &video_loop_started,
                    session_control_video,
                    dc,
                    pc_for_video,
                    runtime,
                    input_for_dc,
                    video_cancel_loop,
                );
            }
```

#### Step 1.6 — Create the host-owned `nexus-video` channel BEFORE `create_answer()`

This is the heart of the fix. Find:

```rust
    pc.set_remote_description(offer).await?;

    let answer = pc.create_answer(None).await?;
    pc.set_local_description(answer.clone()).await?;
```

- [ ] Insert the channel-creation + stream-start block **between** `set_remote_description` and `create_answer`:

```rust
    pc.set_remote_description(offer).await?;

    // Host sends video — create the channel in the answer SDP so mobile receives it
    // via onDataChannel as soon as the answer is applied (before in-band SCTP
    // negotiation for a second offerer-created channel can stall or miss the
    // 15s mobile ICE-disconnected reconnect window).
    let host_video_dc = pc
        .create_data_channel(
            "nexus-video",
            Some(RTCDataChannelInit {
                ordered: Some(true),
                ..Default::default()
            }),
        )
        .await
        .context("Failed to create nexus-video data channel")?;
    info!("Host nexus-video data channel created (answer SDP)");
    start_video_stream(
        &video_loop_started,
        session_control.clone(),
        host_video_dc,
        pc.clone(),
        tokio::runtime::Handle::current(),
        input.clone(),
        video_cancel.clone(),
    );

    let answer = pc.create_answer(None).await?;
    pc.set_local_description(answer.clone()).await?;
```

#### Step 1.7 — Add the `start_video_stream` helper function

- [ ] Add this free function immediately **after** the closing brace of `async fn start_session(...)` (i.e., just before the existing `run_video_loop_with_restart` doc comment, ~line 406):

```rust
/// Spawn the capture/send thread once per session (guards against duplicate
/// channels when legacy mobile clients also offer `nexus-video`).
fn start_video_stream(
    video_loop_started: &Arc<AtomicBool>,
    session_control: Arc<StdMutex<SessionControl>>,
    video_dc: Arc<webrtc::data_channel::RTCDataChannel>,
    pc: Arc<RTCPeerConnection>,
    runtime: tokio::runtime::Handle,
    input: Arc<Mutex<InputHandler>>,
    video_cancel: Arc<AtomicBool>,
) {
    if video_loop_started.swap(true, Ordering::SeqCst) {
        debug!("Video stream already started — ignoring duplicate nexus-video channel");
        return;
    }
    info!("Video channel negotiated — starting capture stream");
    std::thread::spawn(move || {
        run_video_loop_with_restart(
            session_control,
            video_dc,
            pc,
            runtime,
            input,
            video_cancel,
        );
    });
}
```

> **Note:** `swap(true, ...)` atomically reads-and-sets. The first caller (host channel) sees `false` and starts the loop; any later legacy mobile-offered channel sees `true` and is ignored. This prevents two capture loops fighting over DXGI.

#### Step 1.8 — Add monitor-switch capturer reinit inside `stream_video_loop`

Inside `fn stream_video_loop(...)`, find where `frame_delay` is computed, just before the capture call:

```rust
        let frame_delay = std::time::Duration::from_millis(1000 / fps as u64);

        let frame_result = session_control
            .lock()
            .unwrap()
```

- [ ] Insert a pre-capture reinit guard between `frame_delay` and `let frame_result`:

```rust
        let frame_delay = std::time::Duration::from_millis(1000 / fps as u64);

        {
            let mut guard = session_control.lock().unwrap();
            if !guard.capturer_mut().is_capturer_initialized() {
                if let Err(e) = guard.capturer_mut().initialize() {
                    warn!("Capturer reinitialize before capture failed: {e:#}");
                } else {
                    consecutive_capture_errors = 0;
                }
            }
        }

        let frame_result = session_control
            .lock()
            .unwrap()
```

- [ ] Then find the `Err(e) => {` arm that handles capture failures (it begins with `consecutive_capture_errors += 1;`). Insert the "Capturer not initialized" recovery at the **top** of that arm:

```rust
            Err(e) => {
                let err_msg = format!("{e:#}");
                if err_msg.contains("Capturer not initialized") {
                    if let Ok(mut guard) = session_control.lock() {
                        if let Err(init_err) = guard.capturer_mut().initialize() {
                            warn!("Capturer reinitialize after monitor switch failed: {init_err:#}");
                        } else {
                            consecutive_capture_errors = 0;
                        }
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    continue;
                }
                consecutive_capture_errors += 1;
```

---

### Task 2 — `apps/mobile/lib/services/webrtc_service.dart` (Mac/mobile, core)

**File:** `apps/mobile/lib/services/webrtc_service.dart`

#### Step 2.1 — Stop creating the `nexus-video` channel on the offerer

Find the channel-creation block inside the offer setup (~line 308), after `_wireDataChannel(_dataChannel!);`:

```dart
      _wireDataChannel(_dataChannel!);

      _videoChannel = await _peerConnection!.createDataChannel(
        'nexus-video',
        RTCDataChannelInit()..ordered = true,
      );
      _attachVideoChannel(_videoChannel!);

      final offer = await _peerConnection!.createOffer({
```

- [ ] Replace the `_videoChannel = ...` + `_attachVideoChannel(...)` lines with an explanatory comment (do **not** delete `_wireDataChannel` or `createOffer`):

```dart
      _wireDataChannel(_dataChannel!);

      // nexus-video is created by the Windows host in its SDP answer — do not
      // create it here or SCTP in-band negotiation can miss the mobile reconnect
      // window and leave the session stuck on "Waiting for desktop video…".

      final offer = await _peerConnection!.createOffer({
```

> The host-created channel arrives via the existing `onDataChannel` handler (~line 239) which calls `_attachVideoChannel(channel)` when `channel.label == 'nexus-video'`. No new receive code is needed.

#### Step 2.2 — Extend the ICE-disconnect reconnect grace while awaiting first video

Find the `RTCPeerConnectionStateDisconnected` case (~line 264):

```dart
          case RTCPeerConnectionState.RTCPeerConnectionStateDisconnected:
            _logDebug('ICE disconnected — waiting 15s before reconnect');
            // ICE Disconnected is often transient (idle screen, brief packet
            // loss). Don't tear down immediately — give ICE 15s to recover.
            _disconnectedRecoveryTimer?.cancel();
            _disconnectedRecoveryTimer = Timer(
              const Duration(seconds: 15),
              () {
```

- [ ] Replace the fixed 15s with a conditional 45s-while-awaiting-video grace:

```dart
          case RTCPeerConnectionState.RTCPeerConnectionStateDisconnected:
            // ICE Disconnected is often transient. While waiting for the host's
            // nexus-video data channel (delivered in the answer SDP), allow extra
            // time before tearing down and reconnecting.
            final waitingForVideo = _videoChannel == null;
            final graceSeconds = waitingForVideo ? 45 : 15;
            _logDebug(
              'ICE disconnected — waiting ${graceSeconds}s before reconnect',
            );
            _disconnectedRecoveryTimer?.cancel();
            _disconnectedRecoveryTimer = Timer(
              Duration(seconds: graceSeconds),
              () {
```

> Note `Duration(seconds: graceSeconds)` is **not** `const` (it now takes a variable). Leaving `const` here is a compile error.

---

### Task 3 — `apps/host-daemon/src/capture.rs` (Windows host, supporting)

**File:** `apps/host-daemon/src/capture.rs`

#### Step 3.1 — Make `select_monitor` re-open DXGI instead of nulling the capturer

Find `pub fn select_monitor(&mut self, index: usize) -> Result<()>` (~line 245). The current body sets `self.capturer = None`, which leaves the video thread capturing against a torn-down handle (`Capturer not initialized` ×30). Replace the post-validation body:

```rust
    pub fn select_monitor(&mut self, index: usize) -> Result<()> {
        if index >= self.monitors.len() {
            anyhow::bail!("Invalid monitor index: {}", index);
        }

        if self.selected_monitor == index && self.capturer.is_some() {
            return Ok(());
        }

        self.selected_monitor = index;
        info!("Selected monitor {} for capture", index);
        // Re-open DXGI immediately so the video thread never sees a torn-down
        // capturer while still trying to capture frames.
        self.initialize()
    }
```

#### Step 3.2 — Make `initialize` borrow-safe (no held `&self.monitors` borrow across `release_capturer`)

Find the Windows `pub fn initialize(&mut self) -> Result<()>` (the `#[cfg(target_os = "windows")]` one, ~line 270). Replace its body:

```rust
    #[cfg(target_os = "windows")]
    pub fn initialize(&mut self) -> Result<()> {
        let (monitor_index, width, height) = {
            let monitor = &self.monitors[self.selected_monitor];
            (self.selected_monitor, monitor.width, monitor.height)
        };

        // Release any previous handle before opening a new duplication session.
        self.release_capturer();

        // Initialize DXGI Desktop Duplication
        self.capturer = Some(DxgiCapturer::new(monitor_index)?);

        info!(
            "DXGI capturer initialized for monitor {} ({}x{})",
            monitor_index, width, height
        );

        Ok(())
    }
```

#### Step 3.3 — Add `is_capturer_initialized`

Find the end of `pub fn capture(&mut self)` (the line `capturer.capture()` ~line 304). Add the accessor after it:

```rust
        capturer.capture()
    }

    pub fn is_capturer_initialized(&self) -> bool {
        self.capturer.is_some()
    }
```

---

### Task 4 — `apps/host-daemon/src/session_control.rs` (Windows host, compile)

**File:** `apps/host-daemon/src/session_control.rs`

The capturer is moved into a `std::thread::spawn` in the video loop; `SessionControl` holds a DXGI handle that is not auto-`Send`. Assert it explicitly.

- [ ] Append to the **end of the file** (after the closing brace of `fn bandwidth_quality_factor`):

```rust

unsafe impl Send for SessionControl {}
unsafe impl Sync for SessionControl {}
```

> **Safety note:** This is sound here because `SessionControl` is only ever accessed behind an `Arc<std::sync::Mutex<…>>`, so all access is serialized. Do not add unsynchronized access paths.

---

### Task 5 — `apps/host-daemon/src/input.rs` (Windows host, compile)

**File:** `apps/host-daemon/src/input.rs`

The `windows` crate's `HWND` wraps an `isize` on this version. Find the `"focus_window"` handler (~line 364):

```rust
            "focus_window" => {
                let hwnd = value["hwnd"].as_i64().unwrap_or(0);
                if hwnd != 0 {
                    crate::window_list::focus_window(hwnd)?;
                }
                Ok(None)
            }
```

- [ ] Cast the `i64` to `isize` to match `focus_window`'s signature:

```rust
                    crate::window_list::focus_window(hwnd as isize)?;
```

---

### Task 6 — `apps/host-daemon/src/window_list.rs` (Windows host, compile)

**File:** `apps/host-daemon/src/window_list.rs`

Find `pub fn focus_window(hwnd: isize) -> Result<()>` (~line 79):

```rust
    unsafe {
        let target = HWND(hwnd as *mut std::ffi::c_void);
        let _ = ShowWindow(target, SW_RESTORE);
```

- [ ] Construct `HWND` directly from the `isize` (matches the windows-rs version in use):

```rust
    unsafe {
        let target = HWND(hwnd);
        let _ = ShowWindow(target, SW_RESTORE);
```

> **If your local `windows` crate version expects `*mut c_void`** (newer windows-rs), keep `HWND(hwnd as *mut std::ffi::c_void)` in Task 6 **and** revert Task 5 to pass the pointer form. Tasks 5+6 must agree with each other and with your `Cargo.lock` `windows`/`windows-sys` version. Verify by running `cargo build` (Section 3) — a type mismatch here is the only place these two files can break the build.

---

## 3. Windows Host — Build, Run, Verify

> Run on the **Windows machine** (host LAN IP `10.95.16.165` in the incident). Requires Visual Studio Build Tools 2022 (C++ workload) + Windows 10 SDK.

- [ ] **Step 3.1 — Build (catches all compile fixes in Tasks 1, 3–6):**

```powershell
cd apps\host-daemon
cargo build --release
```
Expected: `Finished release [optimized] target(s)`. If it fails on `HWND`, see the Task 6 note.

- [ ] **Step 3.2 — Lint (optional but recommended):**

```powershell
cargo clippy -- -D warnings
```

- [ ] **Step 3.3 — Stop any running daemon, then run with debug logging:**

```powershell
$env:RUST_LOG="nexus_host_daemon=debug,webrtc=info"; cargo run --release
```

- [ ] **Step 3.4 — Note the pairing code** printed at startup:

```
Host daemon ready — pairing code: XXXXXX
```
Also reachable at the dashboard `http://127.0.0.1:9080`.

- [ ] **Step 3.5 — After the mobile client connects (Section 4), confirm these log lines appear in order**, within ~5s of ICE connecting:

```
INFO  Remote data channel received: input
INFO  Host nexus-video data channel created (answer SDP)
INFO  Video channel negotiated — starting capture stream
INFO  Video stream active — first frame sent (… bytes, …px max)
```

If you see `Video stream already started — ignoring duplicate nexus-video channel` that is **fine** — it means a legacy mobile also offered the channel and the guard worked.

---

## 4. Mac / Mobile — Pull, Build, Run, Verify

> Run on the **Mac** driving the iOS Simulator. The Mac must end up on the **same commit** the Windows host built from (Section 5 puts the complete fix on the branch).

- [ ] **Step 4.1 — Sync the branch carrying the fix** (after Section 5 has been run + pushed from Windows):

```bash
cd nexus-remote
git fetch origin
git checkout cursor/cloud-agent-1779903497182-tu0dl
git pull
```

- [ ] **Step 4.2 — Confirm the fix is present** (both must print a line):

```bash
grep -n "nexus-video is created by the Windows host" apps/mobile/lib/services/webrtc_service.dart
grep -n "waitingForVideo ? 45 : 15" apps/mobile/lib/services/webrtc_service.dart
```
Expected: one match each. (The first proves the offerer-side creation was removed; the second proves the 45s grace.)

- [ ] **Step 4.3 — Clean rebuild Flutter** (a hot reload will NOT pick up WebRTC wiring changes):

```bash
cd apps/mobile
flutter clean
flutter pub get
flutter analyze
```

- [ ] **Step 4.4 — Launch on the simulator** pointed at the host LAN IP:

```bash
./scripts/run-ios-simulator.sh 10.95.16.165
```
(If that script is unavailable: `flutter run` and ensure the app's rendezvous/host target is `10.95.16.165`.)

- [ ] **Step 4.5 — Force a FULL restart, not hot reload:** in the `flutter run` console press **`R`** (capital R). Lowercase `r` (hot reload) is insufficient.

- [ ] **Step 4.6 — Connect:**
  1. On the sim, disconnect any existing session.
  2. Enter the host's current pairing code (from Section 3.4 / dashboard `http://127.0.0.1:9080`).
  3. Wait 5–10 seconds.

- [ ] **Step 4.7 — Confirm mobile debug logs:**

```
nexus-video channel attached (open)
first JPEG frame (… bytes)
```

---

## 5. Git Reconciliation (Run on Windows, Once)

> **STATUS (2026-05-28):** Steps 5.1–5.4 **DONE**. Fix committed as `d546b2a`; merged with origin as `1b1ae44` (conflicts resolved `--ours`, no markers remain); `cargo check` passed clean (exit 0, 11.5s, only pre-existing dead-code warnings). **Step 5.5 (push) and 5.6 (PR to main) are PENDING confirmation.**

> The local working tree (complete fix) and `origin`'s `9e1eadb` (partial fix) both touch `session.rs` and `webrtc_service.dart`. This sequence commits the complete local fix and resolves the overlap by **keeping local** (the superset), losing nothing. **Review the diff before pushing.**

- [x] **Step 5.1 — Sanity check state:** ✅ done

```powershell
cd D:\nexus-remote-main\nexus-remote-main
git status
git log --oneline -3
git log --oneline -3 origin/cursor/cloud-agent-1779903497182-tu0dl
```

- [x] **Step 5.2 — Commit the complete working-tree fix:** ✅ done → commit `d546b2a`

```powershell
git add apps/host-daemon/src/session.rs `
        apps/host-daemon/src/capture.rs `
        apps/host-daemon/src/session_control.rs `
        apps/host-daemon/src/input.rs `
        apps/host-daemon/src/window_list.rs `
        apps/mobile/lib/services/webrtc_service.dart
git commit -m "fix(video): host-owned nexus-video channel + monitor-switch reinit + 45s mobile grace"
```

- [x] **Step 5.3 — Merge origin's partial commit, keeping local for the two overlapping files:** ✅ done → merge `1b1ae44` (both files resolved `--ours`, verified no conflict markers)

```powershell
git merge origin/cursor/cloud-agent-1779903497182-tu0dl
# If (and only if) merge reports conflicts in these two files:
git checkout --ours apps/host-daemon/src/session.rs apps/mobile/lib/services/webrtc_service.dart
git add apps/host-daemon/src/session.rs apps/mobile/lib/services/webrtc_service.dart
git commit --no-edit
```
> `--ours` keeps the local (superset) version — correct here, because the local commit already contains everything `9e1eadb` does, plus the dedupe guard, monitor-switch reinit, and 45s grace.

- [x] **Step 5.4 — Rebuild to confirm the merged tree still compiles:** ✅ `cargo check` passed (exit 0, 11.5s; 40 pre-existing warnings, 0 errors). Still run `cargo build --release` (Section 3) for the deployable binary.

```powershell
cd apps\host-daemon; cargo build --release; cd ..\..
```

- [ ] **Step 5.5 — Review, then push** (shared state — confirm the diff first):

```powershell
git log --oneline -5
git diff origin/cursor/cloud-agent-1779903497182-tu0dl..HEAD --stat
git push origin cursor/cloud-agent-1779903497182-tu0dl
```

- [ ] **Step 5.6 — (Optional) Promote to `main`** via PR once both platforms verify, satisfying incident success-criterion "fix merged to `main` and both platforms deploy from same commit":

```powershell
gh pr create --base main --head cursor/cloud-agent-1779903497182-tu0dl `
  --title "fix(video): host-owned nexus-video channel resolves black-screen" `
  --body "Resolves INC-VIDEO-2026-05-28. Host creates nexus-video in answer SDP; mobile receives via onDataChannel; +45s reconnect grace; monitor-switch capturer reinit; Windows HWND build fixes."
```

---

## 6. End-to-End Success Criteria (Close the Incident)

- [ ] Host logs `Host nexus-video data channel created (answer SDP)` then `first frame sent` within ~5s of ICE connected.
- [ ] iPhone/Android client displays **live desktop** (black screen + spinner replaced by the desktop image).
- [ ] Session stays **active > 2 minutes** with no reconnect loop (dashboard session history not cycling every ~15–55s).
- [ ] Touch / trackpad / keyboard input actuates the host desktop.
- [ ] Switching monitors on the host keeps video flowing (no permanent `Capturer not initialized`).
- [ ] Both platforms run the **same commit**; fix merged toward `main`.

---

## 7. Troubleshooting (If Still Failing)

Capture host logs from `WebRTC offer from mobile-…` through the next 30 seconds and match against:

| Symptom in host log | Cause | Action |
|---------------------|-------|--------|
| No `Host nexus-video data channel created` line | Task 1.6 not applied / built | Re-check Section 2 Task 1, rebuild (3.1) |
| `Capture frame failed` repeatedly | DXGI contention | Close OBS / Game Bar / ShadowPlay / other capture apps |
| `Capturer not initialized` (after Task 3 + 1.8) | Monitor-switch reinit not applied | Re-check Task 3.1 and Task 1.8 |
| `Video frame send failed` | SCTP message too large | Confirm NXVJ chunking present (host commit `2df7593`); mobile reassembles in `_handleVideoBinary` |
| Sessions still cycle every ~15–55s | Mobile still on old build | Mac: redo Section 4 (clean rebuild + capital `R`); confirm Step 4.2 greps match |
| Mobile shows video then drops on idle | 45s grace not applied | Re-check Task 2.2; confirm `Duration(seconds: graceSeconds)` is non-`const` |
| Build fails on `HWND` | windows-rs version mismatch | See Task 6 note; make Tasks 5 + 6 agree with `Cargo.lock` |

**Harmless warnings (NOT the bug):** `could not listen udp 169.254.x.x (os error 10049)` (stale link-local NIC) and `failed to resolve stun host … No available ipv6 IP address` (no IPv6 for STUN). ICE still reaches `connected` on the LAN path.

---

## 8. One-Sentence Summary

Move `nexus-video` data-channel ownership from the mobile offerer to the Windows host answerer (created before `create_answer()` so it rides the answer SDP and is received instantly via `onDataChannel`), add a dedupe guard and monitor-switch capturer reinit on the host, extend the mobile reconnect grace to 45s while awaiting first video, and apply the Windows `HWND`/`Send` build fixes — then commit the superset over `origin`'s partial fix and deploy the same commit to both Windows and Mac.

---

*Plan generated 2026-05-28 for Nexus Remote · companion to INC-VIDEO-2026-05-28.*

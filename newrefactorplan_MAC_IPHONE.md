# Nexus Remote — Mac Host + iPhone Client Bring-Up Plan

**Document ID:** REFACTOR-MAC-IPHONE-2026-06-03
**Status:** Approved design — ready to implement
**Supersedes (targeting only):** `newrefactorplan_MACPROGRESS.md` (REFACTOR-VIDEO-2026-05-28)
**Author:** Generated for Nexus Remote, 03 June 2026

> ## ⚠️ FOLLOW THIS DOCUMENT VERBATIM
>
> This plan **retargets** the H.264-track + TURN rewrite so the **host is THIS
> Mac** and the **client is an iPhone** — instead of the original Windows-host /
> Android-client target. The video/TURN architecture is unchanged and correct;
> what changes is the *platform layer* of the host (capture, input, encoder pick,
> OS label) plus the run/verify steps, which were all written for Windows.
>
> **Do the phases in the exact order written. Do not skip a phase. Do not start a
> phase until the previous phase's VERIFICATION GATE passes.** Tick a checkbox
> only when done AND verified. If a gate fails, STOP and fix before continuing.
>
> **Phases:** **A** toolchain+servers · **B** capture · **C** input · **D**
> encoder+run · **E** iPhone bring-up · **F** end-to-end · **G** package macOS host
> (Program #1) · **H** install iPhone app (Program #2) · **I** scale to iPhone
> screen · **J** seamless app/window switching · **K** voice-to-text · **L** NetBird
> remote mesh · **M** seamless host setup (menu-bar + 1-launch + QR/mDNS) · **N**
> client onboarding + navigation. Host (producer) is built before client (consumer)
> so the iPhone never waits on a track that does not exist.
>
> **Strict order for the core is A→B→C→D→E→F.** After **Gate F** passes, do the
> feature + setup phases — **I** (scaling), **J** (app switching), **K** (voice),
> **L** (NetBird remote), **M** (host menu-bar + onboarding), **N** (iPhone
> onboarding) — in any sensible order, then **package + install LAST (G, H)** once
> the features you want are in. (G/H are lettered early but run last — see §0.3.)
> Never ship a build that hasn't passed Gate F.
>
> **We ship BOTH programs with ZERO paid services** (see §0.0). The custom Nexus app
> stays the engine; **RustDesk** contributes capture/encode *patterns* only
> (`vendor/rustdesk` submodule + `scrap`, per `docs/5-TECH-ARCHITECTURE.md`) and
> **NetBird** is the free self-hosted WireGuard mesh for remote reach. Free Apple-ID
> sideload installs the iPhone app; the macOS host runs locally ad-hoc-signed.
> TestFlight + notarization are the **only** optional paid extras.

---

## 0.0 Operating principle — ZERO paid services (cost ledger)

**Hard rule: this system relies on no paid service.** Every runtime and build
dependency is self-hosted or free/open-source. This is a constraint, not a
preference — if a step below seems to need a paid account, there is a free path and
it is the default.

| Concern | Choice | Cost |
|---------|--------|------|
| Remote-desktop engine | **custom Nexus app**, bootstrapped from **RustDesk patterns** (`vendor/rustdesk` submodule + `scrap` crate — *capture/encode patterns only*, see `docs/5-TECH-ARCHITECTURE.md`) | free / OSS |
| Screen capture | `scrap` (RustDesk-compatible) → macOS CGDisplayStream | free |
| Video encode | ffmpeg `h264_videotoolbox` (already on this Mac) | free |
| Signaling / pairing | self-hosted Go `rendezvous` | free |
| TURN **and STUN** | self-hosted Go `relay` (pion/turn) — serves STUN too, so **no third-party STUN** | free |
| Remote connectivity (off-LAN) | **NetBird** self-hosted WireGuard mesh (or NetBird free tier) — Phase L | free / OSS |
| macOS host install | run locally, ad-hoc-signed (`codesign -s -`) — Phase G | free |
| iPhone install | **free Apple-ID development provisioning** (Xcode sideload, 7-day re-sign) — Phase H | free |
| Voice → text | **iOS on-device Speech** (`SFSpeechRecognizer` via `speech_to_text`, `onDevice: true`) — Phase K | free |

**The only optional cost — explicitly NOT on the default path:** an Apple Developer
Program membership ($99/yr) is needed *only if* you later (a) distribute the iPhone
app via **TestFlight** instead of free sideload, or (b) **notarize** the macOS host
for other Macs. Both are marked **OPTIONAL (paid)** where they appear. Personal use
on your own devices = **$0**.

> Consequence baked into the phases below: the ICE config **self-hosts STUN**
> (`stun:<host>:3478` on the `relay`) instead of `stun.l.google.com`, and remote
> reach is a **NetBird mesh**, never a paid VPS or public cloud.

---

## 0. Why this retarget (read first)

The latest plan (`newrefactorplan_MACPROGRESS.md`) assumed a **Windows host**
(`D:\nexus-remote-main`, DXGI capture, `SendInput`, NVENC, Windows Firewall) and
a **Flutter client on Mac targeting the simulator/Android**. We are flipping the
host to **macOS** so the entire system runs against the machine in front of us,
with the iPhone as the remote control.

What that costs us — the host's platform layer is currently **Windows-only or
stubbed** on macOS. Concretely, every one of these is a real gap found in the
tree today:

| Area | File / line | macOS state today | Needed |
|------|-------------|-------------------|--------|
| Screen capture | `apps/host-daemon/src/capture.rs:487` `GenericCapturer` | **Black 1920×1080 stub** (`vec![0u8; …]`) | Real macOS capture |
| Monitor list | `capture.rs:211` `enumerate_monitors` (non-win) | Hardcoded single 1920×1080 | Real `CGDisplay` list |
| Mouse/keyboard inject | `apps/host-daemon/src/input.rs:443–808` (non-win) | **All no-op stubs** (`debug!("… [stub]")`) | Real `CGEvent` inject |
| Encoder pick | `apps/host-daemon/src/encoder.rs:267` | `[nvenc, qsv, amf, libx264]` → falls to **software libx264** | Add `h264_videotoolbox` |
| OS label to client | `apps/host-daemon/src/network.rs:671` | Hardcoded `"platform": "windows"` | Report `"macos"` |
| Rust toolchain | shell | `rustup` present, **no default toolchain** | `rustup default stable` |

What we get for free (already done / already cross-platform — **do not redo**):

- **Phase 0 TURN server** (Go, `servers/relay`) is implemented and was verified on
  this Mac (allocation created). Re-verify with the Mac LAN IP — see Phase A.
- **Phase 2 mobile** (recvonly transceiver, `RTCVideoView`, TURN creds, JPEG
  plumbing deleted) is done and `flutter analyze` / `flutter test` passed.
- **iOS permissions** already in `apps/mobile/ios/Runner/Info.plist`:
  `NSLocalNetworkUsageDescription`, `NSBonjourServices`, `NSAllowsLocalNetworking`,
  camera/mic descriptions — LAN access to a physical iPhone is pre-wired.
- **`DevicePlatform` enum** (`apps/mobile/lib/models/device.dart:70`) already has
  a `macos` variant + `fromString` mapping — the client can render a Mac host.
- `scrap` (capture crate) is already a dependency and **builds on macOS**; it is
  just not wired on the non-Windows path yet.
- `ffmpeg` on this Mac is **8.1.1 with `h264_videotoolbox`** (hardware) **and**
  `libx264` (software) — the encoder has both a fast path and a fallback.

---

## 0.1 This machine — recorded facts (probed 2026-06-03)

Use these literal values everywhere below.

| Fact | Value |
|------|-------|
| OS | macOS 26.4.1 (build 25E253), Apple Silicon (`arm64`) |
| **`<MAC_LAN_IP>`** | **`10.95.160.3`** (interface `en1`) for physical iPhone/TestFlight pairing on current Wi-Fi |
| Ethernet IP | `10.95.16.81` (`en0`) — reachable from the Mac, but current physical iPhone/TestFlight cannot reach it |
| Rust | `rustup` at `/opt/homebrew/bin/rustup`, **no default toolchain yet** |
| Go | `go1.26.3 darwin/arm64` ✅ |
| Flutter / Dart | Flutter `3.44.0` (stable) / Dart `3.12.0` ✅ |
| Xcode | `26.4.1` (17E202) ✅ |
| ffmpeg | `8.1.1`, encoders include `h264_videotoolbox` + `libx264` ✅ |
| iOS targets | **only** `iPhone 13 Pro Max` simulator (26.4.1). **No physical iPhone connected.** |

**Decision — client target = iPhone 13 Pro Max simulator for bring-up, then a real
iPhone via FREE provisioning for shipping.** The simulator is the only iOS device
present and it can receive + render a WebRTC H.264 track; it shares the Mac's
network stack, so it reaches the host on `127.0.0.1` directly (no LAN, no
local-network prompt). That gets us a working end-to-end fast (Phases A–F). **Then
we ship both programs with no paid services:** the macOS host runs locally
ad-hoc-signed (Phase G), and the iPhone app installs via **free Apple-ID
development provisioning** (Phase H). Remote (off-Wi-Fi) use goes over a
**self-hosted NetBird WireGuard mesh** (Phase L) — not a paid VPS. Feature phases
**I/J/K** add iPhone-screen scaling, seamless app switching, and voice-to-text.
**TestFlight + notarization stay optional** (the only paid extras). Physical-iPhone
steps remain inline as **[Physical iPhone]** notes.

> **2026-06-04 correction after TestFlight bring-up:** keep the simulator as a
> signaling/UI diagnostic only. It can report valid WebRTC state, decoded frames,
> and renderer attachment while still showing an inaccurate black H.264 surface.
> The release video proof is now a **physical iPhone running the TestFlight build**
> (or the free-provisioned equivalent) showing the live desktop.

> **2026-06-06 status update:** TestFlight build `1.0.0 (22)` is the active
> physical-device proof build. It contains the decoded fallback renderer,
> persistent saved-host reconnect by host ID, Mac-aware toolbar/app commands,
> higher-resolution fallback frames, macOS app/window list + focus, selected-window
> crop streaming, physical-iPhone-safe server endpoint defaults, Retina-aware Mac
> input, native iPhone keyboard typing, adaptive quality, live stream health,
> commanded cursor feedback, trusted reconnect marking, stabilized quality
> reconfiguration, last-frame repeat streaming for static macOS screens, longer
> real click press/release timing, app focus Fill mode, touch-down cursor
> preview, pre-scaled H.264 encoder input to mitigate the heavy stream path,
> guarded 1280-wide high/ultra host profiles with higher bitrate, capture worker
> decoupling, prepared encoder-frame caching, fixed-cadence H.264 input that feeds
> the current BGRA frame every target tick instead of replaying stale encoded AUs,
> FPS-aware quality status, raw/drop/repeat encoder-input diagnostics, ICE
> direct-vs-relay path diagnostics, and dashboard
> `/api/latest-frame.jpg` plus live tap/client render/source-vs-encoder telemetry
> for host-side proof. Do not mark Gate F complete until the physical iPhone proves
> smooth near-60 decoded stream stats, exact tap-to-click, native keyboard typing,
> selected-app crop/focus, and input/app controls working.

---

## 0.2 Reference image — the product UX we are building toward

The supplied mockup shows **three iPhone screens**. Treat it as the acceptance
picture for the client; each screen already maps to a real Flutter file. The only
*content* difference for a Mac host is cosmetic: the mockup's host is a Windows
"Gaming PC" — ours is this Mac, so the device label/icon must read **macOS** and
the streamed desktop (screen ③) shows **the macOS desktop**, not the Windows
bloom wallpaper.

| Image screen | What it shows | Flutter file | Mac-host delta |
|--------------|---------------|--------------|----------------|
| ① **Home / Devices** | "Connect to ID" + Connect, "Your ID: 845 271 993", **Saved devices** card ("Gaming PC · Windows 11 · Online"), **Self-hosted server: Healthy**, **Relay ready**, bottom tabs Devices/Recent/Settings | `apps/mobile/lib/screens/devices_screen.dart`, `widgets/device_list_tile.dart` | Saved device shows **"macOS"** + Apple icon (driven by `platform` field — see Phase D.4). Server health card points at the Mac. |
| ② **Connect details** | Device header (logo, name, OS · IP, Online), **Unattended access**, **Connection · Secure (End-to-end)**, toggles **Keyboard / Mouse·Trackpad / File transfer**, **Connect** | `apps/mobile/lib/screens/session_screen.dart` (pre-connect), pairing flow `screens/pairing_screen.dart` | Header reads macOS · `<MAC_LAN_IP>`. Toggles map to the `input` data-channel + (future) file channel. |
| ③ **Active session** | Top bar: back, 🔒 + **"18 ms"** latency, toolbar **Keyboard / Mouse / Monitors / Files / Settings / Disconnect**(red); main = **live remote desktop**; bottom-right **floating trackpad** w/ left/right buttons | `screens/session_screen.dart` + `widgets/session_toolbar.dart`, `widgets/virtual_keyboard.dart`, `widgets/quality_indicator.dart` (latency) | Main area renders **macOS desktop** via `RTCVideoView`. Latency badge = real RTT. Trackpad/keys drive the macOS cursor via Phase C. |

These client widgets already exist (confirmed in tree). This plan does **not**
rebuild them — it makes the **host** feed them real pixels and accept their
input. UI polish to match the mockup pixel-for-pixel is tracked as optional
cleanup in Phase F, not part of the "make it work" bar.

---

## 0.3 Document map & build order

**Reading order:** §0.0 cost ledger → §0 why → §0.1 machine facts → §0.2 image →
**Phases A–N** → reference (Decisions · Rollback · Appendix · Feature coverage ·
Security · Troubleshooting · Definition of done · Distribution).

**Build order (what to implement, and when):**

1. **Core, strictly sequential — A → B → C → D → E → F.** Each gated; F = live macOS
   desktop on the iPhone with working input. *(A, B already done — see ledgers.)*
2. **Features, after Gate F (any order) — I** (scale to screen) · **J** (app
   switching) · **K** (voice).
3. **Remote — L** (NetBird mesh). Needed only for off-Wi-Fi use.
4. **Seamless setup / UX — M** (host menu-bar, 1-launch, QR, mDNS) · **N** (iPhone
   onboarding + discovery + QR pairing).
5. **Package + ship LAST — G** (macOS host `.app`) · **H** (iPhone free-provisioning
   install). Lettered early, but run after the features/setup you want are in.

Everything is **$0** (§0.0); TestFlight + notarization are optional paid extras only.

---

## Phase A — Mac toolchain + servers (rendezvous, relay/TURN)

**Goal:** Get a working Rust toolchain and stand up the two Go services on this
Mac, with TURN minting credentials for `<MAC_LAN_IP>`. This is the transport +
build foundation; nothing else compiles or connects without it.

### Tasks

- [x] **A.1** Pin the Mac LAN IP (used as `<MAC_LAN_IP>` everywhere):
  ```bash
  ipconfig getifaddr en0    # expect 10.95.16.81; if Wi-Fi is en1, use that value instead
  ```
- [x] **A.2** Install a default Rust toolchain (`rustup` is present but unset, so
      `cargo`/`rustc` are not on PATH):
  ```bash
  rustup default stable
  rustup target add aarch64-apple-darwin   # native arm64 build
  cargo --version && rustc --version       # must now print versions
  ```
  Progress note: `rustup default stable` set `stable-aarch64-apple-darwin`;
  `cargo 1.96.0` and `rustc 1.96.0` verified with explicit stable toolchain
  PATH because this Codex shell has no cargo/rustc proxy on PATH.
- [x] **A.3** Build the two Go servers (Go 1.26.3 already present):
  ```bash
  cd ~/Documents/nexus-remote-main/servers/rendezvous && go build -o rendezvous .
  cd ~/Documents/nexus-remote-main/servers/relay       && go build -o relay .
  ```
  (Native macOS binaries — **no** `GOOS=windows`/`relay.exe` here; that was the
  Windows plan.)
- [x] **A.4** Start rendezvous (terminal 1) bound so the iPhone can reach it:
  ```bash
  cd ~/Documents/nexus-remote-main/servers/rendezvous
  PORT=18080 ./rendezvous
  ```
- [x] **A.5** Start relay + TURN (terminal 2), public IP = the Mac LAN IP:
  ```bash
  cd ~/Documents/nexus-remote-main/servers/relay
  PORT=18081 NEXUS_PUBLIC_IP=<MAC_LAN_IP> NEXUS_TURN_SECRET=dev-secret-change-me ./relay
  ```
  TURN always listens on UDP/TCP `3478`; HTTP is `18081` to match the mobile
  `RELAY_URL`. macOS may pop **"Do you want the application 'relay' to accept
  incoming network connections?"** → **Allow** (this is the macOS app firewall;
  there is **no** `New-NetFirewallRule` step on Mac).

### ✅ VERIFICATION GATE A (must pass before Phase B)

- [x] **A.6** Token endpoint returns TURN ICE JSON (note: single quotes on macOS):
  ```bash
  curl -s -X POST http://127.0.0.1:18081/api/v1/relay/token \
    -H 'Content-Type: application/json' -d '{"device_id":"test"}'
  ```
  Expect `urls` starting with `turn:<MAC_LAN_IP>:3478`, plus `username` +
  `credential`.
- [x] **A.7** TURN allocation works (proves real TURN). With a pion sample client
      or coturn utils:
  ```bash
  turnutils_uclient -v -u <username> -w <credential> <MAC_LAN_IP> -p 3478   # if coturn installed
  ```
  Minimum bar: the relay logs an **`Allocation created`** line on auth. (This was
  already observed on this Mac with `NEXUS_PUBLIC_IP=127.0.0.1`; re-confirm with
  the real LAN IP.)

Phase A evidence recorded 2026-06-03:
- `<MAC_LAN_IP>` = `10.95.16.81` from `ipconfig getifaddr en0`.
- Go servers built as native arm64 Mach-O binaries:
  `servers/rendezvous/rendezvous`, `servers/relay/relay`.
- Rendezvous running on `:18080`.
- Relay running on HTTP `:18081` and TURN UDP/TCP `:3478` with
  `public_ip=10.95.16.81`.
- Token endpoint returned `turn:10.95.16.81:3478?transport=udp` plus username
  and credential.
- Pion TURN client allocated `relayed-address=10.95.16.81:54264`; relay log
  printed `Allocation created: protocol=UDP user=1780533566:gate-a`.

Phase A correction recorded 2026-06-04 @ 10:03 AM CDT:
- Physical iPhone/TestFlight proof showed `10.95.16.81:18080` is not reachable
  from the phone on this network. The Mac Wi-Fi interface is `10.95.160.3`
  (`en1`), and that is the endpoint the iPhone must use.
- `scripts/mac-up.sh` now prefers `en1`, launches rendezvous/relay from `/tmp`
  runtime binaries so launchd does not hang on `~/Documents`, and restarts the
  host so env endpoints are refreshed.
- Current live stack proof: rendezvous `http://10.95.160.3:18080/health` is OK,
  relay returns TURN URLs `turn:10.95.160.3:3478`, host dashboard reports
  `signaling_connected=true`, `capture_ready=true`, `input_ready=true`,
  `relay_active=true`, `stun_connected=true`, `local_ip=10.95.160.3`, and fresh
  pairing code `Y7IPOL`.

---

## Phase B — macOS host screen capture (Rust, replaces the black stub)

**Goal:** Make `apps/host-daemon` capture the **real Mac desktop** as BGRA frames,
so the encoder feeds live pixels instead of zeros. Today the non-Windows path is
a placeholder returning a black frame (`capture.rs:487` `GenericCapturer`). We
wire `scrap` (already a dependency, already builds on macOS) for the macOS path.

### Tasks

- [x] **B.1** In `capture.rs`, replace the `GenericCapturer` stub with a real
      macOS capturer backed by `scrap` (CGDisplayStream under the hood). Mirror
      the `DxgiCapturer` shape so `ScreenCapturer` is unchanged above it:
  ```rust
  #[cfg(target_os = "macos")]
  pub struct MacCapturer {
      monitor_index: usize,
      width: u32,
      height: u32,
      inner: scrap::Capturer,
  }

  #[cfg(target_os = "macos")]
  impl MacCapturer {
      pub fn new(monitor_index: usize) -> Result<Self> {
          let mut displays = scrap::Display::all()
              .map_err(|e| anyhow::anyhow!("enumerate displays: {e}"))?;
          if monitor_index >= displays.len() { anyhow::bail!("invalid monitor {monitor_index}"); }
          let display = displays.remove(monitor_index);
          let (width, height) = (display.width() as u32, display.height() as u32);
          let inner = scrap::Capturer::new(display)
              .map_err(|e| anyhow::anyhow!("open capturer: {e}"))?;
          Ok(Self { monitor_index, width, height, inner })
      }

      pub fn capture(&mut self) -> Result<Option<CapturedFrame>> {
          match self.inner.frame() {
              Ok(frame) => {
                  // scrap yields BGRA, possibly with row padding: stride = frame.len()/height.
                  let stride = (frame.len() / self.height as usize) as u32;
                  Ok(Some(CapturedFrame {
                      width: self.width,
                      height: self.height,
                      stride,
                      data: frame.to_vec(),
                      timestamp: std::time::Instant::now(),
                      monitor_index: self.monitor_index,
                      cursor_position: None,   // v1: cursor baked by compositor; refine later
                      cursor_visible: true,
                  }))
              }
              // scrap returns WouldBlock when no new frame is ready — NOT an error.
              Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
              Err(e) => Err(anyhow::anyhow!("capture frame: {e}")),
          }
      }
  }
  ```
  Point the struct field selection at it:
  ```rust
  #[cfg(target_os = "macos")]
  capturer: Option<MacCapturer>,
  #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
  capturer: Option<GenericCapturer>,   // keep the stub for Linux only
  ```
  and update `initialize()` (`capture.rs:290`) so the `macos` branch builds a
  `MacCapturer::new(self.selected_monitor)`.
- [x] **B.2** Real monitor enumeration on macOS — replace the hardcoded single
      monitor at `capture.rs:211`:
  ```rust
  #[cfg(target_os = "macos")]
  pub fn enumerate_monitors() -> Result<Vec<MonitorInfo>> {
      let displays = scrap::Display::all().map_err(|e| anyhow::anyhow!("{e}"))?;
      let mut out = Vec::new();
      for (i, d) in displays.iter().enumerate() {
          out.push(MonitorInfo {
              index: i,
              name: format!("Display {}", i + 1),
              width: d.width() as u32,
              height: d.height() as u32,    // NOTE: pixel (Retina) size, e.g. 2880×1800
              x: 0, y: 0,
              is_primary: i == 0,
              scale_factor: 1.0,            // refine via NSScreen.backingScaleFactor later
          });
      }
      if out.is_empty() { anyhow::bail!("no displays"); }
      Ok(out)
  }
  ```
  Keep the existing `#[cfg(not(target_os = "windows"))]` Linux stub but tighten it
  to `#[cfg(all(not(target_os="windows"), not(target_os="macos")))]`.
- [x] **B.3** `Cargo.toml`: `scrap` is already declared and compiles on macOS, so
      **no dependency change is required** for capture. (If a build error reveals
      scrap is gated, move it under `[target.'cfg(any(target_os="windows",
      target_os="macos"))'.dependencies]`.)
- [x] **B.4** Build the host (debug is fine for bring-up; release later):
  ```bash
  cd ~/Documents/nexus-remote-main/apps/host-daemon
  cargo build
  cargo clippy -- -D warnings
  ```

### ✅ VERIFICATION GATE B (must pass before Phase C)

- [x] **B.5** Host compiles clean on macOS (`cargo build` + clippy, no warnings).
- [x] **B.6** **Screen Recording permission (TCC).** First capture will be **black
      or empty** until granted. Grant it: **System Settings → Privacy & Security →
      Screen & System Audio Recording →** enable the **terminal app** you launch
      `cargo run` from (Terminal / iTerm / VS Code). **Fully quit and reopen** that
      app afterward (TCC only re-reads on relaunch).
- [x] **B.7** Capture smoke test — add a temporary debug that logs the mean byte of
      a captured frame (or dump one frame to a PPM/PNG) and confirm it is **not
      all-zero** and changes when the screen changes. Remove the temp code after.

Phase B evidence recorded 2026-06-03:
- `apps/host-daemon/src/capture.rs` now has a macOS `MacCapturer` backed by
  `scrap::Capturer`, while Linux keeps the `GenericCapturer` stub and Windows
  keeps DXGI.
- macOS monitor enumeration now uses `scrap::Display::all()` instead of the
  hardcoded 1920x1080 fallback.
- No Cargo dependency change was required; `scrap = "0.5"` already compiled.
- Final `cargo build` passed after temp smoke code removal.
- Final `cargo clippy -- -D warnings` passed after temp smoke code removal.
- Temporary smoke test captured `1920x1080`, stride `7691`, length `8306688`,
  `mean_byte=100.29`, proving the frame was not all-zero. Temp test was removed.

> **Why TCC matters:** the exact symptom of a missing Screen-Recording grant is a
> *black stream that never errors* — identical to the old `GenericCapturer` stub.
> If video is black in Phase F, suspect this first.

---

## Phase C — macOS host input injection (Rust, replaces the stubs)

**Goal:** Make the iPhone's trackpad/keyboard (image screen ③) actually move the
**macOS** cursor and type. Today every non-Windows inject method in `input.rs`
(`mouse_move`/`mouse_down`/`mouse_up`/`mouse_scroll`/`key_down`/`key_up`/
`type_text`/`clipboard_*`, lines 443–808) is a no-op stub. **Do not touch the
`input` data-channel wiring or the JSON protocol** — only the platform injection.

### Recommended approach — `enigo` (fast path)

`enigo` wraps macOS `CGEvent` and is cross-platform, so it replaces all stubs with
a few lines each and minimal new code. Direct `core-graphics` `CGEvent*` is the
alternative (more code, zero extra dep) — note it in `## Decisions` if you prefer
it, but `enigo` is the recommended bring-up path.

### Tasks

- [x] **C.1** `Cargo.toml` — add enigo for macOS (and keep it off Windows so the
      `SendInput` path is untouched):
  ```toml
  [target.'cfg(target_os = "macos")'.dependencies]
  enigo = "0.2"
  ```
- [x] **C.2** Give `InputHandler` an enigo instance on macOS. The struct at
      `input.rs:219` gates `last_mouse_pos` on Windows; add a parallel macOS field:
  ```rust
  #[cfg(target_os = "macos")]
  enigo: enigo::Enigo,   // construct in InputHandler::new() with Enigo::new(&Settings::default())?
  ```
  Progress note: a stored `enigo::Enigo` made the host non-`Send` on macOS
  (`CGEventSource` is not thread-sendable), so the verified implementation keeps
  `InputHandler` sendable and constructs short-lived macOS Enigo handles per
  event via `macos_enigo()`. This preserves the planned Enigo backend without
  breaking async/session ownership.
- [x] **C.3** Replace the macOS stub bodies (currently `#[cfg(not(target_os =
      "windows"))]`; **change each to `#[cfg(target_os = "macos")]`** and keep a
      Linux `not(windows)+not(macos)` stub so Linux still builds):
  ```rust
  #[cfg(target_os = "macos")]
  fn mouse_move(&mut self, x: i32, y: i32, _relative: bool) -> Result<()> {
      use enigo::{Coordinate, Mouse};
      self.enigo.move_mouse(x, y, Coordinate::Abs)?;   // x,y already host-pixel coords from client
      Ok(())
  }

  #[cfg(target_os = "macos")]
  fn mouse_down(&mut self, button: MouseButton) -> Result<()> {
      use enigo::{Button, Direction, Mouse};
      self.enigo.button(map_button(button), Direction::Press)?;
      Ok(())
  }
  // mouse_up → Direction::Release ; mouse_scroll → enigo.scroll(delta, Axis::*) ;
  // key_down/up → enigo.key(map_key(key), Direction::Press/Release) ;
  // type_text → enigo.text(text) ; clipboard_* → see C.5
  ```
  Add two small mappers next to the methods:
  - `map_button(MouseButton) -> enigo::Button` (Left/Right/Middle; X1/X2 → Back/Forward).
  - `map_key(KeyCode) -> enigo::Key` covering the `KeyCode` enum
    (`input.rs:~120–216`): letters/digits → `Key::Unicode(c)`; arrows, F-keys,
    Enter/Tab/Esc/Backspace/Delete, modifiers (Cmd=`Key::Meta`, Option=`Key::Alt`,
    Ctrl, Shift), Home/End/PageUp/Down. Media keys can map to no-op initially.
- [x] **C.4** **Modifier mapping caveat (macOS):** the client sends Windows-style
      modifiers. On macOS, **Ctrl↔Cmd** expectations differ (copy is ⌘C, not �ctrl
      C). For bring-up, map the protocol's "Ctrl" to macOS **Control** literally
      (1:1 key fidelity) and leave any ⌘-remap as a Phase F polish item — note it
      in `## Decisions`. Do not silently swap.
- [x] **C.5** Clipboard on macOS — replace the stub `clipboard_set`/`clipboard_get`
      (`input.rs:760`/`802`) using `pbcopy`/`pbpaste` (zero dep) or an `arboard`
      crate. `pbcopy`/`pbpaste` via `std::process::Command` is the smallest change.
- [x] **C.6** Build again: `cargo build && cargo clippy -- -D warnings`.

### ✅ VERIFICATION GATE C (must pass before Phase D)

- [x] **C.7** **Accessibility permission (TCC).** Synthetic events are dropped
      silently until granted. **System Settings → Privacy & Security →
      Accessibility →** enable the terminal app running the host, then **quit +
      reopen** it. (Distinct from Screen Recording in Phase B — the host needs
      **both**.)
- [x] **C.8** Unit-level sanity: a tiny `#[cfg(target_os="macos")]` test or a
      temporary `main` that calls `mouse_move(200,200)` then a left click — confirm
      the real cursor jumps and clicks. Keyboard: `type_text("hello")` into a
      focused TextEdit window appears. Remove temp code after.

Phase C evidence recorded 2026-06-03:
- `apps/host-daemon/Cargo.toml` now gates `enigo = "0.2"` and
  `core-graphics = "0.23"` to macOS only; Windows `SendInput` dependencies are
  untouched.
- `apps/host-daemon/src/input.rs` now has real macOS paths for mouse move,
  button down/up, scroll, key down/up, text entry, and clipboard set/get. Linux
  keeps explicit non-Windows/non-macOS stubs.
- macOS mouse and keyboard use Enigo event injection. `type_text` uses
  `pbcopy` plus a CoreGraphics Command+V event so exact text is inserted without
  layout drift, then restores the previous clipboard when it can.
- Protocol `ctrl`, `alt`, `shift`, and `meta` map literally to macOS Control,
  Option, Shift, and Command/Meta. No Ctrl/Cmd swap was added.
- `AXIsProcessTrusted()` returned `true`, proving Accessibility trust for the
  process used for this gate.
- Temporary smoke test moved the cursor to `(200,200)`, clicked, and typed exact
  `nexus-c8-smoke` into a frontmost TextEdit window; Computer Use read TextEdit
  value containing `nexus-c8-smoke`.
- Temporary smoke test was removed after verification.
- Final `cargo fmt -- --check`, `cargo build`, and
  `cargo clippy -- -D warnings` passed after temp code removal. Cargo still
  reports the dependency future-compat notice for `block v0.1.6`, not a host
  crate warning.

---

## Phase D — macOS host encoder + ICE/TURN + run the host

**Goal:** Pick the macOS hardware encoder (`h264_videotoolbox`), point host ICE at
the Mac's TURN, report the OS as macOS, and run the daemon so it registers and is
ready to serve a track. The capture→encode→`write_sample` loop and `add_track`
(`session.rs:356`, `stream_video_loop` at `session.rs:519`) are already wired and
platform-agnostic — they just need a real encoder + real frames (Phases B/C).

### Tasks

- [x] **D.1** Add VideoToolbox to encoder auto-detection. In `encoder.rs`:
  - Extend the preference list (`encoder.rs:267`) to put `h264_videotoolbox`
    **first on macOS**:
    ```rust
    #[cfg(target_os = "macos")]
    const ENCODER_PREF: &[&str] = &["h264_videotoolbox", "libx264"];
    #[cfg(not(target_os = "macos"))]
    const ENCODER_PREF: &[&str] = &["h264_nvenc", "h264_qsv", "h264_amf", "libx264"];
    ```
    (selection still filters by what `ffmpeg -hide_banner -encoders` reports).
  - Add the `h264_videotoolbox` ffmpeg arg branch (alongside the existing
    nvenc/qsv/amf/libx264 branches ~`encoder.rs:57–127`). Low-latency real-time
    args:
    ```
    -c:v h264_videotoolbox -profile:v baseline -level 4.0
    -realtime 1 -b:v {bitrate}k -maxrate {bitrate}k -bufsize {bitrate/2}k
    -g {fps} -bf 0 -allow_sw 1 -f h264 -
    ```
    Keep the same Annex-B / AUD (`-aud 1` won't apply to videotoolbox the same way
    — videotoolbox emits Annex-B with start codes; the existing start-code splitter
    in `encoder.rs` already frames on `00 00 01`, so keep splitting on start codes
    and, if no AUD NAL appears, start a new access unit on each SPS/IDR boundary).
    Verify framing in Gate D.
  - Log the chosen encoder: `info!("ffmpeg encoder: {chosen}")` (already present).
- [x] **D.2** ICE/TURN config — `build_ice_servers` (`session.rs:702`) already
      fetches TURN creds from `config.relay_server`. Ensure the host config's
      `relay_server` defaults to **`http://<MAC_LAN_IP>:18081`** (set in
      `apps/host-daemon/src/config.rs` default, or via env/`.env.local`).
      **STUN — self-host it (zero paid/3rd-party services):** point ICE at the
      relay's own STUN (`stun:<MAC_LAN_IP>:3478`, served by pion on the same port)
      instead of `stun:stun.l.google.com:19302`. Over a NetBird mesh (Phase L)
      host/srflx candidates form on the mesh interface, so external STUN is moot.
- [x] **D.3** ICE candidate filter (`session.rs:211` `set_interface_filter` /
      `set_ip_filter`) was written for Windows virtual adapters (`vEthernet`,
      `Hyper-V`, `172.x`). On macOS the junk interfaces differ. **Adjust** so the
      real Wi-Fi/Ethernet survives:
  - Interface filter: drop `utun*` (VPN/Back-to-My-Mac), `awdl0` (AirDrop),
    `llw0`, `bridge*`, `vmnet*` (VMware/Docker), `gif*`, `stf*`; **keep** `en0`/`en1`.
  - IP filter: keep the `10.95.16.0/24` LAN; drop link-local `169.254.x`,
    loopback, and (as the Windows plan did) IPv6 for the first LAN bring-up.
  - **Sanity:** make sure the filter does **not** drop `<MAC_LAN_IP>` (`10.95.16.x`
    is allowed — the Windows plan dropped `172.x`, which is irrelevant here).
- [x] **D.4** OS label to the client — `network.rs:671` hardcodes
      `"platform": "windows"` in the rendezvous registration. Make it report the
      real OS so the iPhone shows **macOS** (image ① / ②):
  ```rust
  "platform": std::env::consts::OS,   // "macos" on this machine
  ```
  (`DevicePlatform.fromString` already maps `"macos"`; `dashboard.rs:647`
  `os_label()` already returns `"macOS"`.)
- [x] **D.5** Delete/curtail Windows-only run-time assumptions that would panic or
      mislead on macOS bring-up: the tray (`tray.rs`) is already `cfg`-gated to a
      Windows no-op — fine, leave it. Do **not** add the Windows Firewall rules
      from the old Phase 1.9 (N/A on macOS; the app-firewall "Allow" prompt covers
      it).
- [x] **D.6** Run the host (verbose), from the terminal that now has **both** TCC
      grants (Screen Recording + Accessibility):
  ```bash
  cd ~/Documents/nexus-remote-main/apps/host-daemon
  RUST_LOG=nexus_host_daemon=debug,webrtc=info \
    NEXUS_RELAY_URL=http://<MAC_LAN_IP>:18081 \
    NEXUS_RENDEZVOUS_URL=http://<MAC_LAN_IP>:18080 \
    cargo run
  ```

### ✅ VERIFICATION GATE D (must pass before Phase E)

- [x] **D.7** Host log shows `ffmpeg encoder: h264_videotoolbox` (not libx264),
      the daemon **registers** with rendezvous, and signaling connects.
- [x] **D.8** Dashboard reachable at `http://127.0.0.1:9080` and shows OS
      **macOS** + a **pairing code**.
- [x] **D.9** Encoder framing sanity (optional but recommended): pipe
      `ffmpeg -f lavfi -i testsrc=size=1280x720:rate=30 -c:v h264_videotoolbox
      -profile:v baseline -f h264 out.h264` and confirm `out.h264` is non-empty +
      plays. Confirms the videotoolbox args + Annex-B framing are valid before a
      live client depends on them.

> Phase D is "producer ready" — you do **not** need the iPhone to see video here.

Phase D evidence recorded 2026-06-03 local:
- `apps/host-daemon/src/encoder.rs` now prefers `h264_videotoolbox` on macOS,
  falls back to `libx264`, keeps Windows encoder preference unchanged, and keeps
  Annex-B splitting with SPS/IDR fallback when no AUD is present.
- `apps/host-daemon/src/config.rs` now defaults relay to
  `http://10.95.16.81:18081` and STUN to `stun:10.95.16.81:3478`.
- `apps/host-daemon/src/session.rs` now keeps macOS `en0` / `en1`, drops
  `utun*`, `awdl0`, `llw0`, `bridge*`, `vmnet*`, `gif*`, `stf*`, keeps IPv4
  `10.95.16.0/24`, and drops link-local, loopback, and IPv6.
- `apps/host-daemon/src/network.rs` now reports
  `"platform": std::env::consts::OS` (`"macos"` here).
- Final `cargo fmt`, `cargo build`, and `cargo clippy -- -D warnings` passed.
- `ffmpeg -hide_banner -encoders` listed `h264_videotoolbox`; VideoToolbox smoke
  wrote `/tmp/nexus-videotoolbox-smoke.h264` at `49K`.
- Host launched with `NEXUS_RELAY_URL=http://10.95.16.81:18081` and
  `NEXUS_RENDEZVOUS_URL=http://10.95.16.81:18080`.
- Host log showed `ffmpeg encoder: h264_videotoolbox`, registered pairing code
  `XE0963`, and connected signaling WebSocket.
- Dashboard API `http://127.0.0.1:9080/api/status` returned `os_label:"macOS"`,
  `pairing_code:"XE0963"`, `local_ip:"10.95.16.81"`,
  `signaling_connected:true`, `capture_ready:true`, and `input_ready:true`.
- Dashboard infra API showed rendezvous and relay online; relay token endpoint
  returned `turn:10.95.16.81:3478?transport=udp`.

---

## Phase E — iPhone client (Flutter) bring-up

**Goal:** Run the existing, already-finished mobile client on the **iPhone 13 Pro
Max simulator**, pointed at the Mac's services, and confirm it reaches the
pre-connect UI (image ① / ②). Phase 2 (recvonly transceiver, `RTCVideoView`, TURN
creds, JPEG deletion) is **already implemented and analyzer-clean** — this phase
is run + point-at-host, not code.

### Tasks

- [x] **E.1** Dependencies + analyzer (re-confirm on this branch):
  ```bash
  cd ~/Documents/nexus-remote-main/apps/mobile
  flutter pub get
  cd ios && pod install && cd ..      # WebRTC-SDK pods are vendored; refresh if needed
  flutter analyze                      # expect: no issues
  ```
- [x] **E.2** Launch on the simulator. **Simulator shares the Mac network**, so
      target `127.0.0.1` (the services from Phase A):
  ```bash
  flutter run -d "iPhone 13 Pro Max" \
    --dart-define=RENDEZVOUS_URL=http://127.0.0.1:18080 \
    --dart-define=SIGNALING_URL=ws://127.0.0.1:18080/api/v1/signaling \
    --dart-define=RELAY_URL=http://127.0.0.1:18081
  ```
  > The app's built-in defaults are already `127.0.0.1:18080/18081`
  > (`server_config_provider.dart`, `device_service.dart`), so the defines are
  > belt-and-suspenders for the simulator.
  >
  > **[Physical iPhone]** Use `<MAC_LAN_IP>` instead of `127.0.0.1` in all three
  > defines, put the iPhone on the **same Wi-Fi** as the Mac, and **accept the
  > "find devices on your local network" prompt** (Info.plist already declares it).
- [x] **E.3** In the running app: it should show image-① **Home/Devices** with
      "Your ID" + Saved devices. Enter the **pairing code** from the host dashboard
      (D.8). Press **`R`** (capital — full restart) if you changed defines.

### ✅ VERIFICATION GATE E (must pass before Phase F)

- [x] **E.4** App builds, installs, and launches on the simulator with no render
      errors; the **Home/Devices** screen (image ①) renders.
- [x] **E.5** Entering the pairing code advances to **Connect details** (image ②)
      with the host shown as **macOS · `<MAC_LAN_IP>` · Online** and the
      **Secure (End-to-end)** + toggle rows present. (Proves rendezvous lookup +
      the Phase D.4 platform label.)

      Progress note 2026-06-04 @ 7:50 AM CDT: verified `flutter pub get`,
      `flutter analyze`, `flutter test`, simulator build/install/launch, Join
      Network, Enter Code, code `YNJ5MX`, and saved `Nexus Host` device card.
      Actual app behavior returns to **Devices** with a `Connect` card instead
      of a separate details page; the rendezvous lookup + macOS host card are
      proven.

---

## Phase F — End-to-end on this Mac + verification + cleanup

**Goal:** Prove the **live macOS desktop streams to the iPhone** over a stable
session, input works, then clean up. This is the "fixed once and for all" bar.

### Run order (all on this one Mac)

- [x] **F.1** Terminals 1–3 running (Phase A.4, A.5, D.6): rendezvous, relay+TURN,
      host daemon. Terminal 3 (host) must have **both TCC grants**.
- [x] **F.2** Simulator running the client (E.2), pairing code entered (E.3),
      **Connect** tapped (image ② button).

### ✅ VERIFICATION GATE F (all must pass)

> **2026-06-04 verification correction:** F.3/F.6/F.7 may be diagnosed in the
> simulator, but F.4/F.5 acceptance must be proven on a physical iPhone/TestFlight
> run. Simulator black video is not by itself a release blocker when host H.264
> dumps decode to visible desktop frames and device/TestFlight remains untested.

> **2026-06-05 live device correction:** A physical iPhone/TestFlight reconnect
> exposed a host answer hang: a stale failed `RTCPeerConnection` could remain in
> `active` and block the sequential signaling loop forever on `prev.pc.close()`.
> The host now cancels stale video, takes the old session out of the lock, caps
> peer close at 3 seconds, and logs answer stages. Verified live at `22:53:55`:
> offer received, answer sent, session active, ICE completed, fallback frames
> decoded on iPhone with `frame_rx=588`, `fallback_view_seq=588`, and nonzero
> render stage.

- [x] **F.3** **Host log**, within ~5 s of the offer:
      `ffmpeg encoder: h264_videotoolbox` → `add_track: H.264 video track added` →
      `video track: first sample written`.
- [ ] **F.4** **iPhone simulator shows the LIVE macOS desktop** (image ③ main
      area) in `RTCVideoView` — **not black**. Moving windows on the Mac updates
      the iPhone within a frame or two.
      - If **black but session stays up** → Phase B TCC (Screen Recording) — most
        likely culprit; re-grant + relaunch the host's terminal.
- [ ] **F.5** **Input works:** dragging the iPhone's floating **trackpad** (image
      ③ bottom-right) moves the **macOS** cursor; tap = click; on-screen
      **Keyboard** types into a focused Mac app.
      - If no movement → Phase C TCC (Accessibility) — re-grant + relaunch.
- [x] **F.6** **Latency badge** (image ③ "18 ms") shows a real RTT, and the
      session **stays Active > 2 minutes** with no Disconnected→Failed→reconnect
      churn on the dashboard.
- [x] **F.7** **TURN path proven:** in `flutter run` / WebRTC stats confirm the
      selected candidate pair. Because host + client are on the same Mac, the
      direct/host candidate will normally win — to actually exercise TURN, do the
      **[Physical iPhone]** variant on Wi-Fi (or temporarily block direct UDP) and
      confirm video still flows via `relay` candidates.

      Progress note 2026-06-04 @ 7:50 AM CDT: simulator diagnostic session showed
      `WebRTC`, `1ms`, active mobile session in dashboard, H.264 first sample and
      ongoing RTP sample stats, plus TURN allocations in `/tmp/nexus-relay.log`.
      Simulator surface remained black, so F.4/F.5 are still **not** accepted.
      User-provided TestFlight physical screenshots from build `1.0.0 (2)` prove
      the real device reaches pairing but fails lookup with `Connection refused`
      because the uploaded build points at public Nexus endpoints
      `69.1.215.129:18080/18081`, which are currently refused.
      Progress note 2026-06-04 @ 9:02 AM CDT: current Mac host dashboard, opened
      in the in-app browser, shows `Workstation`, `macOS`, Capture `Ready`, Input
      `Ready`, Relay `Active`, Signaling `Connected`, Relay `Connected`, local IP
      `10.95.16.81`, and a live pairing code. Direct LAN lookup for that code
      returns `Nexus Host`, `platform=macos`, `local_ip=10.95.16.81`, and
      `status=online`. F.4/F.5 remain unchecked because physical iPhone build 3
      video/input proof is still missing.
      Progress note 2026-06-04 @ 9:09 AM CDT: Mac host remains live with
      `pairing_code=DO3IM7`, `os_label=macOS`, `local_ip=10.95.16.81`, and
      daemon/signaling/capture/input/relay/STUN all true. F.4/F.5 remain blocked
      on physical iPhone TestFlight build 3 video/input proof; simulator evidence
      is explicitly non-authoritative per this gate.
      Progress note 2026-06-04 @ 10:03 AM CDT: latest physical iPhone/TestFlight
      screenshot showed build 3 fails because it still tries
      `http://10.95.16.81:18080`. Reproduced and fixed the Mac-side endpoint:
      current TestFlight-facing endpoint is `http://10.95.160.3:18080`, relay is
      `http://10.95.160.3:18081`, TURN is `10.95.160.3:3478`, and fresh pairing
      code is `Y7IPOL`. F.4/F.5 remain open until the phone shows live desktop
      video and working input.
      Progress note 2026-06-04 @ 10:15 AM CDT: TestFlight build `1.0.0 (4)` was
      built, uploaded, processed `VALID`, and is already attached to internal
      group `First Test Group`. Build 4 embeds the Wi-Fi endpoints
      `10.95.160.3:18080/18081` and resets stale saved `10.95.16.81` endpoints.
      F.4/F.5 remain open until physical iPhone build 4 proves live video/input.

### Cleanup (only after Gate F passes)

- [ ] **F.8** Remove the temporary capture/input debug code from Phases B.7 / C.8.
- [ ] **F.9** Update `CLAUDE.md`: host is now **cross-platform (Windows + macOS)**;
      capture = scrap (DXGI on Win / CGDisplayStream on Mac); input = SendInput /
      CGEvent; encoder picks nvenc/qsv/amf/videotoolbox/libx264. Mark the
      video-channel incident docs **Resolved**.
- [ ] **F.10** **Change logging (repo rule):** update `changes_summary.md`
      (timestamp `YYYY-MM-DD @ HH:MM AM/PM`) and `PROGRESS.md` with the Mac-host
      milestone.
- [ ] **F.11** Optional UI polish to match the mockup exactly: macOS device icon
      (replace `Icons.desktop_windows_outlined` in `device_list_tile.dart` /
      `session_screen.dart` with an Apple/`laptop_mac` glyph when
      `platform == macos`), and the trackpad/toolbar styling. **Not required for
      "make it work."**
- [ ] **F.12** Commit on this branch and open one PR:
      `feat(host): macOS host support (CGDisplayStream capture + CGEvent input + VideoToolbox) for iPhone client`.

---

## Phase G — Package the macOS host (Program #1) — free local run; optional signed `.app`

**Goal:** Turn the host daemon from a `cargo run` process into an actual macOS
**program** you launch like an app. **Default path is 100% free:** an
ad-hoc-signed `Nexus Host.app` bundle that runs on *this* Mac with no Apple account.
Developer-ID signing + **notarization is OPTIONAL (paid)** — only needed to hand the
app to *other* Macs without Gatekeeper warnings. Either way, bundling as a stable
`.app` **fixes the TCC pain** — Screen-Recording + Accessibility grants key to the
bundle identity, so they stick once instead of re-granting whichever terminal ran
`cargo run`.

### Tasks

- [x] **G.1** Release binary:
  ```bash
  cd ~/Documents/nexus-remote-main/apps/host-daemon
  cargo build --release          # -> target/release/nexus-host-daemon
  ```
- [x] **G.2** Wrap it in an `.app` bundle `Nexus Host.app`:
  ```
  Nexus Host.app/Contents/
    Info.plist
    MacOS/nexus-host-daemon        (the release binary)
    Resources/AppIcon.icns         (optional)
  ```
  `Info.plist` keys: `CFBundleIdentifier = com.nexus.remote.host`,
  `CFBundleExecutable = nexus-host-daemon`, `CFBundleName = Nexus Host`,
  `LSMinimumSystemVersion = 13.0`, `LSUIElement = true` (menu-bar agent, no Dock
  icon), and `NSScreenCaptureUsageDescription = "Nexus streams this Mac's screen
  to your paired device."` (Accessibility has **no** usage-description key — it's a
  manual toggle, prompted at runtime.)
- [ ] **G.2b** **Bundle the dependencies (critical — GUI apps don't inherit shell
      PATH).** A Finder-launched `.app` gets a minimal `PATH`, so `ffmpeg` (and the
      `rendezvous`/`relay` binaries) are **not found** even when installed in
      `/opt/homebrew/bin`. This silently breaks encode + M.1 on a clean Mac / for
      future users. Fix — do both:
  - Drop the binaries in the bundle and call them by **absolute path**:
    ```
    Nexus Host.app/Contents/Resources/
      ffmpeg                 (static macOS arm64 build, ~40 MB)
      rendezvous   relay     (the Go servers, so M.1 can spawn them)
    ```
    In `encoder.rs`, resolve `ffmpeg` from `Contents/Resources/` (or a configured
    path) instead of the bare string `"ffmpeg"`; keep a `PATH` fallback for
    `cargo run`. Same for the servers spawned in M.1.
  - Dev fallback: `brew install ffmpeg` (already satisfied on this Mac — §0.1).
- [x] **G.3** **Sign — free ad-hoc (default, $0).** No Apple account needed for your
      own Mac; ad-hoc-sign so the bundle has a stable identity TCC can pin grants to:
  ```bash
  codesign --force --deep --sign - "Nexus Host.app"   # "-" = ad-hoc, free
  codesign --verify --verbose=2 "Nexus Host.app"
  ```
  First launch: right-click → **Open** (or `xattr -dr com.apple.quarantine
  "Nexus Host.app"`) to clear Gatekeeper locally. **No paid account, no notarization.**
- [ ] **G.4** **(OPTIONAL — paid) Developer-ID sign + notarize**, only to give the
      `.app`/`.dmg` to *other* Macs warning-free. Requires the paid Apple Developer
      Program; skip entirely for personal use:
  ```bash
  codesign --force --options runtime --timestamp \
    --sign "Developer ID Application: <Your Name> (<TEAMID>)" "Nexus Host.app"
  ditto -c -k --keepParent "Nexus Host.app" NexusHost.zip
  xcrun notarytool submit NexusHost.zip --apple-id <id> --team-id <TEAMID> \
    --password <app-specific-pw> --wait
  xcrun stapler staple "Nexus Host.app"
  ```
- [x] **G.5** **Distribution channel — NOT the Mac App Store** (its sandbox blocks
      screen capture **and** CGEvent input — a hard constraint). **Free default:** hand
      over the **ad-hoc `.app` / zip**; the recipient right-click → **Open** once.
      **Optional (paid):** a **notarized `.dmg`** (G.4) for a no-warning double-click.
      Progress note 2026-06-04: `dist/Nexus Host.app` rebuilt/ad-hoc-signed and
      `dist/NexusHost-macOS.zip` created.
- [ ] **G.6** (Optional real-program polish) macOS menu-bar item via a `tray.rs`
      impl (currently a Windows-only no-op) + launch-at-login. Not required for
      "both work together," but it's what makes the host feel shipped.

### ✅ VERIFICATION GATE G

- [ ] **G.7** Double-clicking `Nexus Host.app` starts the daemon (dashboard at
      `http://127.0.0.1:9080`); macOS prompts **once** for Screen Recording +
      Accessibility against **"Nexus Host"** — grant, relaunch, grants persist.
- [ ] **G.8** Re-run Gate F with the **.app** (not `cargo run`) as the host — the
      live macOS desktop still streams to the iPhone.

---

## Phase H — Install the iPhone app (Program #2) — FREE Apple-ID provisioning

**Goal:** Put the existing Flutter client on a **real iPhone for $0** using free
Apple-ID development provisioning — **no paid Program, no TestFlight, no public
servers.** Bundle id `com.nexus.remote` is already set. Remote reach is handled by
**NetBird (Phase L)**; on the same Wi-Fi you point the app at the Mac's LAN IP.

> **Reach the host with no paid infra:** set the three server URLs in the app's
> **Settings → self-hosted server** field (`server_config_provider`, image ①
> "Self-hosted server" card) — `http://<MAC_LAN_IP>:18080/…` on the same Wi-Fi, or
> `http://<mac-netbird-ip>:18080/…` over the mesh. No rebuild to switch networks; the
> Mac host stays local and self-hosted STUN/TURN do NAT traversal.

### Tasks

- [ ] **H.1** **Free signing.** Xcode → `Runner` → Signing & Capabilities: sign in
      with your **free Apple ID**, pick the **Personal Team**, enable **Automatically
      manage signing**. This fills the empty `DEVELOPMENT_TEAM` with a free personal
      team — **no $99 Program**. (Free-tier limits: ~3 sideloaded apps; App IDs
      expire — see H.4.)
- [ ] **H.2** **Trust the dev cert on the iPhone.** First install: iPhone **Settings
      → General → VPN & Device Management → trust your developer certificate** (per
      `docs/IOS-BUILD.md`).
- [ ] **H.3** **Build + run on the device** (plug in iPhone, unlock, "Trust This
      Computer"):
  ```bash
  cd ~/Documents/nexus-remote-main/apps/mobile
  flutter devices                                   # confirm the iPhone appears
  flutter run --release -d <your-iphone> \
    --dart-define=RENDEZVOUS_URL=http://<MAC_LAN_IP>:18080 \
    --dart-define=SIGNALING_URL=ws://<MAC_LAN_IP>:18080/api/v1/signaling \
    --dart-define=RELAY_URL=http://<MAC_LAN_IP>:18081
  ```
  (Or open `ios/Runner.xcworkspace` in Xcode → Run.) Accept the **local-network**
  prompt — `Info.plist` already declares it.
- [ ] **H.4** **Free-provisioning caveat:** a free-Apple-ID app **stops launching
      after 7 days** — just `flutter run` again to re-sign. The only cost is time,
      not money.
- [x] **H.5** **(OPTIONAL — paid) TestFlight**, only if you later enroll in the paid
      Program and want cable-free distribution to other testers: set a paid team in
      H.1, create an App Store Connect record, `flutter build ipa --release` (URLs via
      defines or the in-app field), upload via Xcode Organizer / Transporter / `xcrun
      altool`, add Internal testers (no review). **Not required** for "both programs
      working together."
      Progress note 2026-06-04: App Store Connect app `Nexus Remote Beta`
      (`com.conorg.nexusrustdesk.beta`) has build `1.0.0 (2)` uploaded, `VALID`,
      `IN_BETA_TESTING`, with Conor present as an internal tester. Runtime still
      requires live Nexus endpoints at `69.1.215.129:18080` and `:18081`.
      Progress note 2026-06-04 @ 7:50 AM CDT: TestFlight build `1.0.0 (3)` was
      uploaded successfully (delivery UUID
      `1de76a06-e696-4923-8d03-d64fe7b423bf`) with default endpoints set to the
      live Mac LAN services (`10.95.16.81:18080/18081`) and an in-app
      **Settings → Network → Server endpoints** editor so future endpoint moves
      do not require a rebuild.
      Progress note 2026-06-04 @ 8:35 AM CDT: direct App Store Connect API check
      shows build `1.0.0 (3)` is `VALID` and attached to internal group
      `First Test Group`; Conor is present as internal tester. Next proof is
      installing build 3 on the physical iPhone and verifying live video + input.
      Progress note 2026-06-04 @ 9:02 AM CDT: direct App Store Connect API checks
      show build `1.0.0 (3)` / build id
      `1de76a06-e696-4923-8d03-d64fe7b423bf` is `VALID`, `expired=false`,
      uploaded `2026-06-04T05:50:02-07:00`, belongs to marketing version
      `1.0.0`, and is present in internal group `First Test Group`. Conor
      (`conor.ghobrial@gmail.com`) is present as tester. H.6/H.7 remain unchecked
      because physical install/live-video/input proof is still pending.
      Progress note 2026-06-04 @ 9:07 AM CDT: fixed the sibling release helper
      `/Users/conorg/Documents/rustdesk-nexus/nexus/ios/verify-testflight-build.mjs`
      so sparse App Store Connect build payloads no longer false-negative when
      `relationships.preReleaseVersion` is omitted. Its checker now covers that
      fixture, and the live command for build `1.0.0 (3)` exits successfully with
      `NEXUS_TESTFLIGHT_BUILD=present` and `NEXUS_TESTFLIGHT_PROCESSING_STATE=VALID`.
      H.6/H.7 remain unchecked because physical install/live-video/input proof is
      still pending.
      Progress note 2026-06-04 @ 9:09 AM CDT: live TestFlight verifier still
      reports build `1.0.0 (3)` present/VALID. H.6/H.7 remain blocked because
      Codex cannot operate the physical iPhone or inspect real-device video/input
      without a user-provided screenshot/report/live diagnostic from that device.
      Progress note 2026-06-04 @ 9:03 PM CDT: real-device TestFlight build
      `1.0.0 (4)` paired and established WebRTC but showed a black video area.
      Host evidence proved macOS capture/H.264 encode were alive, so Option 1
      was implemented instead of switching apps: keep Nexus UI/pairing/control
      and add a RustDesk-style fallback live JPEG frame stream over the existing
      WebRTC data channel. Build `1.0.0 (5)` was uploaded to TestFlight, is
      `VALID`, and is attached to internal group `First Test Group`
      (delivery/build id `8ca89c4f-390c-4561-9e2d-f63e067a427c`). H.6/H.7
      remain unchecked until the physical iPhone installs build 5 and proves
      live desktop video plus working input.
      Progress note 2026-06-04 @ 9:25 PM CDT: build 5 diagnostics then showed
      `host_error: open macOS capturer: other error`. Root cause was a stale
      macOS TCC grant after the host app was rebuilt with an ad-hoc signature.
      `scripts/build-host-app.sh` now uses the stable Apple Development signing
      identity when available, host startup probes the real capturer before
      setting `capture_ready=true`, and the macOS capturer error now names the
      Screen Recording fix. The current signed `Nexus Host.app` was removed and
      re-added in Screen & System Audio Recording and Accessibility; logs now
      show both permissions granted and `macOS capturer initialized for monitor
      0 (2560x1440)`. H.6/H.7 remain unchecked until physical iPhone proof.
      Progress note 2026-06-04 @ 9:51 PM CDT: real-device build 5 diagnostics
      proved Mac capture, RTP, and fallback JPEG delivery were alive while the
      native iOS `RTCVideoView` still rendered black. Build `1.0.0 (6)` now
      prefers verified `host_frame` fallback JPEGs over native renderer output
      whenever fallback frames arrive, and live diagnostics include mobile
      data-channel/message/frame counts plus Mac-side `host_pipeline_state`
      (codec, peer/ICE, source capture, fallback, H.264 samples, RTP counters).
      Upload/build id `75cb4e45-9124-4fe5-be90-8323358749db` is `VALID` and
      attached to internal group `First Test Group`. `scripts/mac-up.sh` now
      launches the stable signed host binary via launchd with writable logs,
      Homebrew `ffmpeg` on PATH, and a longer dashboard wait; dashboard reports
      capture/input/signaling/relay/STUN healthy. H.6/H.7 remain unchecked until
      physical iPhone build 6 proves visible live desktop plus working input.
      Progress note 2026-06-04 @ 10:08 PM CDT: build 6 proved fallback rendering
      worked but also exposed stale fallback UI during reconnect (`pc=Closed`,
      `dc=closed`, `frame_rx=0`) and the overlay still said Windows. Build
      `1.0.0 (7)` now clears fallback frames whenever the session leaves
      `connected` and says `Waiting for host to answer...`. Mac launch crash was
      traced to Apple `CGYDisplayStreamFrameAvailable` from the startup
      `scrap`/CGDisplayStream probe; macOS startup now only enumerates monitors
      and checks Screen Recording permission, opening the live capturer only
      inside a real WebRTC video session. Build/upload id
      `bf0c44cd-7c62-4695-b40c-cc47198c137c` is `VALID` and attached to
      internal group `First Test Group`. H.6/H.7 remain unchecked until physical
      iPhone build 7 proves visible live desktop plus working input.
      Progress note 2026-06-05 @ 4:58 PM CDT: live dashboard proof showed the
      Mac host was capturing and publishing valid JPEG desktop frames
      (`/api/latest-frame.jpg` showed the desktop, frame sequence advancing,
      frame age under ~300ms) while TestFlight still rendered black. Root cause
      is architectural: Nexus is not the RustDesk iOS client core; it currently
      uses Nexus WebRTC/control code plus RustDesk-compatible `scrap` capture
      ideas. Short-term fix build `1.0.0 (9)` removes the risky manual
      `ui.Image` decode/dispose path from the iPhone fallback renderer and uses
      Flutter's managed `Image` pipeline with a new `FallbackFrameView`; live
      diagnostics now show `fallback_view=#...`. Verification passed:
      `flutter analyze`, `flutter test`, Apple validation. Build/upload id
      `a1b362e2-e771-49c3-bffe-32cb65c21d3b` is `VALID` and attached to
      internal group `First Test Group`. H.6/H.7 remain unchecked until the
      physical iPhone installs build 9 and proves visible live desktop plus
      working input. Full RustDesk behavior still requires replacing/embedding
      the Nexus custom stream/control stack with RustDesk-compatible client core
      instead of only borrowing capture patterns.
      Progress note 2026-06-05 @ 5:18 PM CDT: user-provided real-device
      screenshot showed `view=fallback`, `last_msg=host_frame`, `dc_rx=66`,
      `frame_rx=46`, `pc=RTCPeerConnectionStateConnected`,
      `dc=RTCDataChannelOpen`, `fallback=#46 640x360 34151B age=6ms`, but the
      stage still painted black. This proves Mac capture/network/data-channel
      delivery are working and narrows the failure to iPhone decode/paint. Build
      `1.0.0 (10)` now uses a sequential `ui.Image` decoder inside
      `FallbackFrameView` so frame floods cannot discard every decoded image,
      keeps the last decoded frame alive, and exposes iPhone-side
      `client_render_state` telemetry back to the Mac dashboard/API
      (`event`, `view`, `frame_rx`, fallback seq/bytes, decode error, stage
      size). The rebuilt/signed Mac `Nexus Host.app` is relaunched with the
      dashboard telemetry card, pairing code `F5P0CX`, and build/upload id
      `0f29cad3-1748-446e-b7b8-bf8547877471` is `VALID` and attached to
      internal group `First Test Group`. Verification passed: `flutter analyze`,
      `flutter test`, `cargo check`, `cargo test`, Apple validation. H.6/H.7
      remain unchecked until the physical iPhone installs build 10 and proves
      visible live desktop plus working input.
      Progress note 2026-06-05 @ 5:36 PM CDT: live build 10 iPhone telemetry
      reported `view=fallback`, `frame_rx=224`, `fallback=#224 640x360`,
      no decode error, but `stage=0x463`. Root cause found: portrait session
      video `Stack` could resolve to zero width because all video/gesture
      children were `Positioned.fill` inside a loose `DecoratedBox`/`ClipRRect`
      chain. Build `1.0.0 (11)` wraps the portrait session stage in
      `SizedBox.expand` and sets session stacks to `StackFit.expand`; expected
      telemetry after install is nonzero `stage`, e.g. `567x463`. Verification
      passed: `flutter analyze`, `flutter test`, Apple validation. Build/upload
      id `a27e4334-dda0-4573-912f-e203e28cc074` is `VALID` and attached to
      internal group `First Test Group`. H.6/H.7 remain unchecked until physical
      iPhone build 11 proves visible live desktop plus working input.
      Progress note 2026-06-05 @ 11:25 PM CDT: user-provided build 11/12
      screenshots proved the desktop stream is now visible, but also exposed two
      usability gaps: fallback frames were too soft (`640x360`/low JPEG filtering)
      and the Mac app picker did not enumerate enough running apps or zoom clearly
      to a selected window. Build `1.0.0 (13)` raises fallback JPEG defaults to
      1920px wide at quality 72, uses medium image filtering, expands macOS
      app/window enumeration to include foreground-capable apps plus app-only rows,
      returns window bounds to the iPhone, and switches to Pixel zoom centered on
      the selected window. Verification passed: `cargo check`, `cargo test`,
      `flutter analyze`, `flutter test`, Apple validation, Apple upload, and
      App Store Connect processing. Build/upload id
      `dfd4dcec-beff-4ef1-9b7b-e8e3df6aefcf` is `VALID`,
      `internalBuildState=IN_BETA_TESTING`; internal group `First Test Group` has
      `hasAccessToAllBuilds=true`, and tester `Conor G` is `INSTALLED`. H.6/H.7
      remain open until the physical iPhone installs build 13 and proves visible,
      sharper live desktop plus working input/app controls.
      Progress note 2026-06-05 @ 11:55 PM CDT: user-provided TestFlight
      screenshot showed pairing failed because the app tried
      `http://127.0.0.1:18080`. Root cause: build 13 was created without endpoint
      dart-defines, so the no-env compile fallback remained simulator-localhost;
      saved localhost endpoints also survived app updates. Build `1.0.0 (14)`
      makes release defaults use the current Mac Wi-Fi endpoint
      (`http://10.95.160.3:18080` / `http://10.95.160.3:18081`) and auto-resets
      saved loopback/old Ethernet endpoints (`127.0.0.1`, `localhost`, `::1`,
      `0.0.0.0`, `10.95.16.81`) back to the safe defaults. Verification passed:
      `flutter analyze`, `flutter test`, Apple validation, Apple upload, and
      App Store Connect processing. Build/upload id
      `71561fdc-d9c1-4ac0-9409-baab6590e38e` is `VALID`,
      `internalBuildState=IN_BETA_TESTING`. H.6/H.7 remain open until the
      physical iPhone installs build 14 and proves pairing reaches the Mac Wi-Fi
      endpoint plus live desktop/input/app controls.
      Progress note 2026-06-05 @ 12:20 AM CDT: after successful pairing, user
      reported intermittent blur, trackpad taps missing app targets, selected
      apps not filling/focusing precisely, and no native iPhone keyboard typing.
      Root causes found: macOS host ignored `relative=true` mouse moves, so
      trackpad deltas were treated as absolute points; macOS window bounds were
      AX logical points while the video/touch mapper uses capture pixels; and
      the mobile default stream profile stayed at Balanced (960p). Build
      `1.0.0 (15)` fixes macOS relative trackpad motion, advertises monitor
      Retina scale/origin, converts selected-window bounds into monitor-local
      video pixels before Pixel zoom, raises default/migrated stream profile to
      Ultra, and replaces the custom virtual keyboard overlay with a native
      iPhone keyboard text bar that sends typed text, Backspace, and Return.
      Verification passed: `cargo check`, `cargo test`, `flutter analyze`,
      `flutter test`, host app rebuild/restart, Apple validation, Apple upload,
      and App Store Connect processing. Build/upload id
      `f948ca58-d70d-48cd-9de0-8e711393d7d3` is `VALID`,
      `internalBuildState=IN_BETA_TESTING`. H.6/H.7 remain open until the
      physical iPhone installs build 15 and proves clear live desktop, precise
      app zoom/focus, trackpad click, and native keyboard input.
      Progress note 2026-06-05 @ 8:20 PM CDT: user-provided build 15
      screenshot proved live Mac video is visible, but tapping a visible remote
      text field did not reliably click/focus it and the native typing bar did
      not reliably raise the iPhone keyboard. Root cause found: the mobile click
      planner treated trackpad-mode taps as "click current host cursor" instead
      of "move to the rendered Mac pixel under the phone tap, then click".
      Build `1.0.0 (16)` makes every phone tap on the rendered Mac screen send
      an absolute host mouse move to the mapped remote pixel before clicking,
      keeps trackpad-relative behavior only for drags, forces the native
      `SessionTextInputBar` to request/show iOS text input on appear/tap/return,
      and tightens selected-window Pixel zoom with less padding, a higher zoom
      ceiling, and landscape toolbar/header reserve so selected apps fill the
      visible iPhone stage more precisely. Verification passed: `cargo check`,
      `cargo test`, `flutter analyze`, `flutter test`, host app rebuild/restart,
      Apple validation, Apple upload, and App Store Connect processing. Build
      id `b63ea670-0b67-4f08-a62d-3f1b5ed68e4f` is `VALID`; internal group
      `First Test Group` has `hasAccessToAllBuilds=true`. Fresh Mac host
      pairing code after restart was `VKPLV9`; dashboard status reported
      `capture_ready=true`, `input_ready=true`, `signaling_connected=true`, and
      `relay_active=true`. H.6/H.7 remain open until the physical iPhone
      installs build 16 and proves exact tap-to-Mac-pixel clicks, native
      keyboard typing into a focused remote field, and selected-app zoom/focus.
      Progress note 2026-06-06 @ 8:24 AM CDT: runtime/QOL improvement list was
      saved in `docs/2026-06-06-runtime-qol-improvements.md` and implemented.
      Build `1.0.0 (17)` adds adaptive quality, richer health HUD, commanded
      cursor overlay, explicit tap/drag labels, automatic native keyboard
      affordance after remote taps, trusted reconnect marking, and selected-window
      host-side crop streaming so selected apps encode as their own stream
      region instead of a magnified full desktop. Verification passed:
      `flutter test`, `flutter analyze`, `cargo check --manifest-path
      apps/host-daemon/Cargo.toml`, `cargo test --manifest-path
      apps/host-daemon/Cargo.toml`, host app rebuild/restart, Apple validation,
      Apple upload, and App Store Connect processing. Build id
      `ce44fdd4-89f3-4dcc-b375-c4735b3ae2c4` is `VALID`; internal group
      `First Test Group` has `hasAccessToAllBuilds=true`. Fresh Mac host
      pairing code after restart was `7IMZOH`; dashboard status reported
      `capture_ready=true`, `input_ready=true`, `signaling_connected=true`, and
      `relay_active=true`. H.6/H.7 remain open until the physical iPhone installs
      build 17 and proves exact tap-to-Mac-pixel clicks, native keyboard typing
      into a focused remote field, selected-app crop/focus, and working controls.
      Progress note 2026-06-06 @ 9:03 AM CDT: live TestFlight build 17 session
      showed connection health, but user reported lag and taps not clicking the
      intended Mac UI. Dashboard telemetry showed the native renderer stuck at
      `640x360` while adaptive quality repeatedly reconfigured the host encoder
      between low/high profiles. Build `1.0.0 (18)` stabilizes adaptive quality
      with sustained-pressure/sustained-recovery windows, starts direct sessions
      at Ultra/40 Mbps defaults, replaces instant click up/down with a 55 ms
      real press/release, and emits `tap_local`, `tap_stream`, and `tap_host`
      telemetry for live diagnosis. Verification passed: `flutter analyze`,
      focused adaptive/coordinate/click tests, full `flutter test`, Apple
      validation, Apple upload, and Apple build-status processing. Delivery id
      `4e5cb94a-16ea-4933-91e0-961942c42991` is `VALID`. H.6/H.7 remain open
      until the physical iPhone installs build 18 and proves exact
      tap-to-Mac-pixel clicks, native keyboard typing into a focused remote
      field, selected-app crop/focus, and working controls.
      Progress note 2026-06-06 @ 9:47 AM CDT: user-provided build 18 screenshots
      showed the stream connected but reporting `Low · 640x360 · 1fps`, selected
      Cursor focus still not filling the iPhone viewport, no visible cursor, and
      no reliable clicking. Live host telemetry showed `frame_rx=0`, native
      renderer `640x360`, and host H.264 sample counts near 1 fps because macOS
      capture returns no new frame when the desktop pixels are static. Build
      `1.0.0 (19)` fixes the root cause by caching the last captured Mac frame
      and feeding it to the encoder every target frame interval, forcing mobile
      sessions away from persisted Low/adaptive settings, using Fill mode for
      selected app/window focus, showing the phone-side cursor overlay on
      touch-down, increasing tap jitter tolerance, and logging applied host
      `session_config` crop values. Verification passed: `cargo check`, full
      `cargo test`, `flutter analyze`, full `flutter test`, host app
      rebuild/restart, Apple validation, Apple upload, and Apple build-status
      processing. Delivery id `1a64b865-b33c-4963-b001-130dcc0c2b21` is
      `VALID`. Fresh Mac host pairing code after restart was `UGAWGZ`. H.6/H.7
      remain open until the physical iPhone installs build 19 and proves smooth
      stream stats, exact tap-to-Mac-pixel clicks, visible cursor overlay, native
      keyboard typing into a focused remote field, selected-app fill/crop/focus,
      and working controls.
      Progress note 2026-06-06 @ 1:24 PM CDT: user-provided build 20 testing
      still showed roughly 13-14fps despite low latency. Diagnosis found the
      old black-screen fallback workaround was now the performance bottleneck:
      the Mac host encoded/sent 1920x1080 base64 JPEG `host_frame` messages at
      10fps inside the same loop as WebRTC, and the mobile render strategy
      preferred any fallback frame over the native `RTCVideoView`. Build
      `1.0.0 (21)` fixes that path by preferring native WebRTC whenever a
      renderer exists, and the current Mac host disables fallback JPEG by
      default (`NEXUS_FALLBACK_FRAME_FPS=0`). Verification passed: `flutter
      analyze`, full `flutter test`, `cargo check --manifest-path
      apps/host-daemon/Cargo.toml`, full `cargo test --manifest-path
      apps/host-daemon/Cargo.toml`, host app rebuild/restart, Apple upload, and
      App Store Connect processing. Delivery id
      `fb5f7f7e-70a7-4ef3-a45f-5ee18dbb7b55` is `VALID`. Fresh Mac host pairing
      code after restart was `S76MGD`. H.6/H.7 remain open until the physical
      iPhone installs build 21 and proves near-60fps native WebRTC video, exact
      tap-to-Mac-pixel clicks, visible cursor overlay, native keyboard typing,
      selected-app fill/crop/focus, and working controls.
      Progress note 2026-06-06 @ 1:51 PM CDT: diagnosis continued from build
      21 low-FPS proof. The second bottleneck was the host loop: it submitted
      raw BGRA to ffmpeg only when `scrap` produced a new capture generation,
      then replayed the last encoded H.264 access unit on intervening ticks;
      iPhone decode/render stats can drop those stale AUs instead of counting
      them as fresh frames. The loop also slept `work time + frame delay`
      instead of fixed target cadence. Build `1.0.0 (22)` and the rebuilt Mac
      host now feed the current BGRA frame to H.264 every target tick, use
      fixed cadence, report raw frames submitted/dropped/repeated, report
      ICE direct-vs-relay path/RTT/candidates, and mark low decoded FPS as
      degraded even when latency is low. Verification passed: `flutter
      analyze`, full `flutter test`, `cargo check --manifest-path
      apps/host-daemon/Cargo.toml`, full `cargo test --manifest-path
      apps/host-daemon/Cargo.toml`, host app release rebuild/sign/restart,
      Apple upload, and App Store Connect processing. Delivery id
      `f9fb381a-8639-4a12-9555-64e444c4637f` is `VALID`. Fresh Mac host pairing
      code after restart was `GA468S`. H.6/H.7 remain open until the physical
      iPhone installs build 22 and proves near-60fps native WebRTC video, exact
      tap-to-Mac-pixel clicks, visible cursor overlay, native keyboard typing,
      selected-app fill/crop/focus, and working controls.
      Progress note 2026-06-06 @ 3:07 PM CDT: user-provided build 22 testing
      showed FPS improved but still below 60, and selecting Codex/app focus did
      not leave the selected app scaled alone. Live log diagnosis showed direct
      ICE path, host-side sample rate below target, and the selected-app crop
      being applied then cleared immediately: `crop=Some(...)` followed by
      `crop=None`. Root cause: mobile resent the same `monitor_index` in session
      prefs after setting `stream_crop`, and host `select_monitor()` cleared
      crop even when the monitor was unchanged. Build `1.0.0 (23)` fixes that
      crop reset, changes selected-app focus from cover-fill to contain-fit so
      the entire selected app remains visible on iPhone, and removes redundant
      ffmpeg `scale` filtering when Rust has already pre-scaled the encoder
      frame. Verification passed: `flutter analyze`, full `flutter test`,
      `cargo check --manifest-path apps/host-daemon/Cargo.toml`, full
      `cargo test --manifest-path apps/host-daemon/Cargo.toml`, host app release
      rebuild/sign/restart, Apple upload, and App Store Connect processing.
      Delivery id `1320708c-760b-4bf9-82bb-392298515a8f` is `VALID`. Fresh Mac
      host pairing code after restart was `FRF0LP`. H.6/H.7 remain open until
      the physical iPhone installs build 23 and proves near-60fps native WebRTC
      video, exact tap-to-Mac-pixel clicks, visible cursor overlay, native
      keyboard typing, selected-app full-visible crop/focus, and working
      controls.

### ✅ VERIFICATION GATE H (the "both programs, $0" bar)

- [ ] **H.6** The iPhone installs **Nexus Remote** via free provisioning and launches
      (image ① Home/Devices).
- [ ] **H.7** With the **Mac host** (Phase G `.app`) running, the iPhone pairs (over
      LAN now, or NetBird after Phase L) and shows the **live macOS desktop** + working
      trackpad/keyboard — **both programs talking, zero paid services.**

---

## Phase I — Scale the macOS desktop to the iPhone screen

**Goal:** the macOS desktop fits/fills the iPhone screen and **touches land on the
right pixel**. Mostly **verification** — the client already implements this:
`RTCVideoView` `objectFit`, pinch-zoom + two-finger pan (`session_screen.dart`
`_currentScale`, clamp 0.5–6.0), persisted **scaling modes** `fit / readable / pixel
/ fill` (`providers/theme_provider.dart`), and a coordinate mapper
(`utils/remote_coordinate_mapper.dart` `mapLocalToRemote`). New work = make it
correct against the **macOS Retina** capture resolution from Phase B.

### Tasks

- [x] **I.1** Host advertises its true capture size. The mapper needs host pixel
      `width×height` (e.g. Retina 2880×1800). Source it from the macOS monitor list
      (`enumerate_monitors`, Phase B.2) / `session_control`; build the mobile
      `RemoteCoordinateMapper` with those, not a hardcoded 1920×1080.
      Progress note 2026-06-05: macOS monitor enumeration now publishes capture
      pixel width/height, pixel origin, and Retina `scale_factor`.
- [ ] **I.2** `mapLocalToRemote` must invert the active `objectFit`/letterbox: under
      `fit` (aspect-fit, black bars) a tap in the bars clamps; a tap on content maps
      to the matching host pixel. Test four corners + center.
- [x] **I.3** Retina factor: scrap captures at **pixel** resolution while macOS input
      (Phase C `Coordinate::Abs`) may expect **points**. If the cursor lands at
      half/double offset, that's the 2× backing scale — reconcile once and document
      whether the mapper or the host owns the divide-by-`scale_factor`.
      Progress note 2026-06-05: host owns the conversion. Mobile sends
      monitor-local video pixels; macOS input converts absolute pixel coordinates
      to display points using the selected monitor's scale/origin. Relative
      trackpad movement is sent as true relative motion.
- [x] **I.4** Expose the modes in session **Settings** (already persisted): `fit`
      (whole desktop), `fill` (fill width, pan vertically), `pixel` (1:1 + pan),
      `readable` (zoomed for legibility). Default `fit`.
      Progress note 2026-06-05: selected app/window rows now switch to Pixel mode
      and center/scale the chosen window so the stream fills the iPhone stage more
      clearly.

### ✅ VERIFICATION GATE I

- [ ] **I.5** `fit` shows the entire macOS desktop, no overflow. Tapping a Dock icon
      on the iPhone clicks **that exact** Dock icon on the Mac (within a few px).
      Pinch-zoom + pan work; `fill`/`pixel` reposition correctly.

---

## Phase J — Seamless app / window switching

**Goal:** switch between macOS apps from the iPhone (image ② app picker / "Monitors"
row). The **client is already built** — `widgets/app_picker_sheet.dart`,
`session.windowsStream`, `listWindows()` → `{"type":"list_windows"}`,
`focusWindow(id)` → `{"type":"focus_window",…}`, `models/remote_window.dart`. The
**host side is the gap:** `apps/host-daemon/src/window_list.rs` lists + focuses
windows on **Windows only**; non-Windows returns empty + a no-op.

### Tasks

- [x] **J.1** Implement macOS `list_visible_windows()` in `window_list.rs` via
      System Events accessibility enumeration: collect foreground-capable apps,
      window titles, app-only rows, and window bounds (`x/y/width/height`) for
      iPhone-side selected-window zoom. Manual host-side enumeration on this Mac
      returned Finder, Simulator, Claude, Code, TextEdit, Chrome, Calendar,
      Preview, System Settings, and Codex rows.
- [x] **J.2** Implement macOS `focus_window(id)`: activate the owning app via
      System Events and AXRaise the specific named window when present. App-only
      rows activate the app without zoom bounds.
- [x] **J.3** Wire the input-channel handlers (`input.rs process_json` / `session.rs`)
      so `list_windows` → `window_list::windows_json()` (already returns the list) and
      `focus_window` → `window_list::focus_window(id)` on macOS. Fix the stale "Windows
      host" copy in `app_picker_sheet.dart` (cosmetic).
- [ ] **J.4** (Optional) **Per-app stream scoping.** Today capture = full desktop, so
      switching apps brings them forward and the full-screen stream follows (simple +
      robust — recommended). True single-window capture (ScreenCaptureKit
      `SCContentFilter` per window) is a later enhancement — note in Decisions.

### ✅ VERIFICATION GATE J

- [ ] **J.5** Opening the app picker on the iPhone lists the Mac's running apps;
      tapping "Safari" brings Safari to the front on the Mac and the iPhone stream
      follows. Switching between three apps is seamless.

---

## Phase K — Voice input (voice-to-text), on-device, FREE

**Goal:** speak into the iPhone → transcribe **on-device** → inject as keystrokes on
the Mac (image ③ Keyboard gets a mic affordance). Uses the iOS **Speech framework**
(`SFSpeechRecognizer`) via the `speech_to_text` Flutter plugin in **on-device mode**
— no cloud, no API key, **no cost.**

### Tasks

- [ ] **K.1** Add `speech_to_text` to `apps/mobile/pubspec.yaml` (free native-iOS
      plugin). `flutter pub get` + `pod install`.
- [ ] **K.2** `Info.plist`: add `NSSpeechRecognitionUsageDescription` ("Nexus turns
      your speech into keystrokes on the remote Mac."). `NSMicrophoneUsageDescription`
      is already present. Request both on first use.
- [ ] **K.3** Force on-device recognition (privacy + zero reliance):
      `speech.listen(…, onDevice: true)` → `requiresOnDeviceRecognition = true`. Use
      the device locale; if its on-device model isn't downloaded, show a clear message
      — do **not** silently fall back to cloud.
- [ ] **K.4** UI: add a **mic button** to `widgets/session_toolbar.dart` (next to
      Keyboard) or `widgets/virtual_keyboard.dart`. Press-and-hold to dictate; show
      the interim transcript; send on final.
- [ ] **K.5** Send the transcript over the **existing** `TypeText` path — **no host
      code change:** `{"type":"type_text","text":"<final transcript>"}` →
      `input.rs process_json` → `type_text` → Phase C `enigo.text()` / CGEvent.
- [ ] **K.6** (Optional) **Voice commands**, not just dictation: match a small local
      grammar before typing — "switch to Safari" → `focus_window` (Phase J), "press
      enter" → `KeyPress(Enter)`, "scroll down" → `MouseScroll`. All on-device. Scope
      in Decisions.

### ✅ VERIFICATION GATE K

- [ ] **K.7** Holding the mic and saying "hello world" types "hello world" into the
      focused Mac app. With Wi-Fi **and** cellular off (airplane mode), dictation still
      works — proving on-device, no network, no paid API.

---

## Phase L — Remote connectivity: NetBird mesh (FREE) + self-hosted STUN

**Goal:** host + iPhone reach each other **off-LAN with no paid services and no
public IP**, via a **NetBird** WireGuard mesh. On the same Wi-Fi you don't need this;
NetBird is the zero-cost remote path that replaces any VPS / port-forward idea.

### Tasks

- [ ] **L.1** Stand up NetBird (either is free):
  - **Self-hosted (no third-party reliance):** run the NetBird control plane
    (management + signal, ships its own coturn) on a box you own — even this Mac or a
    Pi — per the NetBird self-host guide. 100% free / OSS.
  - **NetBird free tier:** use `app.netbird.io` free plan to skip hosting the control
    plane. Free; minor third-party reliance.
- [ ] **L.2** Join both ends: NetBird daemon on the **Mac host**, the **NetBird iOS
      app** on the iPhone (free). Each gets a stable `100.x` mesh IP with automatic
      WireGuard NAT traversal.
- [ ] **L.3** Point the iPhone at the Mac's **NetBird IP** in the three URLs via the
      in-app **Settings → self-hosted server** field — no rebuild to switch between LAN
      and mesh. `rendezvous` + `relay` keep running locally on the Mac.
- [ ] **L.4** ICE over the mesh: in the Phase D.3 interface filter **allow** the
      NetBird device (its `utunX` / `wt0`) so WebRTC forms host/srflx candidates on the
      mesh; self-hosted `relay` TURN stays the fallback, self-hosted STUN per D.2.
- [ ] **L.5** TLS/ATS: WireGuard already encrypts, so plain `http/ws` over the mesh IP
      is fine — add a narrow ATS exception for the mesh subnet, or use **mkcert** (free)
      for a locally-trusted cert. **No paid cert, no public domain.**

### ✅ VERIFICATION GATE L

- [ ] **L.6** iPhone on **cellular** (Wi-Fi off), Mac on its own network, both on the
      NetBird mesh: the iPhone pairs via the Mac's NetBird IP and shows the live macOS
      desktop. Remote, **$0**, no public IP, no port-forward.

---

## Setup & navigation — gap assessment (expert review 2026-06-03)

**Two audiences, one bar each.**
- **You (dogfood):** start the host with one action; permission prompts are guided;
  pair by scanning a QR; never touch a terminal/env var for day-to-day use.
- **Future users:** install two apps, follow an in-app first-run, never touch
  Xcode/terminal/IPs. Honest limit: *free distribution* is technical (see
  §Distribution); the experience **after install** is the same seamless flow.

**Assessed against the tree (evidence in parens):**

| # | Area | Today | Gap → seamless target |
|---|------|-------|----------------------|
| 1 | Host startup | 3 processes by hand — `rendezvous`, `relay`, `host-daemon` separate; `main.rs` doesn't spawn the servers | host `.app` **supervises all three** (children or `launchd`), one launch |
| 2 | Host control | **no macOS menu-bar** (`tray.rs` is a Windows-only no-op) | menu-bar: status dot, **pairing QR**, network mode (LAN/NetBird), Quit |
| 3 | Host permissions | manual TCC + manual relaunch (B/C) | **guided**: detect (`CGPreflightScreenCaptureAccess`, `AXIsProcessTrusted`), deep-link the exact Settings pane, prompt relaunch |
| 4 | Pairing | host shows a **text code only** (`dashboard.rs`); iPhone already has a **QR scanner** (`mobile_scanner`, `pairing_screen.dart`) with **nothing to scan** | host renders a **QR** = `{server URL + code}` → scan = zero typing (closes a half-built loop) |
| 5 | Discovery | **Bonjour declared but unused** (`Info.plist NSBonjourServices`; no mDNS code) | host **advertises `_nexus._tcp`**; app **auto-lists nearby hosts** — no IP entry on LAN |
| 6 | Server address | typed/threaded through pairing+devices (`server_config_provider`) | QR/discovery remove typing; keep a **manual field** as fallback |
| 7 | Client onboarding | **no welcome/first-run/permissions** — 5 screens only; empty state is just "Tap Join Network to pair your first PC" (`devices_screen.dart`) | **first-run wizard**: welcome → permissions → add-device |
| 8 | Client permissions | local-network/camera/mic/speech requested ad hoc | onboarding explains + requests each; **Settings shows status** + re-request |
| 9 | Remote setup | NetBird fully manual (Phase L) | guided "**Remote access**" toggle: install NetBird, join, **auto-fill mesh IP** |
| 10 | Navigation / IA | rich Settings exist (DISPLAY/INPUT/NETWORK/SECURITY/Scaling) but **no Voice, no server card in Settings**; server health scattered | clear IA: **Devices** (hosts + health card), **Recent**, **Settings** (+ **Voice**, + **Server/Remote**); prominent **+ Add device** |
| 11 | Updates | dashboard has an updates stub | host self-update (**Sparkle**, free) for the ad-hoc `.app`; app via re-sideload/optional TestFlight |
| 12 | Distribution | free sideload = 7-day, Xcode, ~3-app cap; ad-hoc host = Gatekeeper right-click-Open | see §Distribution — free self-host is the product; paid Apple path is an optional growth toggle |
| 13 | Setup docs/scripts | many **scattered, Windows-heavy** scripts (`dev-up.*`, `mac-connect.sh`, `setup-ios.sh`, `run-ios-now.command`, …) | one `scripts/mac-setup.command` (double-click) + a **SETUP.md** per role |

---

## Phase M — Seamless host setup (macOS menu-bar app) [zero-paid]

**Goal:** one launch, guided grants, scan-to-pair. Builds on Phase G's `.app`.

- [ ] **M.1** **Supervise the stack:** the host `.app` (or `host-daemon`) spawns +
      health-monitors `rendezvous` and `relay` as child processes (or installs a
      per-user `launchd` agent). One launch starts all three; one quit stops them.
- [ ] **M.2** **macOS menu-bar item** (replace the Windows-only `tray.rs` with a
      `#[cfg(target_os="macos")]` impl, e.g. `tray-icon`/`objc2`): status dot
      (capturing / waiting / error), **Show Pairing QR**, **Network: LAN ⇄ NetBird**,
      **Open dashboard**, **Quit**.
- [ ] **M.3** **Guided permissions:** at launch check `CGPreflightScreenCaptureAccess()`
      + `AXIsProcessTrusted()`; if missing, show a sheet explaining *why* and deep-link
      the exact pane —
      `x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture`
      / `…?Privacy_Accessibility` — then prompt relaunch.
- [ ] **M.4** **Pairing QR:** render a QR for `nexus://pair?host=<url>&code=<code>` on
      the dashboard (`dashboard.rs`) **and** the menu-bar (`rendezvous` already mints
      the code — just encode URL+code). Feeds the scanner the iPhone already has.
- [ ] **M.5** **mDNS advertise** `_nexus._tcp` (name, port, device id) so the app finds
      the Mac with no typing. Pure-LAN, free.
- [ ] **M.6** **Launch at login** toggle (`SMAppService`).
- [ ] **M.7** **First-run host wizard:** permissions → choose LAN or NetBird (Phase L)
      → show the QR.

### ✅ VERIFICATION GATE M

- [ ] **M.8** **One** app launch brings up capture + servers, prompts for any missing
      grant with a working deep-link, and shows a pairing **QR** in the menu-bar; it
      auto-starts after logout/login. No terminal, no env vars.

---

## Phase N — Seamless client onboarding & navigation [zero-paid]

**Goal:** first launch → grants → discover/scan → paired in under a minute, no typing.

- [ ] **N.1** **First-run wizard** (new — today there are only 5 screens, no
      onboarding): Welcome → Permissions → Add your first device. Gate behind a
      "seen onboarding" flag (reuse prefs/`theme_provider`).
- [ ] **N.2** **mDNS discovery:** browse `_nexus._tcp` (Bonjour already declared in
      `Info.plist`) and show **nearby hosts** on Devices; tap → pair. Add a free
      discovery plugin (`nsd`/`bonsoir`).
- [ ] **N.3** **QR pairing end-to-end:** the scanner exists — parse
      `nexus://pair?host=&code=` (M.4), **auto-set the server URL**, pair in one scan.
- [ ] **N.4** **Permissions screen** + Settings status: Local Network, Camera (QR),
      Microphone + **Speech** (Phase K). Explain each; re-request from Settings.
- [ ] **N.5** **Surface the server / health card** (image ①) on Devices, with a clear
      **manual "Self-hosted server" field** as the fallback, plus a **Remote
      (NetBird)** entry (Phase L).
- [ ] **N.6** **Empty + transitional states** on Devices/Recent (first-run, no-hosts,
      offline-host, connecting, failed) — never a blank list.
- [ ] **N.7** **Navigation tidy:** add **Voice** (Phase K) + **Scaling mode** (Phase I,
      already persisted) to session Settings/toolbar; keep the 3-tab shell, make
      **+ Add device** prominent.

### ✅ VERIFICATION GATE N

- [ ] **N.8** Fresh install → onboarding explains + requests permissions → the Mac
      **appears automatically** (mDNS) or **one QR scan** pairs it → live desktop. **No
      IP typed, no terminal, under a minute.**

---

## Decisions (fill in as you implement)

- **Input lib:** `enigo` for mouse/key/scroll injection, plus direct
  `core-graphics` Command+V for exact `type_text`. `enigo::Enigo` is not stored
  on `InputHandler` because the macOS handle is not `Send`; per-event handles
  keep the host async-safe.
- **Capture backend:** `scrap`/CGDisplayStream (recommended, already a dep) vs
  ScreenCaptureKit (more modern, more code) → `scrap`/CGDisplayStream.
- **Ctrl vs Cmd mapping** on macOS (literal 1:1 vs remap copy/paste to ⌘) →
  literal 1:1 for Phase C; polish remap remains Phase F.
- **Client target / install:** iPhone 13 sim (bring-up) → **real iPhone via free
  Apple-ID provisioning** (default, $0) → TestFlight only if you opt into the paid
  Program → _____
- **Remote networking:** **NetBird self-hosted** control plane (zero third-party) vs
  NetBird free tier (easier) — both free; LAN needs neither → _____
- **macOS host run:** ad-hoc-signed local `.app` (free, default) vs Developer-ID +
  notarized for other Macs (optional, **paid**) → _____
- **App switching:** full-desktop stream follows focus (simple, recommended) vs
  per-window ScreenCaptureKit capture (later) → _____
- **Voice scope:** dictation only (type transcript) vs dictation + local voice
  commands (focus app / keys / scroll) → _____
- **Retina scale owner:** mapper divides by `scale_factor` vs host injects in pixels
  (decide once so taps land) → _____

---

## Rollback

The working branch `feature/h264-video-track` isolates everything:
```bash
git switch -                       # back to the previous branch, or
git checkout feature/h264-video-track -- .   # discard working-tree changes
```
The macOS host changes are additive behind `#[cfg(target_os = "macos")]`, so the
Windows path is untouched and revertible independently.

---

## Appendix — files this retarget touches (host = macOS)

| Phase | File | Change |
|-------|------|--------|
| A | shell | `rustup default stable`; build Go servers as native macOS binaries |
| B | `apps/host-daemon/src/capture.rs` | **`MacCapturer` via scrap** replaces black `GenericCapturer`; real `enumerate_monitors` on macOS |
| C | `apps/host-daemon/src/input.rs` | macOS `CGEvent`/enigo inject replaces all non-win stubs; macOS clipboard |
| C | `apps/host-daemon/Cargo.toml` | add `enigo` under `cfg(target_os="macos")` |
| D | `apps/host-daemon/src/encoder.rs` | add `h264_videotoolbox` branch + macOS-first preference |
| D | `apps/host-daemon/src/session.rs` | macOS ICE interface/IP filter (utun/awdl/vmnet…); keep `<MAC_LAN_IP>` |
| D | `apps/host-daemon/src/config.rs` | default `relay_server` = `http://<MAC_LAN_IP>:18081` |
| D | `apps/host-daemon/src/network.rs` | `"platform": std::env::consts::OS` instead of hardcoded `"windows"` |
| E | `apps/mobile` | **no code change** — run on iPhone sim with `127.0.0.1` defines |
| F | `CLAUDE.md`, `changes_summary.md`, `PROGRESS.md`, incident docs | doc updates |
| F (opt) | `apps/mobile/lib/widgets/device_list_tile.dart`, `screens/session_screen.dart` | macOS device icon |
| **G** | `apps/host-daemon` (new `Nexus Host.app` bundle + `Info.plist`) | **Program #1** — release build; **ad-hoc-signed (free)**; Developer-ID notarize optional/paid |
| **H** | `apps/mobile/ios/Runner.xcodeproj` (`DEVELOPMENT_TEAM` = free Personal Team) | **Program #2** — `flutter run --release` to device via **free provisioning**; TestFlight optional/paid |
| **I** | `apps/mobile/lib/utils/remote_coordinate_mapper.dart`, `providers/theme_provider.dart`, `screens/session_screen.dart` | scale to iPhone screen — verify vs macOS Retina; modes fit/readable/pixel/fill (client already built) |
| **J** | `apps/host-daemon/src/window_list.rs` (+ `session.rs`/`input.rs` handlers) | macOS `list_visible_windows` + `focus_window` (CGWindowList / NSRunningApplication); client `app_picker_sheet` already built |
| **K** | `apps/mobile/pubspec.yaml` (`speech_to_text`), `ios/Runner/Info.plist`, `widgets/session_toolbar.dart` | on-device voice→text → existing `type_text`; **no host change** |
| **L** | NetBird (Mac daemon + iOS app); `session.rs` ICE filter allows mesh iface | free remote WireGuard mesh; iPhone targets the Mac's `100.x` via the in-app server field |

**Unchanged from the prior plan (already done, do not redo):** `servers/relay`
TURN server; mobile recvonly transceiver + `RTCVideoView` + TURN creds + JPEG
deletion; iOS `Info.plist` permissions; `DevicePlatform` enum; the client-side
scaling/coordinate-mapper and app-picker UI (host side is the gap — Phases I/J).

---

## Feature coverage vs the reference image (3 iPhone screens)

| Image element | Where | Status for Mac+iPhone |
|---------------|-------|------------------------|
| ① Connect-to-ID / pairing code / Your ID | `pairing_screen.dart`, rendezvous | ✅ works |
| ① Saved devices (OS + IP + Online) | `device_list_tile.dart` | ✅ — shows **macOS** after Phase D.4 (icon polish optional) |
| ① Self-hosted server "Healthy" / Relay ready | `server_config_provider`, dashboard | ✅ — points at the Mac; **the** field used for LAN/NetBird switch |
| ② Connection · Secure (End-to-end) | DTLS-SRTP now; Noise post-demo | ✅ transport encrypted |
| ② Toggles: Keyboard / Mouse·Trackpad | input channel + Phase C | ✅ after Phase C |
| ② Toggle: File transfer | — | ⚠️ **not implemented** — future (own data channel); out of scope here |
| ② Unattended access | config | ⚠️ partial/future |
| ③ Live remote desktop | `RTCVideoView` + Phases B/D | ✅ after Gate F (shows macOS desktop) |
| ③ Latency badge ("18 ms") | `quality_indicator.dart` | ✅ real RTT |
| ③ Toolbar: Keyboard / Mouse / Monitors / Settings / Disconnect | `session_toolbar.dart` | ✅ client built |
| ③ Toolbar: **Monitors** / app picker | `app_picker_sheet.dart` + Phase J | ✅ after Phase J (macOS window list) |
| ③ Floating trackpad + L/R buttons | `session_screen.dart` | ✅ → drives macOS cursor (Phase C + I) |
| (new) Voice → text mic | Phase K | ➕ added on-device, free |
| ③ Scale desktop to phone | Phase I | ✅ fit/readable/pixel/fill |

Legend: ✅ in scope & reachable · ➕ new in this plan · ⚠️ acknowledged gap (File
transfer + full Unattended access are **future**, not part of the "make it work,
both programs, $0" bar).

---

## Security & privacy notes (still zero-paid)

- **Transport:** WebRTC DTLS-SRTP today; Noise XX over the data channel post-demo
  (`docs/5-TECH-ARCHITECTURE.md`). End-to-end, no third-party key service.
- **TURN secret:** set `NEXUS_TURN_SECRET` to a real value in any non-throwaway run
  (the dev fallback logs a warning). Self-hosted — no managed-TURN credentials.
- **macOS TCC:** the host needs **Screen Recording** (Phase B) + **Accessibility**
  (Phase C); a packaged signed `.app` (Phase G) keeps both grants stable.
- **Voice:** on-device only (`requiresOnDeviceRecognition`) — audio never leaves the
  iPhone; works in airplane mode.
- **NetBird:** WireGuard (modern, audited crypto). Self-host the control plane to
  keep everything on infrastructure you own.
- **No secrets in git:** keep `NEXUS_TURN_SECRET`, Apple IDs, NetBird setup keys in
  `.env.local` (gitignored).

---

## Troubleshooting matrix

| Symptom | Likely cause | Fix |
|---------|--------------|-----|
| Video black, session stable | Screen-Recording TCC missing (Phase B) | Grant + relaunch the host app/terminal |
| Trackpad/keys do nothing | Accessibility TCC missing (Phase C) | Grant + relaunch |
| Host log shows `libx264`, not videotoolbox | encoder detection (Phase D.1) | confirm `ffmpeg -encoders | grep videotoolbox`; fix pref list |
| iPhone shows host as "Windows" | `network.rs` platform string (D.4) | report `std::env::consts::OS` |
| Taps land offset | Retina scale / mapper (Phase I.3) | reconcile pixel vs point once |
| App picker empty on macOS | `window_list.rs` non-win stub (Phase J) | implement CGWindowList |
| Works on Wi-Fi, not on cellular | no mesh (Phase L) | join both ends to NetBird; allow mesh iface in ICE |
| App won't launch after a week | free-provisioning 7-day expiry (H.4) | `flutter run` again to re-sign |

---

## Definition of done (acceptance — all $0)

1. **Gate F:** iPhone (sim) shows the **live macOS desktop**, stable > 2 min, trackpad
   + keyboard drive the Mac.
2. **Gate H:** the app runs on a **real iPhone** via **free** provisioning and pairs
   with the Mac host — no paid account.
3. **Gate I:** desktop **scales to the iPhone screen** (fit/fill/pixel/readable) and
   taps land on the right pixel.
4. **Gate J:** **switch between macOS apps** from the iPhone seamlessly.
5. **Gate K:** **voice-to-text** types into the focused Mac app, on-device (airplane
   mode).
6. **Gate L:** works **remotely over NetBird** (iPhone on cellular), no public IP, no
   paid service.
7. **Cost ledger (§0.0) holds:** every required component is self-hosted or free;
   TestFlight + notarization remain unused (optional).
8. **Gate M:** **one** macOS app launch brings up host + servers, guides any missing
   permission, and shows a scannable pairing **QR**; auto-starts after login.
9. **Gate N:** a fresh-install iPhone is guided through permissions and **paired in
   under a minute by discovery or one QR scan** — no IP typed, no terminal.

---

## Distribution — the honest zero-paid reality (for "future users")

| Path | Cost | Friction | Use when |
|------|------|----------|----------|
| **iPhone — free sideload** (Xcode / AltStore) | **$0** | technical; **7-day** re-sign; ~3-app cap | you + a few technical users |
| iPhone — TestFlight | paid ($99/yr) | easy link, ≤10k testers | broad beta — **optional** |
| iPhone — App Store | paid | review; frictionless | public launch — **optional** |
| **macOS host — ad-hoc `.app`** (right-click → Open) | **$0** | one Gatekeeper warning, first open | you + technical users |
| macOS host — notarized `.dmg` | paid | double-click, no warning | non-technical users — **optional** |
| **Remote networking — NetBird** | **$0** | install NetBird both ends (Phase L) | all off-LAN use |

**Recommendation:** ship the **free self-host path as the product** — menu-bar host
`.app` (M) + onboarding app (N) + a one-double-click `scripts/mac-setup.command` and a
`SETUP.md` per role. Treat paid Apple enrollment (TestFlight / notarized `.dmg`) as a
**later growth toggle, never a dependency.** The §0.0 cost ledger stays **$0** for you
and any user willing to do a one-time free sideload.

# Nexus Remote — Video Path Rewrite Plan (H.264 Track + TURN)

**Document ID:** REFACTOR-VIDEO-2026-05-28
**Status:** In progress — **Windows side fully ready.** Phase 0 Gate 0 and Phase 1 Gate 1 passed; Task 1.9 firewall rules created+verified (elevated). Phase 0/1 committed as `30b02c2 feat(host,relay): H.264 WebRTC video track + pion TURN relay (Phase 0-1)` and **pushed** to `origin/feature/h264-video-track` (HEAD == origin) — Mac can pull it. Live Windows services confirmed: relay `turn_addr=10.95.16.165:3478`, host `signaling/stun/relay/capture/input=true`, `local_ip=10.95.16.165`. **Phase 2 DONE on Mac** (Gate 2 passed: analyze clean, 12/12 tests, simulator launches). **Both sides ready for Phase 3 E2E.** ⚠️ Known: Mac worked on a divergent local `feature/h264-video-track` (its own Phase 0/1 edits; never pulled `30b02c2`) — this does NOT block Phase 3 (Windows runs all backend, Mac runs only Flutter) but must be reconciled at PR time (Task 3.6): Windows Go/Rust is source of truth, take only Mac's Flutter Phase 2 changes.
**Author:** Generated for Nexus Remote, 28 May 2026
**Revision:** rev 2 — 28 May 2026. Synced Phase 0 to the as-built `main.go` (EventHandler allocation logging + dual udp/tcp TURN URLs) and added a stale-port pre-flight. See the IDE/agent directive immediately below.

> ## ⚠️ FOLLOW THIS DOCUMENT VERBATIM
>
> This plan replaces the broken JPEG-over-DataChannel video path with a real
> WebRTC H.264 video track, a real TURN relay, and ICE candidate filtering.
> **Do the phases in the exact order written. Do not skip a phase. Do not start
> a phase until the previous phase's VERIFICATION GATE passes.** Each task has a
> checkbox — tick it only when done and verified. If a gate fails, STOP and fix
> before continuing; do not proceed to the next phase hoping it resolves itself.
>
> **Order is fixed:** Phase 0 (TURN, Go) → Phase 1 (Host, Windows/Rust) →
> Phase 2 (Mobile, Mac/Flutter) → Phase 3 (End-to-end + cleanup).
> The host (producer) is built before the mobile (consumer) on purpose, so the
> mobile never waits on a track that does not exist.

> ## 🤖 DIRECTIVE TO THE IMPLEMENTING IDE / CODING AGENT (read first)
>
> **Implement EXACTLY what this document and the already-committed code specify.
> Do not substitute your own judgment for the design.**
>
> 1. **Do NOT make any edit you believe is "better"** than what is written here or
>    already present in the repo. If you think something is wrong, suboptimal, or
>    missing, **STOP and surface it as a comment/question to the human** — do not
>    silently change it.
> 2. **No unrequested changes.** No refactors, renames, reformatting, file moves,
>    dependency bumps, or "cleanups" beyond what a numbered task explicitly asks
>    for. One task → one focused change.
> 3. **Already-written code is the source of truth.** Treat `servers/relay/main.go`
>    (Phase 0) and any committed Phase 1 code as authoritative — do not revert or
>    restyle it. In particular, **preserve** in `main.go`: the `EventHandler`
>    allocation logging (Task 0.2) and the dual `transport=udp` + `transport=tcp`
>    TURN URLs (Task 0.3).
> 4. **Never touch the `input` DataChannel path** in any phase — input must keep
>    working unchanged.
> 5. **On any build/lint/gate failure, fix only the specific cause.** Do not work
>    around it by editing unrelated code or loosening a gate.
> 6. **Respect the phase order and gates.** Do not start a phase before the prior
>    phase's VERIFICATION GATE actually passes — even if you think you can.

---

## 0. Why this rewrite (root cause, for the record)

The previous "black screen + 15–55s session churn" was **not** the data-channel
timing bug the incident docs describe — that fix is already present on both
sides. The real failures are lower in the stack:

1. **No data channel of any kind opened** after ICE reached `connected`, meaning
   **DTLS/SCTP never completed or never survived** — consistent with Windows
   Firewall dropping sustained inbound UDP and/or virtual-adapter ICE candidate
   pollution selecting an unusable path.
2. The **"relay" is not a TURN server** — it returns `ws://…`, which WebRTC ICE
   cannot use (`servers/relay/main.go`, and mobile only accepts `turn:` URLs in
   `webrtc_service.dart`). So when P2P is blocked there is **no fallback** →
   permanent failure → churn.
3. The video architecture itself (motion-JPEG over SCTP with
   `maxRetransmits: 0`, custom NXVJ chunking, per-pixel scaling under a mutex) is
   fragile and inefficient and is being removed entirely.

**Target architecture:** host emits an H.264 video track (RTP/RTCP, with NACK +
congestion control); ffmpeg does hardware encode (NVENC/QSV/AMF) with software
`libx264` fallback; a real `pion/turn` server provides a working fallback path;
mobile renders `RTCVideoView`. The `input` DataChannel (JSON) is unchanged.

---

## 0.1 Pre-flight (do once, before Phase 0)

- **Progress 2026-05-29 (Windows):** `git status` checked in
  `D:\nexus-remote-main\nexus-remote-main`; working branch
  `feature/h264-video-track` created from the current Windows workspace.
  Existing dirty relay work was preserved. Host LAN IP confirmed by `ipconfig`
  as `10.95.16.165` on the Ethernet adapter. Mac-only checks are not available
  from this Windows run.

- [ ] **Confirm both machines are on the same branch** (the `cursor/…` branch per
      the diagnostic brief), and commit/stash any loose work so this rewrite is a
      clean diff:
  - Windows: `git status` in `D:\nexus-remote-main\nexus-remote-main`
  - Mac: `git status` in `~/nexus-remote-main`
- [ ] **Create a working branch on both machines** so the rewrite is isolated and
      revertible:
  - Windows: `git checkout -b feature/h264-video-track`
  - Mac: `git checkout -b feature/h264-video-track`
- [ ] **Record the host LAN IP** (used everywhere below as `<HOST_LAN_IP>`).
      Current value from the brief: `10.95.16.165`. Confirm with `ipconfig` on
      Windows and use the real LAN adapter (the `10.95.16.x` one), NOT a
      Hyper-V/WSL/VMware adapter.

---

## Phase 0 — Real TURN server (Go, `servers/relay`)  [Windows machine builds it]

**Goal:** Replace the WebSocket app-relay with an embedded `pion/turn` server +
an HTTP endpoint that mints ephemeral ICE credentials in standard format. This is
the transport foundation; everything else points at it.

### Tasks

- [x] **0.1** Add the dependency:
  ```powershell
  cd D:\nexus-remote-main\nexus-remote-main\servers\relay
  go get github.com/pion/turn/v4@latest
  ```
- [x] **0.2** Add a TURN listener to `servers/relay/main.go`. Keep the existing
      HTTP router/health, but **replace the token + relay handlers**. Use the
      coturn-compatible "REST API" ephemeral credential scheme so any standards
      client (webrtc-rs, flutter_webrtc) works:
  - Shared secret from env `NEXUS_TURN_SECRET` (fallback to a constant for dev,
    but log a warning).
  - Realm: `"nexus"`.
  - Public/relay IP from env `NEXUS_PUBLIC_IP` (set this to `<HOST_LAN_IP>`).
  - Start the TURN server on UDP `:3478` (and TCP `:3478`):
    ```go
    udpListener, err := net.ListenPacket("udp4", "0.0.0.0:3478")
    // ...
    turnServer, err := turn.NewServer(turn.ServerConfig{
        Realm: "nexus",
        AuthHandler: func(username, realm string, srcAddr net.Addr) ([]byte, bool) {
            // username = "<unixExpiry>:<id>"; password = base64(HMAC-SHA1(secret, username))
            cred := longTermCredential(username, turnSecret) // compute same as token endpoint
            return turn.GenerateAuthKey(username, realm, cred), true
        },
        PacketConnConfigs: []turn.PacketConnConfig{{
            PacketConn: udpListener,
            RelayAddressGenerator: &turn.RelayAddressGeneratorStatic{
                RelayAddress: net.ParseIP(publicIP), // <HOST_LAN_IP>
                Address:      "0.0.0.0",
            },
        }},
    })
    ```
  - **Also pass an `EventHandler`** (`OnAllocationCreated` / `OnAllocationDeleted`)
    that `log.Printf`s each event. REQUIRED — it produces the **"Allocation
    created"** line VERIFICATION GATE 0 checks for. Already present in `main.go`;
    do NOT remove it.
- [x] **0.3** Rewrite `RequestRelayToken` (keep route `POST /api/v1/relay/token`)
      to return **ICE-server JSON** instead of `ws://`:
  ```go
  // username = fmt.Sprintf("%d:%s", time.Now().Add(10*time.Minute).Unix(), deviceID)
  // credential = base64(HMAC-SHA1(turnSecret, username))
  json.NewEncoder(w).Encode(map[string]any{
      "urls": []string{
          fmt.Sprintf("turn:%s:3478?transport=udp", publicIP),
          fmt.Sprintf("turn:%s:3478?transport=tcp", publicIP), // TCP fallback for UDP-blocked nets
      },
      "username":   username,
      "credential": credential,
      "ttl":        600,
  })
  ```
  `longTermCredential(username, secret)` = `base64.StdEncoding(hmac-sha1(secret, username))`.
  Use the **same function** in the AuthHandler and the token endpoint so they agree.
- [x] **0.4** Delete the now-dead WebSocket relay machinery (`RelayConnect`,
      `RelaySession`, `TCPRelay`, `pending`/`sessions` maps) — the TURN server
      replaces all of it. Keep `/health` and `/api/v1/relay/status`.
- [x] **0.5** Build:
  ```powershell
  cd D:\nexus-remote-main\nexus-remote-main\servers\relay
  go build -o relay.exe .
  ```

### ✅ VERIFICATION GATE 0 (must pass before Phase 1)

- [x] **Pre-flight: stop any stale `relay.exe`/host process** still holding port
      `18081` or `3478` before starting, or the HTTP bind fails with
      `Only one usage of each socket address...` (this happened in practice):
  ```powershell
  Get-NetTCPConnection -LocalPort 18081 -State Listen -ErrorAction SilentlyContinue |
    ForEach-Object { Stop-Process -Id $_.OwningProcess -Force }
  ```
- [x] Run it (HTTP on `18081` to match the mobile `RELAY_URL`; TURN is always
      `3478`):
  ```powershell
  $env:PORT="18081"; $env:NEXUS_PUBLIC_IP="<HOST_LAN_IP>"; $env:NEXUS_TURN_SECRET="dev-secret-change-me"; .\relay.exe
  ```
- [x] Token endpoint returns proper JSON:
  ```powershell
  curl.exe -s -X POST http://127.0.0.1:18081/api/v1/relay/token -H "Content-Type: application/json" -d '{\"device_id\":\"test\"}'
  ```
  Expect `urls` starting with `turn:<HOST_LAN_IP>:3478`, plus `username` and `credential`.
- [x] **TURN allocate works** (proves real TURN, not a placeholder). Install the
      pion test client or use `turnutils_uclient` if available; quickest is the
      pion sample, but the minimum bar is: the server logs an **Allocation
      created** line when a client authenticates. If you have coturn utils:
  ```powershell
  turnutils_uclient -v -u <username> -w <credential> <HOST_LAN_IP> -p 3478
  ```
  Expect successful allocation, no auth error.

  - **Progress 2026-05-29 (Windows):** `go build -o relay.exe .` passed.
    Relay started with `PORT=18081`, `NEXUS_PUBLIC_IP=10.95.16.165`, and
    `NEXUS_TURN_SECRET=dev-secret-change-me`. Token endpoint returned
    `turn:10.95.16.165:3478` UDP/TCP URLs plus ephemeral username/credential.
    Pion `turn-client/udp` allocated `10.95.16.165:54027`; server log emitted
    `Allocation created`.
    Refresh 2026-05-29 (Windows): stale port pre-flight was rerun; no stale
    process remained on `18081` or `3478`. `go build -o relay.exe .` passed,
    relay PID `1000` started on HTTP `18081` and TURN UDP/TCP `3478`, token
    endpoint returned both `turn:10.95.16.165:3478?transport=udp` and
    `turn:10.95.16.165:3478?transport=tcp`, and Pion
    `turn-client/udp` allocated `10.95.16.165:62712`. Relay log emitted
    `Allocation created`.

---

## Phase 1 — Host emits H.264 video track (Windows, Rust `apps/host-daemon`)

**Goal:** Replace the JPEG/`nexus-video` DataChannel send path with a real H.264
`TrackLocalStaticSample` fed by an ffmpeg subprocess; add TURN to the host's ICE
config; filter junk ICE candidates. **Do not touch the `input` channel.**

### Tasks

- [x] **1.1** Install ffmpeg on the host and confirm it is on PATH:
  ```powershell
  winget install --id Gyan.FFmpeg -e
  # open a NEW PowerShell window, then:
  ffmpeg -version
  ffmpeg -hide_banner -encoders | findstr /i "nvenc qsv amf libx264"
  ```
  Note which hardware encoder appears (`h264_nvenc` / `h264_qsv` / `h264_amf`).
- [x] **1.2** In `apps/host-daemon/src/session.rs`, **add the video track to the
      peer connection BEFORE `create_answer()`** (replace the `nexus-video`
      DataChannel creation at the current lines ~339–366):
  ```rust
  use webrtc::api::media_engine::MIME_TYPE_H264;
  use webrtc::rtp_transceiver::rtp_codec::RTCRtpCodecCapability;
  use webrtc::track::track_local::track_local_static_sample::TrackLocalStaticSample;
  use webrtc::media::Sample;

  let video_track = Arc::new(TrackLocalStaticSample::new(
      RTCRtpCodecCapability {
          mime_type: MIME_TYPE_H264.to_owned(),
          clock_rate: 90000,
          channels: 0,
          // Constrained Baseline 4.0 — decodes in iOS hardware, supports 720p60.
          sdp_fmtp_line: "level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42e028".to_owned(),
          rtcp_feedback: vec![],
      },
      "video".to_owned(),
      "nexus-video".to_owned(),
  ));
  let rtp_sender = pc.add_track(video_track.clone() as Arc<dyn webrtc::track::track_local::TrackLocal + Send + Sync>).await?;
  // Drain RTCP (PLI/NACK/REMB) so the sender processes feedback. v1: just read.
  tokio::spawn(async move {
      let mut buf = vec![0u8; 1500];
      while let Ok((_n, _)) = rtp_sender.read(&mut buf).await {}
  });
  ```
- [x] **1.3** Create a new module `apps/host-daemon/src/encoder.rs` that owns the
      ffmpeg subprocess. Public API:
  ```rust
  pub struct H264Encoder { /* child, stdin, AU receiver */ }
  impl H264Encoder {
      /// Auto-detect encoder (nvenc→qsv→amf→libx264), spawn ffmpeg.
      pub fn start(width: u32, height: u32, fps: u32, bitrate_kbps: u32) -> Result<Self>;
      /// Feed one raw BGRA frame (host capture resolution) to ffmpeg stdin.
      pub fn submit_bgra(&mut self, bgra: &[u8]) -> Result<()>;
      /// Receive the next complete H.264 access unit (Annex-B, may be multi-NAL).
      pub fn next_access_unit(&mut self) -> Option<Vec<u8>>;
  }
  ```
  - **Encoder selection:** run `ffmpeg -hide_banner -encoders` once, pick the
    first available of `h264_nvenc`, `h264_qsv`, `h264_amf`, else `libx264`.
    `info!("ffmpeg encoder: {chosen}")`.
  - **ffmpeg command (hardware example, nvenc):**
    ```
    ffmpeg -hide_banner -loglevel warning
      -f rawvideo -pixel_format bgra -video_size {W}x{H} -framerate {fps} -i -
      -vf scale=1280:-2:flags=fast_bilinear
      -c:v h264_nvenc -preset p1 -tune ll -profile:v baseline -level 4.0
      -bf 0 -g {fps} -rc cbr -b:v {bitrate}k -maxrate {bitrate}k -bufsize {bitrate/2}k
      -aud 1 -f h264 -
    ```
  - **Software fallback (libx264):**
    ```
    ... -c:v libx264 -preset ultrafast -tune zerolatency -profile:v baseline -level 4.0
        -bf 0 -g {fps} -b:v {bitrate}k -maxrate {bitrate}k -bufsize {bitrate/2}k
        -x264-params aud=1 -pix_fmt yuv420p -f h264 -
    ```
  - **AU framing:** `-aud 1` makes ffmpeg insert an Access Unit Delimiter
    (NAL type 9) at each AU boundary. Read stdout, split on Annex-B start codes
    (`00 00 00 01` / `00 00 01`), and start a NEW access unit each time a NAL of
    **type 9 (AUD)** appears. Emit the accumulated bytes (including start codes)
    as one access unit. This is the unit webrtc-rs's H264 payloader expects.
  - **Threading:** spawn one thread to write BGRA to stdin, one to read+frame
    stdout into a channel. `submit_bgra` is non-blocking (drop frame if stdin
    pipe is full — real-time prefers freshness). `next_access_unit` pops the
    channel.
- [x] **1.3a** (authorized 2026-05-28) **Startup encoder probe.** At daemon
      startup, run the read-only detection from 1.3 **once** (`ffmpeg
      -hide_banner -encoders`), `info!("ffmpeg encoder: {chosen}")`, and cache the
      result so `H264Encoder::start()` reuses it. **Do NOT start any
      encode/stream at startup** — detection + one log line only. This makes
      GATE 1 verifiable without a phone (the encoder is otherwise selected
      per-session). Scope is exactly this; no other behavior change.
- [x] **1.4** Rewrite the capture→send loop in `session.rs`
      (`run_video_loop_with_restart` / `stream_video_loop`) to:
  1. Start `H264Encoder` at session start (size = selected monitor; fps/bitrate
     from `session_control` / `session_config`).
  2. Loop: `capture_frame()` (DXGI, unchanged in `capture.rs`) →
     `encoder.submit_bgra(&frame.data)`.
  3. Separate consumer: `while let Some(au) = encoder.next_access_unit()` →
     `video_track.write_sample(&Sample { data: au.into(), duration: Duration::from_secs_f64(1.0/fps), ..Default::default() }).await`.
  4. `info!("video track: first sample written ({} bytes)")` once.
  5. Honor `video_cancel` for teardown; kill the ffmpeg child on cancel.
- [x] **1.4a** Keep the `input` DataChannel unchanged. Remove the video-loop
      `host_error` messages sent over the `input` DataChannel, and report
      encoder/video failures with host-side `error!` / `warn!` logging instead.
- [x] **1.5** Add TURN to the host's ICE config in `session.rs` (`RTCConfiguration`
      currently only has the Google STUN URL). At session start, fetch ephemeral
      creds from the relay token endpoint (host already has `reqwest`):
  ```rust
  // POST {relay_base}/api/v1/relay/token  -> { urls, username, credential }
  ice_servers: vec![
      RTCIceServer { urls: vec!["stun:stun.l.google.com:19302".into()], ..Default::default() },
      RTCIceServer { urls: turn_urls, username: turn_user, credential: turn_cred, ..Default::default() },
  ],
  ```
  Relay base comes from config (`config.relay_server` or equivalent; if absent,
  add it — default `http://<HOST_LAN_IP>:18081`).
- [x] **1.6** Add ICE candidate filtering in `session.rs` `SettingEngine` (next to
      the existing `set_ice_timeouts`):
  ```rust
  setting_engine.set_interface_filter(Box::new(|name: &str| {
      let n = name.to_lowercase();
      !(n.contains("vethernet") || n.contains("vmware") || n.contains("virtualbox")
        || n.contains("wsl") || n.contains("loopback") || n.contains("bluetooth")
        || n.contains("hyper-v") || n.contains("tailscale") || n.contains("zerotier"))
  }));
  setting_engine.set_ip_filter(Box::new(|ip: std::net::IpAddr| {
      match ip {
          std::net::IpAddr::V4(v4) => !(v4.is_link_local() || v4.is_loopback()
              || v4.octets()[0] == 172), // drop Hyper-V default 172.16-31.x
          std::net::IpAddr::V6(_) => false, // LAN test is IPv4-only; drop v6
      }
  }));
  ```
  (If your real LAN is itself `172.x`, allowlist `10.95.16.0/24` instead — adjust
  to keep `<HOST_LAN_IP>`.)
- [x] **1.7** Delete the dead JPEG path: `frame_to_jpeg`, `send_jpeg_chunked`,
      `NXVJ_*` consts, `MAX_BUFFERED_BYTES`, the idle-refresh logic, and the
      `nexus-video` branch in `on_data_channel` (the host no longer receives a
      video channel). Remove `jpeg-encoder` from `Cargo.toml`. Keep `capture.rs`
      and the `input` channel handling intact.
- [x] **1.8** Build:
  ```powershell
  cd D:\nexus-remote-main\nexus-remote-main\apps\host-daemon
  cargo build --release
  cargo clippy -- -D warnings
  ```
- [x] **1.9** Add Windows Firewall inbound rules (run PowerShell **as
      Administrator**). Confirm the exe name first:
  ```powershell
  Get-ChildItem D:\nexus-remote-main\nexus-remote-main\apps\host-daemon\target\release\*.exe
  New-NetFirewallRule -DisplayName "Nexus Host UDP In" -Direction Inbound -Action Allow -Protocol UDP -Program "D:\nexus-remote-main\nexus-remote-main\apps\host-daemon\target\release\nexus-host-daemon.exe"
  New-NetFirewallRule -DisplayName "Nexus TURN UDP 3478" -Direction Inbound -Action Allow -Protocol UDP -LocalPort 3478
  New-NetFirewallRule -DisplayName "Nexus TURN TCP 3478" -Direction Inbound -Action Allow -Protocol TCP -LocalPort 3478
  ```

  - **Progress 2026-05-29 (Windows):** ✅ DONE. All three rules created via an
    elevated (UAC) PowerShell session and verified present with
    `Get-NetFirewallRule`:
    - `Nexus Host UDP In` — Inbound / Allow / UDP / program-scoped to
      `D:\nexus-remote-main\nexus-remote-main\apps\host-daemon\target\release\nexus-host-daemon.exe`
    - `Nexus TURN UDP 3478` — Inbound / Allow / UDP / LocalPort 3478
    - `Nexus TURN TCP 3478` — Inbound / Allow / TCP / LocalPort 3478
    All three are Enabled=True. (Earlier note: the non-elevated Codex shell could
    not create them; that blocker is now resolved.)

### ✅ VERIFICATION GATE 1 (must pass before Phase 2)

- [x] Host builds clean (`cargo build --release` + clippy, no warnings).
- [x] Start rendezvous, relay (with TURN), and host daemon with debug logging:
  ```powershell
  $env:RUST_LOG="nexus_host_daemon=debug"; cargo run --release
  ```
- [x] On host startup logs you see: `ffmpeg encoder: <chosen>` from the
      Task 1.3a startup probe, and the daemon registers + signaling connects
      (dashboard at `http://127.0.0.1:9080`).
- [x] You do **not** yet need the phone to see video here — Phase 1 is "producer
      ready." A standalone sanity check of the encoder: temporarily run the
      ffmpeg command from 1.3 by hand piping `-f lavfi -i testsrc` to a file and
      confirm it produces playable H.264. (Optional but recommended.)

  - **Progress 2026-05-29 (Windows):** `cargo build --release` and
    `cargo clippy -- -D warnings` pass with no warnings. Existing rendezvous
    (`http://127.0.0.1:18080`) and the Phase 0 TURN relay were running; the
    release host daemon started with `RUST_LOG=nexus_host_daemon=debug,webrtc=info`,
    registered with rendezvous, connected signaling, and opened the dashboard at
    `http://127.0.0.1:9080`. No mobile/offer was available in this Windows run,
    so the session-level `ffmpeg encoder: h264_nvenc` log was not produced here.
    Standalone ffmpeg sanity check using `h264_nvenc` produced a non-empty H.264
    file in `%TEMP%` and then removed it. Additional verification:
    `cargo test --release -- --nocapture` passed all host-daemon tests
    (17 unit + 7 benchmark/latency + 7 pairing integration).
    Follow-up 2026-05-29 (Windows): Windows services are running for Phase 3
    startup: rendezvous PID `10144` on `0.0.0.0:18080`, relay PID `38004` on
    HTTP `18081` and TURN UDP/TCP `3478`, and host daemon PID `26704` via
    `cargo run --release` PID `8704` with dashboard `http://127.0.0.1:9080`.
    Host registered and connected signaling. The `ffmpeg encoder: h264_nvenc`
    session log still requires a mobile offer/session to trigger the encoder.
    Refresh 2026-05-29 (Windows): `cargo build --release`,
    `cargo clippy -- -D warnings`, and `cargo test access_unit_framer -- --nocapture`
    passed. `ffmpeg -hide_banner -encoders` lists `h264_nvenc`, `h264_qsv`,
    `h264_amf`, and `libx264`; a standalone `h264_nvenc` `testsrc` encode
    produced a non-empty H.264 file (`361595` bytes) in `%TEMP%` and the temp
    file was removed. Host restarted via `cargo run --release` with
    `RUST_LOG=nexus_host_daemon=debug,webrtc=info`,
    `NEXUS_RENDEZVOUS_URL=http://10.95.16.165:18080`, and
    `NEXUS_RELAY_URL=http://10.95.16.165:18081`; dashboard `/api/status`
    reports `signaling_connected=true`, `relay_active=true`,
    `stun_connected=true`, and pairing code `T2ESTQ`.
    Follow-up 2026-05-29 (Windows): authorized Task 1.3a and Task 1.4a were
    implemented. `cargo build --release` and `cargo clippy -- -D warnings`
    passed. Host restarted via `cargo run --release`; startup log emitted
    `ffmpeg encoder: h264_nvenc` from the startup probe, dashboard `/api/status`
    reported `signaling_connected=true`, `relay_active=true`, and
    `stun_connected=true`, and the refreshed pairing code was `RP5WEA`.
    The video-loop `host_error` send over the `input` DataChannel was removed;
    video failures now stay in host logs.

---

## Phase 2 — Mobile renders the video track (Mac, Flutter `apps/mobile`)

**Goal:** Offer a recvonly video transceiver, render `RTCVideoView`, add TURN
creds to ICE, delete the JPEG plumbing. `onTrack` + `_remoteRenderer` are already
wired — this is mostly deletion + a widget swap.

- **Progress 2026-05-29 (Windows note):** Phase 2 is Mac/Flutter and was not run
  from Windows.
- **✅ Phase 2 DONE on Mac (per `newrefactorplan_MACPROGRESS.md`, 2026-05-28):**
  Tasks 2.1–2.7 complete and **Gate 2 passed** — `flutter analyze` clean,
  `flutter test` 12/12, `flutter run -d "iPhone 13 Pro Max"` with the Phase 3
  dart-defines built/installed/launched on the simulator with no render errors.
  Recvonly video transceiver added, TURN creds merged into `_iceServers`,
  `RTCVideoView` swapped in for `Image.memory`, JPEG plumbing deleted.
- **⚠️ BRANCH DIVERGENCE — reconcile before the PR (Task 3.6), NOT before Phase 3:**
  The Mac worked on its **own locally-created** `feature/h264-video-track` and did
  its own Phase 0 (Go relay) and Phase 1 (Rust host) edits there; it never pulled
  Windows' pushed `30b02c2`. Two independent branches now exist. This does **not**
  block Phase 3: in the E2E test Windows runs ALL backend services (rendezvous +
  relay/TURN + host daemon) from its own hardware-verified build, and the Mac runs
  ONLY `flutter run`, so the Mac's local Go/Rust copies are never executed. The
  token shape the Mac parses (`urls`/`username`/`credential`) matches what the
  Windows relay emits. **At PR time:** Windows Go/Rust (`30b02c2`, incl. relay
  `EventHandler` + dual udp/tcp URLs) is the source of truth; take ONLY the Mac's
  Flutter Phase 2 changes (`webrtc_service.dart`, `session_screen.dart`) on top of
  origin — do not let the Mac's divergent Go/Rust overwrite the Windows build.

### Tasks

- [ ] **2.1** `git pull` the branch on Mac so it has the host/relay changes
      context (relay endpoint shape changed):
  ```bash
  cd ~/nexus-remote-main
  git fetch && git checkout feature/h264-video-track && git pull
  cd apps/mobile && flutter pub get
  ```
- [ ] **2.2** In `lib/services/webrtc_service.dart` `connect()`, **request video**.
      Replace `createOffer({'offerToReceiveVideo': false, ...})` with an explicit
      recvonly transceiver before creating the offer:
  ```dart
  await _peerConnection!.addTransceiver(
    kind: RTCRtpMediaType.RTCRtpMediaTypeVideo,
    init: RTCRtpTransceiverInit(direction: TransceiverDirection.RecvOnly),
  );
  // keep the input data channel creation as-is
  final offer = await _peerConnection!.createOffer({});
  ```
- [ ] **2.3** Add TURN to `_iceServers` from the start of every connect (not just
      on fallback). Update `requestRelayToken` parsing to the new shape
      (`urls`/`username`/`credential`) and merge into `_iceServers`:
  ```dart
  final tokenData = await deviceService.requestRelayToken(hostDeviceId, clientId);
  if (tokenData?['urls'] is List) {
    _iceServers = [
      ..._defaultIceServers(),
      {
        'urls': tokenData!['urls'],
        'username': tokenData['username'],
        'credential': tokenData['credential'],
      },
    ];
  }
  ```
- [ ] **2.4** Confirm `onTrack` sets the renderer (already at the current
      lines ~233–237 — keep it):
  ```dart
  _peerConnection!.onTrack = (event) {
    if (event.track.kind == 'video' && event.streams.isNotEmpty) {
      _remoteRenderer?.srcObject = event.streams[0];
      _markPeerConnected();
    }
  };
  ```
- [ ] **2.5** In `lib/screens/session_screen.dart`, replace the JPEG
      `Image.memory(...)` widget with:
  ```dart
  RTCVideoView(
    session.remoteRenderer!,
    objectFit: RTCVideoViewObjectFit.RTCVideoViewObjectFitContain,
  )
  ```
  Gate it on `session.remoteRenderer != null && renderer.renderVideo`. Keep the
  "Waiting for desktop video…" placeholder only until the first frame renders.
- [ ] **2.6** Delete the JPEG plumbing from `webrtc_service.dart`:
      `_handleVideoBinary`, `_PendingFrame`, `_attachVideoChannel`,
      `_jpegFrameController` / `jpegFrameStream`, `_pendingVideoFrames`,
      `_maxPendingFrames`, and the `nexus-video` branch in `onDataChannel`.
      Remove the 45s "waiting for video" special-case in the `Disconnected`
      handler (a plain 15s grace is fine now that TURN keeps the path alive).
- [ ] **2.7** `flutter analyze` — fix any issues from the deletions.

### ✅ VERIFICATION GATE 2

- [ ] `flutter analyze` clean.
- [ ] App builds and launches on the simulator (`flutter run` — see Phase 3 for
      the full command). No render errors; the session screen shows the
      `RTCVideoView` placeholder before connecting.

---

## Phase 3 — End-to-end bring-up + verification (both machines)

**Goal:** Prove live desktop video over a stable session, then clean up.

- **Progress 2026-05-29 (Windows):** Full Gate 3 requires the Mac simulator and
  was not executed from this Windows-only run. Windows services were individually
  sanity-checked through Phase 0/Phase 1, but no mobile offer, live video render,
  two-minute session, input regression, or forced TURN-path proof was available.

### Run order

- [x] **3.1** On **Windows**, start the three services (three terminals, or your
      existing scripts), all bound so the LAN can reach them:
  ```powershell
  # Terminal 1 — rendezvous
  cd D:\nexus-remote-main\nexus-remote-main\servers\rendezvous; go run .
  # Terminal 2 — relay + TURN (HTTP 18081, TURN 3478)
  cd D:\nexus-remote-main\nexus-remote-main\servers\relay
  $env:PORT="18081"; $env:NEXUS_PUBLIC_IP="<HOST_LAN_IP>"; $env:NEXUS_TURN_SECRET="dev-secret-change-me"; .\relay.exe
  # Terminal 3 — host daemon (verbose)
  cd D:\nexus-remote-main\nexus-remote-main\apps\host-daemon
  $env:RUST_LOG="nexus_host_daemon=debug,webrtc=info"; cargo run --release
  ```
- [x] **3.2** Note the pairing code from the dashboard (`http://127.0.0.1:9080`).
- [ ] **3.3** On **Mac**, run the simulator pointed at the host LAN IP:
  ```bash
  cd ~/nexus-remote-main/apps/mobile
  flutter run -d "iPhone 13 Pro Max" \
    --dart-define=RENDEZVOUS_URL=http://<HOST_LAN_IP>:18080 \
    --dart-define=SIGNALING_URL=ws://<HOST_LAN_IP>:18080/api/v1/signaling \
    --dart-define=RELAY_URL=http://<HOST_LAN_IP>:18081
  ```
  Then press **`R`** (capital — full restart) and enter the pairing code.

  - **Progress 2026-05-29 (Windows):** Reused the already-running rendezvous
    process on `0.0.0.0:18080`, started relay/TURN with
    `NEXUS_PUBLIC_IP=10.95.16.165`, and started the host with
    `RUST_LOG=nexus_host_daemon=debug,webrtc=info`,
    `NEXUS_RENDEZVOUS_URL=http://10.95.16.165:18080`, and
    `NEXUS_RELAY_URL=http://10.95.16.165:18081`. Verified `/health` on
    rendezvous, `/api/v1/relay/status` on relay, dashboard HTTP 200 on
    `127.0.0.1:9080`, and a fresh TURN allocation. Pairing code logged by the
    host: `LZJGZK` (10-minute TTL from registration; refresh dashboard/logs if
    expired before the Mac step).
    Refresh 2026-05-29 (Windows): services remain live for Mac handoff:
    rendezvous PID `10144` on `18080`, relay PID `1000` on HTTP `18081` and
    TURN UDP/TCP `3478`, and host daemon PID `41864` via `cargo run --release`
    PID `28976` with dashboard `http://127.0.0.1:9080`. Dashboard `/api/status`
    reports `signaling_connected=true`, `relay_active=true`, `stun_connected=true`,
    `local_ip=10.95.16.165`, and pairing code `RP5WEA` with 431 seconds
    remaining when checked; refresh dashboard/logs if expired before the Mac
    step.

### ✅ VERIFICATION GATE 3 (the "fixed once and for all" bar — all must pass)

- [ ] **Host log** shows, within ~5s of the offer:
      `ffmpeg encoder: …` → `add_track` → `video track: first sample written`.
- [ ] **Mobile** `onTrack` fires and the simulator shows the **live Windows
      desktop** (not black) in `RTCVideoView`.
- [ ] **Session stays Active > 2 minutes** with no Disconnected→Failed→reconnect
      churn on the dashboard.
- [ ] **Touch/keyboard input** still moves the Windows cursor (input channel
      regression check).
- [ ] **TURN path proven:** in `flutter run` logs / WebRTC stats, confirm the
      selected candidate pair; force the TURN path once by temporarily blocking
      the direct UDP rule and confirm video still flows via `relay` candidates.

### Cleanup tasks (only after Gate 3 passes)

- [ ] **3.4** Remove dead code/docs: delete the JPEG/NXVJ references in
      `session_control.rs` that only fed the JPEG encoder (keep fps; replace
      `jpeg_quality`/`max_jpeg_width` with `bitrate_kbps`/`max_width`).
- [ ] **3.5** Update `CLAUDE.md` architecture notes (video is now an H.264 track,
      relay is now TURN) and mark the incident/diagnostic docs **Resolved**.
- [ ] **3.6** Commit on both machines and open one PR:
      `feat(video): replace JPEG datachannel with H.264 WebRTC track + TURN`.
- [ ] **3.7** Update `progress.md` / `changes_summary.md` per repo convention.

---

## Rollback

If any phase fails irrecoverably, the working branch isolates the change:
```
git checkout feature/h264-video-track -- .   # stay on branch, or
git switch -                                  # back to the previous branch
```
The old JPEG path is preserved in history at the pre-rewrite commit.

---

## Appendix — quick reference of files touched

| Phase | File | Change |
|-------|------|--------|
| 0 | `servers/relay/main.go` | Embed `pion/turn`; token endpoint returns `turn:` ICE JSON; delete WS relay |
| 0 | `servers/relay/go.mod` | add `github.com/pion/turn/v4` |
| 1 | `apps/host-daemon/src/encoder.rs` | **new** — ffmpeg subprocess H.264 encoder |
| 1 | `apps/host-daemon/src/session.rs` | add_track + write_sample; TURN in ICE; candidate filter; delete JPEG send |
| 1 | `apps/host-daemon/src/session_control.rs` | fps/bitrate/width instead of jpeg quality |
| 1 | `apps/host-daemon/Cargo.toml` | remove `jpeg-encoder` |
| 2 | `apps/mobile/lib/services/webrtc_service.dart` | recvonly transceiver; TURN creds; delete JPEG reassembly |
| 2 | `apps/mobile/lib/screens/session_screen.dart` | `RTCVideoView` instead of `Image.memory` |
| — | `CLAUDE.md`, incident docs, `progress.md` | doc updates |

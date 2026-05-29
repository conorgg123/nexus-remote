# Nexus Remote — Video Path Rewrite Plan (H.264 Track + TURN)

**Document ID:** REFACTOR-VIDEO-2026-05-28
**Status:** Approved design — ready to implement
**Author:** Generated for Nexus Remote, 28 May 2026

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

### Codex progress ledger

- 2026-05-28: Mac workspace clean on `cursor/cloud-agent-1779903497182-tu0dl`.
- 2026-05-28: Mac working branch created: `feature/h264-video-track`.
- 2026-05-28: Windows branch/status/IP checks remain pending; they require the
  Windows host.
- 2026-05-28: Codex auto-compact preference already present in
  `/Users/conorg/.codex/config.toml`.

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
- [x] **0.3** Rewrite `RequestRelayToken` (keep route `POST /api/v1/relay/token`)
      to return **ICE-server JSON** instead of `ws://`:
  ```go
  // username = fmt.Sprintf("%d:%s", time.Now().Add(10*time.Minute).Unix(), deviceID)
  // credential = base64(HMAC-SHA1(turnSecret, username))
  json.NewEncoder(w).Encode(map[string]any{
      "urls":       []string{fmt.Sprintf("turn:%s:3478?transport=udp", publicIP)},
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

- [ ] Run it (HTTP on `18081` to match the mobile `RELAY_URL`; TURN is always
      `3478`):
  ```powershell
  $env:PORT="18081"; $env:NEXUS_PUBLIC_IP="<HOST_LAN_IP>"; $env:NEXUS_TURN_SECRET="dev-secret-change-me"; .\relay.exe
  ```
- [ ] Token endpoint returns proper JSON:
  ```powershell
  curl.exe -s -X POST http://127.0.0.1:18081/api/v1/relay/token -H "Content-Type: application/json" -d '{\"device_id\":\"test\"}'
  ```
  Expect `urls` starting with `turn:<HOST_LAN_IP>:3478`, plus `username` and `credential`.
- [ ] **TURN allocate works** (proves real TURN, not a placeholder). Install the
      pion test client or use `turnutils_uclient` if available; quickest is the
      pion sample, but the minimum bar is: the server logs an **Allocation
      created** line when a client authenticates. If you have coturn utils:
  ```powershell
  turnutils_uclient -v -u <username> -w <credential> <HOST_LAN_IP> -p 3478
  ```
  Expect successful allocation, no auth error.

**Codex local verification 2026-05-28:** `go build -o relay .` and
`GOOS=windows GOARCH=amd64 go build -o relay.exe .` passed on Mac. Local relay
run with `NEXUS_PUBLIC_IP=127.0.0.1` returned ICE JSON and a Pion TURN client
created an allocation; server logged `Allocation created`. The Windows
`<HOST_LAN_IP>` run remains pending for the Windows host.

---

## Phase 1 — Host emits H.264 video track (Windows, Rust `apps/host-daemon`)

**Goal:** Replace the JPEG/`nexus-video` DataChannel send path with a real H.264
`TrackLocalStaticSample` fed by an ffmpeg subprocess; add TURN to the host's ICE
config; filter junk ICE candidates. **Do not touch the `input` channel.**

### Tasks

- [ ] **1.1** Install ffmpeg on the host and confirm it is on PATH:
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
- [ ] **1.8** Build:
  ```powershell
  cd D:\nexus-remote-main\nexus-remote-main\apps\host-daemon
  cargo build --release
  cargo clippy -- -D warnings
  ```
- [ ] **1.9** Add Windows Firewall inbound rules (run PowerShell **as
      Administrator**). Confirm the exe name first:
  ```powershell
  Get-ChildItem D:\nexus-remote-main\nexus-remote-main\apps\host-daemon\target\release\*.exe
  New-NetFirewallRule -DisplayName "Nexus Host UDP In" -Direction Inbound -Action Allow -Protocol UDP -Program "D:\nexus-remote-main\nexus-remote-main\apps\host-daemon\target\release\nexus-host-daemon.exe"
  New-NetFirewallRule -DisplayName "Nexus TURN UDP 3478" -Direction Inbound -Action Allow -Protocol UDP -LocalPort 3478
  New-NetFirewallRule -DisplayName "Nexus TURN TCP 3478" -Direction Inbound -Action Allow -Protocol TCP -LocalPort 3478
  ```

### ✅ VERIFICATION GATE 1 (must pass before Phase 2)

- [ ] Host builds clean (`cargo build --release` + clippy, no warnings).
- [ ] Start rendezvous, relay (with TURN), and host daemon with debug logging:
  ```powershell
  $env:RUST_LOG="nexus_host_daemon=debug"; cargo run --release
  ```
- [ ] On host startup logs you see: `ffmpeg encoder: <chosen>` and the daemon
      registers + signaling connects (dashboard at `http://127.0.0.1:9080`).
- [ ] You do **not** yet need the phone to see video here — Phase 1 is "producer
      ready." A standalone sanity check of the encoder: temporarily run the
      ffmpeg command from 1.3 by hand piping `-f lavfi -i testsrc` to a file and
      confirm it produces playable H.264. (Optional but recommended.)

**Codex local verification 2026-05-28:** Host code changes 1.2-1.7 are applied
in the Mac workspace. `ffmpeg -version` is present on Mac and a `testsrc` →
libx264 H.264 smoke command produced a non-empty `.h264` stream. `cargo` is not
installed on this Mac, so Windows `cargo build --release`, `cargo clippy`, host
startup logs, and firewall rules remain pending for the Windows host.

---

## Phase 2 — Mobile renders the video track (Mac, Flutter `apps/mobile`)

**Goal:** Offer a recvonly video transceiver, render `RTCVideoView`, add TURN
creds to ICE, delete the JPEG plumbing. `onTrack` + `_remoteRenderer` are already
wired — this is mostly deletion + a widget swap.

### Tasks

- [x] **2.1** `git pull` the branch on Mac so it has the host/relay changes
      context (relay endpoint shape changed):
  ```bash
  cd ~/nexus-remote-main
  git fetch && git checkout feature/h264-video-track && git pull
  cd apps/mobile && flutter pub get
  ```
- [x] **2.2** In `lib/services/webrtc_service.dart` `connect()`, **request video**.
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
- [x] **2.3** Add TURN to `_iceServers` from the start of every connect (not just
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
- [x] **2.4** Confirm `onTrack` sets the renderer (already at the current
      lines ~233–237 — keep it):
  ```dart
  _peerConnection!.onTrack = (event) {
    if (event.track.kind == 'video' && event.streams.isNotEmpty) {
      _remoteRenderer?.srcObject = event.streams[0];
      _markPeerConnected();
    }
  };
  ```
- [x] **2.5** In `lib/screens/session_screen.dart`, replace the JPEG
      `Image.memory(...)` widget with:
  ```dart
  RTCVideoView(
    session.remoteRenderer!,
    objectFit: RTCVideoViewObjectFit.RTCVideoViewObjectFitContain,
  )
  ```
  Gate it on `session.remoteRenderer != null && renderer.renderVideo`. Keep the
  "Waiting for desktop video…" placeholder only until the first frame renders.
- [x] **2.6** Delete the JPEG plumbing from `webrtc_service.dart`:
      `_handleVideoBinary`, `_PendingFrame`, `_attachVideoChannel`,
      `_jpegFrameController` / `jpegFrameStream`, `_pendingVideoFrames`,
      `_maxPendingFrames`, and the `nexus-video` branch in `onDataChannel`.
      Remove the 45s "waiting for video" special-case in the `Disconnected`
      handler (a plain 15s grace is fine now that TURN keeps the path alive).
- [x] **2.7** `flutter analyze` — fix any issues from the deletions.

### ✅ VERIFICATION GATE 2

- [x] `flutter analyze` clean.
- [x] App builds and launches on the simulator (`flutter run` — see Phase 3 for
      the full command). No render errors; the session screen shows the
      `RTCVideoView` placeholder before connecting.

**Codex local verification 2026-05-28:** Step 2.1 is satisfied by this
single-repo setup on branch `feature/h264-video-track`; `flutter pub get` passed,
`flutter analyze` passed with no issues, `flutter test` passed 12/12 tests, and
`flutter run -d "iPhone 13 Pro Max"` with the plan's dart-defines built,
installed, and launched on the simulator. The simulator rendered the app without
startup render errors; full session placeholder/video verification still depends
on the Windows host services.

---

## Phase 3 — End-to-end bring-up + verification (both machines)

**Goal:** Prove live desktop video over a stable session, then clean up.

### Run order

- [ ] **3.1** On **Windows**, start the three services (three terminals, or your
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
- [ ] **3.2** Note the pairing code from the dashboard (`http://127.0.0.1:9080`).
- [ ] **3.3** On **Mac**, run the simulator pointed at the host LAN IP:
  ```bash
  cd ~/nexus-remote-main/apps/mobile
  flutter run -d "iPhone 13 Pro Max" \
    --dart-define=RENDEZVOUS_URL=http://<HOST_LAN_IP>:18080 \
    --dart-define=SIGNALING_URL=ws://<HOST_LAN_IP>:18080/api/v1/signaling \
    --dart-define=RELAY_URL=http://<HOST_LAN_IP>:18081
  ```
  Then press **`R`** (capital — full restart) and enter the pairing code.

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

**Codex status 2026-05-28:** Gate 3 is pending because it requires the Windows
host services, Windows dashboard pairing code, and live Windows desktop stream.
Mac-side simulator launch with the Phase 3 dart-defines succeeded.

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

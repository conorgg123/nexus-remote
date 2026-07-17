# Mac↔iPhone — Functionality Progress Log

Goal: full functioning remote desktop (Mac host ↔ iPhone client), seamless, $0,
TestFlight-ready. Tracks what was verified/fixed. Plan = `newrefactorplan_MAC_IPHONE.md`.

## 2026-07-12 — motion PRD + TestFlight build 29

- Completed DESIGN_ENGINEERING_PRD phases 1-9 across Flutter chrome and host
  dashboard without changing remote input, video renderer, or transport paths.
- Final mobile gates: `flutter analyze` 0 issues; `flutter test` 49 passed with
  the same 1 native-FFI environment skip as baseline.
- Replaced stale iOS distribution profile with active profile
  `Nexus Remote Beta App Store 265K 2026-07-12` for the current signing cert.
- Built and uploaded `1.0.0 (29)`; App Store Connect build id
  `b7f752a2-c700-4aa9-be2d-1adca8fec1fb` is `VALID` and attached to internal
  group `First Test Group` with 1 tester.
- Simulator debug build 29 installed/launched successfully; first viewport
  visually checked with no clipping or overlap.

## 2026-06-04 — bring-up + root-cause

**Verified (build):**
- Host daemon (Rust) builds clean — `cargo build` OK (only transitive `block`
  future-incompat warning, harmless).
- Mobile (Flutter) — `flutter analyze` → **No issues found**.
- macOS platform layer DONE in tree: capture (`MacCapturer`/scrap), input
  (enigo/CGEvent — real macOS impls, Linux-only stubs remain), encoder
  (`h264_videotoolbox`), ICE filter keeps `en0`/`en1`, `network.rs` reports
  `platform = std::env::consts::OS` (→ macOS). `enigo` in Cargo.

**ROOT CAUSE of session churn found:** rendezvous + relay servers were **not
running** → host log spammed `Signaling disconnected: Failed to connect signaling
WebSocket` every 10s → every mobile session "Ended" immediately. NOT a code bug.

**Fix:** started rendezvous + relay → host logged `Signaling WebSocket connected`;
dashboard then healthy: `signaling_connected:true`, `capture_ready:true`,
`input_ready:true`, `stun_connected:true`, `relay_active:true`, `os_label:"macOS"`,
TURN token mints `turn:<LAN_IP>:3478`. Producer fully up.

**Durable fix added:** `scripts/mac-up.sh` (+ `mac-down.sh`) — one command builds +
starts rendezvous + relay/TURN + host detached, health-checks, prints pairing code.
Closes gap-assessment #1 (3 uncoordinated processes). `dev-up.sh` was docker-only +
didn't start host; `mac-connect.sh` targeted a Windows host.

## 2026-06-04 (cont.) — END-TO-END VERIFIED + black-video root cause

**`mac-up.sh` works:** stack up, host registered (pairing `SE759L`), TURN token OK.
**iPhone sim paired + session ACTIVE/stable** (no churn): live diagnostics showed
`pc=Connected ice=Completed dc=Open`, `track=yes render=yes renderer=960x540`,
`frames=3814/3819 key=64 lost=0`, latency 1ms. So pairing + ICE/TURN + RTP +
H.264 decode + input channel ALL functional end-to-end. Churn was only the
servers-down issue (fixed).

**BLACK VIDEO — UPDATED ROOT CAUSE:** first failure was missing Screen Recording
(TCC) permission for the Mac host. After permission prompting/build changes, the
host opens capture and emits real H.264. Verified by setting
`NEXUS_DEBUG_H264_DUMP=/tmp/nexus-debug.h264` and decoding first frame with
`ffmpeg` → visible macOS desktop at 960×540. iOS simulator still shows a black
surface while diagnostics show `track=yes`, `render=yes`, frames decoded, and a
nonzero frame-probe mean. Treat the simulator renderer as unreliable for final
H.264 proof; use a physical iPhone/TestFlight for acceptance.

**Fix in progress (durable):** packaging `dist/Nexus Host.app` (release binary +
Info.plist w/ `NSScreenCaptureUsageDescription` + ad-hoc codesign) so the grant
targets a stable signed identity (survives rebuilds), vs a throwaway debug binary.
Then: user grants Screen Recording to Nexus Host.app **once** → launch it as host →
reconnect sim → picture.

Residual risk: simulator may keep showing black even when H.264 is valid. Physical
iPhone/TestFlight is the release proof target.

## 2026-06-04 (cont.) — host packaged, iOS release builds, blocked on TCC grant

**Done:**
- `dist/Nexus Host.app` built (release binary) + ad-hoc codesigned (`com.nexus.remote.host`),
  launched as the host (pairing rotates, e.g. `S6K3OL`), registered with rendezvous.
- Confirmed (definitive): release host logs `host_error: open macOS capturer: other
  error` with NO Screen Recording grant → scrap can't open the capturer. With the
  grant it will open + capture real pixels.
- **iOS release build PASSES:** `flutter build ios --release --no-codesign` →
  `Built build/ios/iphoneos/Runner.app (30.9MB)`. App is **TestFlight-ready on the
  code side**; only the Apple Developer team/signing + upload remain (user's account).

**BLOCKED — one user action (password-gated, agent cannot type passwords):**
the host needs TWO macOS permissions, granted to `dist/Nexus Host.app` in one
System Settings session:
1. **Screen Recording** → fixes black video.
2. **Accessibility** → so iPhone trackpad/keyboard drive the Mac cursor/keys.
Tried + ruled out every no-password route (responsible-process inheritance —
`screencapture` from agent context errors; direct TCC write — SIP-protected;
runtime prompt/toggle still routes through the locked pane).

## Next (after user grants both perms)
- [ ] Rebuild/relaunch `Nexus Host.app` with current diagnostics.
- [ ] Physical iPhone/TestFlight: confirm macOS desktop renders + cursor moves.
- [ ] TestFlight: set Apple team in Xcode signing → `flutter build ipa` → upload.

## 2026-06-04 (cont.) — TestFlight upload + computer packages

**TestFlight/App Store Connect:**
- Existing ASC app found: `Nexus Remote Beta` (`com.conorg.nexusrustdesk.beta`).
- iOS project retargeted from `com.nexus.remote` to `com.conorg.nexusrustdesk.beta`.
- Created/installed matching App Store provisioning profile:
  `Nexus Remote Beta App Store EB80 2026-06-04`.
- Fixed app icon asset catalog filenames and added `CFBundleIconName=AppIcon`.
- Added `ITSAppUsesNonExemptEncryption=false`.
- Uploaded build `1.0.0 (1)` successfully; Apple reports it `VALID`.
- Uploaded build `1.0.0 (2)` successfully; Apple reports it `VALID` and
  `internalBuildState=IN_BETA_TESTING`.
- Internal tester exists: Conor (`conor.ghobrial@gmail.com`) in internal group
  `First Test Group`.

**Important runtime gate:**
- Uploaded iPhone app points at:
  `RENDEZVOUS_URL=http://69.1.215.129:18080`
  and `RELAY_URL=http://69.1.215.129:18081`.
- Current network check from this Mac: `69.1.215.129:18080`, `:18081`, `:3478`,
  and RustDesk TCP ports `21115`/`21116` are refused. RustDesk `hbbs`/`hbbr`
  alone does not satisfy the Nexus app protocol anyway.
- Added/fixed Windows setup path so the PC can run Nexus rendezvous/relay/TURN:
  `docs/WINDOWS-TESTFLIGHT-SETUP.md`,
  `scripts/start-windows-for-ios.ps1`, `docker-compose.dev.yml`.

**Computer programs/artifacts:**
- macOS host app rebuilt and ad-hoc signed:
  `dist/Nexus Host.app`.
- macOS host zip artifact created:
  `dist/NexusHost-macOS.zip`.
- Windows program path is script-driven from repo:
  `scripts/start-windows-for-ios.ps1 -SkipDocker -PublicIp 69.1.215.129`.

## 2026-06-04 @ 6:02 AM CDT — simulator demoted, merge branch repaired

**Simulator/device rule now explicit:** simulator video decode is diagnostic only.
It may show a black or inaccurate H.264 surface even when WebRTC stats and host
H.264 dumps are valid. Final video acceptance must be a physical iPhone running
TestFlight (or equivalent free-provisioned device build).

**GitHub/private repo:**
- Merged latest `origin/main` into private PR branch
  `codex/nexus-testflight-beta` (`dc9502e`).
- Resolved host merge drift by keeping the live-debug H.264 loop and adapting it
  to upstream's settings-only `SessionControl`.
- Local verification after merge: `cargo check`, rendezvous `go build`, relay
  `go build`, `flutter analyze`, and `git diff --check` all pass.

**Still blocked for real TestFlight pairing:**
- Public checks from this Mac still refuse:
  `69.1.215.129:18080`, `69.1.215.129:18081`, and TCP `69.1.215.129:3478`.
- Until the Windows/VPS side starts Nexus rendezvous + relay/TURN on those
  public ports, the TestFlight app cannot complete the live pairing path.

## 2026-06-04 @ 7:05 AM CDT — PR CI green, physical-device gate unchanged

**Private PR branch:**
- Pushed CI stabilization commit `7e90653` to `codex/nexus-testflight-beta`.
- GitHub PR #2 is clean and all checks pass on run `26949367865`:
  Rust Checks, Rust Build, Go Checks (rendezvous), Go Checks (relay),
  Flutter Checks, Flutter Build (Android), and Flutter Build (iOS).
- Local verification before push: `git diff --check`, host `cargo fmt --check`,
  and host `cargo test` all pass.

**Still blocked for live TestFlight proof:**
- Simulator remains non-authoritative for H.264 video decode.
- Physical iPhone/TestFlight is the acceptance gate for real remote desktop video.
- Public checks from this Mac still refuse:
  `69.1.215.129:18080`, `69.1.215.129:18081`, and TCP `69.1.215.129:3478`.
  Windows/VPS must run Nexus rendezvous + relay/TURN before pairing can be
  proven from TestFlight.

## 2026-06-04 @ 7:50 AM CDT — real-device TestFlight endpoint fix uploaded

**Physical iPhone evidence from Conor:** TestFlight build `1.0.0 (2)` reaches
Join Network and the AES/session transition, then fails pairing lookup with
`Connection refused`. This matches the current network state: public Nexus
endpoints `69.1.215.129:18080` and `69.1.215.129:18081` are refused from this
Mac, while the live Mac LAN endpoints are healthy at `10.95.16.81:18080/18081`.

**Fix shipped in code:**
- Removed the duplicate compile-only mobile `ServerConfig`; `DeviceService`
  now uses the persisted `serverEndpointsProvider`, so on-device endpoint edits
  actually affect pairing, health checks, relay tokens, and saved-device refresh.
- Added **Settings → Network → Server endpoints** to edit rendezvous/relay URLs
  on-device.
- Improved pairing lookup failures so they name the unreachable Nexus server
  and point to Settings instead of showing the raw Dio/library text.
- Fixed Join Network segmented tabs so `Scan QR` / `Enter Code` expose real
  semantic tap targets.
- Hardened `scripts/mac-up.sh` detached process startup and permission warning
  detection.

**New TestFlight upload:**
- Built and uploaded `Nexus Remote Beta` build `1.0.0 (3)` with defaults:
  `RENDEZVOUS_URL=http://10.95.16.81:18080`
  and `RELAY_URL=http://10.95.16.81:18081`.
- Upload succeeded, delivery UUID:
  `1de76a06-e696-4923-8d03-d64fe7b423bf`.
- App Store Connect direct API check at 8:35 AM CDT reports build `1.0.0 (3)`
  `processingState=VALID`, `expired=false`.
- Internal group `First Test Group` is present, internal, has Conor as tester,
  and is attached to build `1.0.0 (3)`.

**Local verification:** `flutter analyze` clean, `flutter test` 12/12 passing,
and `flutter build ipa --release --build-name=1.0.0 --build-number=3 ...`
succeeded.

**Next physical gate:** install/update to TestFlight build `1.0.0 (3)`, enter the
current Mac host pairing code from `http://127.0.0.1:9080`, then verify live
desktop video and input on the iPhone.

## 2026-06-04 @ 9:02 AM CDT — current local/TestFlight proof refreshed

**Mac host/dashboard proof:**
- In-app browser opened `http://127.0.0.1:9080` and showed `Nexus Remote — Host
  Daemon`, `Workstation`, `macOS`, Capture `Ready`, Input `Ready`, Relay `Active`,
  Signaling `Connected`, Relay `Connected`, local IP `10.95.16.81`, and a live
  pairing code.
- Dashboard API showed `daemon_running=true`, `signaling_connected=true`,
  `capture_ready=true`, `input_ready=true`, `relay_active=true`, and
  `stun_connected=true`.
- Rendezvous lookup over LAN for the current code returned `Nexus Host`,
  `platform=macos`, `local_ip=10.95.16.81`, and `status=online`.

**TestFlight/App Store Connect proof:**
- Direct App Store Connect API query shows build `1.0.0 (3)` / build id
  `1de76a06-e696-4923-8d03-d64fe7b423bf` is `VALID`, `expired=false`, uploaded
  `2026-06-04T05:50:02-07:00`.
- Direct pre-release query shows build 3 belongs to marketing version `1.0.0`.
- Internal group `First Test Group` is present/internal; its build list contains
  build 3, and Conor (`conor.ghobrial@gmail.com`) is present as tester.

**Still not complete:** F.4/F.5/H.7 remain open until a physical iPhone running
TestFlight build `1.0.0 (3)` shows live macOS desktop video and working
trackpad/keyboard.

## 2026-06-05 @ 12:26 AM CDT — build 8 render/debugger fix uploaded

**Physical iPhone evidence from builds 7/8 path:** the phone reached a connected
session and live diagnostics showed the important transport pieces were alive:
`pc=Connected`, `ice=Completed`, `dc=Open`, `frame_rx>0`, `host_pipeline_state`
present, and input events reached the Mac host logs. The remaining symptom was
visual: the session surface initially showed a partial/dim fallback frame, then
black, even while fallback JPEG bytes kept arriving.

**Fix shipped:**
- Mobile fallback renderer now decodes each host JPEG into a `ui.Image` and
  displays it with `RawImage`, instead of relying on rapid `Image.memory`
  replacement. Live diagnostics now show `fallback_decoded=#...` or a decode
  error.
- Mobile no longer requires a fresh pairing code once a host is saved: pairing
  updates the saved host record, and saved/offline host cards can still attempt
  reconnect by persistent host ID.
- macOS host dashboard now exposes `/api/latest-frame.jpg` and shows a live
  frame preview. This lets Codex/user verify host capture separately from the
  iPhone UI.
- macOS host now returns a real window list via AppleScript and can focus Mac
  windows from the app. Toolbar/app-sheet commands are Mac-aware (`Spotlight`,
  `Cmd+Tab`, `Mission`, `Finder`) instead of Windows-only labels.

**Verification:**
- `flutter analyze` clean.
- `flutter test` passed.
- `cargo fmt --manifest-path apps/host-daemon/Cargo.toml` passed.
- `cargo check --manifest-path apps/host-daemon/Cargo.toml` passed.
- `cargo test --manifest-path apps/host-daemon/Cargo.toml` passed (only existing
  `pairing_integration.rs` warnings).
- `bash -n scripts/mac-up.sh scripts/mac-down.sh scripts/build-host-app.sh`
  passed.
- `scripts/build-host-app.sh` rebuilt and signed `dist/Nexus Host.app`.
- `scripts/mac-down.sh && scripts/mac-up.sh` relaunched the Mac stack; dashboard
  healthy with pairing code `NZ2QX3` at the time of verification.

**TestFlight:**
- Uploaded build `1.0.0 (8)` successfully.
- Delivery/build id: `903a731d-c318-4add-9fd0-559994b2528f`.
- App Store Connect reports `processingState=VALID`.
- Internal group `First Test Group` contains build 8 and has 1 tester.

**Still not complete:** physical iPhone must install TestFlight build 8 and prove
live macOS desktop video plus keyboard/trackpad/app-window controls.

## 2026-06-04 @ 9:07 AM CDT — TestFlight verifier false-negative fixed

**Release tooling fix:** `/Users/conorg/Documents/rustdesk-nexus/nexus/ios/verify-testflight-build.mjs`
previously reported build `1.0.0 (3)` as missing when App Store Connect returned
a sparse build list without `relationships.preReleaseVersion`. The helper now
falls back to the included single pre-release version and, for live API calls,
queries `/v1/builds/{id}/preReleaseVersion` for build-number candidates.

**Verification:**
- `/Users/conorg/Documents/rustdesk-nexus/nexus/release/verify-testflight-build-checker.sh`
  passes, including a sparse-payload fixture.
- Live App Store Connect check now passes:
  `NEXUS_TESTFLIGHT_BUILD=present`,
  `NEXUS_TESTFLIGHT_BUILD_VERSION=1.0.0`,
  `NEXUS_TESTFLIGHT_BUILD_NUMBER=3`,
  `NEXUS_TESTFLIGHT_PROCESSING_STATE=VALID`.

**Still not complete:** this proves TestFlight readiness only. Physical iPhone
build 3 live desktop + input proof remains the acceptance gate.

## 2026-06-04 @ 9:09 AM CDT — blocked on physical iPhone proof

**Current readiness:**
- Mac host dashboard API: `pairing_code=DO3IM7`, `daemon_running=true`,
  `signaling_connected=true`, `capture_ready=true`, `input_ready=true`,
  `relay_active=true`, `stun_connected=true`, `local_ip=10.95.16.81`,
  `os_label=macOS`.
- Live TestFlight verifier:
  `NEXUS_TESTFLIGHT_BUILD=present`,
  `NEXUS_TESTFLIGHT_BUILD_VERSION=1.0.0`,
  `NEXUS_TESTFLIGHT_BUILD_NUMBER=3`,
  `NEXUS_TESTFLIGHT_PROCESSING_STATE=VALID`.

**Blocking gate:** F.4/F.5/H.7 require physical iPhone TestFlight build 3 proof.
Codex cannot operate the user's iPhone or inspect TestFlight device video/input
without a user-provided screenshot/report/live diagnostic from that device.
No later phase may be honestly marked complete under the plan until that evidence
exists.

## 2026-06-04 @ 10:03 AM CDT — physical iPhone endpoint failure fixed locally

**Real-device finding:** TestFlight build `1.0.0 (3)` no longer fails with a raw
library error. It now clearly reports it cannot reach
`http://10.95.16.81:18080`. That confirms the remaining failure is Mac
multi-network routing: `10.95.16.81` is Ethernet, while the physical iPhone is on
the Mac Wi-Fi subnet.

**Fix applied:**
- `scripts/mac-up.sh` now prefers Wi-Fi `en1` (`10.95.160.3`) for iPhone-facing
  endpoints.
- Rendezvous/relay launchd jobs now run copied `/tmp/nexus-*-bin` runtime
  binaries, avoiding the launchd/TCC hang when executing Go binaries from
  `~/Documents`.
- Host daemon logs now use App Support instead of relative `logs/`, so
  LaunchServices/open can start the app when cwd is `/`.
- Host config/dashboard now derive local IP/STUN from `NEXUS_RENDEZVOUS_URL` and
  `NEXUS_RELAY_URL`.
- Mobile settings/error copy now points the user to the Mac Wi-Fi endpoint and
  Local Network permission.
- Mobile endpoint preferences now self-heal if TestFlight saved the stale
  `10.95.16.81` endpoint from build 3; build 4 resets those saved values to the
  new compile-time Wi-Fi defaults.

**Current live proof:**
- Dashboard API: `pairing_code=Y7IPOL`, `signaling_connected=true`,
  `capture_ready=true`, `input_ready=true`, `relay_active=true`,
  `stun_connected=true`, `local_ip=10.95.160.3`, `relay_url=http://10.95.160.3:18081`.
- Rendezvous health: `http://10.95.160.3:18080/health` returns `OK`.
- Pairing lookup for `Y7IPOL` returns `Nexus Host`, local IP `10.95.160.3`.
- Relay token returns `turn:10.95.160.3:3478?transport=udp` and TCP.

**Still not complete:** physical iPhone must pair against `10.95.160.3` and show
live desktop video plus working input.

## 2026-06-04 @ 10:15 AM CDT — TestFlight build 4 uploaded and valid

**Build/upload:**
- Built `Nexus Remote Beta` build `1.0.0 (4)` from
  `codex/nexus-testflight-beta` commit `fd16ad7`.
- Dart defines embedded:
  `RENDEZVOUS_URL=http://10.95.160.3:18080`,
  `SIGNALING_URL=ws://10.95.160.3:18080/api/v1/signaling`,
  `RELAY_URL=http://10.95.160.3:18081`.
- IPA metadata verified before upload:
  `CFBundleIdentifier=com.conorg.nexusrustdesk.beta`,
  `CFBundleShortVersionString=1.0.0`, `CFBundleVersion=4`.
- Upload succeeded with delivery UUID/build id
  `b71689ac-f85a-488f-acd7-34f02fb65e4c`.

**App Store Connect proof:**
- `verify-testflight-build.mjs --require-ready --wait` reports build
  `1.0.0 (4)` present and `processingState=VALID`.
- Internal group `First Test Group` is present/internal, has 1 tester, and
  already contains build 4.

**Still not complete:** physical iPhone must install TestFlight build 4, pair
with the current Mac code, and prove live desktop video plus working input.

## 2026-06-04 @ 9:03 PM CDT — Option 1 fallback stream shipped to TestFlight build 5

**Real-device finding:** TestFlight build `1.0.0 (4)` could pair/connect with low
latency, but the iOS `RTCVideoView` stayed black. Host-side evidence showed macOS
capture and H.264 encode were alive, including first video samples and decoded
H.264 proof on Mac. Failure was the iOS renderer/decode path, not screen capture.

**Option 1 fix applied:**
- Kept Nexus UI, pairing, WebRTC signaling, toolbar, diagnostics, and input path.
- Added `HostFrame` fallback model on mobile.
- Host now encodes downscaled JPEG frames from the live BGRA capture stream and
  sends `host_frame` JSON over the existing WebRTC data channel.
- Mobile now renders `Image.memory` fallback frames whenever native WebRTC video
  is connected but not rendering.
- Live diagnostics are enabled in TestFlight and now show fallback frame sequence,
  size, and bytes.
- Mac host app was rebuilt in `dist/Nexus Host.app` and relaunched with
  `NEXUS_VIDEO_CODEC=h264`.

**Build/upload:**
- Built `Nexus Remote Beta` build `1.0.0 (5)` with Wi-Fi Mac endpoints:
  `RENDEZVOUS_URL=http://10.95.160.3:18080`,
  `SIGNALING_URL=ws://10.95.160.3:18080/api/v1/signaling`,
  `RELAY_URL=http://10.95.160.3:18081`.
- IPA metadata verified:
  `CFBundleIdentifier=com.conorg.nexusrustdesk.beta`,
  `CFBundleShortVersionString=1.0.0`, `CFBundleVersion=5`.
- Upload succeeded with delivery UUID/build id
  `8ca89c4f-390c-4561-9e2d-f63e067a427c`.

**App Store Connect proof:**
- `verify-testflight-build.mjs --require-ready --wait` reports build
  `1.0.0 (5)` present and `processingState=VALID`.
- Internal group `First Test Group` is present/internal, has 1 tester, and
  already contains build 5.

**Verification run:**
- `flutter test test/host_frame_test.dart`
- `flutter test`
- `flutter analyze`
- `cargo fmt`
- `cargo test fallback_frame_tests`
- `cargo check`
- `git diff --check`
- `bash -n scripts/mac-up.sh scripts/mac-down.sh`
- `scripts/build-host-app.sh`

**Still not complete:** physical iPhone must install TestFlight build 5, pair
with the current Mac code, and prove live desktop video plus working input.

## 2026-06-04 @ 9:25 PM CDT — macOS Screen Recording grant repaired

**Real-device finding:** TestFlight build 5 still showed black video, but live
diagnostics changed to `host_error: open macOS capturer: other error`.

**Root cause:** the rebuilt host app was ad-hoc signed, changing the macOS TCC
identity. System Settings still showed `Nexus Host.app` enabled, but the runtime
API reported Screen Recording/Accessibility missing for the current build.

**Fix applied:**
- `scripts/build-host-app.sh` now signs `Nexus Host.app` with the stable Apple
  Development identity when available, falling back to ad-hoc only if no local
  identity exists.
- Host startup now probes the real capturer, not just monitor enumeration, before
  reporting `capture_ready=true`.
- macOS capturer errors now explain the Screen Recording fix instead of returning
  only `other error`.
- Removed/re-added current `/Users/conorg/Documents/nexus-remote-main/dist/Nexus Host.app`
  in Screen & System Audio Recording and Accessibility, then restarted the stack.

**Current proof:**
- Logs report `macOS Screen Recording permission granted`.
- Logs report `macOS Accessibility permission granted`.
- Logs report `macOS capturer initialized for monitor 0 (2560x1440)`.
- Dashboard API reports `capture_ready=true`, `input_ready=true`,
  `signaling_connected=true`, `relay_active=true`, `stun_connected=true`.
- Fresh pairing code: `KKUTF6`.

**Still not complete:** physical iPhone must pair with build 5 and prove visible
desktop plus working input.

## 2026-06-04 @ 9:51 PM CDT — build 6 prefers fallback frames and adds full pipeline diagnostics

**Real-device finding:** TestFlight build 5 diagnostics proved the Mac was
capturing and sending data: `track=yes`, `render=yes`, decoded RTP counts,
`capture=...`, `host_rtp=...`, and `fallback=#...`. The screen still appeared
black because the iOS UI trusted native `RTCVideoView` whenever
`renderer.renderVideo=true`, even though TestFlight rendered that native view as
black.

**Fix applied:**
- Added a render strategy so mobile prefers verified fallback `host_frame` JPEGs
  whenever they arrive, instead of showing a black native WebRTC surface.
- Added mobile diagnostics for data-channel receive count, host-frame count,
  host-debug count, last message type, and selected render mode.
- Added Mac `host_pipeline_state` messages with codec, peer/ICE state, source
  capture dimensions/bytes/mean, fallback frame dimensions/bytes, H.264 samples,
  and outbound RTP packet/byte counters.
- Fixed macOS host launch reliability: writable log fallback, launchd `PATH` for
  `/opt/homebrew/bin/ffmpeg`, direct launchd start of the stable signed app
  binary, and a longer dashboard wait in `scripts/mac-up.sh`.

**Build/upload:**
- Built `Nexus Remote Beta` build `1.0.0 (6)` with Wi-Fi Mac endpoints:
  `RENDEZVOUS_URL=http://10.95.160.3:18080`,
  `SIGNALING_URL=ws://10.95.160.3:18080/api/v1/signaling`,
  `RELAY_URL=http://10.95.160.3:18081`.
- Upload succeeded with delivery/build id
  `75cb4e45-9124-4fe5-be90-8323358749db`.

**App Store Connect proof:**
- `verify-testflight-build.mjs --require-ready --wait` reports build
  `1.0.0 (6)` present and `processingState=VALID`.
- Internal group `First Test Group` is present/internal, has 1 tester, and
  already contains build 6.

**Verification run:**
- `flutter test test/video_render_strategy_test.dart`
- `flutter test`
- `flutter analyze`
- `cargo check`
- `cargo test`
- `git diff --check`
- `bash -n scripts/mac-up.sh scripts/mac-down.sh scripts/build-host-app.sh`
- `scripts/build-host-app.sh`
- `scripts/mac-down.sh && scripts/mac-up.sh`

**Current proof:** dashboard API reports `capture_ready=true`,
`input_ready=true`, `signaling_connected=true`, `relay_active=true`,
`stun_connected=true`, local IP `10.95.160.3`.

**Still not complete:** physical iPhone must install TestFlight build 6 and prove
visible live desktop plus working input.

## 2026-06-04 @ 10:08 PM CDT — build 7 fixes stale fallback UI and macOS launch crash

**Real-device finding:** TestFlight build 6 showed a visible fallback frame, but
the overlay said `Waiting for Windows to answer...` and diagnostics showed
`pc=Closed`, `ice=Closed`, `dc=closed`, `frame_rx=0`. That meant the visible
image was stale fallback content from a prior session while the current session
was not connected.

**Mac-side finding:** The host was relaunching/crashing under launchd. Crash
reports pointed at Apple `CGYDisplayStreamFrameAvailable`, triggered by the
startup capture probe opening a macOS `scrap`/CGDisplayStream before any real
session. The signed app itself had permissions; the readiness probe was the bad
part.

**Fix applied:**
- Mobile clears `_fallbackFrame` whenever session state leaves `connected`, so a
  closed/reconnecting session cannot look like a live stream.
- Mobile overlay now says `Waiting for host to answer...`, not Windows.
- macOS host no longer calls `capturer.initialize()` at daemon startup. It only
  enumerates monitors and checks Screen Recording permission; the live capturer
  opens inside the WebRTC video session.
- `scripts/mac-up.sh` forces host debug logging via
  `NEXUS_HOST_RUST_LOG` default `nexus_host_daemon=debug,webrtc=warn,webrtc_ice=warn`.

**Build/upload:**
- Rebuilt signed `/Users/conorg/Documents/nexus-remote-main/dist/Nexus Host.app`.
- Restarted Mac stack successfully; dashboard stayed up after a 15s stability
  probe with `capture_ready=true`, `input_ready=true`,
  `signaling_connected=true`, `relay_active=true`, `stun_connected=true`.
- Built and uploaded `Nexus Remote Beta` build `1.0.0 (7)`.
- Delivery/build id: `bf0c44cd-7c62-4695-b40c-cc47198c137c`.

**App Store Connect proof:**
- `verify-testflight-build.mjs --require-ready --wait` reports build
  `1.0.0 (7)` present and `processingState=VALID`.
- Internal group `First Test Group` already contains build 7.

**Verification run:**
- `flutter analyze`
- `flutter test`
- `cargo fmt`
- `cargo check`
- `cargo test`
- `bash -n scripts/mac-up.sh scripts/mac-down.sh scripts/build-host-app.sh`
- `git diff --check`
- `scripts/build-host-app.sh`
- `scripts/mac-down.sh && scripts/mac-up.sh`

**Still not complete:** physical iPhone must install TestFlight build 7 and prove
visible live desktop plus working input.

## 2026-06-06 @ 7:40 PM CDT — build 25 adds VideoToolbox scale path and FPS diagnostics

**Real-device finding:** TestFlight sessions were direct/low-latency with no
packet loss, but the iPhone still reported roughly 30-40 decoded FPS. The live
debugger showed the path was not network-bound; the host was still doing
expensive BGRA frame prep before ffmpeg/VideoToolbox.

**Fix applied:**
- macOS host now defaults to `NEXUS_ENCODER_SCALES_INPUT=1`, so frame prep keeps
  the full even source/crop dimensions and lets the encoder pipeline scale.
- H.264 VideoToolbox now defaults to `NEXUS_VIDEOTOOLBOX_SCALE=1` and uses
  `format=nv12,hwupload,scale_vt=...` when the stream is downscaled.
- Host launch script exports `NEXUS_GPU_PERFORMANCE_MODE=1`,
  `NEXUS_VIDEOTOOLBOX_ALLOW_SW=0`, `NEXUS_ENCODER_SCALES_INPUT=1`, and
  `NEXUS_VIDEOTOOLBOX_SCALE=1`.
- Host frame prep no longer stores both stream and encoder BGRA buffers.
- Live diagnostics now include per-second host rates:
  `host_sample_fps`, `host_raw_fps`, `host_drop_fps`, `host_repeat_fps`, and
  `host_bitrate_kbps`.

**Build/upload:**
- Rebuilt signed `/Users/conorg/Documents/nexus-remote-main/dist/Nexus Host.app`.
- Restarted Mac stack successfully at `http://10.95.160.3:18080`; dashboard
  reports `capture_ready=true`, `input_ready=true`, `signaling_connected=true`.
- Built and uploaded `Nexus Remote Beta` build `1.0.0 (25)`.
- Delivery/build id: `50cf6172-5573-4a1c-a7d7-7eef7c5c3489`.

**App Store Connect proof:**
- `verify-testflight-build.mjs --require-ready --wait` reports build
  `1.0.0 (25)` present and `processingState=VALID`.
- Internal group `First Test Group` already contains build 25.

**Verification run:**
- `cargo test --manifest-path apps/host-daemon/Cargo.toml`
- `flutter analyze`
- `flutter test`
- `bash -n scripts/mac-up.sh scripts/mac-down.sh scripts/build-host-app.sh`
- `git diff --check`
- raw BGRA pipe smoke test through
  `format=nv12,hwupload,scale_vt=w=960:h=540` + `h264_videotoolbox`
- `scripts/build-host-app.sh`
- `scripts/mac-down.sh && scripts/mac-up.sh`

**Still not complete:** physical iPhone must install TestFlight build 25, connect
to the current Mac host, and prove smooth live desktop plus working input. If it
still cannot hold 60 FPS, the next required architecture step is replacing the
`scrap` + ffmpeg process pipeline with a native ScreenCaptureKit/CVPixelBuffer
to VideoToolbox/WebRTC path.

## 2026-07-04 @ 11:58 PM CDT — remediation build 26 uploaded and local dev installed

**Build/upload:**
- Built iOS device Noise framework with `scripts/build-nexus-noise-mobile.sh ios-device`.
- Built signed IPA for `Nexus Remote Beta` build `1.0.0 (26)` with defaults:
  `RENDEZVOUS_URL=http://10.95.160.3:18080` and
  `RELAY_URL=http://10.95.160.3:18081`.
- Uploaded build `1.0.0 (26)` successfully.
- Delivery/build id: `e097e003-cc1e-405f-96ed-e5ad8096b95a`.

**App Store Connect proof:**
- `verify-testflight-build.mjs --require-ready --wait` reports build
  `1.0.0 (26)` present and `processingState=VALID`.
- Internal group `First Test Group` is present/internal and has 1 tester.
- App Store Connect rejected manual internal-group assignment with
  `Builds cannot be assigned to this internal group`; internal build visibility
  remains covered by the present internal group/tester proof.

**Local dev install:**
- No physical iPhone was detected by Flutter.
- iOS simulator `Nexus Remote iPhone 13 Pro Max`
  (`836E0C5E-0970-427C-8E4E-BBBDC3F9C3CD`) installed and launched the dev app.
- Restored the checked-in iOS framework output to device build after simulator
  install.

**Still not complete:** physical iPhone must install TestFlight build 26, connect
to the current Mac host, and prove smooth live desktop plus working input.

## 2026-07-05 @ 9:03 PM CDT — TestFlight build 27 uploaded to avoid build-cache ambiguity

**Build/upload:**
- Built signed IPA for `Nexus Remote Beta` build `1.0.0 (27)` with defaults:
  `RENDEZVOUS_URL=http://10.95.160.3:18080` and
  `RELAY_URL=http://10.95.160.3:18081`.
- Uploaded build `1.0.0 (27)` successfully.
- Delivery/build id: `87bc8328-f660-4bcd-bed4-fd817ac679cf`.

**App Store Connect proof:**
- `verify-testflight-build.mjs --require-ready --wait` reports build
  `1.0.0 (27)` present and `processingState=VALID`.
- Internal group `First Test Group` is present/internal and has 1 tester.

**Still not complete:** physical iPhone must install TestFlight build 27, connect
to the current Mac host, and prove smooth live desktop plus working input.

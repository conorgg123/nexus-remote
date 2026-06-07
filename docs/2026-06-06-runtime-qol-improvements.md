# Runtime and QOL Improvements - 2026-06-06

## Goal

Improve Nexus Remote runtime behavior and daily usability for real iPhone to Mac/PC control.

## Implementation List

- [x] Adaptive quality: automatically switch resolution, bitrate, and FPS based on latency, decoded FPS, frame backlog, and packet loss. Stage/orientation is reported through live telemetry and focus mode uses the visible viewport.
- [x] Real cursor feedback: show the commanded remote cursor position on the iPhone view so taps and trackpad movement are visible.
- [x] Tap/click mode labels: make input semantics explicit in the toolbar/status UI.
- [x] One-tap focus and type flow: when the user taps the remote screen, show the native iPhone keyboard bar without needing a separate control tap.
- [x] Window focus mode: selecting an app/window hides nonessential overlays and prioritizes that window in the usable iPhone viewport.
- [x] Runtime health indicator: show live stream health such as resolution, FPS, latency, packet loss, render mode, adaptive profile, and degradation reason.
- [x] Persistent trusted device reconnect: after successful pairing, recent devices are marked trusted and reconnect from saved device ID without needing the latest pairing code.
- [x] Host-side window crop stream: when a selected app/window is focused, stream that window region instead of magnifying the full desktop.
- [x] Static desktop FPS fix: keep feeding the encoder from the last captured Mac frame when macOS capture reports no new pixels, so a still desktop does not collapse to near-zero FPS.
- [x] Smooth phone stream guard: pre-scale Mac BGRA frames before ffmpeg, force mobile sessions to 1280-wide/60fps high profile, disable adaptive downshift for proof builds, and clamp host `ultra` to a 1280-wide higher-bitrate stream so old TestFlight settings cannot re-trigger the slow 1920-wide path.
- [x] Encoder telemetry: live diagnostics now reports captured source dimensions and encoder input dimensions, e.g. `src=2560x1440 enc=1280x720`, so low FPS can be traced to capture/encode/decode instead of guessing.
- [x] Current-stack 60Hz cadence: create the macOS `scrap::Capturer` inside a capture worker thread, cache prepared encoder frames, and repeat the last encoded H.264 access unit on ticks where ffmpeg/VideoToolbox has no fresh output.
- [x] Native renderer priority: TestFlight build 21 no longer lets diagnostic JPEG fallback frames override the native WebRTC renderer.
- [x] Fallback JPEG hot-path removal: macOS host defaults `NEXUS_FALLBACK_FRAME_FPS` to `0`, so 1920x1080 base64 JPEG diagnostics no longer compete with the 60fps video loop.
- [x] Native cadence fix: TestFlight build 22 / Mac host now feeds the current BGRA frame to H.264 every target tick instead of replaying the last encoded access unit. The loop also sleeps to a fixed cadence instead of `work time + frame delay`.
- [x] RustDesk-style performance telemetry: live diagnostics now reports raw encoder input submitted/dropped/repeated, selected ICE path/direct-vs-relay, ICE RTT, local/remote candidate summary, RTP totals, codec, source size, and encoder size.
- [x] FPS-aware health badge: low decoded FPS now marks session health as degraded even when latency is excellent.
- [x] Selected-app crop persistence: host no longer clears `stream_crop` when mobile resends the same selected monitor in session preferences.
- [x] Selected-app full-visible view: selecting an app/window crops the host stream to that window and uses contain-fit instead of cover-fill, so tall iPhone screens do not crop app sides.
- [x] Redundant encoder scaling removal: after Rust pre-scales BGRA frames, ffmpeg no longer runs a second `scale` filter when the input is already at target width.
- [ ] Native 60fps path: replace the ffmpeg stdin prototype path with ScreenCaptureKit capture at target size and direct VideoToolbox encoding. Build 20 telemetry shows the subprocess path can still emit only about 14-15 H.264 samples/sec in a static retest even after clamping to 1280-wide.

## Acceptance Criteria

- Phone taps on the remote view continue to count as mouse clicks at the mapped host pixel.
- Trackpad drag remains relative cursor movement.
- Native iPhone keyboard can be opened from the remote session quickly.
- Selected app/window is visually prioritized and easier to read.
- Runtime health explains quality drops without requiring dashboard inspection.
- Saved/trusted hosts reconnect from device list without requiring a fresh pairing code.
- Live diagnostics shows source size, encoder input size, RTP samples, decoded frames, and renderer size during a connected session.
- Current TestFlight acceptance profile targets a smoother 1280-wide/60fps stream. The host now keeps diagnostic JPEG fallback off by default, TestFlight build 23 prefers the native WebRTC renderer when it exists, keeps selected-app crops alive, and the host encodes the latest frame every tick instead of resending stale encoded access units. True acceptance still requires physical iPhone proof showing decoded frames near 60 during motion. Full-Retina `1920+` should only return after replacing the ffmpeg stdin path with a native hardware encoder path.
- Tests cover new decision logic and input behavior.

## Implementation Notes

- Mobile adaptive planner: `apps/mobile/lib/utils/adaptive_quality.dart`.
- Mobile runtime HUD: `apps/mobile/lib/widgets/quality_indicator.dart`.
- Mobile cursor/crop/focus flow: `apps/mobile/lib/screens/session_screen.dart`.
- Host crop config: `apps/host-daemon/src/session_control.rs`.
- Host crop encoder path: `apps/host-daemon/src/session.rs`.
- Host H.264/VP8 ffmpeg wrapper: `apps/host-daemon/src/encoder.rs`.
- Regression tests: adaptive quality, coordinate mapping, host frame crop metadata, host crop helper/session control.

## Smooth 60fps Requirements

- Capture at or near the target stream size instead of capturing full Retina and resizing later.
- Encode with a native hardware path (ScreenCaptureKit + VideoToolbox on macOS) instead of piping raw BGRA through ffmpeg stdin.
- Decouple capture from encode cadence. With the current stack this means creating `scrap::Capturer` inside the capture thread; the long-term version should use OS-native callbacks.
- Keep focused-app streaming host-side: crop the selected app/window before encoding, then map iPhone taps into that crop.
- Tune bitrate after FPS is stable. More Mbps improves clarity only when the host is already producing frames fast enough.
- Keep live diagnostics visible until physical iPhone proof shows stable decoded FPS, exact tap-to-click, keyboard typing, and selected-app focus/crop.

## Codec Bench - 2026-06-06

- Local Mac encoder-only benchmark at `1280x720@60` shows H.264 VideoToolbox is not the bottleneck: 300 frames encoded in 1.09s, about 274fps.
- Same benchmark with VP8/libvpx encoded 300 frames in 5.48s, about 55fps, so VP8 is worse than H.264 for this Mac host.
- Current host runtime is back on H.264 with fallback JPEG disabled. If TestFlight build 21 still reports 13-14fps, next live suspect is WebRTC sample write pacing, iPhone decode/render stats, or remote offer/ICE path, not raw encoder capacity.
- Build 22 changes the WebRTC sample path: duplicate encoded H.264 access units are gone, exact cadence replaces sleep-after-work pacing, and diagnostics show whether low FPS is raw frame input drops, RTP stalls, relay use, or iPhone decode/render.
- Build 23 removes the remaining redundant ffmpeg `scale` filter for already-pre-scaled frames and fixes selected-window crop reset (`crop=Some(...)` immediately followed by `crop=None`).

## Verification - 2026-06-06

- `flutter test`
- `flutter analyze`
- `cargo check --manifest-path apps/host-daemon/Cargo.toml`
- `cargo test --manifest-path apps/host-daemon/Cargo.toml`
- TestFlight build `1.0.0 (20)` validated and uploaded: delivery `29c709d3-8e0d-4648-9923-ff72e16565d7`, App Store Connect `processingState=VALID`.
- TestFlight build `1.0.0 (21)` validated and uploaded: delivery `fb5f7f7e-70a7-4ef3-a45f-5ee18dbb7b55`, App Store Connect `processingState=VALID`.
- TestFlight build `1.0.0 (22)` validated and uploaded: delivery `f9fb381a-8639-4a12-9555-64e444c4637f`, App Store Connect `processingState=VALID`.
- TestFlight build `1.0.0 (23)` validated and uploaded: delivery `1320708c-760b-4bf9-82bb-392298515a8f`, App Store Connect `processingState=VALID`.

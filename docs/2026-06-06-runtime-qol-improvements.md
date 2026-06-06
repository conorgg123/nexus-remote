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

## Acceptance Criteria

- Phone taps on the remote view continue to count as mouse clicks at the mapped host pixel.
- Trackpad drag remains relative cursor movement.
- Native iPhone keyboard can be opened from the remote session quickly.
- Selected app/window is visually prioritized and easier to read.
- Runtime health explains quality drops without requiring dashboard inspection.
- Saved/trusted hosts reconnect from device list without requiring a fresh pairing code.
- Tests cover new decision logic and input behavior.

## Implementation Notes

- Mobile adaptive planner: `apps/mobile/lib/utils/adaptive_quality.dart`.
- Mobile runtime HUD: `apps/mobile/lib/widgets/quality_indicator.dart`.
- Mobile cursor/crop/focus flow: `apps/mobile/lib/screens/session_screen.dart`.
- Host crop config: `apps/host-daemon/src/session_control.rs`.
- Host crop encoder path: `apps/host-daemon/src/session.rs`.
- Regression tests: adaptive quality, coordinate mapping, host frame crop metadata, host crop helper/session control.

## Verification - 2026-06-06

- `flutter test`
- `flutter analyze`
- `cargo check --manifest-path apps/host-daemon/Cargo.toml`
- `cargo test --manifest-path apps/host-daemon/Cargo.toml`

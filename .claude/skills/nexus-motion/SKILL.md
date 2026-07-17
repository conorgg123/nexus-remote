---
name: nexus-motion
description: Nexus Remote's motion and interaction standards (Flutter mobile + host dashboard). Consult before adding, changing, or reviewing ANY animation, transition, loading state, press feedback, or visibility toggle in apps/mobile or apps/host-daemon/assets/dashboard.html.
---

# Nexus Motion Standards

Derived from Emil Kowalski's animation philosophy (animations.dev,
github.com/emilkowalski/skills), translated to Flutter. The single source of
tokens is `apps/mobile/lib/theme/nexus_motion.dart` (`NexusMotion`) and the
`--ease-*`/`--dur-*` CSS variables in `dashboard.html`. Inline durations or
curves anywhere else are defects.

## The frequency law (decides everything first)

| Seen | Decision | In this app |
| --- | --- | --- |
| 100+/session | NO animation, ever. Instant state only. | Remote input path, virtual keyboard keys, video frames |
| Tens/session | Reduced: ≤200ms, opacity/color only | Session chrome toggles, toolbar active states |
| Occasional | Standard: 200-350ms | Sheets, overlays, badges, lock screen |
| Rare/first-run | Delight allowed | Pairing success/error |

## Hard rules

1. NEVER animate anything between pointer events and
   `sendMouseMove/sendMouseClick/sendScroll/sendKeyEvent`
   (`_buildGestureLayer` in session_screen.dart is sacred, as are
   lib/utils/ input helpers).
2. NEVER wrap the video renderer (`RTCVideoView`, `FallbackFrameView`,
   `video_render_strategy.dart`, JPEG frame plumbing) in animation/filter
   widgets. Monitor switch stays a hard cut.
3. Never enter from scale 0 — floor is `NexusMotion.enterScale` (0.95) + opacity.
4. Never ease-in, never default-linear on UI. Use `NexusMotion.easeOut`
   (enter/exit), `NexusMotion.easeInOut` (on-screen move), `Curves.ease` (color).
5. Exits faster than entrances (chromeIn 200/chromeOut 150; sheetIn 340/sheetOut 220).
6. Prefer implicit animations (AnimatedX/TweenAnimationBuilder = CSS
   transitions: interruptible) for state; explicit controllers only for
   one-shots (shake) and ambient loops (pulse, shimmer).
7. Animate only opacity/transform/color on fixed-size elements. Never animate
   layout (width/height/padding) in the session screen.
8. Every movement gates on `NexusMotion.reduce(context)` /
   `@media (prefers-reduced-motion: reduce)`. Keep short opacity/color, drop
   translation/scale/shake/pulse/stagger/shimmer.
9. Pressables use `NexusPressable` (0.97/120ms) — except keyboard keys
   (instant 0ms highlight, rule 1's frequency class).
10. All modal sheets go through `showNexusSheet` — never raw
    `showModalBottomSheet`.
11. No springs, no bounce, no new animation packages. Personality: crisp,
    precise, secure.
12. Haptics accompany, never replace or delay, visual feedback.

## Review format (required)

When reviewing UI/motion changes, output a markdown table
`| Before | After | Why |` — one row per issue (never Before:/After: lists),
then a verdict: Block on any ease-in/linear UI curve, scale(0) entrance,
animation on the input path or keys, layout-property animation, missing
reduced-motion gating, or inline magic durations. Approve otherwise.

## Debugging

Review new motion in slow motion (`timeDilation = 5.0` from
`package:flutter/scheduler.dart` temporarily, or DevTools "Slow animations"),
then re-check the next day with fresh eyes. Test gestures on a real device.

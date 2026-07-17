# Nexus Remote — Design Engineering PRD (Motion & Interaction Craft)

**Executor:** any coding agent (Claude Code, Cursor, or an IDE agent) — follow this document exactly. File paths, symbol names, and line numbers were read and verified on 2026-07-12 against THIS repo (`~/Documents/nexus-remote-main`, branch `feature/P0-1-loopback-harness`, including its uncommitted working-tree changes). This is the canonical copy; a stale clone at `~/nexus-remote-main` contains a superseded pointer.
**Source material:** Emil Kowalski's "Skills for Design Engineers" — https://github.com/emilkowalski/skills — all three skills reviewed in full: `skills/emil-design-eng/SKILL.md`, `skills/review-animations/SKILL.md` + `skills/review-animations/STANDARDS.md`, `skills/animation-vocabulary/SKILL.md` (philosophy from animations.dev / emilkowal.ski).
**Codebase:** Flutter (Dart ≥3.2, Material 3, Riverpod, go_router) iOS/Android client at `apps/mobile/`; vanilla HTML/CSS/JS host dashboard at `apps/host-daemon/assets/dashboard.html` served by the Rust daemon (now cross-platform: Windows DXGI + macOS CGDisplayStream/VideoToolbox). Mobile builds with `flutter build`, tests with `flutter test`, lints with `flutter analyze`. New Dart files under `lib/` need no registration — imports are enough.
**Relationship to `NEXUS-REMEDIATION-PLAN.md` / media work:** that plan owns security/transport/media correctness (the encoder, `FallbackFrameView`, adaptive quality are ITS surfaces). This PRD owns interaction craft in the app chrome only. The working tree has uncommitted engineering work — do not stash, revert, or reformat files this PRD doesn't list.

---

## 0. Why this plan exists

Emil Kowalski's thesis: **interfaces win on the aggregate of invisible details** — motion that is justified, frequency-budgeted, correctly eased, sub-300ms, physically plausible, interruptible, GPU-cheap, and accessible. Agents (and rushed teams) reliably get these wrong: wrong easing, `scale(0)` entrances, animations on high-frequency actions, jarring unanimated state swaps.

The audit's headline finding: **Nexus Remote has essentially no motion design — and one of the two animations it does have is dead code.** The Flutter app contains exactly two implicit animations, both running on Flutter's default **linear** curve because no `Curves.` value appears anywhere in `lib/`:

1. `AnimatedContainer` in `_tabPill` (`lib/screens/pairing_screen.dart:126`, method at `:115`) — 200ms, no curve, and its child `Icon`/`Text` colors snap instantly while the container background animates (coordinated properties out of sync — exactly what frame-by-frame review catches).
2. `AnimatedOpacity` in `_buildSessionHeader` (`lib/screens/session_screen.dart:1076`, method at `:1073`) — 200ms, no curve, and **it never actually animates**: in fullscreen the header is tree-removed by `if (_showToolbar)` (`session_screen.dart:745-750`) the same frame the opacity target changes, and the portrait layout only builds it while the toolbar is shown (header at `:599`). A fade that can never be seen.

Everything else — connection overlays, toolbar/keyboard visibility, status badges, sheet transitions, error states, the web dashboard's toast (`display:none` → `display:block`) — snaps. Meanwhile a working `ShimmerPlaceholder` sits unused in dead code (`lib/widgets/error_widgets.dart:214-276`, zero references outside its own file). The product's stated ambition (ObjectiveAnalysis.md: out-execute RustDesk on **mobile UX**) is exactly the lane this PRD serves: the streaming/input engineering is being fixed on this branch; this PRD makes the chrome around it feel precise and alive — while the input and video paths stay untouched and instant.

**Translation stance (translate, don't transplant):** the resource is written in CSS/React. Every rule below is mapped to its Flutter-native equivalent (implicit animations = CSS transitions; explicit controllers = keyframes; `Curves`/`Cubic` = cubic-bezier; `MediaQuery.disableAnimationsOf` = `prefers-reduced-motion`). The one surface where the resource applies **verbatim** is the host dashboard, which is real CSS.

### What the app already does right (do NOT change)

| What | Where (verified) | Why it's right (resource principle) |
| --- | --- | --- |
| The remote-input gesture layer has **zero** animation: raw `Listener` dispatches mouse moves/clicks/scrolls immediately | `_buildGestureLayer`, `lib/screens/session_screen.dart:1537` (mounted at `:687` and `:814`) | Frequency framework: 100+/day actions get *no animation, ever*. This is the app's Raycast moment — protect it. |
| The video render path picks native renderer vs fallback JPEG frames with `gaplessPlayback` and calibrated `FilterQuality` | `chooseVideoRenderMode`, `lib/models/video_render_strategy.dart`; `FallbackFrameView`, `lib/widgets/fallback_frame_view.dart` (e.g. `:146`) | Content pipeline, not chrome. Any animation/filter wrapper here costs frames. Out of bounds. |
| Haptic feedback accompanies input events without delaying them (connect tap `lightImpact`, `device_card_widget.dart:29`; session gestures in `_buildGestureLayer`) | `device_card_widget.dart`, `session_screen.dart` | Feedback that confirms "the interface heard you" with zero added latency. |
| Swipe-to-dismiss on recent connections uses `Dismissible` with default physics | `Dismissible` in `lib/screens/recent_screen.dart` | Gesture-driven, interruptible, system-owned motion. Do not re-implement. |
| App picker uses `DraggableScrollableSheet` (drag with real physics) | `lib/widgets/app_picker_sheet.dart` | Framework-owned gesture physics. |
| `RefreshIndicator`, `NavigationBar` destination switching, dialog transitions, go_router page transitions | `devices_screen.dart`, `main_shell.dart`, `session_screen.dart` (`_handleDisconnect` dialog), `main.dart` | System-owned motion; Material 3 defaults are correct here. Restraint is a finding too. |
| A consistent dark token palette exists (`NexusTheme`) | `lib/theme/nexus_theme.dart` (still no motion tokens — that gap is Phase 1) | Foundation to extend with motion tokens — not replace. |
| Quality HUD guards placeholder values (`'--ms'`, `'--fps'`, `'waiting'`) and exposes a full stats tooltip | `lib/widgets/quality_indicator.dart:26-80` | Honest loading states; keep all of it — Phase 3d only adds easing/tabular digits. |
| Dashboard uses JetBrains Mono for the pairing code and expiry countdown | `dashboard.html:40` | Monospace digits are inherently tabular — the countdown doesn't jitter. Already correct. |

### The principles applied (resource → Flutter translation)

1. **Frequency budget** (emil-design-eng "Should this animate at all?"): input path & virtual-keyboard keys = *never animate*; session chrome toggles (tens/session) = reduced, fast (≤200ms); sheets/overlays (occasional) = standard; pairing success/error (rare, first-run) = delight allowed.
2. **Easing decision tree** (STANDARDS.md): enter/exit → strong ease-out `Cubic(0.23, 1, 0.32, 1)`; on-screen move/morph → `Cubic(0.77, 0, 0.175, 1)`; color/state tint → `Curves.ease`; constant motion → linear. **`ease-in` and default-linear are banned on UI.**
3. **Duration budget**: press 120ms; color 150ms; chrome enter 200ms/exit 150ms; crossfades 200-250ms; overlay reveal 350ms; sheets 340ms enter / 220ms exit. Everything ≤350ms; nothing UI above 500ms.
4. **Physicality**: nothing enters from `scale(0)` — entrances start at scale 0.95-0.97 + opacity; press feedback scales to 0.97.
5. **Interruptibility**: implicit animations (`AnimatedOpacity`, `AnimatedScale`, `AnimatedSwitcher`) — Flutter's equivalent of CSS transitions — retarget mid-flight. Explicit `AnimationController` keyframe sequences only where a one-shot effect is wanted (shake, stagger-in).
6. **Asymmetric timing**: chrome/sheet exits are faster than entries; hide-on-command snaps faster than reveal.
7. **Perceived performance**: skeleton shimmer instead of a bare spinner on the devices list; instant pressed states on keys; a live "connecting" status pulse so waiting feels attended.
8. **Only cheap properties**: opacity/transform/color on fixed-size elements. Never animate layout (width/height/padding) on the session screen. Flutter analogue of the CSS-variable-recalc trap: never drive per-frame values through providers/`setState` storms on ancestors of the video renderer.
9. **Accessibility**: every movement gated by `MediaQuery.disableAnimationsOf(context)` (= `prefers-reduced-motion`): keep short opacity/color transitions, drop translation/scale/shake/pulse/stagger/shimmer. Dashboard gets a real `@media (prefers-reduced-motion: reduce)` block.
10. **Cohesion** (Sonner principles): one motion vocabulary defined once (`NexusMotion`), referenced everywhere; personality = *crisp, precise, secure* — fast ease-out, no bounce. **Springs are deliberately not used anywhere** (see below).
11. **Tabular numbers** (animation-vocabulary "Polish"): the latency/fps readout gets `FontFeature.tabularFigures()` so live stats don't jitter width every second.
12. **Vocabulary**: phase names use the resource's terms — *crossfade*, *fade+slide entrance*, *stagger*, *shake*, *pulse*, *skeleton/shimmer*, *press feedback* — so review conversations have precise words.

### What does NOT transfer (do not cargo-cult)

| Resource mechanic | Why not / Flutter-native answer |
| --- | --- |
| `@starting-style`, `data-mounted` pattern | CSS-only. Flutter: implicit animations + `TweenAnimationBuilder` handle entry. |
| `transform-origin: var(--radix-popover-content-transform-origin)` | Radix/Base-UI specific. Flutter menus are origin-correct by default. No popover work needed. |
| WAAPI / Framer Motion `x`/`y` hardware-acceleration caveats | Web-engine specifics. Flutter analogue already encoded in principle 8. |
| `clip-path: inset()` tricks (hold-to-delete, tab reveals, comparison sliders) | Powerful but unneeded here; **skip** — no current surface justifies it. |
| Hover states & `@media (hover: hover)` gating (mobile side) | Touch app: no hover. Applies **only** to the web dashboard, where it IS applied (Phase 7). |
| Tooltip skip-delay-on-subsequent-hover | The quality HUD `Tooltip` is long-press on touch — keep Flutter defaults. |
| Springs (`useSpring`, stiffness/damping/bounce) | Nexus's personality is a precision security tool → duration+strong-curve motion. Gesture surfaces (Dismissible, DraggableScrollableSheet) already carry framework spring physics. Custom springs = personality mismatch (STANDARDS.md "Cohesion"). |
| Toast stacking/swipe system (Sonner itself) | Out of scope; mobile uses Material `SnackBar`. The dashboard toast is rebuilt with Sonner-style *motion* (Phase 7) but not a stacking system. |
| `blur` to mask crossfades | Expensive per-frame on mobile. **Dashboard only** uses a 2px blur on the rare pairing-code swap (cheap, real CSS). |

---

## 1. Phase ordering and rules of engagement

| Phase | Scope | New files |
| --- | --- | --- |
| 1 | Motion foundation: tokens, `NexusPressable`, `FadeReveal`, `showNexusSheet` | `lib/theme/nexus_motion.dart`, `lib/widgets/nexus_pressable.dart`, `lib/widgets/fade_reveal.dart`, `lib/widgets/nexus_sheet.dart` |
| 2 | Press feedback & instant key states (toolbar, connect CTA, virtual keyboard) | — |
| 3 | Session chrome & connection-state motion (overlay reveal, message crossfade, status pulse, chrome show/hide, quality HUD, app-lock fade) | — |
| 4 | Bottom-sheet cohesion: all 10 `showModalBottomSheet` call sites → `showNexusSheet` | — |
| 5 | Devices & lists: skeleton loading, first-load stagger, status-badge crossfade, refresh-icon crossfade | — |
| 6 | Pairing moments: phase crossfade, synced tab pills, error shake, success delight | — |
| 7 | Host dashboard (real CSS): easing tokens, toast motion, buttons/nav/views, pairing-code swap, reduced-motion | — |
| 8 | Encode the taste: repo skill | `.claude/skills/nexus-motion/SKILL.md` |
| 9 | Verification protocol + acceptance checklist | — |

**Phase gate (ends every phase):** `cd apps/mobile && flutter analyze` (zero new warnings vs pre-PRD baseline) and `flutter test` (all green) — for Phase 7, instead open `dashboard.html` in a browser and run the manual checks listed there, then `cd apps/host-daemon && cargo build` to confirm the asset embeds; for Phase 8 no build needed. Never start phase N+1 with phase N red. After each phase, append one line to `changes_summary.md` with timestamp per repo convention (`YYYY-MM-DD @ HH:MM AM/PM`).

### Global guardrails (hard constraints, all phases)

1. **The input hot path is sacred.** Never add any animation, delay, debounce, or wrapper widget between pointer events and `session.sendMouseMove/sendMouseClick/sendScroll/sendKeyEvent`. Out of bounds for motion: `_buildGestureLayer` (`session_screen.dart:1537`), everything it calls, all of `lib/services/`, `lib/utils/` (including `remote_coordinate_mapper.dart`, `remote_click_planner.dart`, `relative_move_accumulator.dart`, `adaptive_quality.dart`).
2. **The video frame path is sacred.** Never wrap the video renderer content — `RTCVideoView`, `FallbackFrameView` (`lib/widgets/fallback_frame_view.dart`), `lib/models/video_render_strategy.dart`, or the JPEG frame plumbing — in `AnimatedSwitcher`/`AnimatedOpacity`/filters. No per-frame effects. Monitor switching stays a hard cut.
3. **Virtual keyboard keys get instant state, never tweened animation** (100+/session frequency class). Pressed feedback = 0ms color swap + haptic. No `AnimatedScale`, no duration on key press visuals.
4. **No new dependencies.** No `flutter_animate`, no lottie, no rive. Everything below uses the Flutter SDK.
5. **Every duration/curve comes from `NexusMotion`.** An inline `Duration(milliseconds:)` or `Cubic(...)` in phases 2-6 is a defect (exceptions: `Duration.zero`; the sanctioned 900ms success dwell and 1500ms shimmer period).
6. **Every movement is reduced-motion-gated** via `NexusMotion` helpers (mobile) or the `prefers-reduced-motion` block (dashboard). Opacity/color may remain, shortened; translation/scale/shake/pulse/stagger/shimmer must disappear.
7. **Out of scope — do not touch:** `apps/host-daemon/src/` (dashboard.html in `assets/` is allowed), `servers/`, `vendor/`, `packaging/`, `dist/`, `lib/services/` (including `webrtc_service.dart`, `noise_service.dart`, `noise_ffi.dart`, `copilot_service.dart`, `device_service.dart`), `lib/screens/trust_center_screen.dart`, the light-theme oddity at `main.dart:31` (`NexusTheme.dark().copyWith(brightness: Brightness.light)` — known issue, separate fix), pairing's fake handshake delays, and all security/network code. **The working tree has uncommitted engineering work — never stash, revert, or mass-reformat.**
8. **Do not delete the dead-code files** (`lib/widgets/error_widgets.dart` partially becomes live in Phase 5; `lib/widgets/device_card.dart` and `lib/widgets/device_list_tile.dart` stay untouched — deletion is a separate cleanup task requiring `/recovery/` backups per `CLAUDE.md`).
9. **`docs/design-preview.html` is illustration-only.** Never copy timing/easing/values from it; `NexusMotion` and this PRD are the spec.
10. **API floor:** the codebase already uses `Color.withValues(alpha:)` (e.g., `quality_indicator.dart:45`), which requires Flutter ≥3.27 — so `MediaQuery.disableAnimationsOf` (3.10+), `AnimatedScale` (2.5+), and `sheetAnimationStyle`/`AnimationStyle` (3.22+) are all safely available. If `flutter analyze` disagrees, stop and log a deviation rather than substituting APIs.
11. **`lib/screens/onboarding_screen.dart` is optional stretch only** (rare-tier surface, currently static). If — and only if — phases 1-8 are complete and green, a 40ms `_StaggeredEntrance`-style cascade on its step cards is permitted. Skipping it entirely is the expected outcome.

---

## 2. Phase 1 — Motion foundation

Everything later references these four files. No existing file changes in this phase; the app compiles identically before and after.

### 1a. Create `lib/theme/nexus_motion.dart`

Single motion vocabulary (STANDARDS.md easing + duration tables, translated). The three cubic curves are Emil's exact published values.

```dart
import 'package:flutter/material.dart';

/// Nexus Remote motion tokens.
///
/// Derived from Emil Kowalski's animation standards (animations.dev):
/// - UI animations stay under ~350ms; exits faster than entrances.
/// - Strong custom curves instead of weak built-ins; never ease-in on UI.
/// - Movement is gated by the platform reduced-motion setting; short
///   opacity/color transitions may remain (gentler, not zero).
///
/// Personality: crisp, precise, secure. No bounce, no springs.
class NexusMotion {
  NexusMotion._();

  // Durations ---------------------------------------------------------------
  /// Press feedback on any pressable (budget 100-160ms).
  static const Duration press = Duration(milliseconds: 120);

  /// Color/tint state changes (active toggles, status colors).
  static const Duration color = Duration(milliseconds: 150);

  /// Session chrome (toolbar/header/keyboard) entrance.
  static const Duration chromeIn = Duration(milliseconds: 200);

  /// Session chrome exit — asymmetric: hiding is a command, snap faster.
  static const Duration chromeOut = Duration(milliseconds: 150);

  /// Small element crossfades (icons, badges, single-line text).
  static const Duration swap = Duration(milliseconds: 200);

  /// Screen-phase crossfades (pairing form <-> progress).
  static const Duration phase = Duration(milliseconds: 250);

  /// Full-screen overlay reveal (connecting -> desktop). Modal-class budget.
  static const Duration reveal = Duration(milliseconds: 350);

  /// Bottom sheet enter / exit (drawer-class budget, asymmetric).
  static const Duration sheetIn = Duration(milliseconds: 340);
  static const Duration sheetOut = Duration(milliseconds: 220);

  /// List entrance stagger step (30-80ms band) and per-item entrance.
  static const Duration staggerStep = Duration(milliseconds: 40);
  static const Duration itemIn = Duration(milliseconds: 300);

  /// Error shake (one-shot) and success pop-in.
  static const Duration shake = Duration(milliseconds: 300);
  static const Duration success = Duration(milliseconds: 350);

  /// Ambient "connecting" pulse period (constant motion, gentle opacity yoyo).
  static const Duration pulse = Duration(milliseconds: 1200);

  // Curves ------------------------------------------------------------------
  /// Strong ease-out for entrances/exits (cubic-bezier(0.23, 1, 0.32, 1)).
  static const Curve easeOut = Cubic(0.23, 1.0, 0.32, 1.0);

  /// Strong ease-in-out for on-screen movement (cubic-bezier(0.77, 0, 0.175, 1)).
  static const Curve easeInOut = Cubic(0.77, 0.0, 0.175, 1.0);

  /// iOS-like drawer curve (cubic-bezier(0.32, 0.72, 0, 1)). Documented for
  /// the dashboard and any future custom sheet; Flutter's modal bottom sheet
  /// owns its position curve for drag interruptibility (see showNexusSheet).
  static const Curve drawer = Cubic(0.32, 0.72, 0.0, 1.0);

  /// Color/tint transitions.
  static const Curve colorEase = Curves.ease;

  // Scales ------------------------------------------------------------------
  /// Press scale for pressables (0.95-0.98 band).
  static const double pressScale = 0.97;

  /// Entrance scale floor — nothing enters from scale(0).
  static const double enterScale = 0.95;

  /// Entrance translation for list items (logical px).
  static const double enterShift = 8.0;

  // Reduced motion ----------------------------------------------------------
  /// True when the OS asks for reduced motion (iOS Reduce Motion,
  /// Android "Remove animations").
  static bool reduce(BuildContext context) =>
      MediaQuery.disableAnimationsOf(context);

  /// Movement durations collapse to zero under reduced motion; opacity/color
  /// transitions should instead pass through [gentle].
  static Duration moveDuration(BuildContext context, Duration d) =>
      reduce(context) ? Duration.zero : d;

  /// Opacity/color transitions keep a short, gentle duration under reduced
  /// motion ("fewer and gentler, not zero").
  static Duration gentle(BuildContext context, Duration d) =>
      reduce(context) ? const Duration(milliseconds: 100) : d;
}
```

**Why:** one vocabulary, defined once (Sonner cohesion). `Cubic(0.23,1,0.32,1)`, `Cubic(0.77,0,0.175,1)`, `Cubic(0.32,0.72,0,1)` are the resource's exact recommended curves.

**Do not:** add spring constants, bounce curves, or extra durations "for flexibility." The vocabulary is deliberately small.

### 1b. Create `lib/widgets/nexus_pressable.dart`

The app-wide press-feedback primitive (resource: "Buttons must feel responsive… applies to any pressable element", `scale(0.97)`, 100-160ms, ease-out). Implemented with `Listener` so it *observes* pointers without competing with the child's own `InkWell`/`GestureDetector` tap handling — zero added input latency.

```dart
import 'package:flutter/material.dart';

import '../theme/nexus_motion.dart';

/// Wraps any pressable child with scale-down press feedback
/// (0.97, 120ms, strong ease-out).
///
/// Uses [Listener] (observation only) so the child keeps full ownership of
/// tap/gesture handling — this widget never delays or consumes events.
/// Under reduced motion the scale is suppressed entirely.
class NexusPressable extends StatefulWidget {
  const NexusPressable({
    super.key,
    required this.child,
    this.enabled = true,
    this.pressedScale = NexusMotion.pressScale,
  });

  final Widget child;
  final bool enabled;
  final double pressedScale;

  @override
  State<NexusPressable> createState() => _NexusPressableState();
}

class _NexusPressableState extends State<NexusPressable> {
  bool _pressed = false;

  void _set(bool value) {
    if (_pressed != value && mounted) setState(() => _pressed = value);
  }

  @override
  Widget build(BuildContext context) {
    final bool reduce = NexusMotion.reduce(context);
    return Listener(
      onPointerDown: widget.enabled ? (_) => _set(true) : null,
      onPointerUp: widget.enabled ? (_) => _set(false) : null,
      onPointerCancel: widget.enabled ? (_) => _set(false) : null,
      child: AnimatedScale(
        scale: widget.enabled && _pressed && !reduce
            ? widget.pressedScale
            : 1.0,
        duration: NexusMotion.press,
        curve: NexusMotion.easeOut,
        child: widget.child,
      ),
    );
  }
}
```

**Implementation notes (do not deviate):** `AnimatedScale` is implicit → interruptible/retargetable (rapid tap-tap-tap stays smooth). `Listener` default `HitTestBehavior.deferToChild` is correct — the child defines the hit area.

**Do not:** use this on virtual-keyboard `_KeyButton`s (guardrail 3), on list tiles inside sheets, or on the gesture layer.

### 1c. Create `lib/widgets/fade_reveal.dart`

Shared show/hide primitive for full-screen overlays and session chrome: interruptible opacity (+optional slide) with `IgnorePointer` while hidden, and tree-removal after the exit completes (so hidden spinners stop ticking and invisible chrome never blocks taps).

```dart
import 'package:flutter/material.dart';

import '../theme/nexus_motion.dart';

/// Fade (and optional slide) an overlay/chrome element in and out.
///
/// - While hidden (and while fading out) the child ignores pointers, so an
///   invisible overlay can never block the remote-input gesture layer.
/// - After the exit transition finishes, the child is removed from the tree
///   (spinners stop ticking, zero cost when hidden).
/// - Interruptible: re-showing mid-exit retargets smoothly (implicit
///   animations, the Flutter equivalent of CSS transitions).
/// - Reduced motion: slide is suppressed; opacity uses a gentle short fade.
class FadeReveal extends StatefulWidget {
  const FadeReveal({
    super.key,
    required this.visible,
    required this.child,
    this.duration = NexusMotion.chromeIn,
    this.exitDuration = NexusMotion.chromeOut,
    this.slideFrom = Offset.zero,
  });

  final bool visible;
  final Widget child;
  final Duration duration;
  final Duration exitDuration;

  /// Fractional offset the child enters from (e.g. Offset(0, 0.08) slides up
  /// 8% of its own height). Suppressed under reduced motion.
  final Offset slideFrom;

  @override
  State<FadeReveal> createState() => _FadeRevealState();
}

class _FadeRevealState extends State<FadeReveal> {
  late bool _present = widget.visible;

  @override
  void didUpdateWidget(FadeReveal oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.visible && !_present) {
      setState(() => _present = true);
    }
  }

  @override
  Widget build(BuildContext context) {
    if (!_present) return const SizedBox.shrink();

    final bool reduce = NexusMotion.reduce(context);
    final Duration d = widget.visible
        ? NexusMotion.gentle(context, widget.duration)
        : NexusMotion.gentle(context, widget.exitDuration);

    Widget result = AnimatedOpacity(
      opacity: widget.visible ? 1.0 : 0.0,
      duration: d,
      curve: NexusMotion.easeOut,
      onEnd: () {
        if (!widget.visible && mounted) setState(() => _present = false);
      },
      child: widget.child,
    );

    if (widget.slideFrom != Offset.zero && !reduce) {
      result = AnimatedSlide(
        offset: widget.visible ? Offset.zero : widget.slideFrom,
        duration: d,
        curve: NexusMotion.easeOut,
        child: result,
      );
    }

    return IgnorePointer(ignoring: !widget.visible, child: result);
  }
}
```

**Implementation notes (do not deviate):** `onEnd` fires per completed transition — retargeting mid-exit re-runs the implicit animation toward 1.0 and `onEnd` then sees `visible == true`, so `_present` correctly stays. `IgnorePointer` applies the moment `visible` flips false — hidden chrome can never eat a remote-desktop tap even during its 150ms exit.

### 1d. Create `lib/widgets/nexus_sheet.dart`

One cohesive bottom-sheet entry point (Sonner cohesion; STANDARDS duration table "modals/drawers 200-500ms"; asymmetric exit).

```dart
import 'package:flutter/material.dart';

import '../theme/nexus_motion.dart';
import '../theme/nexus_theme.dart';

/// The one way to open a modal bottom sheet in Nexus Remote.
///
/// Cohesion: every sheet shares surface color, a 20px top radius, and
/// asymmetric drawer-class timing (340ms in / 220ms out).
///
/// Note on curves: Flutter's ModalBottomSheetRoute owns the sheet's position
/// curve (a decelerate ease-out that switches to linear while dragging — the
/// framework's interruptibility contract). We deliberately keep it and tune
/// what is exposed: durations. Do NOT re-implement sheet physics to chase the
/// drawer cubic; that would break drag interruptibility. (Translate, don't
/// transplant.)
Future<T?> showNexusSheet<T>({
  required BuildContext context,
  required WidgetBuilder builder,
  bool isScrollControlled = false,
}) {
  final bool reduce = NexusMotion.reduce(context);
  return showModalBottomSheet<T>(
    context: context,
    backgroundColor: NexusTheme.surface,
    isScrollControlled: isScrollControlled,
    shape: const RoundedRectangleBorder(
      borderRadius: BorderRadius.vertical(top: Radius.circular(20)),
    ),
    sheetAnimationStyle: reduce
        ? AnimationStyle.noAnimation
        : AnimationStyle(
            duration: NexusMotion.sheetIn,
            reverseDuration: NexusMotion.sheetOut,
          ),
    builder: builder,
  );
}
```

**Implementation notes (do not deviate):** `sheetAnimationStyle` (Flutter 3.22+, safe per guardrail 10) controls duration/reverseDuration; the route's internal position easing stays framework-owned — intentional, per the doc comment. `AnimationStyle.noAnimation` under reduced motion removes the slide entirely.

**Phase 1 gate:** `flutter analyze && flutter test` — no call sites changed yet; both must be green.

---

## 3. Phase 2 — Press feedback & instant key states

### 2a. Session toolbar buttons: press scale + eased active tint

**Location:** `_ToolbarButton`, `lib/widgets/session_toolbar.dart:209-273` (its `build` starts at `:224`).
**Problem:** the most-pressed buttons in the product (Keyboard/Trackpad/Alt+Tab/etc., tens of presses per session) have no press feedback beyond the ink splash, and the `isActive` tint snaps instantly — a jarring binary swap on a deliberate toggle. Principles: press feedback (`scale(0.97)` on any pressable); color state change → `ease` ~150ms; interruptible implicit animation for rapidly-toggled state.

**Change:** wrap the `InkWell` in `NexusPressable` and convert the inner `Container` to `AnimatedContainer`, preserving every existing decoration value:

```dart
  @override
  Widget build(BuildContext context) {
    final color = isDestructive
        ? NexusTheme.error
        : (isActive ? NexusTheme.primary : NexusTheme.textSecondary);

    return NexusPressable(
      child: InkWell(
        onTap: () {
          HapticFeedback.selectionClick();
          onPressed();
        },
        borderRadius: BorderRadius.circular(10),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 2),
          child: AnimatedContainer(
            duration: NexusMotion.gentle(context, NexusMotion.color),
            curve: NexusMotion.colorEase,
            width: 64,
            padding: const EdgeInsets.symmetric(vertical: 9),
            decoration: BoxDecoration(
              // Keep the file's existing color/border/alpha values verbatim —
              // only the Container -> AnimatedContainer conversion and the
              // duration/curve are new.
              color: isActive
                  ? color.withValues(alpha: 0.17)
                  : Colors.white.withValues(alpha: 0.03),
              borderRadius: BorderRadius.circular(13),
              border: Border.all(
                color: isActive
                    ? color.withValues(alpha: 0.72)
                    : NexusTheme.border.withValues(alpha: 0.82),
              ),
            ),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(icon, color: color, size: 24),
                const SizedBox(height: 6),
                Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    color: color,
                    fontSize: 10,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
```

If the current file's decoration constants differ slightly from the above, keep the file's values — the *change* is `NexusPressable` + `AnimatedContainer(duration, curve)` only. Add imports: `import '../theme/nexus_motion.dart';` and `import 'nexus_pressable.dart';`.

**Do not:** animate the icon/label `color:` with a separate wrapper (the eased container carries the state change; avoids triple-nested implicit animations on a 10+ button row). Do not add scale feedback to the whole toolbar container.

### 2b. Device card Connect CTA: press scale

**Location:** `lib/widgets/device_card_widget.dart` — the gradient Connect `DecoratedBox` at `:93` with its `InkWell` at `:104`, and the trailing menu `IconButton` at `:139`. Note: in this copy the whole card is already wrapped in an `InkWell` at `:37` with `HapticFeedback.lightImpact()` at `:29`.
**Problem:** the primary CTA has no press feedback. Principle: buttons must feel responsive; scale 0.95-0.98.

**Change:** wrap the Connect `DecoratedBox` (`:93`) in `NexusPressable(enabled: <the same online/away condition the InkWell's onTap uses>)`, keeping everything inside byte-identical. Wrap the menu `IconButton` (`:139`) in `NexusPressable` the same way. Add import: `import 'nexus_pressable.dart';`.

**Do not:** wrap the card-level `InkWell` (`:37`) — a whole card scaling on press is heavy-handed at list density (reduce, don't add, at tens-frequency). Do not animate the gradient.

### 2c. Virtual keyboard: instant pressed state + missing haptics (no animation)

**Location:** `_KeyButton`, `lib/widgets/virtual_keyboard.dart:345-381`; the QWERTY letter path in `_buildQwertyRow` (letters call `widget.onText` directly with no haptic, unlike `_sendKey`); `_ModifierKey` (latched-state key above `_KeyButton`).
**Problem (three findings):**
1. `_KeyButton` uses a bare `GestureDetector` with **no visual pressed state at all** — keys feel dead.
2. QWERTY keys have **no haptic**, while special keys get one via `_sendKey` — inconsistent physical feedback.
3. Frequency class is 100+/session → per the frequency framework these keys must get **zero tweened animation**: feedback must be instant (0ms), like a real keyboard highlight.

**Change:** replace `_KeyButton` with a stateful instant-highlight version:

```dart
class _KeyButton extends StatefulWidget {
  final String label;
  final VoidCallback onPressed;
  final bool small;

  const _KeyButton(
    this.label, {
    required this.onPressed,
    this.small = false,
  });

  @override
  State<_KeyButton> createState() => _KeyButtonState();
}

class _KeyButtonState extends State<_KeyButton> {
  bool _down = false;

  @override
  Widget build(BuildContext context) {
    // Deliberately NO AnimatedContainer / AnimatedScale: virtual keyboard
    // keys are a 100+/session action — feedback must be instant (0ms),
    // like a hardware keyboard highlight. (Frequency framework: no
    // animation, ever, on the highest-frequency actions.)
    return GestureDetector(
      onTapDown: (_) => setState(() => _down = true),
      onTapUp: (_) => setState(() => _down = false),
      onTapCancel: () => setState(() => _down = false),
      onTap: widget.onPressed,
      child: Container(
        constraints: BoxConstraints(
          minWidth: widget.small ? 40 : 48,
          minHeight: widget.small ? 32 : 40,
        ),
        alignment: Alignment.center,
        decoration: BoxDecoration(
          color: _down ? NexusTheme.primary.withValues(alpha: 0.45) : Colors.white12,
          borderRadius: BorderRadius.circular(6),
          border: Border.all(color: _down ? NexusTheme.primary : Colors.white24),
        ),
        child: Text(
          widget.label,
          style: TextStyle(
            color: Colors.white,
            fontSize: widget.small ? 11 : 14,
          ),
        ),
      ),
    );
  }
}
```

(If the current `_KeyButton` body carries extra fields/behavior added upstream, preserve them — the change is the `_down` pressed state.) In `_buildQwertyRow`, add `HapticFeedback.selectionClick();` as the first line of the letter `onPressed` closure so letters feel identical to special keys.

`_ModifierKey` already snaps color instantly on toggle — **correct for a key; leave as-is.**

**Do not:** introduce `NexusPressable`, `AnimatedContainer`, or any `Duration` here. Dev-layout keys share `_KeyButton` and inherit the fix.

**Phase 2 gate:** `flutter analyze && flutter test`. Manual: rapid-fire taps on toolbar and keys must never lag input (feedback is parallel, not serial).

---

## 4. Phase 3 — Session chrome & connection-state motion

The session screen is the hero surface. Rules here are asymmetric: the *chrome* may move (occasional/tens frequency); the *content* (video, input) never does.

### 3a. Connected reveal: fade out the connecting overlay

**Location:** the two `sessionState.when(...)` blocks that swap the overlay for `SizedBox.shrink()` — `lib/screens/session_screen.dart:694-699` and `:820-825` — plus the two `if (waitingForVideo) _buildWaitingForVideoOverlay()` sites at `:701` and `:827`. Overlay builders: `_buildConnectingOverlay` `:1688`, `_buildWaitingForVideoOverlay` `:1746`, `_buildErrorOverlay` `:1791`.
**Problem:** the moment the session connects — the single most anticipated state change in the product — is a hard cut from a black overlay to the live desktop. Principle: prevent jarring changes; enter/exit → strong ease-out; modal-class budget. Also, message changes inside the overlay (`connecting` → `signaling` → `reconnecting`) snap.

**Change (both `when` sites, identical shape):** replace each `sessionState.when(...)` expression with a `FadeReveal`-wrapped overlay that stays mounted across states and fades away on connect:

```dart
        Builder(builder: (context) {
          final SessionState? state = sessionState.valueOrNull;
          final bool connected = state == SessionState.connected;
          final bool failed = sessionState.hasError;
          return FadeReveal(
            visible: !connected && !failed,
            duration: NexusMotion.chromeIn,
            exitDuration: NexusMotion.reveal,
            child: _buildConnectingOverlay(state ?? SessionState.connecting),
          );
        }),
        if (sessionState.hasError)
          _buildErrorOverlay(sessionState.error.toString()),
```

**Why `exitDuration: reveal` (350ms):** the desktop appearing *through* the dissolving black is the payoff moment — a 350ms strong-ease-out dissolve reads as "the tunnel opened," while entry stays a quick 200ms. Asymmetric on purpose.

At `:701` and `:827`, replace `if (waitingForVideo) _buildWaitingForVideoOverlay()` with:

```dart
        FadeReveal(
          visible: waitingForVideo,
          child: _buildWaitingForVideoOverlay(),
        ),
```

Inside `_buildConnectingOverlay` (`:1688`), wrap the status-message `Text` in an `AnimatedSwitcher` keyed by the message string:

```dart
              AnimatedSwitcher(
                duration: NexusMotion.gentle(context, NexusMotion.swap),
                switchInCurve: NexusMotion.easeOut,
                switchOutCurve: NexusMotion.easeOut,
                child: Text(
                  message,
                  key: ValueKey<String>(message),
                  style: const TextStyle(color: Colors.white, fontSize: 18),
                  textAlign: TextAlign.center,
                ),
              ),
```

(Preserve the existing style if it differs — the change is the `AnimatedSwitcher` + `ValueKey`.)

**Implementation notes (do not deviate):** `FadeReveal` applies `IgnorePointer` during the exit fade, so the first tap after connect reaches the gesture layer even mid-dissolve. The `failed` split preserves the existing error-overlay path exactly (error *copy* is out of scope). Both `when` sites must get the same treatment so portrait and fullscreen behave identically.

**Do not:** animate `RTCVideoView`/`FallbackFrameView` themselves; the reveal is carried entirely by the overlay's opacity. No scale/zoom on the reveal.

### 3b. Status dot: connecting pulse, eased color

**Location:** the `Icon(Icons.circle, size: 10, ...)` status dot inside `_buildSessionHeader` (`lib/screens/session_screen.dart:1073` onward).
**Problem:** a static dot communicates "waiting" no better than a frozen app; the green/orange swap snaps. Principles: state indication is a valid purpose; ambient *pulse* for an in-progress state; color → ease.

**Change:** replace that `Icon` with `_StatusDot(connected: _session?.state == SessionState.connected)` and add at file scope (next to the other private widgets at the bottom of `session_screen.dart`):

```dart
class _StatusDot extends StatefulWidget {
  final bool connected;
  const _StatusDot({required this.connected});

  @override
  State<_StatusDot> createState() => _StatusDotState();
}

class _StatusDotState extends State<_StatusDot>
    with SingleTickerProviderStateMixin {
  late final AnimationController _pulse = AnimationController(
    vsync: this,
    duration: NexusMotion.pulse,
  );

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _syncPulse();
  }

  @override
  void didUpdateWidget(_StatusDot oldWidget) {
    super.didUpdateWidget(oldWidget);
    _syncPulse();
  }

  void _syncPulse() {
    final bool shouldPulse =
        !widget.connected && !NexusMotion.reduce(context);
    if (shouldPulse && !_pulse.isAnimating) {
      _pulse.repeat(reverse: true);
    } else if (!shouldPulse && _pulse.isAnimating) {
      _pulse.stop();
      _pulse.value = 0;
    }
  }

  @override
  void dispose() {
    _pulse.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return FadeTransition(
      opacity: _pulse.drive(
        Tween<double>(begin: 1.0, end: 0.45)
            .chain(CurveTween(curve: Curves.easeInOut)),
      ),
      child: AnimatedContainer(
        duration: NexusMotion.gentle(context, NexusMotion.color),
        curve: NexusMotion.colorEase,
        width: 10,
        height: 10,
        decoration: BoxDecoration(
          shape: BoxShape.circle,
          color: widget.connected ? NexusTheme.success : NexusTheme.warning,
        ),
      ),
    );
  }
}
```

**Implementation notes:** the pulse is an explicit repeating controller — correct because it's *constant ambient motion*, not a state transition. It hard-stops at full opacity when connected or under reduced motion. `Curves.easeInOut` (built-in) is the one sanctioned built-in-curve exception (ambient yoyo), allowed only here and in 6c's shake shaping.

### 3c. Session chrome show/hide: consistent fade+slide, and delete the dead fade

**Location:** `lib/screens/session_screen.dart` — dead `AnimatedOpacity` inside `_buildSessionHeader` at `:1076`; fullscreen header `if (_showToolbar) Positioned(...)` at `:745-750`; fullscreen toolbar `if (_showToolbar)` at `:752` onward; fullscreen keyboard block `if (_showKeyboard && session != null) ...[` at `:779`; portrait keyboard block `if (_showKeyboard) ...[` at `:650`; portrait header at `:599`.
**Problem:** chrome pops in/out with tree-conditionals — jarring appear/disappear on a tens-per-session toggle — while the only intended fade (the header `AnimatedOpacity`) can never run because the parent `if` removes the subtree the same frame. Principles: prevent jarring changes; fast 200ms in / 150ms out; exits faster than entrances; invisible chrome must never block the desktop.

**Changes:**

1. In `_buildSessionHeader` (`:1073` onward): delete the `AnimatedOpacity` wrapper (`:1076` and its matching closing paren) — visibility is now owned by the callers.

2. Fullscreen header (`:745-750`) — remove the `if (_showToolbar)` guard, keep `Positioned`, wrap in `FadeReveal`:

```dart
        Positioned(
          top: 0,
          left: 0,
          right: 0,
          child: FadeReveal(
            visible: _showToolbar,
            slideFrom: const Offset(0, -0.15),
            child: _buildSessionHeader(settings),
          ),
        ),
```

3. Fullscreen toolbar (`:752` onward) — same transform: remove `if (_showToolbar)`, wrap the `SessionToolbar` in `FadeReveal(visible: _showToolbar, slideFrom: const Offset(0, 0.25), child: ...)`, keeping the existing `Positioned` values exactly.

4. Fullscreen keyboard block (`:779`) — replace `if (_showKeyboard && session != null) ...[` with `if (session != null) ...[` and wrap each of the two `Positioned` children's contents (`SessionTextInputBar`, `VirtualKeyboard`) in `FadeReveal(visible: _showKeyboard, slideFrom: const Offset(0, 0.20), child: ...)`.

5. Portrait keyboard block (`:650`): portrait is a `Column` — animating layout height would violate the GPU-only rule (it would relayout the video stage every frame). **Keep the portrait `if (_showKeyboard)` tree-conditional exactly as-is** and add this comment above it:

```dart
        // Portrait keyboard is a hard show/hide on purpose: it participates
        // in Column layout, and animating layout (height) violates the
        // transform/opacity-only rule. The fullscreen overlay variant fades.
        if (_showKeyboard) ...[
```

**Implementation notes (do not deviate):** `FadeReveal` keeps chrome mounted during fades and `IgnorePointer`s it when hidden. Slide offsets are fractional (`AnimatedSlide` semantics — the resource's translateY-in-percent rule) and auto-suppressed under reduced motion.

**Do not:** animate the always-visible eye/debug `IconButton` row (the escape hatch that brings chrome back). Do not animate the debug log panel.

### 3d. Quality HUD: eased status color + tabular stats

**Location:** `QualityIndicator._buildIndicator`, `lib/widgets/quality_indicator.dart:26-80`; `_getColor` `:81-85`; `_getIcon` below it. This copy's HUD is richer than before: a `Tooltip` wrapping a two-line readout (`'$latency · $fps'` and `'${transport} · $resolution'`).
**Problem:** (1) good/fair/poor color and icon snap — jarring on a passively-watched status; (2) the latency/fps line redraws every stats tick and proportional digits make the pill jitter width; (3) raw `Colors.green/orange/red` break token cohesion.
**Principles:** preventing jarring change; tabular numbers for tickers; cohesion.

**Change — three surgical edits, keeping the Tooltip, both text lines, and all guard strings (`'--ms'`, `'--fps'`, `'waiting'`) exactly as they are:**

1. Convert the inner `Container` to `AnimatedContainer(duration: NexusMotion.gentle(context, NexusMotion.color), curve: NexusMotion.colorEase, ...)` — decoration values unchanged. (`_buildIndicator` needs a `BuildContext` parameter; update its three call sites in `build` to pass `context`.)
2. Wrap the `Icon(icon, color: color, size: 16)` in the keyed `AnimatedSwitcher` pattern:

```dart
          AnimatedSwitcher(
            duration: NexusMotion.gentle(context, NexusMotion.swap),
            switchInCurve: NexusMotion.easeOut,
            switchOutCurve: NexusMotion.easeOut,
            child: Icon(icon, key: ValueKey<int>(icon.codePoint),
                color: color, size: 16),
          ),
```

3. Add `fontFeatures: const [FontFeature.tabularFigures()]` to BOTH line styles (the 11px colored line and the 9px secondary line), and replace `_getColor`'s raw colors with `NexusTheme.success` / `NexusTheme.warning` / `NexusTheme.error`.

Add imports: `import 'dart:ui' show FontFeature;`, `import '../theme/nexus_motion.dart';` (`nexus_theme.dart` is already imported here).

**Do not:** animate the numbers themselves (they change every second — frequency says color ease is the entire budget). Do not restructure the Tooltip or the two-line layout.

### 3e. App lock gate: fade in/out

**Location:** `_AppLockGateState.build`, `lib/widgets/app_lock_gate.dart:73-80` (`if (!_locked) return widget.child;` at `:74`, overlay `Positioned.fill`/`ColoredBox` at `:79-80`).
**Problem:** the biometric lock overlay appears/disappears with a hard cut. Occasional frequency → standard fade; unlock should feel like the app exhales.

**Change:** replace the `build` method:

```dart
  @override
  Widget build(BuildContext context) {
    return Stack(
      children: [
        widget.child,
        Positioned.fill(
          child: FadeReveal(
            visible: _locked,
            duration: NexusMotion.chromeIn,
            exitDuration: NexusMotion.phase,
            child: ColoredBox(
              // ... existing ColoredBox subtree byte-identical ...
            ),
          ),
        ),
      ],
    );
  }
```

Add imports: `import 'fade_reveal.dart';` and `import '../theme/nexus_motion.dart';`.

**Phase 3 gate:** `flutter analyze && flutter test`. Manual (real device): connect to a host — overlay dissolves over the desktop; toggle controls rapidly 10× — no stuck invisible chrome, taps reach the desktop immediately after hiding; enable iOS Reduce Motion — no slides, no pulse, short fades only.

---

## 5. Phase 4 — Bottom-sheet cohesion (10 call sites)

**Problem:** ten `showModalBottomSheet` call sites with drifting parameters and default timing. Cohesion principle: one sheet identity, one timing, asymmetric exit. Verified call sites:

| # | File:line | Symbol |
| --- | --- | --- |
| 1 | `lib/screens/devices_screen.dart:179` | `_showFilterSheet` (`:178`) |
| 2 | `lib/screens/devices_screen.dart:231` | `_showDeviceMenu` (`:230`) |
| 3 | `lib/screens/session_screen.dart:295` | `_handleClipboard` (`:291`) |
| 4 | `lib/screens/session_screen.dart:380` | `_showAppPicker` (`:377`) |
| 5 | `lib/screens/session_screen.dart:1186` | `_showSessionQuickMenu` (`:1185`) |
| 6 | `lib/screens/session_screen.dart:1837` | `_showMonitorPicker` (`:1836`) |
| 7 | `lib/widgets/session_toolbar.dart:159` | `_showSessionSettings` (`:157`) |
| 8 | `lib/screens/settings_screen.dart:574` | `_editServerEndpoints` |
| 9 | `lib/screens/settings_screen.dart:703` | `_editCopilotEndpoint` |
| 10 | `lib/screens/settings_screen.dart:767` | `_showPicker` (`:760`) |

**Change (mechanical, per site):** replace `showModalBottomSheet(` / `showModalBottomSheet<void>(` / `showModalBottomSheet<String>(` with `showNexusSheet(` (keeping the generic type argument), delete any `backgroundColor:` and `shape:` arguments (the helper owns them), keep `isScrollControlled:` where present, keep every `builder:` byte-identical. Add `import '../widgets/nexus_sheet.dart';` (screens) / `import 'nexus_sheet.dart';` (widgets).

**Do not:** convert `showDialog` sites (disconnect confirm) — dialogs keep Material defaults. Do not alter `DraggableScrollableSheet` inside `AppPickerSheet`.

**Phase 4 gate:** `flutter analyze && flutter test`, plus `grep -rn "showModalBottomSheet" apps/mobile/lib --include="*.dart"` must return only `lib/widgets/nexus_sheet.dart`.

---

## 6. Phase 5 — Devices & lists: perceived performance and non-jarring state

### 5a. Skeleton loading for the devices list (revive the dead shimmer)

**Location:** loading branch `loading: () => const Center(child: CircularProgressIndicator())`, `lib/screens/devices_screen.dart:117`. Existing-but-unused `ShimmerPlaceholder` at `lib/widgets/error_widgets.dart:214-276` (verified: zero references outside its own file; its `AnimationController` at `:232-240`).
**Problem:** a bare centered spinner is the weakest possible loading state; a skeleton that mirrors the coming layout makes the wait feel shorter (perceived performance). The project already built the shimmer and never wired it.

**Change 1:** make `ShimmerPlaceholder` reduced-motion-aware. In `_ShimmerPlaceholderState`, replace `initState` and add `didChangeDependencies`:

```dart
  @override
  void initState() {
    super.initState();
    _controller = AnimationController(
      duration: const Duration(milliseconds: 1500),
      vsync: this,
    );
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (MediaQuery.disableAnimationsOf(context)) {
      _controller.stop();
      _controller.value = 0.5;
    } else if (!_controller.isAnimating) {
      _controller.repeat();
    }
  }
```

(`build` stays as-is — at `value = 0.5` the gradient is a static two-tone placeholder. The 1500ms period is constant ambient motion → linear by definition; correct per the easing tree.)

**Change 2:** add a private skeleton card to `devices_screen.dart` (file scope):

```dart
class _DeviceCardSkeleton extends StatelessWidget {
  const _DeviceCardSkeleton();

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.all(16),
      decoration: BoxDecoration(
        color: NexusTheme.surface,
        borderRadius: BorderRadius.circular(16),
        border: Border.all(color: NexusTheme.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: const [
          Row(
            children: [
              ShimmerPlaceholder(
                  width: 48, height: 48,
                  borderRadius: BorderRadius.all(Radius.circular(12))),
              Spacer(),
              ShimmerPlaceholder(
                  width: 64, height: 20,
                  borderRadius: BorderRadius.all(Radius.circular(10))),
            ],
          ),
          SizedBox(height: 14),
          ShimmerPlaceholder(width: 140, height: 16),
          SizedBox(height: 10),
          ShimmerPlaceholder(width: 200, height: 12),
          SizedBox(height: 16),
          ShimmerPlaceholder(
              height: 40,
              borderRadius: BorderRadius.all(Radius.circular(10))),
        ],
      ),
    );
  }
}
```

**Change 3:** replace the loading branch (`:117`) with:

```dart
                  loading: () => ListView.separated(
                    physics: const NeverScrollableScrollPhysics(),
                    padding: const EdgeInsets.fromLTRB(16, 8, 16, 16),
                    itemCount: 3,
                    separatorBuilder: (_, __) => const SizedBox(height: 12),
                    itemBuilder: (_, __) => const _DeviceCardSkeleton(),
                  ),
```

Add import to `devices_screen.dart`: `import '../widgets/error_widgets.dart';`.

**Do not:** shimmer anything on the session screen. Do not touch the raw `error: (e, _) => Center(child: Text('Error: $e'))` branch at `:118` beyond leaving it exactly as-is (error copy is out of scope for this PRD).

### 5b. First-load stagger for device cards

**Location:** the `data:` branch `ListView.separated` in `lib/screens/devices_screen.dart` (list at `:124`, item builder returns `DeviceCardWidget`).
**Problem:** cards all appear at once when data lands. Stagger principle: 30-80ms cascade, decorative only, never blocking interaction; entrances from opacity 0 + small translate (never scale(0)).

**Change 1:** add a one-shot entrance widget (file scope in `devices_screen.dart`):

```dart
class _StaggeredEntrance extends StatelessWidget {
  const _StaggeredEntrance({
    required this.index,
    required this.play,
    required this.child,
  });

  final int index;
  final bool play;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    if (!play || NexusMotion.reduce(context)) return child;
    final int step = index.clamp(0, 5); // cap cascade at 200ms total
    return TweenAnimationBuilder<double>(
      tween: Tween(begin: 0.0, end: 1.0),
      duration: NexusMotion.itemIn + NexusMotion.staggerStep * step,
      curve: Interval(
        (NexusMotion.staggerStep.inMilliseconds * step) /
            (NexusMotion.itemIn.inMilliseconds +
                NexusMotion.staggerStep.inMilliseconds * step),
        1.0,
        curve: NexusMotion.easeOut,
      ),
      builder: (context, t, child) => Opacity(
        opacity: t,
        child: Transform.translate(
          offset: Offset(0, NexusMotion.enterShift * (1 - t)),
          child: child,
        ),
      ),
      child: child,
    );
  }
}
```

**Change 2:** in `_DevicesScreenState`, add field `bool _didFirstLoad = false;`. At the top of the `data:` branch:

```dart
                  data: (allDevices) {
                    final bool playEntrance = !_didFirstLoad;
                    if (!_didFirstLoad) {
                      WidgetsBinding.instance.addPostFrameCallback((_) {
                        if (mounted) _didFirstLoad = true;
                      });
                    }
```

and wrap the returned `DeviceCardWidget` in `_StaggeredEntrance(index: index, play: playEntrance, child: ...)` with the existing arguments byte-identical. Add import: `import '../theme/nexus_motion.dart';`.

**Implementation notes (do not deviate):** `_didFirstLoad` is deliberately mutated *without* `setState` in a post-frame callback — the stagger must play exactly once and must NOT replay on filter/search/refresh rebuilds. Cards remain tappable during the cascade.

**Do not:** stagger `recent_screen.dart`'s list, and do not stagger after pull-to-refresh.

### 5c. Status badge & infra pills: crossfade state changes

**Location:** `_statusBadge`, `lib/widgets/device_card_widget.dart:192` onward; `_InfraPill` (bottom of the same file, its 6×6 status dot `Container`).
**Problem:** ONLINE/AWAY/OFFLINE badge and Relays/STUN pills snap between colored states while the user watches the list refresh. Principle: prevent jarring change; entrances from scale ≥0.95 + opacity.

**Change:** in `_statusBadge`, wrap the returned `Container` in an `AnimatedSwitcher` keyed by status:

```dart
    return AnimatedSwitcher(
      duration: NexusMotion.swap,
      switchInCurve: NexusMotion.easeOut,
      switchOutCurve: NexusMotion.easeOut,
      transitionBuilder: (child, animation) => FadeTransition(
        opacity: animation,
        child: ScaleTransition(
          scale: Tween<double>(begin: NexusMotion.enterScale, end: 1.0)
              .animate(animation),
          child: child,
        ),
      ),
      child: Container(
        key: ValueKey<DeviceStatus>(device.status),
        // ... existing Container decoration/child byte-identical ...
      ),
    );
```

In `_InfraPill.build`, convert the small status-dot `Container` to `AnimatedContainer(duration: NexusMotion.color, curve: NexusMotion.colorEase, ...)`, leaving the `Text` widgets as-is. Add import: `import '../theme/nexus_motion.dart';`. Remove `const` only as far as the compiler requires.

### 5d. App picker refresh: icon⇄spinner crossfade

**Location:** refresh `IconButton` ternary, `lib/widgets/app_picker_sheet.dart:164-171`.
**Problem:** icon and spinner swap with a hard cut on every refresh tap.

**Change:** wrap the ternary in `AnimatedSwitcher`:

```dart
                    IconButton(
                      onPressed: _refreshing ? null : _refresh,
                      icon: AnimatedSwitcher(
                        duration: NexusMotion.gentle(context, NexusMotion.color),
                        switchInCurve: NexusMotion.easeOut,
                        switchOutCurve: NexusMotion.easeOut,
                        child: _refreshing
                            ? const SizedBox(
                                key: ValueKey('spinner'),
                                width: 20,
                                height: 20,
                                child: CircularProgressIndicator(strokeWidth: 2),
                              )
                            : const Icon(Icons.refresh, key: ValueKey('icon')),
                      ),
                    ),
```

Add import: `import '../theme/nexus_motion.dart';`.

**Phase 5 gate:** `flutter analyze && flutter test`. Manual: cold-start — skeleton → staggered cards; pull-to-refresh — NO stagger replay; toggle a device's status — badge crossfades.

---

## 7. Phase 6 — Pairing moments (rare = delight allowed)

Pairing is first-run/rare — the "can add delight" tier, and the user's first impression.

### 6a. Form ⇄ progress phase crossfade

**Location:** the body ternary in `_PairingScreenState.build`, `lib/screens/pairing_screen.dart:76-94` (`_buildProgress()` at `:79`, `SingleChildScrollView` at `:80`); `_buildProgress` at `:391`.
**Problem:** the entire screen hard-swaps between the form and the progress view. Principle: prevent jarring change; 250ms ease-out crossfade; entrances from scale 0.97 (never 0).

**Change:** wrap the ternary in an `AnimatedSwitcher` and key both branches:

```dart
      body: AnimatedSwitcher(
        duration: NexusMotion.gentle(context, NexusMotion.phase),
        switchInCurve: NexusMotion.easeOut,
        switchOutCurve: NexusMotion.easeOut,
        transitionBuilder: (child, animation) => FadeTransition(
          opacity: animation,
          child: NexusMotion.reduce(context)
              ? child
              : ScaleTransition(
                  scale: Tween<double>(begin: 0.97, end: 1.0)
                      .animate(animation),
                  child: child,
                ),
        ),
        child: _phase == _PairingPhase.pairing ||
                _phase == _PairingPhase.handshake ||
                _phase == _PairingPhase.encrypting
            ? KeyedSubtree(
                key: const ValueKey('progress'), child: _buildProgress())
            : KeyedSubtree(
                key: const ValueKey('form'),
                child: SingleChildScrollView(
                  // ... existing subtree byte-identical ...
                ),
              ),
      ),
```

Also wrap the progress message `Text` in `_buildProgress` (`:391` onward) in the same `AnimatedSwitcher`-keyed-by-message pattern as Phase 3a (duration `swap`, `ValueKey<String>(message)`).

### 6b. Tab pills: fix the desynced, curveless animation

**Location:** `_tabPill`, `lib/screens/pairing_screen.dart:115-146` (`AnimatedContainer` at `:126`).
**Problem:** the `AnimatedContainer` animates the background over 200ms on the **default linear curve** while the `Icon` and `Text` colors snap instantly — coordinated properties out of sync, and linear easing on a state change. Principle: color → ease; coordinated properties animate together.

**Change:** replace the method with a single lerp-driven implementation so background, icon, and text move as one:

```dart
  Widget _tabPill(int index, IconData icon, String label) {
    final selected = _tabIndex == index;
    return Expanded(
      child: GestureDetector(
        onTap: () => setState(() => _tabIndex = index),
        child: TweenAnimationBuilder<double>(
          tween: Tween(begin: selected ? 1.0 : 0.0, end: selected ? 1.0 : 0.0),
          duration: NexusMotion.gentle(context, NexusMotion.color),
          curve: NexusMotion.colorEase,
          builder: (context, t, _) {
            final Color fg = Color.lerp(
                NexusTheme.textSecondary, NexusTheme.primary, t)!;
            final Color bg = Color.lerp(Colors.transparent,
                NexusTheme.primary.withValues(alpha: 0.2), t)!;
            return Container(
              padding: const EdgeInsets.symmetric(vertical: 12),
              decoration: BoxDecoration(
                color: bg,
                borderRadius: BorderRadius.circular(10),
              ),
              child: Row(
                mainAxisAlignment: MainAxisAlignment.center,
                children: [
                  Icon(icon, size: 18, color: fg),
                  const SizedBox(width: 8),
                  Text(
                    label,
                    style: TextStyle(fontWeight: FontWeight.w600, color: fg),
                  ),
                ],
              ),
            );
          },
        ),
      ),
    );
  }
```

(Preserve the file's current padding/opacity values if they differ — the change is the single-`t` lerp + `Curves.ease`.)

### 6c. Error shake on the code row

**Location:** `lib/screens/pairing_screen.dart` — the `Row` of `_codeBox(i)` inside `_buildCodeEntry`; error entry points at `:445-448` (unknown code), `:466-469` (expired), `:472-475` (connection exception).
**Problem:** a failed pairing shows red text with zero physical acknowledgment. *Shake* is the canonical rejected-input signal, rare-tier, paired with error haptic.

**Change 1:** add a one-shot shake widget (file scope):

```dart
class _ShakeX extends StatefulWidget {
  const _ShakeX({required this.trigger, required this.child});

  /// Increment to play the shake once.
  final int trigger;
  final Widget child;

  @override
  State<_ShakeX> createState() => _ShakeXState();
}

class _ShakeXState extends State<_ShakeX>
    with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(
    vsync: this,
    duration: NexusMotion.shake,
  );
  late final Animation<double> _x = TweenSequence<double>([
    TweenSequenceItem(tween: Tween(begin: 0, end: -8), weight: 1),
    TweenSequenceItem(tween: Tween(begin: -8, end: 8), weight: 2),
    TweenSequenceItem(tween: Tween(begin: 8, end: -6), weight: 2),
    TweenSequenceItem(tween: Tween(begin: -6, end: 4), weight: 2),
    TweenSequenceItem(tween: Tween(begin: 4, end: 0), weight: 1),
  ]).animate(CurvedAnimation(parent: _c, curve: Curves.easeInOut));

  @override
  void didUpdateWidget(_ShakeX oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.trigger != oldWidget.trigger &&
        !NexusMotion.reduce(context)) {
      _c.forward(from: 0);
    }
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: _x,
      builder: (context, child) => Transform.translate(
        offset: Offset(_x.value, 0),
        child: child,
      ),
      child: widget.child,
    );
  }
}
```

**Change 2:** add field `int _shakeTrigger = 0;` to the state and wrap the code-box `Row` in `_ShakeX(trigger: _shakeTrigger, child: ...)`.

**Change 3:** at each of the three error `setState` sites, add `_shakeTrigger++;` inside the closure and `HapticFeedback.heavyImpact();` immediately before it.

**Implementation note:** an explicit one-shot controller (keyframe-style) is correct here — a shake is fire-and-forget, not a retargetable state.

### 6d. Success: a real moment instead of a SnackBar

**Location:** success handling `lib/screens/pairing_screen.dart:454-458` (sets `_PairingPhase.success` at `:454`, `showSnackBar` at `:457`).
**Problem:** first successful pairing — the product's biggest emotional beat — is a text toast during a screen pop. Rare-tier: delight is allowed and warranted.

**Change 1:** add a success view (file scope):

```dart
class _PairingSuccess extends StatelessWidget {
  const _PairingSuccess({required this.deviceName});

  final String deviceName;

  @override
  Widget build(BuildContext context) {
    final bool reduce = NexusMotion.reduce(context);
    return Center(
      child: Column(
        mainAxisAlignment: MainAxisAlignment.center,
        children: [
          TweenAnimationBuilder<double>(
            tween: Tween(begin: 0.0, end: 1.0),
            duration: NexusMotion.gentle(context, NexusMotion.success),
            curve: NexusMotion.easeOut,
            builder: (context, t, child) => Opacity(
              opacity: t,
              child: Transform.scale(
                scale: reduce
                    ? 1.0
                    : NexusMotion.enterScale + (1 - NexusMotion.enterScale) * t,
                child: child,
              ),
            ),
            child: Container(
              width: 96,
              height: 96,
              decoration: BoxDecoration(
                shape: BoxShape.circle,
                color: NexusTheme.success.withValues(alpha: 0.15),
                border: Border.all(
                    color: NexusTheme.success.withValues(alpha: 0.5), width: 2),
              ),
              child: const Icon(Icons.check_rounded,
                  size: 56, color: NexusTheme.success),
            ),
          ),
          const SizedBox(height: 24),
          const Text(
            'Paired',
            style: TextStyle(
              fontSize: 22,
              fontWeight: FontWeight.w700,
              color: NexusTheme.textPrimary,
            ),
          ),
          const SizedBox(height: 8),
          Text(
            deviceName,
            style: const TextStyle(color: NexusTheme.textSecondary),
          ),
        ],
      ),
    );
  }
}
```

**Change 2:** extend the 6a build ternary with a third branch: when `_phase == _PairingPhase.success`, show `KeyedSubtree(key: const ValueKey('success'), child: _PairingSuccess(deviceName: _pairedName ?? ''))`. Add field `String? _pairedName;`.

**Change 3:** replace the success block (`:454-458` and the pop that follows) with:

```dart
      if (!mounted) return;
      HapticFeedback.mediumImpact();
      setState(() {
        _phase = _PairingPhase.success;
        _pairedName = device.name;
      });
      await Future<void>.delayed(const Duration(milliseconds: 900));
      if (!mounted) return;
      context.pop();
```

(keeping the preceding `addDevice` call exactly as-is; delete the SnackBar. The 900ms hold is dwell time on a terminal state, not animation duration.)

**Do not:** add confetti, sound, or multi-stage choreography. Do not touch the fake handshake delays.

**Phase 6 gate:** `flutter analyze && flutter test`. Manual: wrong code — row shakes + heavy haptic; valid code — progress crossfade → check pop-in → auto-return.

---

## 8. Phase 7 — Host dashboard (the resource applies verbatim: real CSS)

All edits in `apps/host-daemon/assets/dashboard.html` (532 lines in this copy; still zero transitions — verified). Mouse-driven web surface: hover states are legitimate and must be gated.

### 7a. Easing/duration tokens

**Location:** `:root` block, `dashboard.html:9-13`.
**Change:** extend it with (keep every existing variable):

```css
      /* Motion tokens (Emil Kowalski / animations.dev standard curves) */
      --ease-out: cubic-bezier(0.23, 1, 0.32, 1);
      --ease-in-out: cubic-bezier(0.77, 0, 0.175, 1);
      --ease-drawer: cubic-bezier(0.32, 0.72, 0, 1);
      --dur-fast: 150ms;
      --dur-press: 160ms;
      --dur-toast-in: 300ms;
      --dur-toast-out: 200ms;
```

### 7b. Buttons: hover ease + press scale

**Location:** `.btn` rules, `dashboard.html:41-44`.
**Problem:** hover color/border snaps (no transition); no `:active` press feedback.
**Change:** replace lines 41-44 with:

```css
    .btn { background: transparent; border: 1px solid var(--border); color: var(--muted); padding: 8px 16px; border-radius: 8px; cursor: pointer; font-size: 13px; transition: border-color var(--dur-fast) ease, color var(--dur-fast) ease, opacity var(--dur-fast) ease, transform var(--dur-press) var(--ease-out); }
    @media (hover: hover) and (pointer: fine) {
      .btn:hover { border-color: var(--purple); color: var(--purple); }
      .btn-primary:hover { opacity: .9; color: #fff; }
    }
    .btn:active { transform: scale(0.97); }
    .btn-primary { background: var(--purple); border-color: var(--purple); color: #fff; font-weight: 600; }
```

(Exact properties listed — never `transition: all`.)

### 7c. Sidebar nav: eased state + hover

**Location:** `.nav-item` rules, `dashboard.html:20-21`.
**Change:** append `transition: background-color var(--dur-fast) ease, color var(--dur-fast) ease;` to the `.nav-item` rule, keep `.nav-item.active` as-is, and add:

```css
    @media (hover: hover) and (pointer: fine) {
      .nav-item:not(.active):hover { background: rgba(139,92,246,.07); color: var(--text); }
    }
```

### 7d. View switching: subtle fade-in (opacity only — dashboard stays crisp)

**Location:** `.view` rules, `dashboard.html:28-29`.
**Change:** replace with:

```css
    .view { display: none; }
    .view.active { display: block; animation: view-in var(--dur-fast) var(--ease-out); }
    @keyframes view-in { from { opacity: 0; } to { opacity: 1; } }
```

(Keyframes acceptable: the old view unmounts via `display:none`, nothing to interrupt. 150ms, opacity only, no movement.)

### 7e. Toast: from `display:none` snap to Sonner-class motion

**Location:** `.toast` rules `dashboard.html:75-76`; `toast()` JS `:302`.
**Problem:** the toast toggles `display` — unanimatable, jarring both directions, on the surface Emil literally built his reputation fixing. Enter/exit → translate+opacity with ease-out; exit faster than enter; interruptible.
**Change:** replace CSS lines 75-76 with:

```css
    .toast { position: fixed; bottom: 24px; right: 24px; background: var(--surface2); border: 1px solid var(--purple); padding: 12px 20px; border-radius: 10px; z-index: 99; opacity: 0; transform: translateY(12px); visibility: hidden; pointer-events: none; transition: opacity var(--dur-toast-out) ease, transform var(--dur-toast-out) var(--ease-out), visibility 0s linear var(--dur-toast-out); }
    .toast.show { opacity: 1; transform: translateY(0); visibility: visible; transition: opacity var(--dur-toast-in) ease, transform var(--dur-toast-in) var(--ease-out), visibility 0s; }
```

Replace the `toast()` function (`:302`) with a retarget-safe version:

```js
    let toastTimer = null;
    function toast(msg) {
      const t = document.getElementById('toast');
      t.textContent = msg;
      t.classList.add('show');
      if (toastTimer) clearTimeout(toastTimer);
      toastTimer = setTimeout(() => t.classList.remove('show'), 2500);
    }
```

### 7f. Pairing-code rotation: blur-masked crossfade

**Location:** `.pairing-code` CSS `dashboard.html:40`; in `applyData`, the pairing-code block at `:343-345` and `setText('pairing-code', ...)` at `:351`.
**Change:** CSS — extend line 40:

```css
    .pairing-code { font-family: 'JetBrains Mono', monospace; font-size: 42px; font-weight: 700; letter-spacing: 8px; color: var(--purple); transition: opacity 250ms ease, filter 250ms ease; }
    .pairing-code.swapping { opacity: 0; filter: blur(2px); }
```

JS — replace `setText('pairing-code', d.pairing_code || '------');` (`:351`) with `swapPairingCode(d.pairing_code || '------');` and add next to `setText`:

```js
    let pairingSwapTimer = null;
    function swapPairingCode(next) {
      const el = document.getElementById('pairing-code');
      if (!el || el.textContent === next) return;
      if (el.textContent.trim() === '' || el.textContent === '------') {
        el.textContent = next; return;
      }
      el.classList.add('swapping');
      if (pairingSwapTimer) clearTimeout(pairingSwapTimer);
      pairingSwapTimer = setTimeout(() => {
        el.textContent = next;
        el.classList.remove('swapping');
      }, 250);
    }
```

### 7g. Reduced motion (required)

**Location:** append after the `@media (max-width: 900px)` rule at `dashboard.html:77`:

```css
    @media (prefers-reduced-motion: reduce) {
      .btn, .btn:active { transition-duration: 100ms; transform: none; }
      .view.active { animation: none; }
      .toast, .toast.show { transform: none; transition: opacity 100ms ease, visibility 0s; }
      .pairing-code, .pairing-code.swapping { filter: none; transition: opacity 100ms ease; }
      .nav-item { transition-duration: 100ms; }
    }
```

**Do not:** animate `.log-list` entries (high-frequency tier: none), the sidebar metrics, the `daemon-dot`, or add a pulse to `.badge-running` (always-on-screen ambient motion is noise).

**Phase 7 gate (manual, in a browser):** click through all 7 nav views (fade, no movement); hover buttons (150ms ease); hold-click a button (0.97 press); trigger two toasts back-to-back (second retargets, no flicker); call `swapPairingCode('TEST42')` from the console (blur crossfade); toggle OS reduced-motion → transforms gone, fades shortened. Then `cd apps/host-daemon && cargo build`.

---

## 9. Phase 8 — Encode the taste: repo skill

So the standard survives beyond this PRD: any future agent session inherits the rules.

**Create `.claude/skills/nexus-motion/SKILL.md`** with exactly this content:

```markdown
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
```

**Also:** append a one-line pointer to the repo `README.md` under an existing suitable section (do not restructure the README): `Motion/interaction standards: see .claude/skills/nexus-motion/SKILL.md and DESIGN_ENGINEERING_PRD.md.`

**Phase 8 gate:** file exists at the exact path; README line added; no build impact.

---

## 10. Phase 9 — Verification protocol (required, in order)

1. **Static sweep — banned patterns.** All must return empty (or only sanctioned files):
   ```bash
   cd apps/mobile
   # raw sheets outside the helper (expect: only lib/widgets/nexus_sheet.dart)
   grep -rn "showModalBottomSheet" lib --include="*.dart" | grep -v nexus_sheet.dart
   # inline durations in files this PRD changed (expect: none; tokens only)
   grep -rn "Duration(milliseconds:" lib/screens lib/widgets --include="*.dart" \
     | grep -v nexus_motion.dart | grep -v error_widgets.dart \
     | grep -v "Duration(milliseconds: 900)" \
     | grep -v -f <(git diff --name-only | grep -v '^apps/mobile' || true)
   # NOTE: files NOT listed in this PRD may legitimately contain durations
   # (this branch has in-flight engineering work) — only files this PRD
   # touched are held to the token rule.
   # ease-in and linear curves in PRD-touched files (expect: none)
   grep -rn "Curves.easeIn\b\|Curves.linear\b" lib --include="*.dart"
   ```
2. **Build & lint:** `flutter analyze` — zero new warnings vs. pre-PRD baseline (record the baseline first; this branch may have a nonzero baseline).
3. **Tests:** `flutter test` — no new failures vs. baseline.
4. **Accessibility audit:** on-device, enable iOS Settings → Accessibility → Motion → Reduce Motion (and/or Android "Remove animations"), then verify: no slides/shakes/pulses/stagger/shimmer sweep anywhere; sheets appear instantly; fades ≤100ms. Repeat on the dashboard with OS reduced-motion.
5. **The resource's own review technique — slow motion:** temporarily set `timeDilation = 5.0` in `main()` (`package:flutter/scheduler.dart`), walk: devices cold load (skeleton→stagger), connect flow (overlay dissolve, message crossfade, dot pulse), chrome toggle, a sheet, pairing error+success. Check coordinated properties move together (tab pills!), nothing enters from nothing, no easing that stops abruptly. Remove `timeDilation` before committing.
6. **Input-latency spot check (guardrail 1):** in a live session, rapid-tap and drag on the remote desktop — behavior must be byte-identical to pre-PRD (no wrapper intercepts; taps register during any chrome fade).
7. **Fresh-eyes pass:** re-watch the connect flow and pairing success the next day before sign-off.
8. **Change logging (repo rule):** update `changes_summary.md` (timestamped) and `PROGRESS.md`. Conventional commits, e.g. `feat(mobile): motion foundation and session chrome transitions (DESIGN_ENGINEERING_PRD phases 1-6)` / `feat(host): dashboard motion polish (phase 7)`.

## 11. Acceptance checklist (definition of done)

- [ ] `lib/theme/nexus_motion.dart`, `lib/widgets/nexus_pressable.dart`, `lib/widgets/fade_reveal.dart`, `lib/widgets/nexus_sheet.dart` exist with the exact tokens/APIs specified.
- [ ] Zero `Duration(milliseconds:` literals in PRD-touched files outside sanctioned exceptions (success dwell 900ms; shimmer period 1500ms).
- [ ] Zero `Curves.easeIn`/`Curves.linear` on UI in PRD-touched files; only sanctioned built-ins are `Curves.ease` (color) and `Curves.easeInOut` (pulse/shake shaping).
- [ ] All 10 sheet call sites use `showNexusSheet`; grep sweep clean.
- [ ] Toolbar buttons, Connect CTA, and card menu button have `NexusPressable` press feedback; virtual keyboard keys have 0ms highlight + haptic and NO tweened animation.
- [ ] Connecting overlay fades (200ms in / 350ms out) at BOTH `sessionState.when` sites, never blocks input when dismissed, spinner unmounts after fade; status messages crossfade; status dot pulses only while not connected and not reduced-motion.
- [ ] Fullscreen chrome (header/toolbar/keyboard) fade+slide with `IgnorePointer` when hidden; the dead `AnimatedOpacity` (old `session_screen.dart:1076`) is gone; portrait keyboard remains a hard toggle with the explanatory comment.
- [ ] Devices: skeleton on load; stagger plays exactly once; badges crossfade from scale 0.95.
- [ ] Pairing: form⇄progress⇄success crossfade; pills lerp all colors together on `Curves.ease`; error shakes + heavy haptic; success shows check pop + 900ms dwell, no SnackBar.
- [ ] Quality HUD: eased container/icon, tabular figures on both lines, token colors — Tooltip and guard strings untouched.
- [ ] Dashboard: motion tokens in `:root`; buttons/nav eased + press scale + hover-gated; views fade; toast slides with asymmetric timing and retarget-safe JS; pairing code blur-crossfades; `prefers-reduced-motion` block present.
- [ ] `.claude/skills/nexus-motion/SKILL.md` created; README pointer added.
- [ ] `flutter analyze`/`flutter test` at baseline or better; a11y audit passed; slow-motion review done; input-latency spot check passed; `changes_summary.md`/`PROGRESS.md` updated; no unrelated working-tree changes stashed/reverted.

## 12. Summary review table (the resource's required format)

| Before | After | Why |
| --- | --- | --- |
| No motion tokens; the only two animations run on default **linear** curves | `NexusMotion` vocabulary: strong ease-out `Cubic(.23,1,.32,1)`, ease-in-out `Cubic(.77,0,.175,1)`, drawer `Cubic(.32,.72,0,1)`, budgeted durations | Built-in/default easings are too weak; linear on UI is a block-level finding |
| Session header `AnimatedOpacity` that can never run (parent `if` removes it same frame) — `session_screen.dart:1076` | `FadeReveal` owns visibility: fade+slide 200ms in / 150ms out, `IgnorePointer` when hidden | A dead animation is worse than none; exits faster than entrances; invisible chrome must never eat input |
| Connecting→connected is a hard cut from black (both layouts) | Overlay dissolves 350ms strong-ease-out over the live desktop; status text crossfades; dot pulses while waiting | The hero state change; prevent jarring change; perceived performance |
| Toolbar/keys/CTA give no press feedback | `NexusPressable` scale 0.97 @120ms; keyboard keys get **instant 0ms** highlight + haptic | Buttons must feel responsive; 100+/session keys get no animation, ever |
| 10 divergent `showModalBottomSheet` sites, default timing | One `showNexusSheet`: 340ms in / 220ms out, one shape, framework drag physics kept | Cohesion; asymmetric timing; translate-don't-transplant |
| Devices list: bare spinner, cards pop in at once, badges snap | Skeleton shimmer → one-time 40ms stagger (opacity+8px rise) → badge crossfade from scale 0.95 | Perceived performance; stagger 30-80ms; nothing appears from nothing |
| Quality HUD snaps color/icon; proportional digits jitter | Eased container + icon crossfade + tabular figures | Prevent jarring change; tabular numbers for tickers |
| Pairing: whole-screen hard swaps; pills animate bg on linear while text/icon snap; errors are silent text; success is a SnackBar | Phase crossfades; single-lerp pills on `ease`; shake + heavy haptic on error; check pop-in + dwell on success | Coordinated properties in sync; rare-tier delight; shake = canonical rejected-input signal |
| Dashboard: toast `display:none→block`, unanimatable; hover snaps; no press states; no reduced-motion support | Sonner-class toast (translate+fade, 300/200ms, retarget-safe), eased hover gated by `(hover:hover)`, `:active` scale, view fades, blur-masked code swap, `prefers-reduced-motion` block | The resource verbatim (real CSS) |
| Input path & video (incl. `FallbackFrameView`): no animation | **Unchanged — protected by guardrail** | Restraint is a finding: 100+/session = never animate |

**Verdict on the current build (resource vocabulary): Block** — default-linear/curveless animation on UI, dead animation on the hero surface, unanimatable `display:none` toast, no press feedback, no reduced-motion handling. This PRD is the remediation; on completion of phases 1-8 + protocol 9, the build meets **Approve** criteria.

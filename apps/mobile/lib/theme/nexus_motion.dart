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

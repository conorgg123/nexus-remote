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
        scale:
            widget.enabled && _pressed && !reduce ? widget.pressedScale : 1.0,
        duration: NexusMotion.press,
        curve: NexusMotion.easeOut,
        child: widget.child,
      ),
    );
  }
}

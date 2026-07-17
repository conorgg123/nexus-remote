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

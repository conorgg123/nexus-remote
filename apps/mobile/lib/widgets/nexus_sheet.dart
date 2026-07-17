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

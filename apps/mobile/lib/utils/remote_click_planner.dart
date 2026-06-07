import 'dart:ui';

/// A single primitive mouse operation to send to the host, in order.
///
/// `type` is one of `'move'`, `'down'`, `'up'`. For `'move'`, [x]/[y] are the
/// absolute remote-pixel target. For `'down'`/`'up'`, [button] is the mouse
/// button and [x]/[y] are unused.
typedef RemoteMouseOp = ({String type, double x, double y, String button});

/// Plans the ordered mouse operations for a tap/click.
///
/// A tap on the rendered remote screen is always an absolute target: the host
/// cursor moves to the exact remote pixel under the phone tap, then clicks.
/// Trackpad mode only changes drag behavior; it must not make taps click at an
/// unrelated stale host-cursor position.
List<RemoteMouseOp> planRemoteClick({
  required Offset? remoteAbsolute,
  required String button,
}) {
  // A tap outside the rendered content maps to null — nothing
  // to do rather than clicking at a clamped edge.
  if (remoteAbsolute == null) return const [];

  return [
    (type: 'move', x: remoteAbsolute.dx, y: remoteAbsolute.dy, button: ''),
    (type: 'down', x: 0, y: 0, button: button),
    (type: 'up', x: 0, y: 0, button: button),
  ];
}

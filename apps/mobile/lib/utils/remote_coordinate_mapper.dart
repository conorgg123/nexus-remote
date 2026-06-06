import 'dart:math' as math;
import 'dart:ui';

/// Maps touch coordinates on the phone viewport to remote desktop pixels.
class RemoteCoordinateMapper {
  final Size viewportSize;
  final Size remoteSize;
  final String scalingMode;
  final double readableScale;
  final double pixelScale;
  final Offset contentOffset;

  const RemoteCoordinateMapper({
    required this.viewportSize,
    required this.remoteSize,
    required this.scalingMode,
    this.readableScale = 1.2,
    this.pixelScale = 1.0,
    this.contentOffset = Offset.zero,
  });

  Offset? mapLocalToRemote(Offset local) {
    if (remoteSize.width <= 0 || remoteSize.height <= 0) return null;

    final rect = _contentRect();
    if (!rect.contains(local)) return null;

    final inContent = local - rect.topLeft;
    var nx = inContent.dx / rect.width;
    var ny = inContent.dy / rect.height;

    if (scalingMode == 'fill') {
      // cover crop — map through visible portion
      final scale = math.max(
        viewportSize.width / remoteSize.width,
        viewportSize.height / remoteSize.height,
      );
      final displayedW = remoteSize.width * scale;
      final displayedH = remoteSize.height * scale;
      final cropX = (displayedW - viewportSize.width) / 2;
      final cropY = (displayedH - viewportSize.height) / 2;
      final fullX = local.dx + cropX;
      final fullY = local.dy + cropY;
      nx = fullX / displayedW;
      ny = fullY / displayedH;
    }

    nx = nx.clamp(0.0, 1.0);
    ny = ny.clamp(0.0, 1.0);

    return Offset(
      nx * remoteSize.width,
      ny * remoteSize.height,
    );
  }

  Offset? mapRemoteToLocal(Offset remote) {
    if (remoteSize.width <= 0 || remoteSize.height <= 0) return null;
    if (remote.dx < 0 ||
        remote.dy < 0 ||
        remote.dx > remoteSize.width ||
        remote.dy > remoteSize.height) {
      return null;
    }

    if (scalingMode == 'fill') {
      final scale = math.max(
        viewportSize.width / remoteSize.width,
        viewportSize.height / remoteSize.height,
      );
      final displayedW = remoteSize.width * scale;
      final displayedH = remoteSize.height * scale;
      final cropX = (displayedW - viewportSize.width) / 2;
      final cropY = (displayedH - viewportSize.height) / 2;
      return Offset(remote.dx * scale - cropX, remote.dy * scale - cropY);
    }

    final rect = _contentRect();
    return Offset(
      rect.left + (remote.dx / remoteSize.width) * rect.width,
      rect.top + (remote.dy / remoteSize.height) * rect.height,
    );
  }

  Rect _contentRect() {
    final rw = remoteSize.width;
    final rh = remoteSize.height;
    final vw = viewportSize.width;
    final vh = viewportSize.height;

    if (scalingMode == 'fill') {
      return Rect.fromLTWH(0, 0, vw, vh);
    }

    var scale = math.min(vw / rw, vh / rh);
    if (scalingMode == 'readable') {
      scale *= readableScale;
    } else if (scalingMode == 'pixel') {
      scale *= pixelScale;
    }

    final w = rw * scale;
    final h = rh * scale;
    var left = (vw - w) / 2;
    var top = (vh - h) / 2;
    if (scalingMode == 'pixel') {
      left += contentOffset.dx;
      top += contentOffset.dy;
    }
    return Rect.fromLTWH(left, top, w, h);
  }
}

import 'dart:ui';

import 'monitor.dart';

class RemoteWindow {
  final int hwnd;
  final String title;
  final String app;
  final String kind;
  final double? x;
  final double? y;
  final double? width;
  final double? height;

  const RemoteWindow({
    required this.hwnd,
    required this.title,
    this.app = '',
    this.kind = 'window',
    this.x,
    this.y,
    this.width,
    this.height,
  });

  factory RemoteWindow.fromJson(Map<String, dynamic> json) {
    return RemoteWindow(
      hwnd: (json['hwnd'] as num?)?.toInt() ?? 0,
      title: json['title'] as String? ?? 'Untitled',
      app: json['app'] as String? ?? '',
      kind: json['kind'] as String? ?? 'window',
      x: (json['x'] as num?)?.toDouble(),
      y: (json['y'] as num?)?.toDouble(),
      width: (json['width'] as num?)?.toDouble(),
      height: (json['height'] as num?)?.toDouble(),
    );
  }

  Rect? get bounds {
    final bx = x;
    final by = y;
    final bw = width;
    final bh = height;
    if (bx == null || by == null || bw == null || bh == null) return null;
    if (bw <= 20 || bh <= 20) return null;
    return Rect.fromLTWH(bx, by, bw, bh);
  }

  bool get isAppOnly => kind == 'app';

  Rect? boundsInRemotePixels(RemoteMonitor monitor) {
    final logicalBounds = bounds;
    if (logicalBounds == null) return null;
    final scale = monitor.scaleFactor > 0 ? monitor.scaleFactor : 1.0;
    return Rect.fromLTWH(
      logicalBounds.left * scale - monitor.x,
      logicalBounds.top * scale - monitor.y,
      logicalBounds.width * scale,
      logicalBounds.height * scale,
    );
  }
}

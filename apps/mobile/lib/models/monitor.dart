class RemoteMonitor {
  final int index;
  final String name;
  final int width;
  final int height;
  final int x;
  final int y;
  final bool isPrimary;
  final double scaleFactor;

  const RemoteMonitor({
    required this.index,
    required this.name,
    required this.width,
    required this.height,
    this.x = 0,
    this.y = 0,
    this.isPrimary = false,
    this.scaleFactor = 1.0,
  });

  factory RemoteMonitor.fromJson(Map<String, dynamic> json) {
    return RemoteMonitor(
      index: json['index'] as int? ?? 0,
      name: json['name'] as String? ?? 'Display ${json['index']}',
      width: json['width'] as int? ?? 0,
      height: json['height'] as int? ?? 0,
      x: json['x'] as int? ?? 0,
      y: json['y'] as int? ?? 0,
      isPrimary: json['is_primary'] as bool? ?? false,
      scaleFactor: (json['scale_factor'] as num?)?.toDouble() ?? 1.0,
    );
  }
}

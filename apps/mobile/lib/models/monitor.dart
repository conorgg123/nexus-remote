class RemoteMonitor {
  final int index;
  final String name;
  final int width;
  final int height;
  final bool isPrimary;

  const RemoteMonitor({
    required this.index,
    required this.name,
    required this.width,
    required this.height,
    this.isPrimary = false,
  });

  factory RemoteMonitor.fromJson(Map<String, dynamic> json) {
    return RemoteMonitor(
      index: json['index'] as int? ?? 0,
      name: json['name'] as String? ?? 'Display ${json['index']}',
      width: json['width'] as int? ?? 0,
      height: json['height'] as int? ?? 0,
      isPrimary: json['is_primary'] as bool? ?? false,
    );
  }
}

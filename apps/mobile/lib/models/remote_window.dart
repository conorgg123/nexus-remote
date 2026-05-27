class RemoteWindow {
  final int hwnd;
  final String title;

  const RemoteWindow({required this.hwnd, required this.title});

  factory RemoteWindow.fromJson(Map<String, dynamic> json) {
    return RemoteWindow(
      hwnd: (json['hwnd'] as num?)?.toInt() ?? 0,
      title: json['title'] as String? ?? 'Untitled',
    );
  }
}

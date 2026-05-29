import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../models/remote_window.dart';
import '../services/webrtc_service.dart';
import '../theme/nexus_theme.dart';

/// Start menu shortcuts and live window list from the Windows host.
class AppPickerSheet extends StatefulWidget {
  final WebRTCSession session;

  const AppPickerSheet({super.key, required this.session});

  @override
  State<AppPickerSheet> createState() => _AppPickerSheetState();
}

class _AppPickerSheetState extends State<AppPickerSheet> {
  List<RemoteWindow> _windows = [];
  StreamSubscription<List<RemoteWindow>>? _windowsSub;
  bool _refreshing = false;
  String? _loadError;
  String _searchQuery = '';
  final _searchController = TextEditingController();

  @override
  void initState() {
    super.initState();
    _windowsSub = widget.session.windowsStream.listen((windows) {
      if (mounted) {
        setState(() {
          _windows = windows;
          _refreshing = false;
          _loadError = null;
        });
      }
    });
    _refresh();
    Future<void>.delayed(const Duration(seconds: 8), () {
      if (!mounted || !_refreshing) return;
      setState(() {
        _refreshing = false;
        _loadError = widget.session.isInputChannelOpen
            ? 'PC did not return a window list. Rebuild and restart the Windows host daemon (latest main), then press R in the simulator.'
            : 'Input channel not open yet. Wait for WebRTC to connect, or full-restart the session (R).';
      });
    });
  }

  @override
  void dispose() {
    _windowsSub?.cancel();
    _searchController.dispose();
    super.dispose();
  }

  void _refresh() {
    setState(() {
      _refreshing = true;
      _loadError = null;
    });
    widget.session.requestWindows();
  }

  void _run(VoidCallback action) {
    HapticFeedback.selectionClick();
    action();
    Navigator.pop(context);
  }

  @override
  Widget build(BuildContext context) {
    final session = widget.session;
    final query = _searchQuery.trim().toLowerCase();
    final filtered = query.isEmpty
        ? _windows
        : _windows.where((w) => w.title.toLowerCase().contains(query)).toList();

    return SafeArea(
      child: DraggableScrollableSheet(
        expand: false,
        initialChildSize: 0.55,
        minChildSize: 0.35,
        maxChildSize: 0.85,
        builder: (context, scrollController) {
          return Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 12, 8, 0),
                child: Row(
                  children: [
                    const Expanded(
                      child: Text(
                        'Apps & Start',
                        style: TextStyle(
                          fontSize: 20,
                          fontWeight: FontWeight.bold,
                          color: NexusTheme.textPrimary,
                        ),
                      ),
                    ),
                    IconButton(
                      onPressed: _refreshing ? null : _refresh,
                      icon: _refreshing
                          ? const SizedBox(
                              width: 20,
                              height: 20,
                              child: CircularProgressIndicator(strokeWidth: 2),
                            )
                          : const Icon(Icons.refresh),
                    ),
                  ],
                ),
              ),
              Padding(
                padding:
                    const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                child: Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: [
                    _QuickChip(
                      icon: Icons.window,
                      label: 'Start',
                      onTap: () => _run(session.sendStartMenu),
                    ),
                    _QuickChip(
                      icon: Icons.apps,
                      label: 'Alt+Tab',
                      onTap: () => _run(session.sendAltTab),
                    ),
                    _QuickChip(
                      icon: Icons.view_carousel,
                      label: 'Task view',
                      onTap: () => _run(session.sendTaskView),
                    ),
                    _QuickChip(
                      icon: Icons.terminal,
                      label: 'Run',
                      onTap: () => _run(session.sendRunDialog),
                    ),
                    _QuickChip(
                      icon: Icons.folder,
                      label: 'Explorer',
                      onTap: () => _run(session.sendExplorer),
                    ),
                    _QuickChip(
                      icon: Icons.desktop_windows,
                      label: 'Desktop',
                      onTap: () => _run(session.sendShowDesktop),
                    ),
                  ],
                ),
              ),
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
                child: TextField(
                  controller: _searchController,
                  decoration: InputDecoration(
                    hintText: 'Search windows…',
                    prefixIcon: const Icon(Icons.search),
                    filled: true,
                    fillColor: NexusTheme.background,
                    border: OutlineInputBorder(
                      borderRadius: BorderRadius.circular(12),
                      borderSide: const BorderSide(color: NexusTheme.border),
                    ),
                    isDense: true,
                  ),
                  onChanged: (value) => setState(() => _searchQuery = value),
                ),
              ),
              const Padding(
                padding: EdgeInsets.fromLTRB(16, 4, 16, 8),
                child: Text(
                  'Open windows on PC',
                  style: TextStyle(
                    fontSize: 12,
                    fontWeight: FontWeight.w600,
                    color: NexusTheme.textSecondary,
                    letterSpacing: 0.5,
                  ),
                ),
              ),
              Expanded(
                child: filtered.isEmpty
                    ? Center(
                        child: Padding(
                          padding: const EdgeInsets.all(20),
                          child: Text(
                            _loadError ??
                                (_refreshing
                                    ? 'Loading…'
                                    : query.isNotEmpty
                                        ? 'No windows match "$_searchQuery"'
                                        : 'No open windows — tap refresh'),
                            textAlign: TextAlign.center,
                            style: const TextStyle(
                              color: NexusTheme.textSecondary,
                              fontSize: 14,
                            ),
                          ),
                        ),
                      )
                    : ListView.builder(
                        controller: scrollController,
                        itemCount: filtered.length,
                        itemBuilder: (context, index) {
                          final window = filtered[index];
                          return ListTile(
                            leading: const Icon(Icons.app_shortcut,
                                color: NexusTheme.primary),
                            title: Text(
                              window.title,
                              maxLines: 2,
                              overflow: TextOverflow.ellipsis,
                              style: const TextStyle(
                                  color: NexusTheme.textPrimary),
                            ),
                            onTap: () =>
                                _run(() => session.focusWindow(window.hwnd)),
                          );
                        },
                      ),
              ),
            ],
          );
        },
      ),
    );
  }
}

class _QuickChip extends StatelessWidget {
  final IconData icon;
  final String label;
  final VoidCallback onTap;

  const _QuickChip({
    required this.icon,
    required this.label,
    required this.onTap,
  });

  @override
  Widget build(BuildContext context) {
    return ActionChip(
      avatar: Icon(icon, size: 18, color: NexusTheme.primary),
      label: Text(label),
      backgroundColor: NexusTheme.surface,
      side: const BorderSide(color: NexusTheme.border),
      onPressed: onTap,
    );
  }
}

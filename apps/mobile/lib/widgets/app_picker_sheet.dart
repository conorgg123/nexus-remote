import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../models/device.dart';
import '../models/remote_window.dart';
import '../services/webrtc_service.dart';
import '../theme/nexus_motion.dart';
import '../theme/nexus_theme.dart';

/// Start/app shortcuts and live window list from the host.
class AppPickerSheet extends StatefulWidget {
  final WebRTCSession session;
  final DevicePlatform platform;
  final ValueChanged<RemoteWindow>? onFocusWindow;

  const AppPickerSheet({
    super.key,
    required this.session,
    required this.platform,
    this.onFocusWindow,
  });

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
            ? _isMac
                ? 'Mac did not return a window list. Confirm Accessibility permission for Nexus Host, then refresh.'
                : 'PC did not return a window list. Rebuild and restart the Windows host daemon, then refresh.'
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

  bool get _isMac => widget.platform == DevicePlatform.macos;

  void _spotlightOrStart() {
    if (_isMac) {
      widget.session.sendSystemCommand('spotlight');
    } else {
      widget.session.sendStartMenu();
    }
  }

  void _switcher() {
    if (_isMac) {
      widget.session.sendSystemCommand('app_switcher');
    } else {
      widget.session.sendAltTab();
    }
  }

  void _taskView() {
    if (_isMac) {
      widget.session.sendSystemCommand('mission_control');
    } else {
      widget.session.sendTaskView();
    }
  }

  void _openFiles() {
    if (_isMac) {
      widget.session.sendSystemCommand('finder');
    } else {
      widget.session.sendExplorer();
    }
  }

  void _showDesktop() {
    if (_isMac) {
      widget.session.sendSystemCommand('show_desktop');
    } else {
      widget.session.sendShowDesktop();
    }
  }

  @override
  Widget build(BuildContext context) {
    final session = widget.session;
    final query = _searchQuery.trim().toLowerCase();
    final filtered = query.isEmpty
        ? _windows
        : _windows
            .where(
              (w) =>
                  w.title.toLowerCase().contains(query) ||
                  w.app.toLowerCase().contains(query),
            )
            .toList();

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
                        'Apps & Windows',
                        style: TextStyle(
                          fontSize: 20,
                          fontWeight: FontWeight.bold,
                          color: NexusTheme.textPrimary,
                        ),
                      ),
                    ),
                    IconButton(
                      onPressed: _refreshing ? null : _refresh,
                      icon: AnimatedSwitcher(
                        duration:
                            NexusMotion.gentle(context, NexusMotion.color),
                        switchInCurve: NexusMotion.easeOut,
                        switchOutCurve: NexusMotion.easeOut,
                        child: _refreshing
                            ? const SizedBox(
                                key: ValueKey('spinner'),
                                width: 20,
                                height: 20,
                                child:
                                    CircularProgressIndicator(strokeWidth: 2),
                              )
                            : const Icon(Icons.refresh, key: ValueKey('icon')),
                      ),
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
                      label: _isMac ? 'Spotlight' : 'Start',
                      onTap: () => _run(_spotlightOrStart),
                    ),
                    _QuickChip(
                      icon: Icons.apps,
                      label: _isMac ? 'Cmd+Tab' : 'Alt+Tab',
                      onTap: () => _run(_switcher),
                    ),
                    _QuickChip(
                      icon: Icons.view_carousel,
                      label: _isMac ? 'Mission' : 'Task view',
                      onTap: () => _run(_taskView),
                    ),
                    if (!_isMac)
                      _QuickChip(
                        icon: Icons.terminal,
                        label: 'Run',
                        onTap: () => _run(session.sendRunDialog),
                      ),
                    _QuickChip(
                      icon: Icons.folder,
                      label: _isMac ? 'Finder' : 'Explorer',
                      onTap: () => _run(_openFiles),
                    ),
                    _QuickChip(
                      icon: Icons.desktop_windows,
                      label: 'Desktop',
                      onTap: () => _run(_showDesktop),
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
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 4, 16, 8),
                child: Text(
                  _isMac ? 'Open windows on Mac' : 'Open windows on PC',
                  style: const TextStyle(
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
                            leading: Icon(
                              window.isAppOnly
                                  ? Icons.apps
                                  : Icons.app_shortcut,
                              color: NexusTheme.primary,
                            ),
                            title: Text(
                              window.title,
                              maxLines: 2,
                              overflow: TextOverflow.ellipsis,
                              style: const TextStyle(
                                  color: NexusTheme.textPrimary),
                            ),
                            subtitle: window.app.isNotEmpty &&
                                    !window.title.startsWith(window.app)
                                ? Text(
                                    window.app,
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: const TextStyle(
                                      color: NexusTheme.textSecondary,
                                    ),
                                  )
                                : null,
                            onTap: () => _run(() {
                              session.focusWindow(window.hwnd);
                              widget.onFocusWindow?.call(window);
                            }),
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

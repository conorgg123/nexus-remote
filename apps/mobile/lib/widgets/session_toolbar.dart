import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../providers/theme_provider.dart';
import '../theme/nexus_theme.dart';

class SessionToolbar extends ConsumerWidget {
  final VoidCallback onKeyboardToggle;
  final VoidCallback onTrackpadToggle;
  final VoidCallback onFitToggle;
  final VoidCallback onClipboard;
  final VoidCallback onDisconnect;
  final VoidCallback? onCtrlAltDel;
  final String scalingMode;
  final bool keyboardVisible;
  final bool trackpadActive;

  const SessionToolbar({
    super.key,
    required this.onKeyboardToggle,
    required this.onTrackpadToggle,
    required this.onFitToggle,
    required this.onClipboard,
    required this.onDisconnect,
    this.onCtrlAltDel,
    required this.scalingMode,
    required this.keyboardVisible,
    required this.trackpadActive,
  });

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final settings = ref.watch(settingsProvider);

    return Center(
      child: Container(
        margin: const EdgeInsets.symmetric(horizontal: 8),
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
        decoration: BoxDecoration(
          color: NexusTheme.surface.withOpacity(0.95),
          borderRadius: BorderRadius.circular(28),
          border: Border.all(color: NexusTheme.border),
          boxShadow: [
            BoxShadow(
              color: Colors.black.withOpacity(0.4),
              blurRadius: 12,
              offset: const Offset(0, 4),
            ),
          ],
        ),
        child: SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              _ToolbarButton(
                icon: Icons.keyboard,
                label: 'Keyboard',
                isActive: keyboardVisible,
                onPressed: onKeyboardToggle,
              ),
              _ToolbarButton(
                icon: Icons.touch_app,
                label: 'Trackpad',
                isActive: trackpadActive,
                onPressed: onTrackpadToggle,
              ),
              _ToolbarButton(
                icon: Icons.fit_screen,
                label: _fitLabel(scalingMode),
                isActive: scalingMode == 'fit',
                onPressed: onFitToggle,
              ),
              if (settings.clipboardSync)
                _ToolbarButton(
                  icon: Icons.content_paste,
                  label: 'Clipboard',
                  onPressed: onClipboard,
                ),
              if (settings.mapCtrlAltDel && onCtrlAltDel != null)
                _ToolbarButton(
                  icon: Icons.security,
                  label: 'Ctrl+Alt+Del',
                  onPressed: onCtrlAltDel!,
                ),
              _ToolbarButton(
                icon: Icons.settings,
                label: 'Settings',
                onPressed: () => _showSessionSettings(context, ref),
              ),
              _ToolbarButton(
                icon: Icons.call_end,
                label: 'Disconnect',
                isDestructive: true,
                onPressed: onDisconnect,
              ),
            ],
          ),
        ),
      ),
    );
  }

  String _fitLabel(String mode) => switch (mode) {
        'readable' => 'Readable',
        'pixel' => 'Pixel',
        _ => 'Fit',
      };

  void _showSessionSettings(BuildContext context, WidgetRef ref) {
    final settings = ref.read(settingsProvider);
    showModalBottomSheet(
      context: context,
      backgroundColor: NexusTheme.surface,
      shape: const RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(20)),
      ),
      builder: (ctx) => SafeArea(
        child: Padding(
          padding: const EdgeInsets.all(20),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              const Text(
                'Session Settings',
                style: TextStyle(
                  fontSize: 20,
                  fontWeight: FontWeight.bold,
                  color: NexusTheme.textPrimary,
                ),
              ),
              const SizedBox(height: 16),
              SwitchListTile(
                title: const Text('Trackpad mode'),
                subtitle: const Text('Swipe to move cursor'),
                value: settings.trackpadMode,
                onChanged: (v) =>
                    ref.read(settingsProvider.notifier).setTrackpadMode(v),
              ),
              SwitchListTile(
                title: const Text('Haptic feedback'),
                value: settings.hapticFeedback,
                onChanged: (v) =>
                    ref.read(settingsProvider.notifier).setHapticFeedback(v),
              ),
              SwitchListTile(
                title: const Text('Show latency'),
                value: settings.showLatency,
                onChanged: (v) =>
                    ref.read(settingsProvider.notifier).setShowLatency(v),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _ToolbarButton extends StatelessWidget {
  final IconData icon;
  final String label;
  final VoidCallback onPressed;
  final bool isActive;
  final bool isDestructive;

  const _ToolbarButton({
    required this.icon,
    required this.label,
    required this.onPressed,
    this.isActive = false,
    this.isDestructive = false,
  });

  @override
  Widget build(BuildContext context) {
    final color = isDestructive
        ? NexusTheme.error
        : (isActive ? NexusTheme.primary : NexusTheme.textSecondary);

    return InkWell(
      onTap: () {
        HapticFeedback.selectionClick();
        onPressed();
      },
      borderRadius: BorderRadius.circular(10),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(icon, color: color, size: 22),
            const SizedBox(height: 2),
            Text(label, style: TextStyle(color: color, fontSize: 9)),
          ],
        ),
      ),
    );
  }
}

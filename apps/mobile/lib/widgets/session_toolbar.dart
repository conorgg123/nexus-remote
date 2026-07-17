import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../providers/theme_provider.dart';
import '../theme/nexus_motion.dart';
import '../theme/nexus_theme.dart';
import 'nexus_pressable.dart';
import 'nexus_sheet.dart';

class SessionToolbar extends ConsumerWidget {
  final VoidCallback onKeyboardToggle;
  final VoidCallback onTrackpadToggle;
  final VoidCallback onFitToggle;
  final VoidCallback onClipboard;
  final VoidCallback? onMonitors;
  final VoidCallback? onAltTab;
  final VoidCallback? onStartMenu;
  final VoidCallback? onAppPicker;
  final VoidCallback onDisconnect;
  final VoidCallback? onCtrlAltDel;
  final String startMenuLabel;
  final String appPickerLabel;
  final String altTabLabel;
  final String scalingMode;
  final bool keyboardVisible;
  final bool trackpadActive;

  const SessionToolbar({
    super.key,
    required this.onKeyboardToggle,
    required this.onTrackpadToggle,
    required this.onFitToggle,
    required this.onClipboard,
    this.onMonitors,
    this.onAltTab,
    this.onStartMenu,
    this.onAppPicker,
    required this.onDisconnect,
    this.onCtrlAltDel,
    this.startMenuLabel = 'Start',
    this.appPickerLabel = 'Apps',
    this.altTabLabel = 'Alt+Tab',
    required this.scalingMode,
    required this.keyboardVisible,
    required this.trackpadActive,
  });

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final settings = ref.watch(settingsProvider);

    return Center(
      child: Container(
        margin: const EdgeInsets.symmetric(horizontal: 10),
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 10),
        decoration: BoxDecoration(
          gradient: LinearGradient(
            colors: [
              NexusTheme.surfaceElevated.withValues(alpha: 0.96),
              Colors.black.withValues(alpha: 0.86),
            ],
            begin: Alignment.topLeft,
            end: Alignment.bottomRight,
          ),
          borderRadius: BorderRadius.circular(20),
          border: Border.all(color: NexusTheme.border.withValues(alpha: 0.85)),
          boxShadow: [
            BoxShadow(
              color: Colors.black.withValues(alpha: 0.46),
              blurRadius: 24,
              offset: const Offset(0, 12),
            ),
          ],
        ),
        child: SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              _ToolbarButton(
                icon: Icons.keyboard_alt_outlined,
                label: keyboardVisible ? 'Typing' : 'Type',
                isActive: keyboardVisible,
                onPressed: onKeyboardToggle,
              ),
              _ToolbarButton(
                icon: Icons.near_me_outlined,
                label: trackpadActive ? 'Drag' : 'Direct',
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
                  icon: Icons.content_paste_outlined,
                  label: 'Paste',
                  onPressed: onClipboard,
                ),
              if (onMonitors != null)
                _ToolbarButton(
                  icon: Icons.monitor,
                  label: 'Display',
                  onPressed: onMonitors!,
                ),
              if (onStartMenu != null)
                _ToolbarButton(
                  icon: Icons.window,
                  label: startMenuLabel,
                  onPressed: onStartMenu!,
                ),
              if (onAppPicker != null)
                _ToolbarButton(
                  icon: Icons.grid_view,
                  label: appPickerLabel,
                  onPressed: onAppPicker!,
                ),
              if (onAltTab != null)
                _ToolbarButton(
                  icon: Icons.swap_horiz,
                  label: altTabLabel,
                  onPressed: onAltTab!,
                ),
              if (settings.mapCtrlAltDel && onCtrlAltDel != null)
                _ToolbarButton(
                  icon: Icons.security,
                  label: 'Ctrl+Alt+Del',
                  onPressed: onCtrlAltDel!,
                ),
              _ToolbarButton(
                icon: Icons.settings_outlined,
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
        'fill' => 'Fill',
        'readable' => 'Readable',
        'pixel' => 'Pixel',
        _ => 'Fit',
      };

  void _showSessionSettings(BuildContext context, WidgetRef ref) {
    final settings = ref.read(settingsProvider);
    showNexusSheet(
      context: context,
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
                subtitle:
                    const Text('Tap clicks exact point; drag moves cursor'),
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

    return NexusPressable(
      child: InkWell(
        onTap: () {
          HapticFeedback.selectionClick();
          onPressed();
        },
        borderRadius: BorderRadius.circular(10),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 2),
          child: AnimatedContainer(
            duration: NexusMotion.gentle(context, NexusMotion.color),
            curve: NexusMotion.colorEase,
            width: 64,
            padding: const EdgeInsets.symmetric(vertical: 9),
            decoration: BoxDecoration(
              color: isActive
                  ? color.withValues(alpha: 0.17)
                  : Colors.white.withValues(alpha: 0.03),
              borderRadius: BorderRadius.circular(13),
              border: Border.all(
                color: isActive
                    ? color.withValues(alpha: 0.72)
                    : NexusTheme.border.withValues(alpha: 0.82),
              ),
            ),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Icon(icon, color: color, size: 24),
                const SizedBox(height: 6),
                Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    color: color,
                    fontSize: 10,
                    fontWeight: FontWeight.w700,
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

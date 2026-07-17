import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';

import '../providers/server_config_provider.dart';
import '../providers/theme_provider.dart';
import '../theme/nexus_theme.dart';
import '../widgets/nexus_sheet.dart';

/// Full settings screen matching mockup with persisted controls
class SettingsScreen extends ConsumerWidget {
  const SettingsScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final settings = ref.watch(settingsProvider);
    final fingerprint = ref.watch(keyFingerprintProvider);
    final endpoints = ref.watch(serverEndpointsProvider);

    return Scaffold(
      body: SafeArea(
        child: ListView(
          padding: const EdgeInsets.only(bottom: 24),
          children: [
            const Padding(
              padding: EdgeInsets.fromLTRB(16, 16, 16, 8),
              child: Text(
                'Settings',
                style: TextStyle(
                  fontSize: 28,
                  fontWeight: FontWeight.bold,
                  color: NexusTheme.textPrimary,
                ),
              ),
            ),
            _securityHeader(fingerprint),
            _section(
              icon: Icons.monitor_outlined,
              title: 'DISPLAY',
              children: [
                _scalingModeControl(ref, settings),
                _navTile(
                  label: 'Color depth',
                  value: _colorDepthLabel(settings.colorDepth),
                  onTap: () => _pickColorDepth(context, ref, settings),
                ),
                _navTile(
                  label: 'Frame rate',
                  value: '${settings.targetFps} FPS',
                  onTap: () => _pickFps(context, ref, settings),
                ),
                _navTile(
                  label: 'Stream resolution',
                  value: _streamResolutionLabel(settings.streamResolution),
                  onTap: () => _pickStreamResolution(context, ref, settings),
                ),
                _toggleTile(
                  label: 'Adjust for network conditions',
                  subtitle:
                      'Dynamically optimize quality for smooth performance.',
                  value: settings.adjustForNetwork,
                  onChanged: (v) => ref
                      .read(settingsProvider.notifier)
                      .setAdjustForNetwork(v),
                ),
              ],
            ),
            _section(
              icon: Icons.touch_app_outlined,
              title: 'INPUT',
              children: [
                _sliderTile(
                  label: 'Trackpad sensitivity',
                  value: settings.trackpadSensitivity.toDouble(),
                  display: '${settings.trackpadSensitivity}%',
                  onChanged: (v) => ref
                      .read(settingsProvider.notifier)
                      .setTrackpadSensitivity(v.round()),
                ),
                _toggleTile(
                  label: 'Haptic feedback',
                  subtitle: 'Vibrate on tap, clicks, and key events.',
                  value: settings.hapticFeedback,
                  onChanged: (v) =>
                      ref.read(settingsProvider.notifier).setHapticFeedback(v),
                ),
                _toggleTile(
                  label: 'Map remote Ctrl+Alt+Del',
                  subtitle: 'Send Ctrl+Alt+Del from the toolbar.',
                  value: settings.mapCtrlAltDel,
                  onChanged: (v) =>
                      ref.read(settingsProvider.notifier).setMapCtrlAltDel(v),
                ),
                _toggleTile(
                  label: 'View only',
                  subtitle: 'Watch without sending control input.',
                  value: settings.hostViewOnly,
                  onChanged: (v) =>
                      ref.read(settingsProvider.notifier).setHostViewOnly(v),
                ),
                _toggleTile(
                  label: 'Confirm before control',
                  subtitle: 'Require explicit approval before input starts.',
                  value: settings.requireControlConfirmation,
                  onChanged: (v) => ref
                      .read(settingsProvider.notifier)
                      .setRequireControlConfirmation(v),
                ),
              ],
            ),
            _section(
              icon: Icons.wifi_outlined,
              title: 'NETWORK',
              children: [
                _sliderTile(
                  label: 'Bandwidth limit',
                  value: settings.bandwidthLimitMbps.toDouble(),
                  min: 1,
                  max: 100,
                  display: settings.bandwidthLimitMbps == 0
                      ? 'Unlimited'
                      : '${settings.bandwidthLimitMbps} Mbps',
                  onChanged: (v) => ref
                      .read(settingsProvider.notifier)
                      .setBandwidthLimitMbps(v.round()),
                ),
                _toggleTile(
                  label: 'Use nearest relay',
                  subtitle:
                      'Automatically route through the closest available relay.',
                  value: settings.useNearestRelay,
                  onChanged: (v) =>
                      ref.read(settingsProvider.notifier).setUseNearestRelay(v),
                ),
                _navTile(
                  label: 'Preferred transport',
                  value: _transportLabel(settings.preferredTransport),
                  onTap: () => _pickTransport(context, ref, settings),
                ),
                _navTile(
                  label: 'Server endpoints',
                  value: _endpointHostLabel(endpoints.rendezvousUrl),
                  onTap: () => _editServerEndpoints(context, ref, endpoints),
                ),
              ],
            ),
            _section(
              icon: Icons.shield_outlined,
              title: 'SECURITY',
              children: [
                _navTile(
                  label: 'Trust Center',
                  value: 'E2EE, identity, transport',
                  onTap: () => context.push('/trust'),
                ),
                _toggleTile(
                  label: 'Biometric unlock',
                  subtitle: 'Use fingerprint or face to unlock the app.',
                  value: settings.biometricUnlock,
                  onChanged: (v) =>
                      ref.read(settingsProvider.notifier).setBiometricUnlock(v),
                ),
                _navTile(
                  label: 'Session lock timeout',
                  value: _timeoutLabel(settings.sessionLockMinutes),
                  onTap: () => _pickTimeout(context, ref, settings),
                ),
                _toggleTile(
                  label: 'Clipboard sync',
                  subtitle: 'Allow clipboard sharing in sessions.',
                  value: settings.clipboardSync,
                  onChanged: (v) =>
                      ref.read(settingsProvider.notifier).setClipboardSync(v),
                ),
                _toggleTile(
                  label: 'Audit logging',
                  subtitle: 'Record connection and auth events.',
                  value: settings.auditLogging,
                  onChanged: (v) =>
                      ref.read(settingsProvider.notifier).setAuditLogging(v),
                ),
                _toggleTile(
                  label: 'File transfer',
                  subtitle: 'Send and receive files over the secure channel.',
                  value: settings.fileTransferEnabled,
                  onChanged: (v) => ref
                      .read(settingsProvider.notifier)
                      .setFileTransferEnabled(v),
                ),
                _toggleTile(
                  label: 'Host audio',
                  subtitle: 'Stream host system audio with video.',
                  value: settings.audioStreamingEnabled,
                  onChanged: (v) => ref
                      .read(settingsProvider.notifier)
                      .setAudioStreamingEnabled(v),
                ),
                _toggleTile(
                  label: 'Telemetry',
                  subtitle: 'Share privacy-safe diagnostics only.',
                  value: settings.telemetryEnabled,
                  onChanged: (v) => ref
                      .read(settingsProvider.notifier)
                      .setTelemetryEnabled(v),
                ),
                _navTile(
                  label: 'Copilot model',
                  value: settings.copilotModelEndpoint.isEmpty
                      ? 'Device default'
                      : _endpointHostLabel(settings.copilotModelEndpoint),
                  onTap: () => _editCopilotEndpoint(context, ref, settings),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }

  Widget _securityHeader(String fingerprint) {
    return Container(
      margin: const EdgeInsets.all(16),
      padding: const EdgeInsets.all(16),
      decoration: BoxDecoration(
        color: NexusTheme.surface,
        borderRadius: BorderRadius.circular(16),
        border: Border.all(color: NexusTheme.border),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Container(
                padding: const EdgeInsets.all(10),
                decoration: BoxDecoration(
                  color: NexusTheme.success.withValues(alpha: 0.15),
                  borderRadius: BorderRadius.circular(12),
                ),
                child: const Icon(Icons.shield, color: NexusTheme.success),
              ),
              const SizedBox(width: 12),
              const Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text('Security',
                        style: TextStyle(
                            fontWeight: FontWeight.w600,
                            fontSize: 16,
                            color: NexusTheme.textPrimary)),
                    Text('E2EE Active',
                        style:
                            TextStyle(color: NexusTheme.success, fontSize: 13)),
                  ],
                ),
              ),
              Container(
                padding:
                    const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
                decoration: BoxDecoration(
                  color: NexusTheme.success.withValues(alpha: 0.15),
                  borderRadius: BorderRadius.circular(20),
                  border: Border.all(
                      color: NexusTheme.success.withValues(alpha: 0.4)),
                ),
                child: const Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(Icons.circle, size: 8, color: NexusTheme.success),
                    SizedBox(width: 4),
                    Text('SECURE',
                        style: TextStyle(
                            color: NexusTheme.success,
                            fontSize: 11,
                            fontWeight: FontWeight.bold)),
                  ],
                ),
              ),
            ],
          ),
          const SizedBox(height: 16),
          InkWell(
            onTap: () {},
            borderRadius: BorderRadius.circular(8),
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 4),
              child: Row(
                children: [
                  const Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text('Key fingerprint',
                            style: TextStyle(
                                fontSize: 12, color: NexusTheme.textSecondary)),
                        SizedBox(height: 4),
                        Text(
                          '4A:7F:2B:9C:D1:E8:F3:05:6A:7B:8C:9D:AE:BF:C0:D1:E2:F3:04',
                          style: TextStyle(
                              fontSize: 12,
                              fontFamily: 'monospace',
                              color: NexusTheme.textPrimary),
                          overflow: TextOverflow.ellipsis,
                        ),
                      ],
                    ),
                  ),
                  IconButton(
                    icon: const Icon(Icons.copy, size: 18),
                    color: NexusTheme.textSecondary,
                    onPressed: () {
                      Clipboard.setData(ClipboardData(text: fingerprint));
                    },
                  ),
                  const Icon(Icons.chevron_right,
                      color: NexusTheme.textSecondary),
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _section({
    required IconData icon,
    required String title,
    required List<Widget> children,
  }) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Icon(icon, size: 16, color: NexusTheme.primary),
              const SizedBox(width: 6),
              Text(
                title,
                style: const TextStyle(
                  fontSize: 12,
                  fontWeight: FontWeight.bold,
                  color: NexusTheme.primary,
                  letterSpacing: 1,
                ),
              ),
            ],
          ),
          const SizedBox(height: 8),
          Container(
            decoration: BoxDecoration(
              color: NexusTheme.surface,
              borderRadius: BorderRadius.circular(16),
              border: Border.all(color: NexusTheme.border),
            ),
            child: Column(children: children),
          ),
        ],
      ),
    );
  }

  Widget _scalingModeControl(WidgetRef ref, AppSettings settings) {
    return Padding(
      padding: const EdgeInsets.all(16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          const Text('Scaling mode',
              style: TextStyle(
                  color: NexusTheme.textPrimary, fontWeight: FontWeight.w500)),
          const SizedBox(height: 12),
          SegmentedButton<String>(
            segments: const [
              ButtonSegment(
                  value: 'fit',
                  label: Text('Fit'),
                  icon: Icon(Icons.fit_screen, size: 16)),
              ButtonSegment(
                  value: 'readable',
                  label: Text('Readable'),
                  icon: Icon(Icons.text_fields, size: 16)),
              ButtonSegment(
                  value: 'pixel',
                  label: Text('Pixel'),
                  icon: Icon(Icons.grid_4x4, size: 16)),
            ],
            selected: {settings.scalingMode},
            onSelectionChanged: (s) =>
                ref.read(settingsProvider.notifier).setScalingMode(s.first),
          ),
        ],
      ),
    );
  }

  Widget _navTile({
    required String label,
    required String value,
    required VoidCallback onTap,
  }) {
    return ListTile(
      title: Text(label, style: const TextStyle(color: NexusTheme.textPrimary)),
      trailing: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(value, style: const TextStyle(color: NexusTheme.textSecondary)),
          const Icon(Icons.chevron_right, color: NexusTheme.textSecondary),
        ],
      ),
      onTap: onTap,
    );
  }

  Widget _toggleTile({
    required String label,
    required String subtitle,
    required bool value,
    required ValueChanged<bool> onChanged,
  }) {
    return SwitchListTile(
      title: Text(label, style: const TextStyle(color: NexusTheme.textPrimary)),
      subtitle: Text(subtitle,
          style:
              const TextStyle(color: NexusTheme.textSecondary, fontSize: 12)),
      value: value,
      onChanged: onChanged,
    );
  }

  Widget _sliderTile({
    required String label,
    required double value,
    required String display,
    required ValueChanged<double> onChanged,
    double min = 0,
    double max = 100,
  }) {
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 12, 16, 8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Expanded(
                  child: Text(label,
                      style: const TextStyle(color: NexusTheme.textPrimary))),
              Text(display,
                  style: const TextStyle(color: NexusTheme.textSecondary)),
            ],
          ),
          Slider(
              value: value.clamp(min, max),
              min: min,
              max: max,
              onChanged: onChanged),
        ],
      ),
    );
  }

  String _colorDepthLabel(String v) => switch (v) {
        'high' => 'High (32-bit)',
        'medium' => 'Medium (16-bit)',
        _ => 'Low (8-bit)',
      };

  String _transportLabel(String v) => switch (v) {
        'p2p' => 'P2P only',
        'relay' => 'Relay only',
        _ => 'Auto (P2P first)',
      };

  String _timeoutLabel(int minutes) =>
      minutes == 0 ? 'Never' : 'After $minutes minutes of inactivity';

  String _endpointHostLabel(String url) {
    final uri = Uri.tryParse(url);
    if (uri == null || uri.host.isEmpty) return 'Configure';
    return uri.hasPort ? '${uri.host}:${uri.port}' : uri.host;
  }

  void _pickColorDepth(BuildContext context, WidgetRef ref, AppSettings s) {
    _showPicker(
        context,
        'Color depth',
        [
          ('high', 'High (32-bit)'),
          ('medium', 'Medium (16-bit)'),
          ('low', 'Low (8-bit)'),
        ],
        s.colorDepth,
        (v) => ref.read(settingsProvider.notifier).setColorDepth(v));
  }

  String _streamResolutionLabel(String v) => switch (v) {
        'low' => 'Low (640p)',
        'high' => 'High (smooth 60)',
        'ultra' => 'Ultra (1280p)',
        _ => 'Balanced (960p)',
      };

  void _pickStreamResolution(
      BuildContext context, WidgetRef ref, AppSettings s) {
    _showPicker(
        context,
        'Stream resolution',
        [
          ('low', 'Low (640p) — less data'),
          ('balanced', 'Balanced (960p)'),
          ('high', 'High (smooth 60)'),
          ('ultra', 'Ultra (1280p sharp)'),
        ],
        s.streamResolution,
        (v) => ref.read(settingsProvider.notifier).setStreamResolution(v));
  }

  void _pickFps(BuildContext context, WidgetRef ref, AppSettings s) {
    _showPicker(
        context,
        'Frame rate',
        [
          ('30', '30 FPS'),
          ('60', '60 FPS'),
          ('120', '120 FPS'),
        ],
        '${s.targetFps}',
        (v) => ref.read(settingsProvider.notifier).setTargetFps(int.parse(v)));
  }

  void _pickTransport(BuildContext context, WidgetRef ref, AppSettings s) {
    _showPicker(
        context,
        'Preferred transport',
        [
          ('auto', 'Auto (P2P first)'),
          ('p2p', 'P2P only'),
          ('relay', 'Relay only'),
        ],
        s.preferredTransport,
        (v) => ref.read(settingsProvider.notifier).setPreferredTransport(v));
  }

  void _pickTimeout(BuildContext context, WidgetRef ref, AppSettings s) {
    _showPicker(
        context,
        'Session lock timeout',
        [
          ('1', 'After 1 minute'),
          ('5', 'After 5 minutes'),
          ('15', 'After 15 minutes'),
          ('0', 'Never'),
        ],
        '${s.sessionLockMinutes}',
        (v) => ref
            .read(settingsProvider.notifier)
            .setSessionLockMinutes(int.parse(v)));
  }

  void _editServerEndpoints(
    BuildContext context,
    WidgetRef ref,
    ServerEndpoints endpoints,
  ) {
    final rendezvousController =
        TextEditingController(text: endpoints.rendezvousUrl);
    final relayController = TextEditingController(text: endpoints.relayUrl);

    showNexusSheet<void>(
      context: context,
      isScrollControlled: true,
      builder: (sheetContext) {
        return Padding(
          padding: EdgeInsets.only(
            left: 16,
            right: 16,
            top: 16,
            bottom: MediaQuery.of(sheetContext).viewInsets.bottom + 16,
          ),
          child: SafeArea(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                const Text(
                  'Server endpoints',
                  style: TextStyle(
                    fontSize: 18,
                    fontWeight: FontWeight.bold,
                    color: NexusTheme.textPrimary,
                  ),
                ),
                const SizedBox(height: 16),
                TextField(
                  controller: rendezvousController,
                  keyboardType: TextInputType.url,
                  autocorrect: false,
                  enableSuggestions: false,
                  style: const TextStyle(color: NexusTheme.textPrimary),
                  decoration: const InputDecoration(
                    labelText: 'Rendezvous URL',
                    hintText: 'http://10.95.160.3:18080',
                  ),
                ),
                const SizedBox(height: 12),
                TextField(
                  controller: relayController,
                  keyboardType: TextInputType.url,
                  autocorrect: false,
                  enableSuggestions: false,
                  style: const TextStyle(color: NexusTheme.textPrimary),
                  decoration: const InputDecoration(
                    labelText: 'Relay URL',
                    hintText: 'http://10.95.160.3:18081',
                  ),
                ),
                const SizedBox(height: 16),
                Row(
                  children: [
                    TextButton.icon(
                      onPressed: () {
                        final defaults = ServerEndpoints.defaults();
                        rendezvousController.text = defaults.rendezvousUrl;
                        relayController.text = defaults.relayUrl;
                      },
                      icon: const Icon(Icons.restart_alt),
                      label: const Text('Defaults'),
                    ),
                    const Spacer(),
                    FilledButton.icon(
                      icon: const Icon(Icons.save),
                      label: const Text('Save'),
                      onPressed: () async {
                        final rendezvous = rendezvousController.text.trim();
                        final relay = relayController.text.trim();
                        if (!_validServerUrl(rendezvous) ||
                            !_validServerUrl(relay)) {
                          ScaffoldMessenger.of(sheetContext).showSnackBar(
                            const SnackBar(
                              content: Text(
                                'Use full http:// or https:// URLs with ports.',
                              ),
                            ),
                          );
                          return;
                        }
                        await ref
                            .read(serverEndpointsProvider.notifier)
                            .updateEndpoints(
                              rendezvousUrl: rendezvous,
                              relayUrl: relay,
                            );
                        if (sheetContext.mounted) {
                          Navigator.pop(sheetContext);
                        }
                        if (context.mounted) {
                          ScaffoldMessenger.of(context).showSnackBar(
                            const SnackBar(
                              content: Text('Server endpoints updated'),
                            ),
                          );
                        }
                      },
                    ),
                  ],
                ),
              ],
            ),
          ),
        );
      },
    ).whenComplete(() {
      rendezvousController.dispose();
      relayController.dispose();
    });
  }

  bool _validServerUrl(String value) {
    final uri = Uri.tryParse(value);
    return uri != null &&
        uri.hasScheme &&
        (uri.scheme == 'http' || uri.scheme == 'https') &&
        uri.host.isNotEmpty &&
        uri.hasPort;
  }

  void _editCopilotEndpoint(
    BuildContext context,
    WidgetRef ref,
    AppSettings settings,
  ) {
    final controller =
        TextEditingController(text: settings.copilotModelEndpoint);
    showNexusSheet<void>(
      context: context,
      isScrollControlled: true,
      builder: (sheetContext) => Padding(
        padding: EdgeInsets.only(
          left: 16,
          right: 16,
          top: 16,
          bottom: MediaQuery.of(sheetContext).viewInsets.bottom + 16,
        ),
        child: SafeArea(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              const Text(
                'Copilot model endpoint',
                style: TextStyle(
                  fontSize: 18,
                  fontWeight: FontWeight.bold,
                  color: NexusTheme.textPrimary,
                ),
              ),
              const SizedBox(height: 16),
              TextField(
                controller: controller,
                keyboardType: TextInputType.url,
                autocorrect: false,
                enableSuggestions: false,
                style: const TextStyle(color: NexusTheme.textPrimary),
                decoration: const InputDecoration(
                  labelText: 'Local or hosted endpoint',
                  hintText: 'http://127.0.0.1:11434',
                ),
              ),
              const SizedBox(height: 16),
              FilledButton.icon(
                icon: const Icon(Icons.save),
                label: const Text('Save'),
                onPressed: () async {
                  await ref
                      .read(settingsProvider.notifier)
                      .setCopilotModelEndpoint(controller.text.trim());
                  if (sheetContext.mounted) Navigator.pop(sheetContext);
                },
              ),
            ],
          ),
        ),
      ),
    ).whenComplete(controller.dispose);
  }

  void _showPicker(
    BuildContext context,
    String title,
    List<(String, String)> options,
    String current,
    ValueChanged<String> onSelect,
  ) {
    showNexusSheet(
      context: context,
      builder: (ctx) => SafeArea(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Padding(
              padding: const EdgeInsets.all(16),
              child: Text(title,
                  style: const TextStyle(
                      fontSize: 18,
                      fontWeight: FontWeight.bold,
                      color: NexusTheme.textPrimary)),
            ),
            ...options.map((opt) => ListTile(
                  title: Text(opt.$2),
                  trailing: current == opt.$1
                      ? const Icon(Icons.check, color: NexusTheme.primary)
                      : null,
                  onTap: () {
                    onSelect(opt.$1);
                    Navigator.pop(ctx);
                  },
                )),
          ],
        ),
      ),
    );
  }
}

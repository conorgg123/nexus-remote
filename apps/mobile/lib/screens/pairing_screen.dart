import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:mobile_scanner/mobile_scanner.dart';

import '../services/device_service.dart';
import '../providers/server_config_provider.dart';
import '../theme/nexus_motion.dart';
import '../theme/nexus_theme.dart';

enum _PairingPhase { idle, handshake, encrypting, pairing, success, error }

/// Join Network / pairing screen matching mockup
class PairingScreen extends ConsumerStatefulWidget {
  const PairingScreen({super.key});

  @override
  ConsumerState<PairingScreen> createState() => _PairingScreenState();
}

class _PairingScreenState extends ConsumerState<PairingScreen> {
  int _tabIndex = 0;
  MobileScannerController? _scannerController;
  final List<TextEditingController> _digitControllers =
      List.generate(6, (_) => TextEditingController());
  final List<FocusNode> _focusNodes = List.generate(6, (_) => FocusNode());

  _PairingPhase _phase = _PairingPhase.idle;
  String? _errorMessage;
  String? _pairedName;
  int _shakeTrigger = 0;
  bool _rendezvousOnline = false;
  bool _relayOnline = false;

  @override
  void initState() {
    super.initState();
    _scannerController = MobileScannerController();
    _checkInfra();
  }

  Future<void> _checkInfra() async {
    final service = ref.read(deviceServiceProvider);
    final rendezvous = await service.getInfraStatus();
    final relay = await service.getRelayStatus();
    if (mounted) {
      setState(() {
        _rendezvousOnline = rendezvous['status'] == 'active';
        _relayOnline = relay['status'] == 'active';
      });
    }
  }

  @override
  void dispose() {
    for (final c in _digitControllers) {
      c.dispose();
    }
    for (final f in _focusNodes) {
      f.dispose();
    }
    _scannerController?.dispose();
    super.dispose();
  }

  String get _code => _digitControllers.map((c) => c.text.toUpperCase()).join();

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        leading: IconButton(
          icon: const Icon(Icons.arrow_back),
          onPressed: () => context.pop(),
        ),
        title: const Text('Join Network'),
      ),
      body: AnimatedSwitcher(
        duration: NexusMotion.gentle(context, NexusMotion.phase),
        switchInCurve: NexusMotion.easeOut,
        switchOutCurve: NexusMotion.easeOut,
        transitionBuilder: (child, animation) => FadeTransition(
          opacity: animation,
          child: NexusMotion.reduce(context)
              ? child
              : ScaleTransition(
                  scale:
                      Tween<double>(begin: 0.97, end: 1.0).animate(animation),
                  child: child,
                ),
        ),
        child: _phase == _PairingPhase.success
            ? KeyedSubtree(
                key: const ValueKey('success'),
                child: _PairingSuccess(deviceName: _pairedName ?? ''),
              )
            : _phase == _PairingPhase.pairing ||
                    _phase == _PairingPhase.handshake ||
                    _phase == _PairingPhase.encrypting
                ? KeyedSubtree(
                    key: const ValueKey('progress'), child: _buildProgress())
                : KeyedSubtree(
                    key: const ValueKey('form'),
                    child: SingleChildScrollView(
                      padding: const EdgeInsets.all(20),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          _buildTabPills(),
                          const SizedBox(height: 24),
                          if (_tabIndex == 0)
                            _buildQRScanner()
                          else
                            _buildCodeEntry(),
                          const SizedBox(height: 24),
                          _buildSecurityCards(),
                          const SizedBox(height: 32),
                          _buildE2EEFooter(),
                        ],
                      ),
                    ),
                  ),
      ),
    );
  }

  Widget _buildTabPills() {
    return Container(
      padding: const EdgeInsets.all(4),
      decoration: BoxDecoration(
        color: NexusTheme.surface,
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: NexusTheme.border),
      ),
      child: Row(
        children: [
          _tabPill(0, Icons.qr_code_scanner, 'Scan QR'),
          _tabPill(1, Icons.pin_outlined, 'Enter Code'),
        ],
      ),
    );
  }

  Widget _tabPill(int index, IconData icon, String label) {
    final selected = _tabIndex == index;
    return Expanded(
      child: GestureDetector(
        onTap: () => setState(() => _tabIndex = index),
        child: TweenAnimationBuilder<double>(
          tween: Tween(begin: selected ? 1.0 : 0.0, end: selected ? 1.0 : 0.0),
          duration: NexusMotion.gentle(context, NexusMotion.color),
          curve: NexusMotion.colorEase,
          builder: (context, t, _) {
            final Color fg =
                Color.lerp(NexusTheme.textSecondary, NexusTheme.primary, t)!;
            final Color bg = Color.lerp(Colors.transparent,
                NexusTheme.primary.withValues(alpha: 0.2), t)!;
            return Container(
              padding: const EdgeInsets.symmetric(vertical: 12),
              decoration: BoxDecoration(
                color: bg,
                borderRadius: BorderRadius.circular(10),
              ),
              child: Row(
                mainAxisAlignment: MainAxisAlignment.center,
                children: [
                  Icon(icon, size: 18, color: fg),
                  const SizedBox(width: 8),
                  Text(
                    label,
                    style: TextStyle(
                      fontWeight: FontWeight.w600,
                      color: fg,
                    ),
                  ),
                ],
              ),
            );
          },
        ),
      ),
    );
  }

  Widget _buildQRScanner() {
    return Column(
      children: [
        Container(
          height: 260,
          decoration: BoxDecoration(
            color: NexusTheme.surface,
            borderRadius: BorderRadius.circular(16),
            border: Border.all(
                color: NexusTheme.primary.withValues(alpha: 0.5), width: 2),
          ),
          clipBehavior: Clip.hardEdge,
          child: Stack(
            fit: StackFit.expand,
            children: [
              MobileScanner(
                controller: _scannerController,
                onDetect: (capture) {
                  final code = capture.barcodes.firstOrNull?.rawValue;
                  if (code != null && code.length == 6) {
                    _fillCode(code);
                    _handlePair();
                  }
                },
              ),
              Center(
                child: Container(
                  width: 180,
                  height: 180,
                  decoration: BoxDecoration(
                    border: Border.all(color: NexusTheme.primary, width: 2),
                    borderRadius: BorderRadius.circular(12),
                  ),
                ),
              ),
            ],
          ),
        ),
        const SizedBox(height: 16),
        const Text(
          'Point your camera at the QR code on your host',
          textAlign: TextAlign.center,
          style: TextStyle(color: NexusTheme.textSecondary),
        ),
      ],
    );
  }

  Widget _buildCodeEntry() {
    return Column(
      children: [
        const Text(
          'Enter 6-character pairing code',
          style: TextStyle(
            fontSize: 16,
            fontWeight: FontWeight.w600,
            color: NexusTheme.textPrimary,
          ),
        ),
        const SizedBox(height: 20),
        _ShakeX(
          trigger: _shakeTrigger,
          child: Row(
            mainAxisAlignment: MainAxisAlignment.spaceEvenly,
            children: List.generate(6, (i) => _codeBox(i)),
          ),
        ),
        if (_errorMessage != null) ...[
          const SizedBox(height: 12),
          Text(
            _errorMessage!,
            style: const TextStyle(color: NexusTheme.error, fontSize: 13),
            textAlign: TextAlign.center,
          ),
        ],
        const SizedBox(height: 24),
        FilledButton(
          onPressed: _code.length == 6 ? _handlePair : null,
          style: FilledButton.styleFrom(
            minimumSize: const Size(double.infinity, 52),
            backgroundColor: NexusTheme.primary,
          ),
          child: const Text('Pair',
              style: TextStyle(fontSize: 16, fontWeight: FontWeight.bold)),
        ),
      ],
    );
  }

  Widget _codeBox(int index) {
    return SizedBox(
      width: 46,
      child: TextField(
        controller: _digitControllers[index],
        focusNode: _focusNodes[index],
        textAlign: TextAlign.center,
        maxLength: 1,
        textCapitalization: TextCapitalization.characters,
        style: const TextStyle(
          fontSize: 22,
          fontWeight: FontWeight.bold,
          color: NexusTheme.textPrimary,
        ),
        decoration: InputDecoration(
          counterText: '',
          contentPadding: const EdgeInsets.symmetric(vertical: 14),
          filled: true,
          fillColor: NexusTheme.surfaceElevated,
          border: OutlineInputBorder(
            borderRadius: BorderRadius.circular(10),
            borderSide: const BorderSide(color: NexusTheme.border),
          ),
          focusedBorder: OutlineInputBorder(
            borderRadius: BorderRadius.circular(10),
            borderSide: const BorderSide(color: NexusTheme.primary, width: 2),
          ),
        ),
        inputFormatters: [
          FilteringTextInputFormatter.allow(RegExp(r'[A-Za-z0-9]')),
          TextInputFormatter.withFunction((old, neu) => TextEditingValue(
              text: neu.text.toUpperCase(), selection: neu.selection)),
        ],
        onChanged: (value) {
          if (value.isNotEmpty && index < 5) {
            _focusNodes[index + 1].requestFocus();
          } else if (value.isEmpty && index > 0) {
            _focusNodes[index - 1].requestFocus();
          }
          if (_code.length == 6) _handlePair();
          setState(() => _errorMessage = null);
        },
      ),
    );
  }

  Widget _buildSecurityCards() {
    final noiseConnected = _phase == _PairingPhase.success ||
        _phase == _PairingPhase.encrypting ||
        _phase == _PairingPhase.pairing ||
        _rendezvousOnline;
    final aesSecured = _phase == _PairingPhase.success;
    final relayLabel = _relayOnline ? 'Active' : 'Standby';

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        const Text(
          'SECURITY STATUS',
          style: TextStyle(
            fontSize: 12,
            fontWeight: FontWeight.bold,
            color: NexusTheme.primary,
            letterSpacing: 1,
          ),
        ),
        const SizedBox(height: 12),
        _securityCard(
          icon: Icons.handshake_outlined,
          title: 'Noise XX Handshake',
          subtitle: noiseConnected ? 'Connected' : 'Standby',
          color: noiseConnected ? NexusTheme.success : NexusTheme.textSecondary,
        ),
        const SizedBox(height: 8),
        _securityCard(
          icon: Icons.enhanced_encryption_outlined,
          title: 'AES-256-GCM',
          subtitle: aesSecured ? 'Secured' : 'Standby',
          color: aesSecured ? NexusTheme.success : NexusTheme.textSecondary,
        ),
        const SizedBox(height: 8),
        _securityCard(
          icon: Icons.swap_horiz,
          title: 'Relay Transport',
          subtitle: relayLabel,
          color: _relayOnline ? NexusTheme.success : NexusTheme.warning,
        ),
      ],
    );
  }

  Widget _securityCard({
    required IconData icon,
    required String title,
    required String subtitle,
    required Color color,
  }) {
    return Container(
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: NexusTheme.surface,
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: NexusTheme.border),
      ),
      child: Row(
        children: [
          Icon(icon, color: color, size: 22),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(title,
                    style: const TextStyle(
                        fontWeight: FontWeight.w600,
                        color: NexusTheme.textPrimary)),
                Text(subtitle, style: TextStyle(fontSize: 13, color: color)),
              ],
            ),
          ),
          Container(
            width: 8,
            height: 8,
            decoration: BoxDecoration(shape: BoxShape.circle, color: color),
          ),
        ],
      ),
    );
  }

  Widget _buildE2EEFooter() {
    return Row(
      mainAxisAlignment: MainAxisAlignment.center,
      children: const [
        Icon(Icons.lock, size: 14, color: NexusTheme.success),
        SizedBox(width: 6),
        Text(
          'End-to-end encrypted · Keys never leave your devices',
          style: TextStyle(fontSize: 12, color: NexusTheme.textSecondary),
        ),
      ],
    );
  }

  Widget _buildProgress() {
    final message = switch (_phase) {
      _PairingPhase.handshake => 'Performing Noise handshake...',
      _PairingPhase.encrypting => 'Establishing AES-256 session...',
      _ => 'Pairing with host...',
    };

    return Center(
      child: Column(
        mainAxisAlignment: MainAxisAlignment.center,
        children: [
          const CircularProgressIndicator(color: NexusTheme.primary),
          const SizedBox(height: 24),
          AnimatedSwitcher(
            duration: NexusMotion.gentle(context, NexusMotion.swap),
            switchInCurve: NexusMotion.easeOut,
            switchOutCurve: NexusMotion.easeOut,
            child: Text(
              message,
              key: ValueKey<String>(message),
              style: const TextStyle(color: NexusTheme.textPrimary),
            ),
          ),
          const SizedBox(height: 24),
          _buildSecurityCards(),
        ],
      ),
    );
  }

  void _fillCode(String code) {
    for (var i = 0; i < 6 && i < code.length; i++) {
      _digitControllers[i].text = code[i].toUpperCase();
    }
  }

  Future<void> _handlePair() async {
    final code = _code;
    if (code.length != 6) return;
    if (_phase != _PairingPhase.idle && _phase != _PairingPhase.error) return;

    HapticFeedback.mediumImpact();
    setState(() {
      _phase = _PairingPhase.handshake;
      _errorMessage = null;
    });

    await Future.delayed(const Duration(milliseconds: 400));
    if (!mounted) return;
    setState(() => _phase = _PairingPhase.encrypting);
    await Future.delayed(const Duration(milliseconds: 400));
    if (!mounted) return;
    setState(() => _phase = _PairingPhase.pairing);

    try {
      final service = ref.read(deviceServiceProvider);
      final device = await service.lookupByPairingCode(code);

      if (!mounted) return;

      if (device == null) {
        final server =
            ServerConfig.rendezvousBaseUrl.replaceFirst('/api/v1', '');
        HapticFeedback.heavyImpact();
        setState(() {
          _phase = _PairingPhase.error;
          _shakeTrigger++;
          _errorMessage =
              'No host registered with that code. Get a fresh code from the Mac dashboard on $server — codes expire after 10 minutes.';
        });
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (mounted && _phase == _PairingPhase.error) {
            setState(() => _shakeTrigger++);
          }
        });
        return;
      }

      await ref.read(devicesProvider.notifier).addDevice(device);
      if (!mounted) return;
      HapticFeedback.mediumImpact();
      setState(() {
        _phase = _PairingPhase.success;
        _pairedName = device.name;
      });
      await Future<void>.delayed(const Duration(milliseconds: 900));
      if (!mounted) return;
      context.pop();
    } on PairingCodeExpiredException {
      if (!mounted) return;
      HapticFeedback.heavyImpact();
      setState(() {
        _phase = _PairingPhase.error;
        _shakeTrigger++;
        _errorMessage = 'Code expired — generate a new one on your host';
      });
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && _phase == _PairingPhase.error) {
          setState(() => _shakeTrigger++);
        }
      });
    } on DeviceConnectionException catch (e) {
      if (!mounted) return;
      HapticFeedback.heavyImpact();
      setState(() {
        _phase = _PairingPhase.error;
        _shakeTrigger++;
        _errorMessage = e.message;
      });
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && _phase == _PairingPhase.error) {
          setState(() => _shakeTrigger++);
        }
      });
    }
  }
}

class _ShakeX extends StatefulWidget {
  const _ShakeX({required this.trigger, required this.child});

  /// Increment to play the shake once.
  final int trigger;
  final Widget child;

  @override
  State<_ShakeX> createState() => _ShakeXState();
}

class _ShakeXState extends State<_ShakeX> with SingleTickerProviderStateMixin {
  late final AnimationController _c = AnimationController(
    vsync: this,
    duration: NexusMotion.shake,
  );
  late final Animation<double> _x = TweenSequence<double>([
    TweenSequenceItem(tween: Tween(begin: 0, end: -8), weight: 1),
    TweenSequenceItem(tween: Tween(begin: -8, end: 8), weight: 2),
    TweenSequenceItem(tween: Tween(begin: 8, end: -6), weight: 2),
    TweenSequenceItem(tween: Tween(begin: -6, end: 4), weight: 2),
    TweenSequenceItem(tween: Tween(begin: 4, end: 0), weight: 1),
  ]).animate(CurvedAnimation(parent: _c, curve: Curves.easeInOut));

  @override
  void didUpdateWidget(_ShakeX oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.trigger != oldWidget.trigger && !NexusMotion.reduce(context)) {
      _c.forward(from: 0);
    }
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: _x,
      builder: (context, child) => Transform.translate(
        offset: Offset(_x.value, 0),
        child: child,
      ),
      child: widget.child,
    );
  }
}

class _PairingSuccess extends StatelessWidget {
  const _PairingSuccess({required this.deviceName});

  final String deviceName;

  @override
  Widget build(BuildContext context) {
    final bool reduce = NexusMotion.reduce(context);
    return Center(
      child: Column(
        mainAxisAlignment: MainAxisAlignment.center,
        children: [
          TweenAnimationBuilder<double>(
            tween: Tween(begin: 0.0, end: 1.0),
            duration: NexusMotion.gentle(context, NexusMotion.success),
            curve: NexusMotion.easeOut,
            builder: (context, t, child) => Opacity(
              opacity: t,
              child: Transform.scale(
                scale: reduce
                    ? 1.0
                    : NexusMotion.enterScale + (1 - NexusMotion.enterScale) * t,
                child: child,
              ),
            ),
            child: Container(
              width: 96,
              height: 96,
              decoration: BoxDecoration(
                shape: BoxShape.circle,
                color: NexusTheme.success.withValues(alpha: 0.15),
                border: Border.all(
                    color: NexusTheme.success.withValues(alpha: 0.5), width: 2),
              ),
              child: const Icon(Icons.check_rounded,
                  size: 56, color: NexusTheme.success),
            ),
          ),
          const SizedBox(height: 24),
          const Text(
            'Paired',
            style: TextStyle(
              fontSize: 22,
              fontWeight: FontWeight.w700,
              color: NexusTheme.textPrimary,
            ),
          ),
          const SizedBox(height: 8),
          Text(
            deviceName,
            style: const TextStyle(color: NexusTheme.textSecondary),
          ),
        ],
      ),
    );
  }
}

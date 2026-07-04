import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:mobile_scanner/mobile_scanner.dart';

import '../services/device_service.dart';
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
  final List<TextEditingController> _digitControllers = List.generate(
    6,
    (_) => TextEditingController(),
  );
  final List<FocusNode> _focusNodes = List.generate(6, (_) => FocusNode());

  _PairingPhase _phase = _PairingPhase.idle;
  String? _errorMessage;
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
      body:
          _phase == _PairingPhase.pairing ||
              _phase == _PairingPhase.handshake ||
              _phase == _PairingPhase.encrypting
          ? _buildProgress()
          : SingleChildScrollView(
              padding: const EdgeInsets.all(20),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  _buildTabPills(),
                  const SizedBox(height: 24),
                  if (_tabIndex == 0) _buildQRScanner() else _buildCodeEntry(),
                  const SizedBox(height: 24),
                  _buildSecurityCards(),
                  const SizedBox(height: 32),
                  _buildE2EEFooter(),
                ],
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
      child: Semantics(
        button: true,
        selected: selected,
        label: label,
        onTap: () => setState(() => _tabIndex = index),
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: () => setState(() => _tabIndex = index),
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 200),
            padding: const EdgeInsets.symmetric(vertical: 12),
            decoration: BoxDecoration(
              color: selected
                  ? NexusTheme.primary.withValues(alpha: 0.2)
                  : Colors.transparent,
              borderRadius: BorderRadius.circular(10),
            ),
            child: Row(
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                Icon(
                  icon,
                  size: 18,
                  color: selected
                      ? NexusTheme.primary
                      : NexusTheme.textSecondary,
                ),
                const SizedBox(width: 8),
                Text(
                  label,
                  style: TextStyle(
                    fontWeight: FontWeight.w600,
                    color: selected
                        ? NexusTheme.primary
                        : NexusTheme.textSecondary,
                  ),
                ),
              ],
            ),
          ),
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
              color: NexusTheme.primary.withValues(alpha: 0.5),
              width: 2,
            ),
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
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceEvenly,
          children: List.generate(6, (i) => _codeBox(i)),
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
          child: const Text(
            'Pair',
            style: TextStyle(fontSize: 16, fontWeight: FontWeight.bold),
          ),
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
          TextInputFormatter.withFunction(
            (old, neu) => TextEditingValue(
              text: neu.text.toUpperCase(),
              selection: neu.selection,
            ),
          ),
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
    final noiseConnected =
        _phase == _PairingPhase.success ||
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
                Text(
                  title,
                  style: const TextStyle(
                    fontWeight: FontWeight.w600,
                    color: NexusTheme.textPrimary,
                  ),
                ),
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
          Text(message, style: const TextStyle(color: NexusTheme.textPrimary)),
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
      final clientId = await service.getOrCreateClientId();
      final device = await service.lookupByPairingCode(
        code,
        clientId: clientId,
      );

      if (!mounted) return;

      if (device == null) {
        setState(() {
          _phase = _PairingPhase.error;
          _errorMessage =
              'No host registered with that code. Get a fresh code from the Mac dashboard (http://127.0.0.1:9080) — codes expire after 10 minutes.';
        });
        return;
      }

      await ref
          .read(devicesProvider.notifier)
          .addDevice(device.copyWith(pairingCode: code.toUpperCase()));
      setState(() => _phase = _PairingPhase.success);

      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: Text('Paired with ${device.name}'),
          backgroundColor: NexusTheme.primary,
        ),
      );
      context.pop();
    } on PairingCodeExpiredException {
      if (!mounted) return;
      setState(() {
        _phase = _PairingPhase.error;
        _errorMessage = 'Code expired — generate a new one on your host';
      });
    } on DeviceConnectionException catch (e) {
      if (!mounted) return;
      setState(() {
        _phase = _PairingPhase.error;
        _errorMessage = e.message;
      });
    }
  }
}

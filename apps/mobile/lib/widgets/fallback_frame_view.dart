import 'dart:async';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';

import '../theme/nexus_theme.dart';

typedef FallbackFrameDecodeError = void Function(int sequence, String error);

class FallbackFrameView extends StatefulWidget {
  final int sequence;
  final Uint8List bytes;
  final BoxFit fit;
  final ValueChanged<int> onDecoded;
  final FallbackFrameDecodeError onDecodeError;

  const FallbackFrameView({
    super.key,
    required this.sequence,
    required this.bytes,
    required this.fit,
    required this.onDecoded,
    required this.onDecodeError,
  });

  @override
  State<FallbackFrameView> createState() => _FallbackFrameViewState();
}

class _FallbackFrameViewState extends State<FallbackFrameView> {
  ui.Image? _decodedImage;
  int? _decodedSequence;
  int? _pendingSequence;
  Uint8List? _pendingBytes;
  bool _decodeInFlight = false;
  int? _lastReportedDecoded;
  int? _lastReportedError;

  @override
  void initState() {
    super.initState();
    _queueDecode(widget.sequence, widget.bytes);
  }

  @override
  void didUpdateWidget(covariant FallbackFrameView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.sequence == widget.sequence &&
        identical(oldWidget.bytes, widget.bytes)) {
      return;
    }

    _queueDecode(widget.sequence, widget.bytes);
  }

  @override
  void dispose() {
    _decodedImage?.dispose();
    super.dispose();
  }

  void _queueDecode(int sequence, Uint8List bytes) {
    _pendingSequence = sequence;
    _pendingBytes = bytes;
    if (!_decodeInFlight) {
      unawaited(_decodeQueuedFrames());
    }
  }

  Future<void> _decodeQueuedFrames() async {
    _decodeInFlight = true;
    try {
      while (mounted && _pendingSequence != null && _pendingBytes != null) {
        final sequence = _pendingSequence!;
        final bytes = _pendingBytes!;
        _pendingSequence = null;
        _pendingBytes = null;

        try {
          final codec = await ui.instantiateImageCodec(bytes);
          final decoded = await codec.getNextFrame();
          codec.dispose();
          if (!mounted) {
            decoded.image.dispose();
            return;
          }

          final previous = _decodedImage;
          setState(() {
            _decodedImage = decoded.image;
            _decodedSequence = sequence;
          });
          previous?.dispose();
          _reportDecoded(sequence);
        } catch (error) {
          _reportError(sequence, error);
        }
      }
    } finally {
      _decodeInFlight = false;
      if (mounted && _pendingSequence != null) {
        unawaited(_decodeQueuedFrames());
      }
    }
  }

  void _reportDecoded(int sequence) {
    if (_lastReportedDecoded == sequence) return;
    _lastReportedDecoded = sequence;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      widget.onDecoded(sequence);
    });
  }

  void _reportError(int sequence, Object error) {
    if (_lastReportedError == sequence) return;
    _lastReportedError = sequence;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      widget.onDecodeError(sequence, error.toString());
    });
  }

  @override
  Widget build(BuildContext context) {
    final image = _decodedImage;
    if (image == null) {
      return Center(
        child: Text(
          'Decoding frame #${widget.sequence}',
          style: const TextStyle(
            color: NexusTheme.textSecondary,
            fontSize: 13,
            fontWeight: FontWeight.w700,
          ),
        ),
      );
    }

    return RawImage(
      key: ValueKey('fallback-frame-${_decodedSequence ?? widget.sequence}'),
      image: image,
      fit: widget.fit,
      filterQuality: FilterQuality.medium,
    );
  }
}

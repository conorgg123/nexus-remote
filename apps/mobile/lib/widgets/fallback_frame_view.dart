import 'dart:typed_data';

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
  late MemoryImage _image;
  late int _imageSequence;
  ImageStream? _imageStream;
  ImageStreamListener? _imageListener;
  int? _lastReportedDecoded;
  int? _lastReportedError;

  @override
  void initState() {
    super.initState();
    _imageSequence = widget.sequence;
    _image = MemoryImage(widget.bytes);
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _listenForDecode();
  }

  @override
  void didUpdateWidget(covariant FallbackFrameView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.sequence == widget.sequence &&
        identical(oldWidget.bytes, widget.bytes)) {
      return;
    }

    final previous = _image;
    _imageSequence = widget.sequence;
    _image = MemoryImage(widget.bytes);
    _listenForDecode();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      previous.evict();
    });
  }

  @override
  void dispose() {
    final listener = _imageListener;
    if (listener != null) {
      _imageStream?.removeListener(listener);
    }
    _image.evict();
    super.dispose();
  }

  void _listenForDecode() {
    final listener = _imageListener;
    if (listener != null) {
      _imageStream?.removeListener(listener);
    }

    final sequence = _imageSequence;
    final stream = _image.resolve(createLocalImageConfiguration(context));
    final nextListener = ImageStreamListener(
      (image, synchronousCall) => _reportDecoded(sequence),
      onError: (error, stackTrace) => _reportError(sequence, error),
    );
    _imageStream = stream;
    _imageListener = nextListener;
    stream.addListener(nextListener);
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
    return Image(
      key: ValueKey('fallback-frame-$_imageSequence'),
      image: _image,
      fit: widget.fit,
      gaplessPlayback: true,
      filterQuality: FilterQuality.low,
      frameBuilder: (context, child, frame, wasSynchronouslyLoaded) {
        if (frame != null || wasSynchronouslyLoaded) {
          _reportDecoded(_imageSequence);
        }
        return child;
      },
      errorBuilder: (context, error, stackTrace) {
        _reportError(_imageSequence, error);
        return const Center(
          child: Icon(
            Icons.broken_image_outlined,
            size: 72,
            color: NexusTheme.error,
          ),
        );
      },
    );
  }
}

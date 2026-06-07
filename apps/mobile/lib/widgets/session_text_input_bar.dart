import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../theme/nexus_theme.dart';

/// Native iOS/Android keyboard bar — sends text to the host on submit.
class SessionTextInputBar extends StatefulWidget {
  final ValueChanged<String> onText;
  final VoidCallback onBackspace;
  final VoidCallback onEnter;
  final VoidCallback? onDismiss;

  const SessionTextInputBar({
    super.key,
    required this.onText,
    required this.onBackspace,
    required this.onEnter,
    this.onDismiss,
  });

  @override
  State<SessionTextInputBar> createState() => _SessionTextInputBarState();
}

class _SessionTextInputBarState extends State<SessionTextInputBar> {
  final _controller = TextEditingController();
  final _focusNode = FocusNode();
  String _lastText = '';

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _showKeyboard();
    });
  }

  @override
  void dispose() {
    _controller.dispose();
    _focusNode.dispose();
    super.dispose();
  }

  void _handleChanged(String value) {
    if (value == _lastText) return;
    if (value.startsWith(_lastText)) {
      final inserted = value.substring(_lastText.length);
      if (inserted.isNotEmpty) widget.onText(inserted);
    } else if (_lastText.startsWith(value)) {
      final deleted = _lastText.length - value.length;
      for (var i = 0; i < deleted; i++) {
        widget.onBackspace();
      }
    } else {
      widget.onText(value);
    }
    _lastText = value;
  }

  void _submit() {
    widget.onEnter();
    _controller.clear();
    _lastText = '';
    _showKeyboard();
  }

  void _showKeyboard() {
    if (!mounted) return;
    _focusNode.requestFocus();
    unawaited(SystemChannels.textInput.invokeMethod<void>('TextInput.show'));
  }

  @override
  Widget build(BuildContext context) {
    return Material(
      color: NexusTheme.surface.withValues(alpha: 0.96),
      child: SafeArea(
        top: false,
        child: Padding(
          padding: const EdgeInsets.fromLTRB(12, 8, 8, 8),
          child: Row(
            children: [
              Expanded(
                child: TextField(
                  controller: _controller,
                  focusNode: _focusNode,
                  autocorrect: false,
                  enableSuggestions: false,
                  autofocus: true,
                  keyboardAppearance: Brightness.dark,
                  textInputAction: TextInputAction.send,
                  textCapitalization: TextCapitalization.none,
                  onChanged: _handleChanged,
                  onSubmitted: (_) => _submit(),
                  onTap: _showKeyboard,
                  decoration: InputDecoration(
                    hintText: 'Type to send to host…',
                    filled: true,
                    fillColor: NexusTheme.background,
                    border: OutlineInputBorder(
                      borderRadius: BorderRadius.circular(12),
                      borderSide: const BorderSide(color: NexusTheme.border),
                    ),
                    contentPadding: const EdgeInsets.symmetric(
                      horizontal: 14,
                      vertical: 10,
                    ),
                  ),
                ),
              ),
              IconButton(
                icon: const Icon(Icons.keyboard_return,
                    color: NexusTheme.primary),
                onPressed: _submit,
                tooltip: 'Send Return',
              ),
              if (widget.onDismiss != null)
                IconButton(
                  icon: const Icon(Icons.keyboard_hide),
                  onPressed: widget.onDismiss,
                ),
            ],
          ),
        ),
      ),
    );
  }
}

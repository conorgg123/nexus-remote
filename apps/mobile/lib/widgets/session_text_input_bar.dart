import 'package:flutter/material.dart';

import '../theme/nexus_theme.dart';

/// Native iOS/Android keyboard bar — sends text to the Windows host on submit.
class SessionTextInputBar extends StatefulWidget {
  final ValueChanged<String> onSubmit;
  final VoidCallback? onDismiss;

  const SessionTextInputBar({
    super.key,
    required this.onSubmit,
    this.onDismiss,
  });

  @override
  State<SessionTextInputBar> createState() => _SessionTextInputBarState();
}

class _SessionTextInputBarState extends State<SessionTextInputBar> {
  final _controller = TextEditingController();
  final _focusNode = FocusNode();

  @override
  void dispose() {
    _controller.dispose();
    _focusNode.dispose();
    super.dispose();
  }

  void _submit() {
    final text = _controller.text;
    if (text.isEmpty) return;
    widget.onSubmit(text);
    _controller.clear();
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
                  textInputAction: TextInputAction.send,
                  onSubmitted: (_) => _submit(),
                  decoration: InputDecoration(
                    hintText: 'Type to send to PC…',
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
                icon: const Icon(Icons.send, color: NexusTheme.primary),
                onPressed: _submit,
                tooltip: 'Send to PC',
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

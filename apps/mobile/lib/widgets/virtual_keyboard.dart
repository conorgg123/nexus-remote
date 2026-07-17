// Virtual keyboard overlay
// Tasks 089-092: Virtual keyboard with modifier keys, special keys, dev layout

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../theme/nexus_theme.dart';

class VirtualKeyboard extends StatefulWidget {
  final Function(String key, Map<String, bool> modifiers) onKey;
  final Function(String text) onText;

  const VirtualKeyboard({
    super.key,
    required this.onKey,
    required this.onText,
  });

  @override
  State<VirtualKeyboard> createState() => _VirtualKeyboardState();
}

class _VirtualKeyboardState extends State<VirtualKeyboard> {
  bool _ctrlPressed = false;
  bool _altPressed = false;
  bool _shiftPressed = false;
  bool _metaPressed = false;
  bool _showDevLayout = false;

  Map<String, bool> get _modifiers => {
        'ctrl': _ctrlPressed,
        'alt': _altPressed,
        'shift': _shiftPressed,
        'meta': _metaPressed,
      };

  void _sendKey(String key) {
    HapticFeedback.selectionClick();
    widget.onKey(key, _modifiers);
  }

  void _toggleModifier(String modifier) {
    setState(() {
      switch (modifier) {
        case 'ctrl':
          _ctrlPressed = !_ctrlPressed;
          break;
        case 'alt':
          _altPressed = !_altPressed;
          break;
        case 'shift':
          _shiftPressed = !_shiftPressed;
          break;
        case 'meta':
          _metaPressed = !_metaPressed;
          break;
      }
    });
    HapticFeedback.mediumImpact();
  }

  @override
  Widget build(BuildContext context) {
    return Container(
      margin: const EdgeInsets.symmetric(horizontal: 8),
      padding: const EdgeInsets.all(8),
      decoration: BoxDecoration(
        color: Colors.black.withValues(alpha: 0.9),
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: Colors.white24),
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          // Modifier row (Task 090)
          _buildModifierRow(),
          const SizedBox(height: 8),

          // Layout toggle
          Row(
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              TextButton(
                onPressed: () => setState(() => _showDevLayout = false),
                child: Text(
                  'Standard',
                  style: TextStyle(
                    color: !_showDevLayout
                        ? NexusTheme.primary
                        : NexusTheme.textSecondary,
                  ),
                ),
              ),
              TextButton(
                onPressed: () => setState(() => _showDevLayout = true),
                child: Text(
                  'Developer',
                  style: TextStyle(
                    color: _showDevLayout
                        ? NexusTheme.primary
                        : NexusTheme.textSecondary,
                  ),
                ),
              ),
            ],
          ),
          const SizedBox(height: 8),

          // Main keyboard
          if (_showDevLayout)
            _buildDevKeyboard() // Task 092
          else
            _buildStandardKeyboard(),
        ],
      ),
    );
  }

  // Modifier keys row (Task 090)
  Widget _buildModifierRow() {
    return Row(
      mainAxisAlignment: MainAxisAlignment.spaceEvenly,
      children: [
        _ModifierKey(
          label: 'Ctrl',
          isPressed: _ctrlPressed,
          onPressed: () => _toggleModifier('ctrl'),
        ),
        _ModifierKey(
          label: 'Alt',
          isPressed: _altPressed,
          onPressed: () => _toggleModifier('alt'),
        ),
        _ModifierKey(
          label: 'Shift',
          isPressed: _shiftPressed,
          onPressed: () => _toggleModifier('shift'),
        ),
        _ModifierKey(
          label: '⊞ Win',
          isPressed: _metaPressed,
          onPressed: () => _toggleModifier('meta'),
        ),
      ],
    );
  }

  // Standard keyboard with special keys (Task 091)
  Widget _buildStandardKeyboard() {
    return Column(
      children: [
        _buildQwertyRow('QWERTYUIOP'),
        const SizedBox(height: 6),
        _buildQwertyRow('ASDFGHJKL'),
        const SizedBox(height: 6),
        _buildQwertyRow('ZXCVBNM'),
        const SizedBox(height: 8),
        // Special keys row
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceEvenly,
          children: [
            _KeyButton('Esc', onPressed: () => _sendKey('Escape')),
            _KeyButton('Tab', onPressed: () => _sendKey('Tab')),
            _KeyButton('←', onPressed: () => _sendKey('Left')),
            _KeyButton('↑', onPressed: () => _sendKey('Up')),
            _KeyButton('↓', onPressed: () => _sendKey('Down')),
            _KeyButton('→', onPressed: () => _sendKey('Right')),
            _KeyButton('⌫', onPressed: () => _sendKey('Backspace')),
          ],
        ),
        const SizedBox(height: 8),

        // Function keys row
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceEvenly,
          children: List.generate(
            6,
            (i) => _KeyButton('F${i + 1}',
                onPressed: () => _sendKey('F${i + 1}'), small: true),
          ),
        ),
        const SizedBox(height: 8),

        // More function keys
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceEvenly,
          children: List.generate(
            6,
            (i) => _KeyButton('F${i + 7}',
                onPressed: () => _sendKey('F${i + 7}'), small: true),
          ),
        ),
        const SizedBox(height: 8),

        // Navigation keys
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceEvenly,
          children: [
            _KeyButton('Home', onPressed: () => _sendKey('Home'), small: true),
            _KeyButton('End', onPressed: () => _sendKey('End'), small: true),
            _KeyButton('PgUp',
                onPressed: () => _sendKey('PageUp'), small: true),
            _KeyButton('PgDn',
                onPressed: () => _sendKey('PageDown'), small: true),
            _KeyButton('Ins', onPressed: () => _sendKey('Insert'), small: true),
            _KeyButton('Del', onPressed: () => _sendKey('Delete'), small: true),
          ],
        ),
      ],
    );
  }

  Widget _buildQwertyRow(String keys) {
    return Row(
      mainAxisAlignment: MainAxisAlignment.center,
      children: keys.split('').map((k) {
        return Padding(
          padding: const EdgeInsets.symmetric(horizontal: 2),
          child: _KeyButton(
            k,
            onPressed: () {
              HapticFeedback.selectionClick();
              final text = _shiftPressed ? k : k.toLowerCase();
              widget.onText(text);
            },
            small: true,
          ),
        );
      }).toList(),
    );
  }

  // Developer keyboard layout (Task 092)
  Widget _buildDevKeyboard() {
    return Column(
      children: [
        // Common dev keys row 1
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceEvenly,
          children: [
            _KeyButton('{', onPressed: () => widget.onText('{')),
            _KeyButton('}', onPressed: () => widget.onText('}')),
            _KeyButton('[', onPressed: () => widget.onText('[')),
            _KeyButton(']', onPressed: () => widget.onText(']')),
            _KeyButton('(', onPressed: () => widget.onText('(')),
            _KeyButton(')', onPressed: () => widget.onText(')')),
          ],
        ),
        const SizedBox(height: 8),

        // Common dev keys row 2
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceEvenly,
          children: [
            _KeyButton('<', onPressed: () => widget.onText('<')),
            _KeyButton('>', onPressed: () => widget.onText('>')),
            _KeyButton(';', onPressed: () => widget.onText(';')),
            _KeyButton(':', onPressed: () => widget.onText(':')),
            _KeyButton("'", onPressed: () => widget.onText("'")),
            _KeyButton('"', onPressed: () => widget.onText('"')),
          ],
        ),
        const SizedBox(height: 8),

        // Operators
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceEvenly,
          children: [
            _KeyButton('=', onPressed: () => widget.onText('=')),
            _KeyButton('+', onPressed: () => widget.onText('+')),
            _KeyButton('-', onPressed: () => widget.onText('-')),
            _KeyButton('*', onPressed: () => widget.onText('*')),
            _KeyButton('/', onPressed: () => widget.onText('/')),
            _KeyButton('|', onPressed: () => widget.onText('|')),
          ],
        ),
        const SizedBox(height: 8),

        // Special chars
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceEvenly,
          children: [
            _KeyButton('&', onPressed: () => widget.onText('&')),
            _KeyButton('!', onPressed: () => widget.onText('!')),
            _KeyButton('@', onPressed: () => widget.onText('@')),
            _KeyButton('#', onPressed: () => widget.onText('#')),
            _KeyButton('\$', onPressed: () => widget.onText('\$')),
            _KeyButton('%', onPressed: () => widget.onText('%')),
          ],
        ),
        const SizedBox(height: 8),

        // More special
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceEvenly,
          children: [
            _KeyButton('\\', onPressed: () => widget.onText('\\')),
            _KeyButton('_', onPressed: () => widget.onText('_')),
            _KeyButton('`', onPressed: () => widget.onText('`')),
            _KeyButton('~', onPressed: () => widget.onText('~')),
            _KeyButton('^', onPressed: () => widget.onText('^')),
            _KeyButton('?', onPressed: () => widget.onText('?')),
          ],
        ),
      ],
    );
  }
}

class _ModifierKey extends StatelessWidget {
  final String label;
  final bool isPressed;
  final VoidCallback onPressed;

  const _ModifierKey({
    required this.label,
    required this.isPressed,
    required this.onPressed,
  });

  @override
  Widget build(BuildContext context) {
    return GestureDetector(
      onTap: onPressed,
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
        decoration: BoxDecoration(
          color: isPressed ? NexusTheme.primary : Colors.white12,
          borderRadius: BorderRadius.circular(8),
          border: Border.all(
            color: isPressed ? NexusTheme.primary : Colors.white24,
          ),
        ),
        child: Text(
          label,
          style: TextStyle(
            color: isPressed ? Colors.black : Colors.white,
            fontWeight: FontWeight.bold,
          ),
        ),
      ),
    );
  }
}

class _KeyButton extends StatefulWidget {
  final String label;
  final VoidCallback onPressed;
  final bool small;

  const _KeyButton(
    this.label, {
    required this.onPressed,
    this.small = false,
  });

  @override
  State<_KeyButton> createState() => _KeyButtonState();
}

class _KeyButtonState extends State<_KeyButton> {
  bool _down = false;

  @override
  Widget build(BuildContext context) {
    // Deliberately NO AnimatedContainer / AnimatedScale: virtual keyboard
    // keys are a 100+/session action — feedback must be instant (0ms),
    // like a hardware keyboard highlight. (Frequency framework: no
    // animation, ever, on the highest-frequency actions.)
    return GestureDetector(
      onTapDown: (_) => setState(() => _down = true),
      onTapUp: (_) => setState(() => _down = false),
      onTapCancel: () => setState(() => _down = false),
      onTap: widget.onPressed,
      child: Container(
        constraints: BoxConstraints(
          minWidth: widget.small ? 40 : 48,
          minHeight: widget.small ? 32 : 40,
        ),
        alignment: Alignment.center,
        decoration: BoxDecoration(
          color: _down
              ? NexusTheme.primary.withValues(alpha: 0.45)
              : Colors.white12,
          borderRadius: BorderRadius.circular(6),
          border: Border.all(
            color: _down ? NexusTheme.primary : Colors.white24,
          ),
        ),
        child: Text(
          widget.label,
          style: TextStyle(
            color: Colors.white,
            fontSize: widget.small ? 11 : 14,
          ),
        ),
      ),
    );
  }
}

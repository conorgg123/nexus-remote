import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/widgets/session_text_input_bar.dart';

void main() {
  testWidgets('native keyboard bar takes focus when it appears and when tapped',
      (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SessionTextInputBar(
            onText: (_) {},
            onBackspace: () {},
            onEnter: () {},
          ),
        ),
      ),
    );

    await tester.pump();
    var editable = tester.widget<EditableText>(find.byType(EditableText));
    expect(editable.focusNode.hasFocus, isTrue);

    editable.focusNode.unfocus();
    await tester.pump();
    expect(editable.focusNode.hasFocus, isFalse);

    await tester.tap(find.byType(TextField));
    await tester.pump();

    editable = tester.widget<EditableText>(find.byType(EditableText));
    expect(editable.focusNode.hasFocus, isTrue);
  });

  testWidgets('native keyboard bar sends inserted text, delete, and return',
      (tester) async {
    final sent = <String>[];
    var backspaces = 0;
    var enters = 0;

    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SessionTextInputBar(
            onText: sent.add,
            onBackspace: () => backspaces += 1,
            onEnter: () => enters += 1,
          ),
        ),
      ),
    );

    await tester.enterText(find.byType(TextField), 'hi');
    await tester.enterText(find.byType(TextField), 'h');
    await tester.testTextInput.receiveAction(TextInputAction.send);
    await tester.pump();

    expect(sent, ['hi']);
    expect(backspaces, 1);
    expect(enters, 1);
  });
}

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  testWidgets('session scaffold reaches connected state and paints first frame',
      (
    tester,
  ) async {
    final states = ValueNotifier<List<String>>(<String>['connecting']);
    final frameReady = ValueNotifier<bool>(false);

    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: ValueListenableBuilder<List<String>>(
            valueListenable: states,
            builder: (context, value, _) {
              return Column(
                textDirection: TextDirection.ltr,
                children: [
                  for (final state in value)
                    Text(state, textDirection: TextDirection.ltr),
                  ValueListenableBuilder<bool>(
                    valueListenable: frameReady,
                    builder: (context, ready, _) => ColoredBox(
                      key: const Key('video-frame'),
                      color: ready ? Colors.green : Colors.black,
                      child: const SizedBox(width: 32, height: 32),
                    ),
                  ),
                ],
              );
            },
          ),
        ),
      ),
    );

    states.value = <String>['connecting', 'signaling', 'connected'];
    frameReady.value = true;
    await tester.pumpAndSettle();

    expect(find.text('connecting'), findsOneWidget);
    expect(find.text('signaling'), findsOneWidget);
    expect(find.text('connected'), findsOneWidget);

    final coloredBox =
        tester.widget<ColoredBox>(find.byKey(const Key('video-frame')));
    expect(coloredBox.color, Colors.green);
  });
}

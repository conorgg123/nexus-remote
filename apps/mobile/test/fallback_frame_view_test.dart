import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/widgets/fallback_frame_view.dart';

void main() {
  testWidgets('renders fallback frame bytes through Flutter image pipeline',
      (tester) async {
    final bytes = base64Decode(
      'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/p9sAAAAASUVORK5CYII=',
    );
    final errors = <String>[];

    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: FallbackFrameView(
            sequence: 7,
            bytes: bytes,
            fit: BoxFit.contain,
            onDecoded: (_) {},
            onDecodeError: (sequence, error) => errors.add(error),
          ),
        ),
      ),
    );

    await tester.pumpAndSettle();

    expect(find.byType(Image), findsOneWidget);
    expect(find.byKey(const ValueKey('fallback-frame-7')), findsOneWidget);
    expect(errors, isEmpty);
  });
}

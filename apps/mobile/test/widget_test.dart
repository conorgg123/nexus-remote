// Widget tests
// Task 006: Flutter testing setup

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/widgets/error_widgets.dart';

void main() {
  group('ErrorScreen Widget Tests', () {
    testWidgets('displays title and message', (tester) async {
      await tester.pumpWidget(
        const MaterialApp(
          home: ErrorScreen(
            title: 'Test Error',
            message: 'Test error message',
          ),
        ),
      );
      
      expect(find.text('Test Error'), findsOneWidget);
      expect(find.text('Test error message'), findsOneWidget);
    });
    
    testWidgets('shows retry button when callback provided', (tester) async {
      bool retried = false;
      
      await tester.pumpWidget(
        MaterialApp(
          home: ErrorScreen(
            title: 'Error',
            message: 'Message',
            onRetry: () => retried = true,
          ),
        ),
      );
      
      expect(find.text('Try Again'), findsOneWidget);
      
      await tester.tap(find.text('Try Again'));
      expect(retried, isTrue);
    });
    
    testWidgets('hides retry when no callback', (tester) async {
      await tester.pumpWidget(
        const MaterialApp(
          home: ErrorScreen(
            title: 'Error',
            message: 'Message',
          ),
        ),
      );
      
      expect(find.text('Try Again'), findsNothing);
    });
  });
  
  group('LoadingOverlay Widget Tests', () {
    testWidgets('displays message', (tester) async {
      await tester.pumpWidget(
        const MaterialApp(
          home: Scaffold(
            body: LoadingOverlay(message: 'Loading data...'),
          ),
        ),
      );
      
      expect(find.text('Loading data...'), findsOneWidget);
    });
    
    testWidgets('shows progress when provided', (tester) async {
      await tester.pumpWidget(
        const MaterialApp(
          home: Scaffold(
            body: LoadingOverlay(
              message: 'Uploading',
              progress: 0.5,
            ),
          ),
        ),
      );
      
      expect(find.text('50%'), findsOneWidget);
    });
  });
  
  group('EmptyState Widget Tests', () {
    testWidgets('displays icon, title, and message', (tester) async {
      await tester.pumpWidget(
        const MaterialApp(
          home: Scaffold(
            body: EmptyState(
              icon: Icons.devices,
              title: 'No Devices',
              message: 'Add a device to get started',
            ),
          ),
        ),
      );
      
      expect(find.text('No Devices'), findsOneWidget);
      expect(find.text('Add a device to get started'), findsOneWidget);
      expect(find.byIcon(Icons.devices), findsOneWidget);
    });
    
    testWidgets('shows action button when provided', (tester) async {
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: EmptyState(
              icon: Icons.add,
              title: 'Empty',
              message: 'Nothing here',
              action: ElevatedButton(
                onPressed: () {},
                child: const Text('Add Item'),
              ),
            ),
          ),
        ),
      );
      
      expect(find.text('Add Item'), findsOneWidget);
    });
  });
}

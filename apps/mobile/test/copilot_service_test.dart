import 'package:flutter_test/flutter_test.dart';
import 'package:nexus_mobile/services/copilot_service.dart';

void main() {
  test('Copilot preview requires confirm for destructive goals', () {
    final service = CopilotService();
    final plan = service.preview('delete old files');
    expect(plan.requiresConfirmation, isTrue);
    expect(service.auditJson(plan), contains('destructive'));
  });

  test('Copilot preview allows read-only inspection', () {
    final service = CopilotService();
    final plan = service.preview('what is on my screen');
    expect(plan.requiresConfirmation, isFalse);
    expect(plan.steps.single.action['type'], 'read_window_list');
  });
}

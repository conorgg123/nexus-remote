import 'dart:convert';

import 'webrtc_service.dart';

enum CopilotRisk { low, destructive }

class CopilotStep {
  final String title;
  final Map<String, dynamic> action;
  final CopilotRisk risk;

  const CopilotStep({
    required this.title,
    required this.action,
    this.risk = CopilotRisk.low,
  });
}

class CopilotPlan {
  final String goal;
  final List<CopilotStep> steps;

  const CopilotPlan({required this.goal, required this.steps});

  bool get requiresConfirmation =>
      steps.any((step) => step.risk == CopilotRisk.destructive);
}

class CopilotService {
  CopilotPlan preview(String goal) {
    final lower = goal.toLowerCase();
    if (lower.contains('delete') ||
        lower.contains('remove') ||
        lower.contains('format')) {
      return CopilotPlan(goal: goal, steps: [
        CopilotStep(
          title: 'Review destructive request',
          action: {'type': 'read_window_list'},
          risk: CopilotRisk.destructive,
        ),
      ]);
    }
    return CopilotPlan(goal: goal, steps: [
      CopilotStep(
        title: 'Inspect visible windows',
        action: {'type': 'read_window_list'},
      ),
    ]);
  }

  void run(WebRTCSession session, CopilotPlan plan, {required bool confirmed}) {
    if (plan.requiresConfirmation && !confirmed) {
      throw StateError('Copilot plan requires confirmation');
    }
    for (final step in plan.steps) {
      session.sendActionApi(step.action, confirmed: confirmed);
    }
  }

  String auditJson(CopilotPlan plan) => jsonEncode({
        'goal': plan.goal,
        'requires_confirmation': plan.requiresConfirmation,
        'steps': [
          for (final step in plan.steps)
            {
              'title': step.title,
              'risk': step.risk.name,
              'action': step.action,
            },
        ],
      });
}

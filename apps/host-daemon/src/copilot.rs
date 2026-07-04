use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum CopilotAction {
    FocusWindow {
        id: isize,
    },
    Click {
        x: i32,
        y: i32,
    },
    TypeText {
        text: String,
    },
    RunCommand {
        command: String,
    },
    ReadScreenRegion {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CopilotPlan {
    pub intent: String,
    pub steps: Vec<CopilotAction>,
    pub requires_confirmation: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CopilotAuditEvent {
    pub action: CopilotAction,
    pub allowed: bool,
    pub reason: String,
}

#[derive(Debug, Default, Clone)]
pub struct CopilotPolicy {
    pub read_only: bool,
    pub allowed_commands: Vec<String>,
}

pub fn classify_destructive(action: &CopilotAction) -> bool {
    match action {
        CopilotAction::RunCommand { command } => {
            let lower = command.to_ascii_lowercase();
            ["rm ", "del ", "format", "shutdown", "reboot"]
                .iter()
                .any(|needle| lower.contains(needle))
        }
        CopilotAction::TypeText { text } => text.to_ascii_lowercase().contains("delete"),
        _ => false,
    }
}

pub fn authorize_action(
    action: CopilotAction,
    policy: &CopilotPolicy,
) -> Result<CopilotAuditEvent> {
    if policy.read_only && !matches!(action, CopilotAction::ReadScreenRegion { .. }) {
        return Ok(CopilotAuditEvent {
            action,
            allowed: false,
            reason: "read-only Copilot mode".to_string(),
        });
    }
    if let CopilotAction::RunCommand { command } = &action {
        if !policy
            .allowed_commands
            .iter()
            .any(|allowed| allowed == command)
        {
            return Ok(CopilotAuditEvent {
                action,
                allowed: false,
                reason: "command not allowlisted".to_string(),
            });
        }
    }
    if classify_destructive(&action) {
        return Ok(CopilotAuditEvent {
            action,
            allowed: false,
            reason: "destructive action requires explicit confirmation".to_string(),
        });
    }
    Ok(CopilotAuditEvent {
        action,
        allowed: true,
        reason: "allowed".to_string(),
    })
}

pub fn preview_plan(intent: &str, steps: Vec<CopilotAction>) -> CopilotPlan {
    let requires_confirmation = steps.iter().any(classify_destructive) || !steps.is_empty();
    CopilotPlan {
        intent: intent.to_string(),
        steps,
        requires_confirmation,
    }
}

pub fn summarize_screen(window_titles: &[String]) -> String {
    if window_titles.is_empty() {
        return "No visible windows".to_string();
    }
    format!("Visible windows: {}", window_titles.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_policy_blocks_actions() {
        let event = authorize_action(
            CopilotAction::Click { x: 1, y: 2 },
            &CopilotPolicy {
                read_only: true,
                allowed_commands: vec![],
            },
        )
        .unwrap();
        assert!(!event.allowed);
    }

    #[test]
    fn destructive_actions_require_confirmation() {
        let event = authorize_action(
            CopilotAction::RunCommand {
                command: "rm -rf /tmp/x".to_string(),
            },
            &CopilotPolicy {
                read_only: false,
                allowed_commands: vec!["rm -rf /tmp/x".to_string()],
            },
        )
        .unwrap();
        assert!(!event.allowed);
        assert!(event.reason.contains("destructive"));
    }

    #[test]
    fn preview_plan_requires_confirmation() {
        let plan = preview_plan("open notes", vec![CopilotAction::FocusWindow { id: 1 }]);
        assert!(plan.requires_confirmation);
    }

    #[test]
    fn screen_summary_lists_windows() {
        assert!(summarize_screen(&["Finder".to_string(), "Safari".to_string()]).contains("Finder"));
    }
}

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::input::{InputEvent, InputHandler, KeyCode, Modifiers, MouseButton};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostAction {
    FocusWindow {
        hwnd: isize,
    },
    Click {
        x: i32,
        y: i32,
        button: String,
    },
    TypeText {
        text: String,
    },
    KeyChord {
        key: String,
        ctrl: bool,
        alt: bool,
        shift: bool,
        meta: bool,
    },
    ReadWindowList,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActionAuditEntry {
    pub action_type: String,
    pub allowed: bool,
    pub requires_confirmation: bool,
}

pub fn action_requires_confirmation(action: &HostAction) -> bool {
    match action {
        HostAction::TypeText { text } => destructive_text(text),
        HostAction::KeyChord { key, ctrl, alt, .. } => {
            (*ctrl && *alt && key.eq_ignore_ascii_case("delete"))
                || key.eq_ignore_ascii_case("enter")
        }
        HostAction::FocusWindow { .. } | HostAction::Click { .. } | HostAction::ReadWindowList => {
            false
        }
    }
}

pub fn audit_entry(action: &HostAction, allowed: bool) -> ActionAuditEntry {
    ActionAuditEntry {
        action_type: action_type(action).to_string(),
        allowed,
        requires_confirmation: action_requires_confirmation(action),
    }
}

pub fn execute_action(handler: &mut InputHandler, action: HostAction) -> Result<Option<String>> {
    match action {
        HostAction::FocusWindow { hwnd } => handler
            .process_json(&serde_json::json!({"type":"focus_window","hwnd":hwnd}).to_string()),
        HostAction::Click { x, y, button } => {
            handler.process(InputEvent::MouseMove {
                x,
                y,
                relative: false,
            })?;
            let button = match button.to_ascii_lowercase().as_str() {
                "right" => MouseButton::Right,
                "middle" => MouseButton::Middle,
                _ => MouseButton::Left,
            };
            handler.process(InputEvent::MouseDown { button })?;
            handler.process(InputEvent::MouseUp { button })
        }
        HostAction::TypeText { text } => handler.process(InputEvent::TypeText { text }),
        HostAction::KeyChord {
            key,
            ctrl,
            alt,
            shift,
            meta,
        } => {
            let modifiers = Modifiers {
                ctrl,
                alt,
                shift,
                meta,
            };
            handler.process(InputEvent::KeyPress {
                key: parse_action_key(&key),
                modifiers,
            })
        }
        HostAction::ReadWindowList => Ok(Some(crate::window_list::windows_json().to_string())),
    }
}

fn action_type(action: &HostAction) -> &'static str {
    match action {
        HostAction::FocusWindow { .. } => "focus_window",
        HostAction::Click { .. } => "click",
        HostAction::TypeText { .. } => "type_text",
        HostAction::KeyChord { .. } => "key_chord",
        HostAction::ReadWindowList => "read_window_list",
    }
}

fn destructive_text(text: &str) -> bool {
    let lowered = text.to_ascii_lowercase();
    ["rm -rf", "format ", "drop table", "delete from", "shutdown"]
        .iter()
        .any(|needle| lowered.contains(needle))
}

fn parse_action_key(key: &str) -> KeyCode {
    match key.to_ascii_uppercase().as_str() {
        "A" => KeyCode::A,
        "C" => KeyCode::C,
        "D" => KeyCode::D,
        "E" => KeyCode::E,
        "R" => KeyCode::R,
        "TAB" => KeyCode::Tab,
        "DELETE" => KeyCode::Delete,
        "ENTER" => KeyCode::Enter,
        "ESCAPE" | "ESC" => KeyCode::Escape,
        _ => KeyCode::Space,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destructive_actions_require_confirmation() {
        assert!(action_requires_confirmation(&HostAction::TypeText {
            text: "rm -rf /".to_string(),
        }));
        assert!(action_requires_confirmation(&HostAction::KeyChord {
            key: "Delete".to_string(),
            ctrl: true,
            alt: true,
            shift: false,
            meta: false,
        }));
        assert!(!action_requires_confirmation(&HostAction::ReadWindowList));
    }
}

//! macOS input backend helpers.
//!
//! Mouse/keyboard events are posted through CGEvent-compatible primitives.
//! Clipboard uses NSPasteboard-compatible `pbcopy`/`pbpaste` command shims.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacInputBackend {
    CgEvent,
    Nspasteboard,
}

impl MacInputBackend {
    pub fn label(self) -> &'static str {
        match self {
            Self::CgEvent => "CGEvent",
            Self::Nspasteboard => "NSPasteboard",
        }
    }
}

pub fn accessibility_help() -> &'static str {
    "Enable Nexus Host in System Settings > Privacy & Security > Accessibility for mouse and keyboard control."
}

pub fn clipboard_backend() -> MacInputBackend {
    MacInputBackend::Nspasteboard
}

pub fn event_backend() -> MacInputBackend {
    MacInputBackend::CgEvent
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_match_platform_apis() {
        assert_eq!(event_backend().label(), "CGEvent");
        assert_eq!(clipboard_backend().label(), "NSPasteboard");
    }

    #[test]
    fn accessibility_help_names_permission() {
        assert!(accessibility_help().contains("Accessibility"));
    }
}

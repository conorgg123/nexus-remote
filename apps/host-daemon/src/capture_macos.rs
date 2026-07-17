//! macOS capture backend selection.
//!
//! ScreenCaptureKit is the preferred backend on macOS 12.3+. The current
//! frame adapter uses the OS capture stack exposed by `scrap`; this module
//! keeps backend selection, permission diagnostics, and future SCStream
//! replacement points explicit instead of hiding them in generic code.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacCaptureBackend {
    ScreenCaptureKit,
    CgDisplayStreamFallback,
}

impl MacCaptureBackend {
    pub fn label(self) -> &'static str {
        match self {
            Self::ScreenCaptureKit => "ScreenCaptureKit",
            Self::CgDisplayStreamFallback => "CGDisplayStreamFallback",
        }
    }
}

pub fn preferred_backend() -> MacCaptureBackend {
    if screen_capture_kit_framework_present() {
        MacCaptureBackend::ScreenCaptureKit
    } else {
        MacCaptureBackend::CgDisplayStreamFallback
    }
}

pub fn permission_help() -> &'static str {
    "Enable Nexus Host in System Settings > Privacy & Security > Screen & System Audio Recording, then restart Nexus Host."
}

fn screen_capture_kit_framework_present() -> bool {
    Path::new("/System/Library/Frameworks/ScreenCaptureKit.framework").exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_labels_are_user_facing() {
        assert_eq!(
            MacCaptureBackend::ScreenCaptureKit.label(),
            "ScreenCaptureKit"
        );
        assert_eq!(
            MacCaptureBackend::CgDisplayStreamFallback.label(),
            "CGDisplayStreamFallback"
        );
    }

    #[test]
    fn permission_help_names_required_privacy_pane() {
        assert!(permission_help().contains("Screen & System Audio Recording"));
    }
}

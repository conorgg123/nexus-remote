use anyhow::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacCaptureEngine {
    ScreenCaptureKit,
}

pub fn preferred_capture_engine() -> MacCaptureEngine {
    MacCaptureEngine::ScreenCaptureKit
}

pub fn screen_recording_permission_message() -> &'static str {
    "Screen Recording permission missing for Nexus Host. Enable it in System Settings > Privacy & Security > Screen & System Audio Recording, then restart Nexus Host."
}

pub fn validate_screen_capturekit_target(width: u32, height: u32, fps: u32) -> Result<()> {
    if width == 0 || height == 0 {
        anyhow::bail!("ScreenCaptureKit target size must be non-zero");
    }
    if !(1..=120).contains(&fps) {
        anyhow::bail!("ScreenCaptureKit target fps must be between 1 and 120");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_prefers_screencapturekit() {
        assert_eq!(
            preferred_capture_engine(),
            MacCaptureEngine::ScreenCaptureKit
        );
    }

    #[test]
    fn macos_permission_message_points_to_system_settings() {
        let message = screen_recording_permission_message();
        assert!(message.contains("Screen Recording"));
        assert!(message.contains("System Settings"));
    }

    #[test]
    fn screencapturekit_target_rejects_empty_size() {
        assert!(validate_screen_capturekit_target(0, 1080, 60).is_err());
        assert!(validate_screen_capturekit_target(1920, 1080, 60).is_ok());
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxInputBackend {
    UInput,
    XTest,
    Unsupported,
}

pub fn detect_linux_input_backend() -> LinuxInputBackend {
    detect_linux_input_backend_from_env(
        std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
        std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
        std::env::var("DISPLAY").ok().as_deref(),
        std::path::Path::new("/dev/uinput").exists(),
    )
}

pub fn detect_linux_input_backend_from_env(
    session_type: Option<&str>,
    wayland_display: Option<&str>,
    display: Option<&str>,
    uinput_available: bool,
) -> LinuxInputBackend {
    if uinput_available && (matches!(session_type, Some("wayland")) || wayland_display.is_some()) {
        return LinuxInputBackend::UInput;
    }
    if matches!(session_type, Some("x11")) || display.is_some() {
        return LinuxInputBackend::XTest;
    }
    if uinput_available {
        return LinuxInputBackend::UInput;
    }
    LinuxInputBackend::Unsupported
}

pub fn clipboard_set_command(session_type: Option<&str>) -> &'static str {
    if matches!(session_type, Some("wayland")) {
        "wl-copy"
    } else {
        "xclip"
    }
}

pub fn clipboard_get_command(session_type: Option<&str>) -> &'static str {
    if matches!(session_type, Some("wayland")) {
        "wl-paste"
    } else {
        "xclip"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wayland_prefers_uinput_when_available() {
        assert_eq!(
            detect_linux_input_backend_from_env(Some("wayland"), Some("wayland-0"), None, true),
            LinuxInputBackend::UInput
        );
    }

    #[test]
    fn x11_uses_xtest_fallback() {
        assert_eq!(
            detect_linux_input_backend_from_env(Some("x11"), None, Some(":0"), false),
            LinuxInputBackend::XTest
        );
    }

    #[test]
    fn clipboard_commands_follow_session_stack() {
        assert_eq!(clipboard_set_command(Some("wayland")), "wl-copy");
        assert_eq!(clipboard_get_command(Some("wayland")), "wl-paste");
        assert_eq!(clipboard_set_command(Some("x11")), "xclip");
    }
}

//! Linux capture backend selection.
//!
//! Wayland capture must go through xdg-desktop-portal/PipeWire. X11 keeps
//! direct capture fallback available for desktops where portals are absent.

use std::env;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxCaptureBackend {
    PipeWirePortal,
    X11Shm,
    Unavailable,
}

impl LinuxCaptureBackend {
    pub fn label(self) -> &'static str {
        match self {
            Self::PipeWirePortal => "PipeWire/xdg-desktop-portal",
            Self::X11Shm => "X11/XSHM",
            Self::Unavailable => "Unavailable",
        }
    }
}

pub fn preferred_backend() -> LinuxCaptureBackend {
    match env::var("XDG_SESSION_TYPE")
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "wayland" => LinuxCaptureBackend::PipeWirePortal,
        "x11" => LinuxCaptureBackend::X11Shm,
        _ if env::var_os("WAYLAND_DISPLAY").is_some() => LinuxCaptureBackend::PipeWirePortal,
        _ if env::var_os("DISPLAY").is_some() => LinuxCaptureBackend::X11Shm,
        _ => LinuxCaptureBackend::Unavailable,
    }
}

pub fn portal_permission_help() -> &'static str {
    "Allow Nexus Host in the desktop screen-share prompt; GNOME/KDE expose this through xdg-desktop-portal and PipeWire."
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_labels_are_user_facing() {
        assert_eq!(
            LinuxCaptureBackend::PipeWirePortal.label(),
            "PipeWire/xdg-desktop-portal"
        );
        assert_eq!(LinuxCaptureBackend::X11Shm.label(), "X11/XSHM");
    }

    #[test]
    fn permission_help_names_portal_and_pipewire() {
        assert!(portal_permission_help().contains("xdg-desktop-portal"));
        assert!(portal_permission_help().contains("PipeWire"));
    }
}

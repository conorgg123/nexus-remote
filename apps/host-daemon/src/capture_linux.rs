use crate::capture::{CapturedFrame, MonitorInfo};
use anyhow::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxCaptureStack {
    PortalPipeWire,
    X11,
    Unsupported,
}

pub fn detect_linux_capture_stack() -> LinuxCaptureStack {
    detect_linux_capture_stack_from_env(
        std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
        std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
        std::env::var("DISPLAY").ok().as_deref(),
    )
}

pub fn detect_linux_capture_stack_from_env(
    session_type: Option<&str>,
    wayland_display: Option<&str>,
    display: Option<&str>,
) -> LinuxCaptureStack {
    if matches!(session_type, Some("wayland")) || wayland_display.is_some() {
        return LinuxCaptureStack::PortalPipeWire;
    }
    if matches!(session_type, Some("x11")) || display.is_some() {
        return LinuxCaptureStack::X11;
    }
    LinuxCaptureStack::Unsupported
}

pub fn parse_xrandr_monitors(output: &str) -> Vec<MonitorInfo> {
    let mut monitors = Vec::new();
    for line in output.lines().filter(|line| line.contains(" connected")) {
        let Some(mode) = line
            .split_whitespace()
            .find(|part| part.contains('x') && part.contains('+'))
        else {
            continue;
        };
        let mut pieces = mode.split(['x', '+']);
        let (Some(width), Some(height), Some(x), Some(y)) =
            (pieces.next(), pieces.next(), pieces.next(), pieces.next())
        else {
            continue;
        };
        let Ok(width) = width.parse::<u32>() else {
            continue;
        };
        let Ok(height) = height.parse::<u32>() else {
            continue;
        };
        let Ok(x) = x.parse::<i32>() else {
            continue;
        };
        let Ok(y) = y.parse::<i32>() else {
            continue;
        };
        let name = line.split_whitespace().next().unwrap_or("Display");
        monitors.push(MonitorInfo {
            index: monitors.len(),
            name: name.to_string(),
            width,
            height,
            x,
            y,
            is_primary: line.contains(" primary "),
            scale_factor: 1.0,
        });
    }
    monitors
}

pub struct LinuxCapturer {
    monitor_index: usize,
    stack: LinuxCaptureStack,
}

impl LinuxCapturer {
    pub fn new(monitor_index: usize) -> Result<Self> {
        Ok(Self {
            monitor_index,
            stack: detect_linux_capture_stack(),
        })
    }

    pub fn stack(&self) -> LinuxCaptureStack {
        self.stack
    }

    pub fn capture(&mut self) -> Result<Option<CapturedFrame>> {
        match self.stack {
            LinuxCaptureStack::PortalPipeWire => anyhow::bail!(
                "PipeWire portal capture backend requires a live xdg-desktop-portal session"
            ),
            LinuxCaptureStack::X11 => {
                anyhow::bail!("X11 capture backend requires live XSHM/X11 capture integration")
            }
            LinuxCaptureStack::Unsupported => anyhow::bail!(
                "Linux capture unsupported: expected Wayland/PipeWire portal or X11 DISPLAY"
            ),
        }
    }
}

pub fn fallback_monitor() -> MonitorInfo {
    MonitorInfo {
        index: 0,
        name: "Primary".to_string(),
        width: 1920,
        height: 1080,
        x: 0,
        y: 0,
        is_primary: true,
        scale_factor: 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wayland_selects_pipewire_portal() {
        assert_eq!(
            detect_linux_capture_stack_from_env(Some("wayland"), Some("wayland-0"), None),
            LinuxCaptureStack::PortalPipeWire
        );
    }

    #[test]
    fn x11_selects_x11_fallback() {
        assert_eq!(
            detect_linux_capture_stack_from_env(Some("x11"), None, Some(":0")),
            LinuxCaptureStack::X11
        );
    }

    #[test]
    fn parses_xrandr_monitor_geometry() {
        let monitors = parse_xrandr_monitors(
            "HDMI-1 connected primary 1920x1080+0+0 normal\nDP-1 connected 1280x720+1920+0 normal",
        );
        assert_eq!(monitors.len(), 2);
        assert_eq!(monitors[0].name, "HDMI-1");
        assert!(monitors[0].is_primary);
        assert_eq!((monitors[1].width, monitors[1].height), (1280, 720));
        assert_eq!((monitors[1].x, monitors[1].y), (1920, 0));
    }
}

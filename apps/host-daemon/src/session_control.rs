//! Shared live session state (capture FPS, monitor, stream quality) updated from mobile.

use anyhow::Result;
use serde_json::json;

use crate::capture::{MonitorInfo, ScreenCapturer};

pub struct SessionControl {
    capturer: ScreenCapturer,
    target_fps: u32,
    max_width: u32,
    bitrate_kbps: u32,
    adjust_for_network: bool,
}

impl SessionControl {
    pub fn new(capturer: ScreenCapturer) -> Self {
        let target_fps = capturer.config().target_fps;
        Self {
            capturer,
            target_fps,
            max_width: 1280,
            bitrate_kbps: 8000,
            adjust_for_network: true,
        }
    }

    pub fn capturer_mut(&mut self) -> &mut ScreenCapturer {
        &mut self.capturer
    }

    pub fn target_fps(&self) -> u32 {
        self.target_fps.max(1)
    }

    pub fn max_width(&self) -> u32 {
        self.max_width.max(320)
    }

    pub fn bitrate_kbps(&self) -> u32 {
        self.bitrate_kbps.max(500)
    }

    pub fn apply_session_config(&mut self, value: &serde_json::Value) -> Result<()> {
        if let Some(fps) = value.get("target_fps").and_then(|v| v.as_i64()) {
            self.target_fps = fps.clamp(15, 120) as u32;
            self.capturer.set_target_fps(self.target_fps);
        }
        if let Some(monitor) = value.get("monitor_index").and_then(|v| v.as_i64()) {
            let _ = self.capturer.select_monitor(monitor as usize);
        }
        if let Some(preset) = value.get("stream_resolution").and_then(|v| v.as_str()) {
            let (w, bitrate) = stream_resolution_preset(preset);
            self.max_width = w;
            self.bitrate_kbps = bitrate;
        }
        if let Some(w) = value
            .get("max_width")
            .or_else(|| value.get("max_jpeg_width"))
            .and_then(|v| v.as_i64())
        {
            self.max_width = w.clamp(480, 2560) as u32;
        }
        if let Some(bitrate) = value.get("bitrate_kbps").and_then(|v| v.as_i64()) {
            self.bitrate_kbps = bitrate.clamp(500, 50_000) as u32;
        }
        if let Some(bw) = value.get("bandwidth_mbps").and_then(|v| v.as_i64()) {
            if value.get("stream_resolution").is_none() {
                let mbps = bw.max(1) as u32;
                self.max_width = bandwidth_to_max_width(mbps);
                self.bitrate_kbps = bandwidth_to_bitrate_kbps(mbps);
            }
        }
        if let Some(adj) = value.get("adjust_for_network").and_then(|v| v.as_bool()) {
            self.adjust_for_network = adj;
        }
        if let Some(cd) = value.get("color_depth").and_then(|v| v.as_str()) {
            match cd {
                "low" => {
                    self.max_width = self.max_width.min(720);
                    self.bitrate_kbps = self.bitrate_kbps.min(2_500);
                }
                "medium" => self.bitrate_kbps = self.bitrate_kbps.min(5_000),
                _ => {}
            }
        }
        if self.adjust_for_network {
            let mbps = value
                .get("bandwidth_mbps")
                .and_then(|v| v.as_i64())
                .unwrap_or(15)
                .max(1) as u32;
            self.bitrate_kbps = self
                .bitrate_kbps
                .min(bandwidth_to_bitrate_kbps(mbps).max(500));
        }
        Ok(())
    }

    pub fn select_monitor(&mut self, index: usize) -> Result<()> {
        self.capturer.select_monitor(index)
    }

    pub fn monitors(&self) -> &[MonitorInfo] {
        self.capturer.monitors()
    }

    pub fn selected_monitor(&self) -> Option<&MonitorInfo> {
        self.monitors().get(self.capturer.selected_monitor_index())
    }

    pub fn list_monitors_json(&self) -> serde_json::Value {
        json!({
            "type": "monitors",
            "monitors": self.monitors().iter().map(|m| json!({
                "index": m.index,
                "name": m.name,
                "width": m.width,
                "height": m.height,
                "x": m.x,
                "y": m.y,
                "is_primary": m.is_primary,
                "scale_factor": m.scale_factor,
            })).collect::<Vec<_>>(),
            "selected": self.capturer.selected_monitor_index(),
        })
    }
}

fn stream_resolution_preset(preset: &str) -> (u32, u32) {
    match preset {
        "low" => (640, 1_500),
        "balanced" => (960, 4_000),
        "high" => (1280, 8_000),
        "ultra" => (1920, 14_000),
        _ => (1280, 8_000),
    }
}

fn bandwidth_to_max_width(mbps: u32) -> u32 {
    match mbps {
        0 => 1920,
        1..=5 => 640,
        6..=15 => 960,
        16..=40 => 1280,
        _ => 1920,
    }
}

fn bandwidth_to_bitrate_kbps(mbps: u32) -> u32 {
    match mbps {
        0 => 8_000,
        1..=5 => 1_500,
        6..=15 => 4_000,
        16..=40 => 8_000,
        _ => 14_000,
    }
}

unsafe impl Send for SessionControl {}
unsafe impl Sync for SessionControl {}

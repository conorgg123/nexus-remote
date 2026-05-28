//! Shared live session state (capture FPS, monitor, stream quality) updated from mobile.

use anyhow::Result;
use serde_json::json;

use crate::capture::{MonitorInfo, ScreenCapturer};

pub struct SessionControl {
    capturer: ScreenCapturer,
    target_fps: u32,
    max_jpeg_width: u32,
    jpeg_quality: u8,
    adjust_for_network: bool,
}

impl SessionControl {
    pub fn new(capturer: ScreenCapturer) -> Self {
        let target_fps = capturer.config().target_fps;
        Self {
            capturer,
            target_fps,
            max_jpeg_width: 960,
            jpeg_quality: 75,
            adjust_for_network: true,
        }
    }

    pub fn capturer_mut(&mut self) -> &mut ScreenCapturer {
        &mut self.capturer
    }

    pub fn target_fps(&self) -> u32 {
        self.target_fps.max(1)
    }

    pub fn max_jpeg_width(&self) -> u32 {
        self.max_jpeg_width.max(320)
    }

    pub fn jpeg_quality(&self) -> u8 {
        self.jpeg_quality.clamp(40, 95)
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
            let (w, q) = stream_resolution_preset(preset);
            self.max_jpeg_width = w;
            self.jpeg_quality = q;
        }
        if let Some(w) = value.get("max_jpeg_width").and_then(|v| v.as_i64()) {
            self.max_jpeg_width = w.clamp(480, 2560) as u32;
        }
        if let Some(q) = value.get("jpeg_quality").and_then(|v| v.as_i64()) {
            self.jpeg_quality = q.clamp(40, 95) as u8;
        }
        if let Some(bw) = value.get("bandwidth_mbps").and_then(|v| v.as_i64()) {
            if !value.get("stream_resolution").is_some() {
                self.max_jpeg_width = bandwidth_to_max_width(bw as u32);
            }
        }
        if let Some(adj) = value.get("adjust_for_network").and_then(|v| v.as_bool()) {
            self.adjust_for_network = adj;
        }
        if let Some(cd) = value.get("color_depth").and_then(|v| v.as_str()) {
            match cd {
                "low" => {
                    self.jpeg_quality = self.jpeg_quality.min(55);
                    self.max_jpeg_width = self.max_jpeg_width.min(720);
                }
                "medium" => self.jpeg_quality = self.jpeg_quality.clamp(55, 75),
                _ => {}
            }
        }
        if self.adjust_for_network {
            let mbps = value
                .get("bandwidth_mbps")
                .and_then(|v| v.as_i64())
                .unwrap_or(15) as u32;
            self.jpeg_quality = (self.jpeg_quality as f32 * bandwidth_quality_factor(mbps)) as u8;
            self.jpeg_quality = self.jpeg_quality.clamp(40, 95);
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

fn stream_resolution_preset(preset: &str) -> (u32, u8) {
    match preset {
        "low" => (640, 55),
        "balanced" => (960, 72),
        "high" => (1280, 82),
        "ultra" => (1920, 88),
        _ => (960, 75),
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

fn bandwidth_quality_factor(mbps: u32) -> f32 {
    match mbps {
        0 => 1.0,
        1..=5 => 0.75,
        6..=15 => 0.88,
        _ => 1.0,
    }
}

unsafe impl Send for SessionControl {}
unsafe impl Sync for SessionControl {}

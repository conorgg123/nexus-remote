//! Shared live session state updated from mobile.

use anyhow::{Context, Result};
use serde_json::json;

use crate::capture::{CaptureConfig, MonitorInfo, ScreenCapturer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamSettings {
    pub target_fps: u32,
    pub max_width: u32,
    pub bitrate_kbps: u32,
    pub selected_monitor: usize,
}

pub struct SessionControl {
    monitors: Vec<MonitorInfo>,
    selected_monitor: usize,
    target_fps: u32,
    max_width: u32,
    bitrate_kbps: u32,
    adjust_for_network: bool,
}

impl SessionControl {
    pub fn new(capture_config: &CaptureConfig, bitrate_kbps: u32) -> Result<Self> {
        let monitors = ScreenCapturer::enumerate_monitors()?;
        let selected_monitor = capture_config
            .selected_monitor
            .unwrap_or_else(|| monitors.iter().position(|m| m.is_primary).unwrap_or(0));
        let selected = monitors
            .get(selected_monitor)
            .context("Selected monitor index is out of range")?;
        let selected_width = selected.width;

        Ok(Self {
            monitors,
            selected_monitor,
            target_fps: capture_config.target_fps.clamp(15, 120),
            max_width: selected_width.clamp(320, 1280),
            bitrate_kbps: bitrate_kbps.clamp(500, 50_000),
            adjust_for_network: true,
        })
    }

    pub fn target_fps(&self) -> u32 {
        self.target_fps.max(1)
    }

    pub fn max_width(&self) -> u32 {
        self.max_width.max(320)
    }

    pub fn bitrate_kbps(&self) -> u32 {
        self.bitrate_kbps.max(250)
    }

    pub fn stream_settings(&self) -> StreamSettings {
        StreamSettings {
            target_fps: self.target_fps(),
            max_width: self.max_width(),
            bitrate_kbps: self.bitrate_kbps(),
            selected_monitor: self.selected_monitor,
        }
    }

    pub fn apply_session_config(&mut self, value: &serde_json::Value) -> Result<()> {
        if let Some(fps) = value.get("target_fps").and_then(|v| v.as_i64()) {
            self.target_fps = fps.clamp(15, 120) as u32;
        }
        if let Some(monitor) = value.get("monitor_index").and_then(|v| v.as_i64()) {
            self.select_monitor(monitor as usize)?;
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
        if let Some(bitrate) = value
            .get("bitrate_kbps")
            .or_else(|| value.get("max_bitrate_kbps"))
            .and_then(|v| v.as_i64())
        {
            self.bitrate_kbps = bitrate.clamp(500, 50_000) as u32;
        }
        if let Some(bw) = value.get("bandwidth_mbps").and_then(|v| v.as_i64()) {
            if value.get("stream_resolution").is_none() {
                self.max_width = bandwidth_to_max_width(bw as u32);
                self.bitrate_kbps = bandwidth_to_bitrate_kbps(bw as u32);
            }
        }
        if let Some(adj) = value.get("adjust_for_network").and_then(|v| v.as_bool()) {
            self.adjust_for_network = adj;
        }
        if let Some(cd) = value.get("color_depth").and_then(|v| v.as_str()) {
            match cd {
                "low" => {
                    self.bitrate_kbps = self.bitrate_kbps.min(2_000);
                    self.max_width = self.max_width.min(720);
                }
                "medium" => {
                    self.bitrate_kbps = self.bitrate_kbps.clamp(2_000, 5_000);
                    self.max_width = self.max_width.min(1280);
                }
                _ => {}
            }
        }
        if self.adjust_for_network {
            let mbps = value
                .get("bandwidth_mbps")
                .and_then(|v| v.as_i64())
                .unwrap_or(15) as u32;
            self.bitrate_kbps = self
                .bitrate_kbps
                .min(bandwidth_to_bitrate_kbps(mbps).max(1_000));
        }
        Ok(())
    }

    pub fn select_monitor(&mut self, index: usize) -> Result<()> {
        if index >= self.monitors.len() {
            anyhow::bail!("Invalid monitor index: {}", index);
        }
        self.selected_monitor = index;
        Ok(())
    }

    pub fn monitors(&self) -> &[MonitorInfo] {
        &self.monitors
    }

    pub fn selected_monitor(&self) -> Option<&MonitorInfo> {
        self.monitors().get(self.selected_monitor)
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
            "selected": self.selected_monitor,
        })
    }
}

fn stream_resolution_preset(preset: &str) -> (u32, u32) {
    match preset {
        "low" => (640, 1_500),
        "balanced" => (960, 3_000),
        "high" => (1280, 6_000),
        "ultra" => (1920, 10_000),
        _ => (1280, 6_000),
    }
}

fn bandwidth_to_max_width(mbps: u32) -> u32 {
    match mbps {
        0 => 1280,
        1..=5 => 640,
        6..=15 => 960,
        16..=40 => 1280,
        _ => 1920,
    }
}

fn bandwidth_to_bitrate_kbps(mbps: u32) -> u32 {
    match mbps {
        0 => 6_000,
        1..=5 => 1_500,
        6..=15 => 3_000,
        16..=40 => 6_000,
        _ => 10_000,
    }
}

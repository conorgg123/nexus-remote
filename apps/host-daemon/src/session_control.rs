//! Shared live session state updated from mobile.

use anyhow::{Context, Result};
use serde_json::json;

use crate::capture::{CaptureConfig, MonitorInfo, ScreenCapturer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamSettings {
    pub target_fps: u32,
    pub max_width: u32,
    pub bitrate_kbps: u32,
    pub selected_monitor: usize,
    pub crop_region: Option<StreamRegion>,
}

pub struct SessionControl {
    monitors: Vec<MonitorInfo>,
    selected_monitor: usize,
    target_fps: u32,
    max_width: u32,
    bitrate_kbps: u32,
    adjust_for_network: bool,
    crop_region: Option<StreamRegion>,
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
            crop_region: None,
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
            crop_region: self.crop_region,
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
        if let Some(crop) = value.get("stream_crop") {
            self.crop_region = parse_stream_region(crop, self.selected_monitor())?;
        }
        if value
            .get("clear_stream_crop")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        {
            self.crop_region = None;
        }
        Ok(())
    }

    pub fn select_monitor(&mut self, index: usize) -> Result<()> {
        if index >= self.monitors.len() {
            anyhow::bail!("Invalid monitor index: {}", index);
        }
        if self.selected_monitor == index {
            return Ok(());
        }
        self.selected_monitor = index;
        self.crop_region = None;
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

fn parse_stream_region(
    value: &serde_json::Value,
    monitor: Option<&MonitorInfo>,
) -> Result<Option<StreamRegion>> {
    let Some(monitor) = monitor else {
        return Ok(None);
    };
    let x = value.get("x").and_then(|v| v.as_i64()).unwrap_or(0).max(0) as u32;
    let y = value.get("y").and_then(|v| v.as_i64()).unwrap_or(0).max(0) as u32;
    let width = value
        .get("width")
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
        .max(0) as u32;
    let height = value
        .get("height")
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
        .max(0) as u32;
    if width < 64 || height < 64 {
        return Ok(None);
    }
    if x >= monitor.width || y >= monitor.height {
        return Ok(None);
    }
    let right = x.saturating_add(width).min(monitor.width);
    let bottom = y.saturating_add(height).min(monitor.height);
    let clipped_width = right.saturating_sub(x);
    let clipped_height = bottom.saturating_sub(y);
    if clipped_width < 64 || clipped_height < 64 {
        return Ok(None);
    }
    Ok(Some(StreamRegion {
        x,
        y,
        width: clipped_width,
        height: clipped_height,
    }))
}

fn stream_resolution_preset(preset: &str) -> (u32, u32) {
    match preset {
        "low" => (640, 1_500),
        "balanced" => (960, 3_000),
        "high" => (1280, 12_000),
        "ultra" => (1280, 16_000),
        _ => (1280, 12_000),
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
        16..=40 => 12_000,
        _ => 16_000,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor() -> MonitorInfo {
        MonitorInfo {
            index: 0,
            name: "Test".to_string(),
            width: 1920,
            height: 1080,
            x: 0,
            y: 0,
            is_primary: true,
            scale_factor: 1.0,
        }
    }

    #[test]
    fn parse_stream_region_clips_to_monitor() {
        let value = json!({
            "x": 1800,
            "y": 900,
            "width": 400,
            "height": 400,
        });

        let region = parse_stream_region(&value, Some(&monitor()))
            .unwrap()
            .unwrap();

        assert_eq!(
            region,
            StreamRegion {
                x: 1800,
                y: 900,
                width: 120,
                height: 180,
            }
        );
    }

    #[test]
    fn parse_stream_region_rejects_tiny_crop() {
        let value = json!({
            "x": 0,
            "y": 0,
            "width": 20,
            "height": 20,
        });

        assert!(parse_stream_region(&value, Some(&monitor()))
            .unwrap()
            .is_none());
    }

    #[test]
    fn high_profile_uses_smooth_phone_bitrate() {
        assert_eq!(stream_resolution_preset("high"), (1280, 12_000));
        assert_eq!(stream_resolution_preset("ultra"), (1280, 16_000));
        assert_eq!(bandwidth_to_bitrate_kbps(40), 12_000);
        assert_eq!(bandwidth_to_bitrate_kbps(100), 16_000);
    }

    #[test]
    fn selecting_current_monitor_preserves_crop_region() {
        let mut control = SessionControl {
            monitors: vec![monitor()],
            selected_monitor: 0,
            target_fps: 60,
            max_width: 1280,
            bitrate_kbps: 12_000,
            adjust_for_network: false,
            crop_region: Some(StreamRegion {
                x: 10,
                y: 20,
                width: 300,
                height: 200,
            }),
        };

        control.select_monitor(0).unwrap();

        assert_eq!(
            control.crop_region,
            Some(StreamRegion {
                x: 10,
                y: 20,
                width: 300,
                height: 200,
            })
        );
    }
}

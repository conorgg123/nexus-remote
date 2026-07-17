use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum AudioBackend {
    Wasapi,
    CoreAudio,
    PipeWire,
    Unsupported,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AudioCaptureConfig {
    pub enabled: bool,
    pub opus_bitrate_bps: u32,
    pub sample_rate_hz: u32,
}

impl Default for AudioCaptureConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            opus_bitrate_bps: 96_000,
            sample_rate_hz: 48_000,
        }
    }
}

pub fn system_audio_backend() -> AudioBackend {
    #[cfg(target_os = "windows")]
    {
        AudioBackend::Wasapi
    }
    #[cfg(target_os = "macos")]
    {
        AudioBackend::CoreAudio
    }
    #[cfg(target_os = "linux")]
    {
        AudioBackend::PipeWire
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        AudioBackend::Unsupported
    }
}

pub fn opus_sync_hint_ms(video_pts_ms: u64, audio_pts_ms: u64) -> i64 {
    audio_pts_ms as i64 - video_pts_ms as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_audio_sync_delta() {
        assert_eq!(opus_sync_hint_ms(1_000, 1_020), 20);
        assert_eq!(opus_sync_hint_ms(1_020, 1_000), -20);
    }
}

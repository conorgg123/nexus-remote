use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioCaptureBackend {
    Wasapi,
    CoreAudio,
    PipeWire,
    Unsupported,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AudioStreamConfig {
    pub enabled: bool,
    pub sample_rate_hz: u32,
    pub channels: u16,
    pub opus_bitrate_bps: u32,
}

impl Default for AudioStreamConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            sample_rate_hz: 48_000,
            channels: 2,
            opus_bitrate_bps: 96_000,
        }
    }
}

pub fn platform_audio_backend() -> AudioCaptureBackend {
    #[cfg(target_os = "windows")]
    {
        return AudioCaptureBackend::Wasapi;
    }
    #[cfg(target_os = "macos")]
    {
        return AudioCaptureBackend::CoreAudio;
    }
    #[cfg(target_os = "linux")]
    {
        return AudioCaptureBackend::PipeWire;
    }
    #[allow(unreachable_code)]
    AudioCaptureBackend::Unsupported
}

pub fn validate_audio_config(config: &AudioStreamConfig) -> Result<()> {
    anyhow::ensure!(
        matches!(config.sample_rate_hz, 44_100 | 48_000),
        "unsupported audio sample rate"
    );
    anyhow::ensure!(
        matches!(config.channels, 1 | 2),
        "unsupported channel count"
    );
    anyhow::ensure!(
        (16_000..=256_000).contains(&config.opus_bitrate_bps),
        "unsupported Opus bitrate"
    );
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedAudioFrame {
    pub timestamp_ms: u64,
    pub opus_payload: Vec<u8>,
}

pub fn package_opus_frame(timestamp_ms: u64, opus_payload: Vec<u8>) -> Result<EncodedAudioFrame> {
    anyhow::ensure!(!opus_payload.is_empty(), "empty Opus payload");
    Ok(EncodedAudioFrame {
        timestamp_ms,
        opus_payload,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_audio_config_is_opus_ready() {
        let config = AudioStreamConfig::default();
        assert_eq!(config.sample_rate_hz, 48_000);
        assert_eq!(config.channels, 2);
        assert_eq!(config.opus_bitrate_bps, 96_000);
        assert!(validate_audio_config(&config).is_ok());
    }

    #[test]
    fn rejects_invalid_audio_config() {
        let mut config = AudioStreamConfig::default();
        config.sample_rate_hz = 8_000;
        assert!(validate_audio_config(&config).is_err());
    }

    #[test]
    fn packages_non_empty_opus_frames() {
        let frame = package_opus_frame(42, vec![1, 2, 3]).unwrap();
        assert_eq!(frame.timestamp_ms, 42);
        assert_eq!(frame.opus_payload, vec![1, 2, 3]);
        assert!(package_opus_frame(42, vec![]).is_err());
    }
}

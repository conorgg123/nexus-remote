//! Configuration module
//!
//! Handles application configuration loading and saving

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Application configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Rendezvous server URL
    pub rendezvous_server: String,

    /// STUN servers for NAT traversal
    pub stun_servers: Vec<String>,

    /// Relay server URL (fallback)
    pub relay_server: Option<String>,

    /// Display settings
    pub display: DisplayConfig,

    /// Network settings
    pub network: NetworkConfig,

    /// Security settings
    pub security: SecurityConfig,
}

/// Display configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayConfig {
    /// Target frame rate
    pub target_fps: u32,

    /// Max bitrate in kbps
    pub max_bitrate_kbps: u32,

    /// Enable hardware encoding
    pub hardware_encoding: bool,

    /// Default display index (0 = primary)
    pub default_display: usize,
}

/// Network configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkConfig {
    /// Port for incoming connections (0 = auto)
    pub listen_port: u16,

    /// Enable relay fallback
    pub enable_relay: bool,

    /// Connection timeout in seconds
    pub connection_timeout_secs: u32,
}

/// Security configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityConfig {
    /// E2EE enforcement mode. P0 defaults to Demo; P1.8 flips to Enforced.
    #[serde(default)]
    pub mode: SecurityMode,

    /// Require pairing for new connections
    pub require_pairing: bool,

    /// Session timeout in minutes (0 = no timeout)
    pub session_timeout_mins: u32,

    /// Allow unattended access
    pub allow_unattended: bool,

    /// Block all remote control/input mutation while still allowing viewing.
    #[serde(default)]
    pub view_only: bool,

    /// Require an explicit per-session control confirmation before input is accepted.
    #[serde(default)]
    pub require_control_confirmation: bool,

    /// Input token-bucket refill rate per session.
    #[serde(default = "default_input_rate_limit_per_sec")]
    pub input_rate_limit_per_sec: u32,

    /// Input token-bucket burst capacity per session.
    #[serde(default = "default_input_burst")]
    pub input_burst: u32,

    /// Max text clipboard payload accepted from a client.
    #[serde(default = "default_max_clipboard_bytes")]
    pub max_clipboard_bytes: usize,

    /// Idle timeout in minutes (0 = disabled).
    #[serde(default)]
    pub idle_timeout_mins: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SecurityMode {
    #[default]
    Demo,
    Enforced,
}

impl SecurityMode {
    pub fn from_env_value(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "demo" | "0" | "false" | "off" => Some(Self::Demo),
            "enforced" | "enforce" | "1" | "true" | "on" => Some(Self::Enforced),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Demo => "demo",
            Self::Enforced => "enforced",
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        let rendezvous_server = std::env::var("NEXUS_RENDEZVOUS_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:18080".to_string());
        let relay_server = std::env::var("NEXUS_RELAY_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:18081".to_string());
        let stun_server =
            stun_from_relay_url(&relay_server).unwrap_or_else(|| "stun:127.0.0.1:3478".to_string());

        Self {
            rendezvous_server,
            stun_servers: vec![stun_server],
            relay_server: Some(relay_server),
            display: DisplayConfig::default(),
            network: NetworkConfig::default(),
            security: SecurityConfig::default(),
        }
    }
}

fn stun_from_relay_url(relay_url: &str) -> Option<String> {
    let without_scheme = relay_url
        .strip_prefix("http://")
        .or_else(|| relay_url.strip_prefix("https://"))
        .unwrap_or(relay_url);
    let host = without_scheme
        .split('/')
        .next()
        .and_then(|authority| authority.split(':').next())
        .filter(|host| !host.is_empty())?;
    Some(format!("stun:{host}:3478"))
}

impl Default for DisplayConfig {
    fn default() -> Self {
        Self {
            target_fps: 60,
            max_bitrate_kbps: 8000,
            hardware_encoding: true,
            default_display: 0,
        }
    }
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            listen_port: 0,
            enable_relay: true,
            connection_timeout_secs: 30,
        }
    }
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            mode: SecurityMode::Enforced,
            require_pairing: true,
            session_timeout_mins: 0,
            allow_unattended: false,
            view_only: false,
            require_control_confirmation: false,
            input_rate_limit_per_sec: default_input_rate_limit_per_sec(),
            input_burst: default_input_burst(),
            max_clipboard_bytes: default_max_clipboard_bytes(),
            idle_timeout_mins: 0,
        }
    }
}

fn default_input_rate_limit_per_sec() -> u32 {
    120
}

fn default_input_burst() -> u32 {
    240
}

fn default_max_clipboard_bytes() -> usize {
    1024 * 1024
}

impl Config {
    /// Load configuration from file, falling back to defaults merged with environment
    pub fn load_or_default() -> Self {
        let mut config = Self::load().unwrap_or_else(|_| Config::default());
        config.apply_env_overrides();
        config
    }

    /// Override config from environment (takes precedence over saved file)
    pub fn apply_env_overrides(&mut self) {
        if let Ok(v) = std::env::var("NEXUS_RENDEZVOUS_URL") {
            if !v.is_empty() {
                self.rendezvous_server = v;
            }
        }
        if let Ok(v) = std::env::var("NEXUS_RELAY_URL") {
            if !v.is_empty() {
                self.relay_server = Some(v);
            }
        }
        if let Ok(v) = std::env::var("NEXUS_SECURITY_MODE") {
            if let Some(mode) = SecurityMode::from_env_value(&v) {
                self.security.mode = release_safe_security_mode(mode);
            }
        }
        if let Ok(v) = std::env::var("NEXUS_DEMO_MODE") {
            if let Some(mode) = SecurityMode::from_env_value(&v) {
                self.security.mode = release_safe_security_mode(mode);
            }
        }
        if let Ok(v) = std::env::var("NEXUS_VIEW_ONLY") {
            if let Some(enabled) = parse_bool_env(&v) {
                self.security.view_only = enabled;
            }
        }
        if let Ok(v) = std::env::var("NEXUS_REQUIRE_CONTROL_CONFIRMATION") {
            if let Some(enabled) = parse_bool_env(&v) {
                self.security.require_control_confirmation = enabled;
            }
        }
        if let Ok(v) = std::env::var("NEXUS_SESSION_TIMEOUT_MINS") {
            if let Ok(mins) = v.parse::<u32>() {
                self.security.session_timeout_mins = mins;
            }
        }
        if let Ok(v) = std::env::var("NEXUS_IDLE_TIMEOUT_MINS") {
            if let Ok(mins) = v.parse::<u32>() {
                self.security.idle_timeout_mins = mins;
            }
        }
        if let Ok(v) = std::env::var("NEXUS_INPUT_RATE_LIMIT_PER_SEC") {
            if let Ok(rate) = v.parse::<u32>() {
                self.security.input_rate_limit_per_sec = rate.max(1);
            }
        }
        if let Ok(v) = std::env::var("NEXUS_INPUT_BURST") {
            if let Ok(burst) = v.parse::<u32>() {
                self.security.input_burst = burst.max(1);
            }
        }
        if let Ok(v) = std::env::var("NEXUS_MAX_CLIPBOARD_BYTES") {
            if let Ok(bytes) = v.parse::<usize>() {
                self.security.max_clipboard_bytes = bytes;
            }
        }
    }

    /// Load configuration from file
    pub fn load() -> Result<Self> {
        let config_path = Self::config_path()?;

        if config_path.exists() {
            let contents =
                std::fs::read_to_string(&config_path).context("Failed to read config file")?;
            let config: Config =
                toml::from_str(&contents).context("Failed to parse config file")?;
            Ok(config)
        } else {
            Err(anyhow::anyhow!("Config file not found"))
        }
    }

    /// Save configuration to file
    pub fn save(&self) -> Result<()> {
        let config_path = Self::config_path()?;

        if let Some(parent) = config_path.parent() {
            std::fs::create_dir_all(parent).context("Failed to create config directory")?;
        }

        let contents = toml::to_string_pretty(self).context("Failed to serialize config")?;
        std::fs::write(&config_path, contents).context("Failed to write config file")?;

        Ok(())
    }

    /// Get config file path
    fn config_path() -> Result<PathBuf> {
        let dirs = directories::ProjectDirs::from("com", "nexus", "host-daemon")
            .context("Failed to get project directories")?;
        Ok(dirs.config_dir().join("config.toml"))
    }

    pub fn security_mode(&self) -> SecurityMode {
        self.security.mode
    }
}

fn release_safe_security_mode(mode: SecurityMode) -> SecurityMode {
    if cfg!(debug_assertions) {
        mode
    } else {
        SecurityMode::Enforced
    }
}

fn parse_bool_env(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = Config::default();
        assert_eq!(config.display.target_fps, 60);
        assert_eq!(config.security_mode(), SecurityMode::Enforced);
        assert!(config.security.require_pairing);
    }

    #[test]
    fn parses_security_mode_env_values() {
        assert_eq!(
            SecurityMode::from_env_value("enforced"),
            Some(SecurityMode::Enforced)
        );
        assert_eq!(
            SecurityMode::from_env_value("demo"),
            Some(SecurityMode::Demo)
        );
        assert_eq!(SecurityMode::from_env_value("nonsense"), None);
    }
}

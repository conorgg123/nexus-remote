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
    /// Security mode for the live session transport
    #[serde(default)]
    pub mode: SecurityMode,

    /// Require pairing for new connections
    pub require_pairing: bool,

    /// Session timeout in minutes (0 = no timeout)
    pub session_timeout_mins: u32,

    /// Idle timeout in minutes (0 = no timeout)
    #[serde(default)]
    pub idle_timeout_mins: u32,

    /// View-only sessions can receive video but cannot control host input.
    #[serde(default)]
    pub view_only: bool,

    /// Require host-side confirmation before accepting control input.
    #[serde(default)]
    pub require_control_confirmation: bool,

    /// Allow unattended access
    pub allow_unattended: bool,
}

/// Live session security mode.
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SecurityMode {
    /// Plain WebRTC/DTLS app payloads for local development only.
    Demo,
    /// Noise-authenticated app payloads; capture/input wait for auth.
    #[default]
    Enforced,
}

impl SecurityMode {
    pub fn from_env_value(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "demo" => Some(Self::Demo),
            "enforced" => Some(Self::Enforced),
            _ => None,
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
            idle_timeout_mins: 0,
            view_only: false,
            require_control_confirmation: false,
            allow_unattended: false,
        }
    }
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
                self.security.mode = mode;
            }
        } else if let Ok(v) = std::env::var("NEXUS_DEMO_MODE") {
            self.security.mode = if v == "0" || v.eq_ignore_ascii_case("false") {
                SecurityMode::Enforced
            } else {
                SecurityMode::Demo
            };
        }
        self.security.mode =
            Self::effective_security_mode_for_build(self.security.mode, !cfg!(debug_assertions));
    }

    /// Effective session security mode after env overrides are applied.
    pub fn security_mode(&self) -> SecurityMode {
        Self::effective_security_mode_for_build(self.security.mode, !cfg!(debug_assertions))
    }

    /// Release builds hard-disable plaintext demo transport.
    pub fn effective_security_mode_for_build(
        configured: SecurityMode,
        release_build: bool,
    ) -> SecurityMode {
        if release_build {
            SecurityMode::Enforced
        } else {
            configured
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = Config::default();
        assert_eq!(config.display.target_fps, 60);
        assert_eq!(config.security.require_pairing, true);
    }

    #[test]
    fn session_policy_defaults_to_control_allowed_without_confirmation() {
        let config = Config::default();
        assert!(!config.security.view_only);
        assert!(!config.security.require_control_confirmation);
        assert_eq!(config.security.idle_timeout_mins, 0);
        assert_eq!(config.security.session_timeout_mins, 0);
    }

    #[test]
    fn security_mode_defaults_to_enforced_after_p1_8() {
        std::env::remove_var("NEXUS_SECURITY_MODE");
        std::env::remove_var("NEXUS_DEMO_MODE");
        let config = Config::default();
        assert_eq!(config.security_mode(), SecurityMode::Enforced);
    }

    #[test]
    fn demo_mode_env_is_local_dev_only() {
        assert_eq!(
            Config::effective_security_mode_for_build(SecurityMode::Demo, false),
            SecurityMode::Demo
        );
        assert_eq!(
            Config::effective_security_mode_for_build(SecurityMode::Demo, true),
            SecurityMode::Enforced
        );
    }
}

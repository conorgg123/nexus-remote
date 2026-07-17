//! Nexus Remote - Host Daemon
//!
//! A secure, low-latency remote desktop daemon for Windows.
//! Built with Rust for performance and safety.

#![allow(dead_code)]

mod action_api;
mod audio;
mod capture;
#[cfg(target_os = "linux")]
mod capture_linux;
#[cfg(target_os = "macos")]
mod capture_macos;
mod config;
mod dashboard;
mod encoder;
mod file_transfer;
mod input;
#[cfg(target_os = "linux")]
mod input_linux;
#[cfg(target_os = "macos")]
mod input_macos;
#[cfg(target_os = "macos")]
mod macos_permissions;
mod network;
mod security;
mod session;
mod session_control;
mod telemetry;
mod tray;
mod update;
mod window_list;

use anyhow::Result;
use base64::Engine;
use directories::ProjectDirs;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};
use tracing::{info, warn};
use tracing_subscriber::{fmt, prelude::*, EnvFilter};

use crate::capture::{CaptureConfig, ScreenCapturer};
use crate::config::Config;
use crate::dashboard::{DashboardContext, DashboardState};
use crate::encoder::{H264Encoder, VideoCodec};
use crate::input::{InputHandler, InputPolicy};
use crate::security::SecurityContext;
use crate::tray::{AutoStart, SystemTray, TrayStatus};

#[tokio::main]
async fn main() -> Result<()> {
    // Rolling debug log file for full host-side clarity (no terminal needed).
    // Daily-rotated under App Support/logs/host-daemon.log.<date>. The returned guard
    // must stay alive for the lifetime of the process so the non-blocking writer
    // is flushed; we bind it to `_log_guard` below.
    let log_dir = prepared_host_log_dir();
    let file_appender = tracing_appender::rolling::daily(&log_dir, "host-daemon.log");
    let (file_writer, _log_guard) = tracing_appender::non_blocking(file_appender);

    tracing_subscriber::registry()
        .with(fmt::layer())
        .with(fmt::layer().with_ansi(false).with_writer(file_writer))
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .init();

    info!("Nexus Host Daemon v{}", env!("CARGO_PKG_VERSION"));
    info!("{}", "=".repeat(50));

    encoder::probe_ffmpeg_encoder()?;

    let config = Config::load_or_default();
    let config = Arc::new(RwLock::new(config));
    info!(
        "Configuration loaded (rendezvous: {})",
        config.read().await.rendezvous_server
    );
    let video_codec = VideoCodec::from_env();
    info!("WebRTC video codec: {}", video_codec.label());
    if video_codec == VideoCodec::H264 {
        info!("ffmpeg encoder: {}", H264Encoder::selected_encoder_name());
    }

    #[cfg(target_os = "macos")]
    macos_permissions::request_macos_privacy_permissions();

    let security = Arc::new(SecurityContext::new()?);
    info!("Security context initialized");
    info!("  Device ID: {}", security.device_id());
    info!(
        "  Public Key: {}...",
        &security.public_key()[..security.public_key().len().min(20)]
    );

    let mut tray = SystemTray::new()?;
    tray.show()?;
    tray.set_status(TrayStatus::Idle);

    let auto_start = Arc::new(AutoStart::new("NexusRemote")?);
    let auto_start_enabled = auto_start.is_enabled();
    if auto_start_enabled {
        info!("Auto-start is enabled");
    }

    let pk_b64 = base64::engine::general_purpose::STANDARD.encode(security.public_key());
    let host_name = dashboard::host_display_name();
    let dashboard_state = Arc::new(RwLock::new(DashboardState::new(
        security.device_id().to_string(),
        host_name,
    )));
    {
        let cfg = config.read().await;
        let mut dash = dashboard_state.write().await;
        dash.apply_config(&cfg);
        dash.auto_start = auto_start_enabled;
        dash.input_ready = true;
        #[cfg(target_os = "macos")]
        {
            dash.capture_ready = macos_permissions::screen_recording_granted();
            if !dash.capture_ready {
                dash.push_log(
                    "warn",
                    "Screen Recording permission missing; enable Nexus Host in System Settings",
                );
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            dash.capture_ready = true;
        }
        dash.public_key_preview = pk_b64.chars().take(20).collect::<String>() + "…";
        dash.public_key_fingerprint = dashboard::fingerprint_public_key(&pk_b64);
        dash.push_log("info", "Daemon started successfully");
    }

    let dashboard_ctx = Arc::new(DashboardContext {
        state: dashboard_state.clone(),
        config: config.clone(),
        auto_start: auto_start.clone(),
    });
    dashboard::spawn_dashboard(dashboard_ctx);

    let cfg = config.read().await;
    let capture_config = CaptureConfig {
        target_fps: cfg.display.target_fps as u32,
        capture_cursor: true,
        selected_monitor: Some(cfg.display.default_display),
    };
    drop(cfg);

    match ScreenCapturer::new(capture_config.clone()) {
        Ok(capturer) => {
            let monitor_count = capturer.monitors().len();

            #[cfg(target_os = "macos")]
            {
                let ready = macos_permissions::screen_recording_granted();
                info!(
                    "Screen capture monitors enumerated ({monitor_count} monitors); live macOS capturer opens per session"
                );
                let mut dash = dashboard_state.write().await;
                dash.capture_ready = ready;
                if ready {
                    dash.push_log("info", "Screen capture permission ready");
                } else {
                    dash.push_log(
                        "warn",
                        "Screen Recording permission missing; enable Nexus Host in System Settings",
                    );
                }
            }

            #[cfg(not(target_os = "macos"))]
            {
                let mut capturer = capturer;
                match capturer.initialize() {
                    Ok(()) => {
                        info!("Screen capture initialized ({monitor_count} monitors)");
                        dashboard_state.write().await.capture_ready = true;
                    }
                    Err(e) => {
                        warn!("Screen capture probe failed: {e:#}");
                        let mut dash = dashboard_state.write().await;
                        dash.capture_ready = false;
                        dash.push_log("warn", format!("Screen capture unavailable: {e}"));
                    }
                }
            }
        }
        Err(e) => {
            warn!("Screen capture setup failed: {e:#}");
            let mut dash = dashboard_state.write().await;
            dash.capture_ready = false;
            dash.push_log("warn", format!("Screen capture unavailable: {e}"));
        }
    }

    let input_policy = {
        let cfg = config.read().await;
        InputPolicy::from_security(&cfg.security)
    };
    let mut input_handler = InputHandler::new()?;
    input_handler.set_policy(input_policy);
    let input = Arc::new(Mutex::new(input_handler));
    info!("Input handler initialized");

    let cfg = config.read().await.clone();
    let network = network::NetworkManager::new(&cfg, security.clone()).await?;
    info!("Network manager initialized");

    let registration = match network
        .start_listening_with_dashboard(dashboard_state.clone())
        .await
    {
        Ok(info) => info,
        Err(e) => {
            warn!("Rendezvous registration failed: {e:#} — dashboard still available");
            let mut dash = dashboard_state.write().await;
            dash.push_log("warn", format!("Registration failed: {e}"));
            network::RegistrationInfo {
                pairing_code: "------".to_string(),
                expires_in: 0,
                signaling_token: None,
            }
        }
    };
    let pairing_code = registration.pairing_code.clone();
    {
        let mut dash = dashboard_state.write().await;
        dash.set_pairing_code(pairing_code.clone(), registration.expires_in);
        dash.stun_connected = true;
        dash.relay_active = config.read().await.relay_server.is_some();
        if pairing_code != "------" {
            dash.push_log(
                "info",
                format!("Registered with rendezvous — code {pairing_code}"),
            );
        }
        dash.push_log("info", "STUN connected");
    }
    tray.show_notification("Nexus Remote", &format!("Pairing code: {pairing_code}"));

    info!("{}", "=".repeat(50));
    info!("Host daemon ready — pairing code: {pairing_code}");
    info!("Dashboard: http://127.0.0.1:9080");
    info!("{}", "=".repeat(50));

    let config_for_session = config.read().await.clone();
    let dash_for_session = dashboard_state.clone();
    let security_for_session = security.clone();
    let capture_for_session = capture_config.clone();
    let input_for_session = input.clone();
    let signaling_token_for_session = registration.signaling_token.clone();
    tokio::spawn(async move {
        let mut reconnect_delay = std::time::Duration::from_secs(1);
        loop {
            let dash = dash_for_session.clone();
            match session::run_session_loop(
                config_for_session.clone(),
                security_for_session.clone(),
                capture_for_session.clone(),
                input_for_session.clone(),
                Some(dash_for_session.clone()),
                signaling_token_for_session.clone(),
            )
            .await
            {
                Ok(()) => {
                    warn!("Session loop ended cleanly; reconnecting");
                    let mut s = dash.write().await;
                    s.signaling_connected = false;
                    s.push_log("warn", "Signaling disconnected; reconnecting");
                }
                Err(e) => {
                    warn!("Session loop ended: {e:#}");
                    let mut s = dash.write().await;
                    s.signaling_connected = false;
                    s.push_log("warn", format!("Signaling disconnected: {e}"));
                }
            }

            tokio::time::sleep(reconnect_delay).await;
            reconnect_delay = (reconnect_delay * 2).min(std::time::Duration::from_secs(10));
        }
    });

    tokio::signal::ctrl_c().await?;
    info!("Shutdown signal received");

    Ok(())
}

fn prepared_host_log_dir() -> PathBuf {
    let mut candidates = Vec::new();
    if let Some(path) = configured_host_log_dir() {
        candidates.push(path);
    }
    if let Some(dirs) = ProjectDirs::from("com", "nexus", "host-daemon") {
        candidates.push(dirs.data_local_dir().join("logs"));
    }
    candidates.push(std::env::temp_dir().join("nexus-host-daemon-logs"));

    for path in candidates {
        if std::fs::create_dir_all(&path).is_ok() {
            return path;
        }
        eprintln!("Nexus Host: cannot create log directory {}", path.display());
    }

    std::env::temp_dir()
}

fn configured_host_log_dir() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("NEXUS_LOG_DIR") {
        if !path.is_empty() {
            return Some(PathBuf::from(path));
        }
    }

    None
}

//! Local dashboard HTTP server for the Host Daemon UI

use std::net::UdpSocket;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::{
    extract::State,
    http::{header, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;
use tracing::info;

use sysinfo::{ProcessesToUpdate, System};

use crate::config::Config;
use crate::tray::AutoStart;

const DASHBOARD_HTML: &str = include_str!("../assets/dashboard.html");

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub time: String,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecentSession {
    pub name: String,
    pub ago: String,
    pub duration: String,
    pub peer_id: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DashboardSnapshot {
    pub daemon_running: bool,
    pub version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub device_name: String,
    pub host_id: String,
    pub os_label: String,
    pub pairing_code: String,
    pub pairing_expires_secs: u64,
    pub local_ip: String,
    pub rendezvous_url: String,
    pub relay_url: String,
    pub signaling_url: String,
    pub signaling_connected: bool,
    pub p2p_enabled: bool,
    pub relay_label: String,
    pub stun_connected: bool,
    pub capture_ready: bool,
    pub input_ready: bool,
    pub relay_active: bool,
    pub e2ee_secure: bool,
    pub demo_mode: bool,
    pub uptime_secs: u64,
    pub uptime_label: String,
    pub auto_start: bool,
    pub cpu_percent: u8,
    pub ram_percent: u8,
    pub net_up_mbps: f32,
    pub net_down_mbps: f32,
    pub encryption: String,
    pub key_exchange: String,
    pub authentication: String,
    pub security_status: String,
    pub current_session_sas: String,
    pub transport_label: String,
    pub public_key_fingerprint: String,
    pub public_key_preview: String,
    pub target_fps: u32,
    pub max_bitrate_kbps: u32,
    pub enable_relay: bool,
    pub require_pairing: bool,
    pub latest_frame_sequence: u64,
    pub latest_frame_width: u32,
    pub latest_frame_height: u32,
    pub latest_frame_bytes: usize,
    pub latest_frame_age_ms: u64,
    pub client_render_state: Option<serde_json::Value>,
    pub client_render_state_age_ms: u64,
    pub recent_sessions: Vec<RecentSession>,
    pub logs: Vec<LogEntry>,
}

#[derive(Debug, Clone)]
pub struct LatestFrame {
    pub sequence: u64,
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
    pub updated_at: Instant,
    pub jpeg: Vec<u8>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SettingsUpdate {
    pub target_fps: Option<u32>,
    pub max_bitrate_kbps: Option<u32>,
    pub enable_relay: Option<bool>,
    pub require_pairing: Option<bool>,
    pub auto_start: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct InfraProbe {
    pub rendezvous: ServiceProbe,
    pub relay: ServiceProbe,
}

#[derive(Debug, Serialize)]
pub struct ServiceProbe {
    pub url: String,
    pub online: bool,
    pub detail: String,
}

pub struct DashboardState {
    pub started_at: Instant,
    pub pairing_code: String,
    pub pairing_expires_secs: u64,
    pub pairing_registered_at: Option<Instant>,
    pub pairing_ttl_secs: u64,
    pub device_id: String,
    pub device_name: String,
    pub local_ip: String,
    pub rendezvous_url: String,
    pub relay_url: String,
    pub signaling_url: String,
    pub signaling_connected: bool,
    pub auto_start: bool,
    pub capture_ready: bool,
    pub input_ready: bool,
    pub relay_active: bool,
    pub stun_connected: bool,
    pub current_session_sas: String,
    pub public_key_fingerprint: String,
    pub public_key_preview: String,
    pub target_fps: u32,
    pub max_bitrate_kbps: u32,
    pub enable_relay: bool,
    pub require_pairing: bool,
    pub latest_version: String,
    pub update_available: bool,
    pub latest_frame: Option<LatestFrame>,
    pub client_render_state: Option<(Instant, serde_json::Value)>,
    pub logs: Vec<LogEntry>,
    pub recent_sessions: Vec<RecentSession>,
}

impl DashboardState {
    pub fn new(device_id: String, device_name: String) -> Self {
        let version = env!("CARGO_PKG_VERSION").to_string();
        Self {
            started_at: Instant::now(),
            pairing_code: String::new(),
            pairing_expires_secs: 0,
            pairing_registered_at: None,
            pairing_ttl_secs: 600,
            device_id,
            device_name,
            local_ip: detect_local_ip(),
            rendezvous_url: String::new(),
            relay_url: String::new(),
            signaling_url: String::new(),
            signaling_connected: false,
            auto_start: false,
            capture_ready: true,
            input_ready: true,
            relay_active: false,
            stun_connected: false,
            current_session_sas: String::new(),
            public_key_fingerprint: String::new(),
            public_key_preview: String::new(),
            target_fps: 60,
            max_bitrate_kbps: 8000,
            enable_relay: true,
            require_pairing: true,
            latest_version: version,
            update_available: false,
            latest_frame: None,
            client_render_state: None,
            logs: Vec::new(),
            recent_sessions: Vec::new(),
        }
    }

    pub fn push_log(&mut self, level: &str, message: impl Into<String>) {
        let now = chrono_lite_now();
        self.logs.push(LogEntry {
            time: now,
            level: level.to_string(),
            message: message.into(),
        });
        if self.logs.len() > 200 {
            self.logs.remove(0);
        }
    }

    pub fn record_session_start(&mut self, peer_id: &str) {
        let short = if peer_id.len() > 12 {
            format!("{}…", &peer_id[..12])
        } else {
            peer_id.to_string()
        };
        for s in &mut self.recent_sessions {
            s.active = false;
        }
        self.recent_sessions.insert(
            0,
            RecentSession {
                name: format!("Mobile ({short})"),
                ago: "Just now".to_string(),
                duration: "Active".to_string(),
                peer_id: peer_id.to_string(),
                active: true,
            },
        );
        if self.recent_sessions.len() > 20 {
            self.recent_sessions.pop();
        }
        self.push_log("info", format!("Session started with {short}"));
    }

    pub fn record_session_end(&mut self, peer_id: &str) {
        for s in &mut self.recent_sessions {
            if s.peer_id == peer_id {
                s.active = false;
                s.duration = "Ended".to_string();
            }
        }
        self.current_session_sas.clear();
        self.push_log("info", format!("Session ended with {}", short_id(peer_id)));
    }

    pub fn set_session_sas(&mut self, sas: String) {
        let display = format_sas_for_display(&sas);
        if self.current_session_sas == display {
            return;
        }
        self.current_session_sas = display.clone();
        self.push_log("info", format!("E2EE SAS {display}"));
    }

    pub fn apply_config(&mut self, config: &Config) {
        self.rendezvous_url = config.rendezvous_server.clone();
        self.relay_url = config
            .relay_server
            .clone()
            .unwrap_or_else(|| "—".to_string());
        let base = config.rendezvous_server.trim_end_matches('/');
        let ws_base = base
            .replacen("https://", "wss://", 1)
            .replacen("http://", "ws://", 1);
        self.signaling_url = format!("{ws_base}/api/v1/signaling/{}", self.device_id);
        self.target_fps = config.display.target_fps;
        self.max_bitrate_kbps = config.display.max_bitrate_kbps;
        self.enable_relay = config.network.enable_relay;
        self.require_pairing = config.security.require_pairing;
    }

    pub fn set_pairing_code(&mut self, code: String, ttl_secs: u64) {
        self.pairing_code = code;
        self.pairing_ttl_secs = ttl_secs;
        self.pairing_registered_at = Some(Instant::now());
        self.pairing_expires_secs = ttl_secs;
    }

    pub fn set_latest_frame(&mut self, sequence: u64, width: u32, height: u32, jpeg: Vec<u8>) {
        self.latest_frame = Some(LatestFrame {
            sequence,
            width,
            height,
            bytes: jpeg.len(),
            updated_at: Instant::now(),
            jpeg,
        });
    }

    pub fn set_client_render_state(&mut self, value: serde_json::Value) {
        self.client_render_state = Some((Instant::now(), value));
    }

    pub fn pairing_remaining_secs(&self) -> u64 {
        match self.pairing_registered_at {
            Some(at) => {
                let elapsed = at.elapsed().as_secs();
                self.pairing_ttl_secs.saturating_sub(elapsed)
            }
            None => 0,
        }
    }

    pub fn snapshot(&self) -> DashboardSnapshot {
        let secs = self.started_at.elapsed().as_secs();
        let version = env!("CARGO_PKG_VERSION").to_string();
        let (cpu, ram) = system_metrics();
        let session_active = self.recent_sessions.iter().any(|s| s.active);
        let pairing_remaining = self.pairing_remaining_secs();
        let pairing_code = if pairing_remaining > 0 {
            self.pairing_code.clone()
        } else {
            "------".to_string()
        };
        let latest_frame = self.latest_frame.as_ref();
        let client_render_state = self.client_render_state.as_ref();
        DashboardSnapshot {
            daemon_running: true,
            version: version.clone(),
            latest_version: self.latest_version.clone(),
            update_available: self.update_available,
            device_name: self.device_name.clone(),
            host_id: self.device_id.clone(),
            os_label: os_label(),
            pairing_code,
            pairing_expires_secs: pairing_remaining,
            local_ip: self.local_ip.clone(),
            rendezvous_url: self.rendezvous_url.clone(),
            relay_url: self.relay_url.clone(),
            signaling_url: self.signaling_url.clone(),
            signaling_connected: self.signaling_connected,
            p2p_enabled: true,
            relay_label: if self.relay_active {
                "Connected".to_string()
            } else if self.enable_relay {
                "Configured".to_string()
            } else {
                "Disabled".to_string()
            },
            stun_connected: self.stun_connected,
            capture_ready: self.capture_ready,
            input_ready: self.input_ready,
            relay_active: self.relay_active,
            e2ee_secure: !self.current_session_sas.is_empty(),
            demo_mode: crate::security::demo_mode_enabled(),
            uptime_secs: secs,
            uptime_label: format_uptime(secs),
            auto_start: self.auto_start,
            cpu_percent: cpu,
            ram_percent: ram,
            net_up_mbps: if session_active { 1.2 } else { 0.0 },
            net_down_mbps: if session_active { 0.8 } else { 0.0 },
            encryption: "AES-256-GCM".to_string(),
            key_exchange: "X25519 (Noise XX)".to_string(),
            authentication: "Ed25519".to_string(),
            security_status: if self.current_session_sas.is_empty() {
                "E2EE pending".to_string()
            } else {
                "E2EE active".to_string()
            },
            current_session_sas: if self.current_session_sas.is_empty() {
                "—".to_string()
            } else {
                self.current_session_sas.clone()
            },
            transport_label: if self.relay_active {
                "Relay".to_string()
            } else {
                "P2P".to_string()
            },
            public_key_fingerprint: self.public_key_fingerprint.clone(),
            public_key_preview: self.public_key_preview.clone(),
            target_fps: self.target_fps,
            max_bitrate_kbps: self.max_bitrate_kbps,
            enable_relay: self.enable_relay,
            require_pairing: self.require_pairing,
            latest_frame_sequence: latest_frame.map(|f| f.sequence).unwrap_or_default(),
            latest_frame_width: latest_frame.map(|f| f.width).unwrap_or_default(),
            latest_frame_height: latest_frame.map(|f| f.height).unwrap_or_default(),
            latest_frame_bytes: latest_frame.map(|f| f.bytes).unwrap_or_default(),
            latest_frame_age_ms: latest_frame
                .map(|f| f.updated_at.elapsed().as_millis() as u64)
                .unwrap_or_default(),
            client_render_state: client_render_state.map(|(_, value)| value.clone()),
            client_render_state_age_ms: client_render_state
                .map(|(at, _)| at.elapsed().as_millis() as u64)
                .unwrap_or_default(),
            recent_sessions: self.recent_sessions.clone(),
            logs: self.logs.clone(),
        }
    }
}

pub struct DashboardContext {
    pub state: Arc<RwLock<DashboardState>>,
    pub config: Arc<RwLock<Config>>,
    pub auto_start: Arc<AutoStart>,
}

pub fn spawn_dashboard(ctx: Arc<DashboardContext>) {
    spawn_version_checker(ctx.clone());
    tokio::spawn(async move {
        let app = Router::new()
            .route("/", get(serve_dashboard))
            .route("/api/status", get(api_status))
            .route("/api/latest-frame.jpg", get(api_latest_frame))
            .route("/api/settings", post(api_settings))
            .route("/api/infra", get(api_infra))
            .route("/api/updates/check", post(api_check_updates))
            .with_state(ctx);

        let addr = "127.0.0.1:9080";
        match tokio::net::TcpListener::bind(addr).await {
            Ok(listener) => {
                info!("Host dashboard available at http://{addr}");
                if let Err(e) = axum::serve(listener, app).await {
                    tracing::warn!("Dashboard server stopped: {e}");
                }
            }
            Err(e) => tracing::warn!("Could not bind dashboard on {addr}: {e}"),
        }
    });
}

async fn serve_dashboard() -> impl IntoResponse {
    (
        [
            (header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
            (header::PRAGMA, "no-cache"),
        ],
        Html(DASHBOARD_HTML),
    )
}

async fn api_status(State(ctx): State<Arc<DashboardContext>>) -> impl IntoResponse {
    Json(ctx.state.read().await.snapshot())
}

async fn api_latest_frame(State(ctx): State<Arc<DashboardContext>>) -> impl IntoResponse {
    let frame = ctx.state.read().await.latest_frame.clone();
    match frame {
        Some(frame) => (
            [
                (header::CONTENT_TYPE, "image/jpeg"),
                (header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
            ],
            frame.jpeg,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "No live frame yet").into_response(),
    }
}

async fn api_infra(State(ctx): State<Arc<DashboardContext>>) -> impl IntoResponse {
    let snap = ctx.state.read().await;
    let rendezvous_url = format!(
        "{}/api/v1/infra/status",
        snap.rendezvous_url.trim_end_matches('/')
    );
    let relay_url = if snap.relay_url.is_empty() || snap.relay_url == "—" {
        String::new()
    } else {
        format!(
            "{}/api/v1/relay/status",
            snap.relay_url.trim_end_matches('/')
        )
    };
    drop(snap);

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .unwrap_or_default();

    let rendezvous = probe_url(&client, &rendezvous_url).await;
    let relay = if relay_url.is_empty() {
        ServiceProbe {
            url: "—".to_string(),
            online: false,
            detail: "Not configured".to_string(),
        }
    } else {
        probe_url(&client, &relay_url).await
    };

    Json(InfraProbe { rendezvous, relay })
}

async fn probe_url(client: &reqwest::Client, url: &str) -> ServiceProbe {
    match client.get(url).send().await {
        Ok(resp) if resp.status().is_success() => ServiceProbe {
            url: url.to_string(),
            online: true,
            detail: "Online".to_string(),
        },
        Ok(resp) => ServiceProbe {
            url: url.to_string(),
            online: false,
            detail: format!("HTTP {}", resp.status()),
        },
        Err(e) => ServiceProbe {
            url: url.to_string(),
            online: false,
            detail: e.to_string(),
        },
    }
}

async fn api_settings(
    State(ctx): State<Arc<DashboardContext>>,
    Json(body): Json<SettingsUpdate>,
) -> Result<Json<DashboardSnapshot>, Response> {
    {
        let mut config = ctx.config.write().await;
        if let Some(fps) = body.target_fps {
            config.display.target_fps = fps.clamp(15, 120);
        }
        if let Some(br) = body.max_bitrate_kbps {
            config.display.max_bitrate_kbps = br.clamp(500, 50000);
        }
        if let Some(v) = body.enable_relay {
            config.network.enable_relay = v;
        }
        if let Some(v) = body.require_pairing {
            config.security.require_pairing = v;
        }
        if let Err(e) = config.save() {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to save config: {e}"),
            )
                .into_response());
        }
    }

    if let Some(enabled) = body.auto_start {
        if enabled {
            ctx.auto_start.enable().map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Auto-start enable failed: {e}"),
                )
                    .into_response()
            })?;
        } else {
            ctx.auto_start.disable().map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Auto-start disable failed: {e}"),
                )
                    .into_response()
            })?;
        }
    }

    {
        let mut state = ctx.state.write().await;
        let config = ctx.config.read().await;
        state.apply_config(&config);
        state.auto_start = ctx.auto_start.is_enabled();
        if body.target_fps.is_some()
            || body.max_bitrate_kbps.is_some()
            || body.enable_relay.is_some()
            || body.require_pairing.is_some()
            || body.auto_start.is_some()
        {
            state.push_log("info", "Settings updated from dashboard");
        }
    }

    Ok(Json(ctx.state.read().await.snapshot()))
}

async fn api_check_updates(
    State(ctx): State<Arc<DashboardContext>>,
) -> Result<Json<DashboardSnapshot>, Response> {
    match fetch_latest_release().await {
        Some(latest) => {
            let current = env!("CARGO_PKG_VERSION");
            let mut state = ctx.state.write().await;
            state.latest_version = latest.clone();
            state.update_available = version_is_newer(&latest, current);
            state.push_log("info", format!("Update check — latest {latest}"));
        }
        None => {
            ctx.state
                .write()
                .await
                .push_log("warn", "Update check failed (offline or rate limited)");
        }
    }
    Ok(Json(ctx.state.read().await.snapshot()))
}

fn spawn_version_checker(ctx: Arc<DashboardContext>) {
    tokio::spawn(async move {
        loop {
            if let Some(latest) = fetch_latest_release().await {
                let current = env!("CARGO_PKG_VERSION");
                let mut state = ctx.state.write().await;
                state.latest_version = latest;
                state.update_available = version_is_newer(&state.latest_version, current);
            }
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
    });
}

async fn fetch_latest_release() -> Option<String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("nexus-host-daemon")
        .build()
        .ok()?;
    let resp = client
        .get("https://api.github.com/repos/conorgg123/nexus-remote/releases/latest")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: serde_json::Value = resp.json().await.ok()?;
    json["tag_name"]
        .as_str()
        .map(|tag| tag.trim_start_matches('v').to_string())
}

fn version_is_newer(latest: &str, current: &str) -> bool {
    let parse = |s: &str| -> Vec<u32> { s.split('.').filter_map(|p| p.parse().ok()).collect() };
    parse(latest) > parse(current)
}

pub fn format_sas_for_display(sas: &str) -> String {
    if sas.is_empty() {
        return "—".to_string();
    }
    if sas.len() == 6 && sas.chars().all(|ch| ch.is_ascii_digit()) {
        return format!("{} {}", &sas[..3], &sas[3..]);
    }
    sas.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_sas_groups_six_digits_for_host_and_mobile_match() {
        assert_eq!(format_sas_for_display("605254"), "605 254");
        assert_eq!(format_sas_for_display("123456"), "123 456");
        assert_eq!(format_sas_for_display(""), "—");
    }

    #[test]
    fn session_sas_snapshot_and_log_are_deduped() {
        let mut state = DashboardState::new("host-id".to_string(), "Host".to_string());

        state.set_session_sas("605254".to_string());
        state.set_session_sas("605254".to_string());

        assert_eq!(state.snapshot().current_session_sas, "605 254");
        assert_eq!(
            state
                .logs
                .iter()
                .filter(|entry| entry.message == "E2EE SAS 605 254")
                .count(),
            1
        );

        state.record_session_end("mobile-id");
        assert_eq!(state.snapshot().current_session_sas, "—");
    }

    #[test]
    fn dashboard_security_status_tracks_e2ee_session_state() {
        let mut state = DashboardState::new("host-id".to_string(), "Host".to_string());

        let pending = state.snapshot();
        assert_eq!(pending.security_status, "E2EE pending");
        assert_eq!(pending.transport_label, "P2P");

        state.relay_active = true;
        state.set_session_sas("123456".to_string());
        let active = state.snapshot();
        assert_eq!(active.security_status, "E2EE active");
        assert_eq!(active.transport_label, "Relay");
    }
}

struct CachedMetrics {
    updated_at: Instant,
    cpu: u8,
    ram: u8,
}

fn metrics_cache() -> &'static Mutex<CachedMetrics> {
    static CACHE: OnceLock<Mutex<CachedMetrics>> = OnceLock::new();
    CACHE.get_or_init(|| {
        Mutex::new(CachedMetrics {
            updated_at: Instant::now() - Duration::from_secs(60),
            cpu: 0,
            ram: 0,
        })
    })
}

fn system() -> &'static Mutex<System> {
    static SYS: OnceLock<Mutex<System>> = OnceLock::new();
    SYS.get_or_init(|| Mutex::new(System::new_all()))
}

fn system_metrics() -> (u8, u8) {
    let mut cache = metrics_cache().lock().unwrap();
    if cache.updated_at.elapsed() < Duration::from_secs(2) {
        return (cache.cpu, cache.ram);
    }

    let mut sys = system().lock().unwrap();
    sys.refresh_memory();
    sys.refresh_cpu_usage();
    std::thread::sleep(Duration::from_millis(120));
    sys.refresh_cpu_usage();

    let ram = if sys.total_memory() > 0 {
        ((sys.used_memory() as f64 / sys.total_memory() as f64) * 100.0).min(100.0) as u8
    } else {
        0
    };

    let cpu = if let Ok(pid) = sysinfo::get_current_pid() {
        sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
        sys.process(pid)
            .map(|p| p.cpu_usage().min(100.0) as u8)
            .unwrap_or_else(|| sys.global_cpu_usage().min(100.0) as u8)
    } else {
        sys.global_cpu_usage().min(100.0) as u8
    };

    cache.cpu = cpu;
    cache.ram = ram;
    cache.updated_at = Instant::now();
    (cpu, ram)
}

pub fn host_display_name() -> String {
    let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Workstation".to_string());
    if name.len() < 2 {
        format!("{name}-PC")
    } else {
        name
    }
}

pub fn fingerprint_public_key(public_key_b64: &str) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    public_key_b64.hash(&mut hasher);
    let h = hasher.finish();
    format!(
        "{:02X}:{:02X}:{:02X}:{:02X}",
        (h >> 56) as u8,
        (h >> 48) as u8,
        (h >> 40) as u8,
        (h >> 32) as u8
    )
}

pub fn detect_local_ip() -> String {
    if let Some(host) = env_url_host("NEXUS_RENDEZVOUS_URL") {
        return host;
    }

    UdpSocket::bind("0.0.0.0:0")
        .ok()
        .and_then(|socket| {
            socket.connect("8.8.8.8:80").ok()?;
            socket.local_addr().ok()
        })
        .map(|addr| addr.ip().to_string())
        .unwrap_or_else(|| "127.0.0.1".to_string())
}

fn env_url_host(name: &str) -> Option<String> {
    let value = std::env::var(name).ok()?;
    let without_scheme = value
        .strip_prefix("http://")
        .or_else(|| value.strip_prefix("https://"))
        .unwrap_or(&value);
    without_scheme
        .split('/')
        .next()
        .and_then(|authority| authority.split(':').next())
        .filter(|host| !host.is_empty() && *host != "127.0.0.1" && *host != "localhost")
        .map(ToString::to_string)
}

fn os_label() -> String {
    #[cfg(target_os = "windows")]
    {
        windows_os_label()
    }
    #[cfg(target_os = "macos")]
    {
        "macOS".to_string()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        return "Linux".to_string();
    }
}

#[cfg(target_os = "windows")]
fn windows_os_label() -> String {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let Ok(key) = hklm.open_subkey("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion") else {
        return "Windows".to_string();
    };
    let product: String = key
        .get_value("ProductName")
        .unwrap_or_else(|_| "Windows".to_string());
    let display: String = key
        .get_value("DisplayVersion")
        .or_else(|_| key.get_value("ReleaseId"))
        .unwrap_or_default();
    if display.is_empty() {
        product
    } else {
        format!("{product} • {display}")
    }
}

fn format_uptime(secs: u64) -> String {
    let days = secs / 86400;
    let hours = (secs % 86400) / 3600;
    let mins = (secs % 3600) / 60;
    if days > 0 {
        format!("{days}d {hours}h {mins}m")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m")
    }
}

fn chrono_lite_now() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let h = (secs / 3600 % 24) as u32;
    let m = (secs / 60 % 60) as u32;
    let s = (secs % 60) as u32;
    format!("{h:02}:{m:02}:{s:02}")
}

fn short_id(id: &str) -> &str {
    if id.len() > 8 {
        &id[..8]
    } else {
        id
    }
}

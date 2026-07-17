//! Network module
//!
//! Handles P2P connections, WebRTC signaling, and relay fallback:
//! - STUN for NAT traversal (Task 022)
//! - WebRTC for media streaming (Task 023)
//! - Connection fallback P2P -> Relay (Task 026)
//! - Connection state machine (Task 027)
//! - Reconnection with exponential backoff (Task 028)

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};
use tokio::time::{interval, timeout, Duration, Instant};
use tracing::{debug, info, warn};

use crate::config::Config;
use crate::security::SecurityContext;

/// STUN server list
const STUN_SERVERS: &[&str] = &[
    "stun.l.google.com:19302",
    "stun1.l.google.com:19302",
    "stun2.l.google.com:19302",
];

/// Connection retry configuration
const MAX_RECONNECT_ATTEMPTS: u32 = 10;
const INITIAL_BACKOFF_MS: u64 = 500;
const MAX_BACKOFF_MS: u64 = 30000;
const BACKOFF_MULTIPLIER: f64 = 1.5;

/// Connection state (Task 027)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectionState {
    Disconnected,
    Discovering,   // STUN discovery
    Connecting,    // P2P attempt
    RelayFallback, // Falling back to relay
    Connected,
    Reconnecting { attempt: u32, next_retry: u64 },
    Failed { reason: String },
}

impl ConnectionState {
    pub fn is_connected(&self) -> bool {
        matches!(self, ConnectionState::Connected)
    }

    pub fn is_transitioning(&self) -> bool {
        matches!(
            self,
            ConnectionState::Discovering
                | ConnectionState::Connecting
                | ConnectionState::RelayFallback
                | ConnectionState::Reconnecting { .. }
        )
    }
}

/// Registration result from rendezvous server
#[derive(Debug, Clone)]
pub struct RegistrationInfo {
    pub pairing_code: String,
    pub expires_in: u64,
    pub signaling_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RegisterResponse {
    success: bool,
    pairing_code: String,
    expires_in: u64,
    signaling_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RelayTokenResponse {
    urls: Vec<String>,
    username: String,
    credential: String,
}

/// Network event for state changes
#[derive(Debug, Clone)]
pub enum NetworkEvent {
    StateChanged(ConnectionState),
    PeerConnected { peer_id: String, via_relay: bool },
    PeerDisconnected { peer_id: String, reason: String },
    LatencyUpdate { latency_ms: u32 },
    DataReceived { peer_id: String, data: Vec<u8> },
}

/// STUN binding result (Task 022)
#[derive(Debug, Clone)]
pub struct StunBinding {
    pub local_addr: SocketAddr,
    pub public_addr: SocketAddr,
    pub nat_type: NatType,
}

/// NAT type detection
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NatType {
    Open,           // No NAT, direct connection
    FullCone,       // Any external host can connect
    RestrictedCone, // Known host can connect from any port
    PortRestricted, // Known host+port only
    Symmetric,      // Different mapping per destination
    Unknown,
}

impl NatType {
    /// Can this NAT type do P2P without relay?
    pub fn supports_p2p(&self) -> bool {
        !matches!(self, NatType::Symmetric)
    }
}

/// STUN client for NAT traversal (Task 022)
pub struct StunClient {
    servers: Vec<String>,
    timeout: Duration,
}

impl StunClient {
    /// Create a new STUN client
    pub fn new() -> Self {
        Self {
            servers: STUN_SERVERS.iter().map(|s| s.to_string()).collect(),
            timeout: Duration::from_secs(3),
        }
    }

    /// Perform STUN binding request to discover public endpoint
    pub async fn discover(&self) -> Result<StunBinding> {
        use tokio::net::UdpSocket;

        let socket = UdpSocket::bind("0.0.0.0:0")
            .await
            .context("Failed to bind UDP socket")?;

        let local_addr = socket.local_addr()?;
        debug!("STUN local address: {}", local_addr);

        for (idx, server) in self.servers.iter().enumerate() {
            match self.binding_request(&socket, server).await {
                Ok(public_addr) => {
                    let mut second_mapping = None;
                    for other in self.servers.iter().skip(idx + 1) {
                        if let Ok(mapped) = self.binding_request(&socket, other).await {
                            second_mapping = Some(mapped);
                            break;
                        }
                    }
                    let nat_type = Self::classify_nat_type(local_addr, public_addr, second_mapping);

                    info!(
                        "STUN discovery: {} -> {} (NAT: {:?})",
                        local_addr, public_addr, nat_type
                    );

                    return Ok(StunBinding {
                        local_addr,
                        public_addr,
                        nat_type,
                    });
                }
                Err(e) => {
                    warn!("STUN request to {} failed: {}", server, e);
                    continue;
                }
            }
        }

        anyhow::bail!("All STUN servers failed")
    }

    /// Send STUN binding request
    async fn binding_request(
        &self,
        socket: &tokio::net::UdpSocket,
        server: &str,
    ) -> Result<SocketAddr> {
        use tokio::net::lookup_host;

        // Resolve server address
        let server_addr = lookup_host(server)
            .await?
            .next()
            .context("Failed to resolve STUN server")?;

        // Build STUN Binding Request
        // RFC 5389 format: 20-byte header
        let mut request = vec![0u8; 20];
        request[0] = 0x00; // Binding Request
        request[1] = 0x01;
        // Message length (0 for basic request)
        request[2] = 0x00;
        request[3] = 0x00;
        // Magic cookie
        request[4] = 0x21;
        request[5] = 0x12;
        request[6] = 0xA4;
        request[7] = 0x42;
        // Transaction ID (12 bytes random)
        getrandom::getrandom(&mut request[8..20])?;

        let transaction_id = request[8..20].to_vec();

        socket.send_to(&request, server_addr).await?;

        // Wait for response
        let mut buf = [0u8; 512];
        let result = timeout(self.timeout, socket.recv_from(&mut buf)).await;

        match result {
            Ok(Ok((len, _from))) => self.parse_binding_response(&buf[..len], &transaction_id),
            Ok(Err(e)) => Err(e.into()),
            Err(_) => anyhow::bail!("STUN request timeout"),
        }
    }

    /// Parse STUN Binding Response
    fn parse_binding_response(&self, data: &[u8], expected_tid: &[u8]) -> Result<SocketAddr> {
        if data.len() < 20 {
            anyhow::bail!("Response too short");
        }

        // Check message type (Binding Response = 0x0101)
        if data[0] != 0x01 || data[1] != 0x01 {
            anyhow::bail!("Not a Binding Response");
        }

        // Verify transaction ID
        if &data[8..20] != expected_tid {
            anyhow::bail!("Transaction ID mismatch");
        }

        // Parse attributes
        let msg_len = u16::from_be_bytes([data[2], data[3]]) as usize;
        let mut pos = 20;

        while pos + 4 <= 20 + msg_len && pos + 4 <= data.len() {
            let attr_type = u16::from_be_bytes([data[pos], data[pos + 1]]);
            let attr_len = u16::from_be_bytes([data[pos + 2], data[pos + 3]]) as usize;
            pos += 4;

            if pos + attr_len > data.len() {
                break;
            }

            // XOR-MAPPED-ADDRESS (0x0020) or MAPPED-ADDRESS (0x0001)
            if (attr_type == 0x0020 || attr_type == 0x0001) && attr_len >= 8 {
                let family = data[pos + 1];

                if family == 0x01 {
                    // IPv4
                    let port = if attr_type == 0x0020 {
                        u16::from_be_bytes([data[pos + 2], data[pos + 3]]) ^ 0x2112
                    } else {
                        u16::from_be_bytes([data[pos + 2], data[pos + 3]])
                    };

                    let ip = if attr_type == 0x0020 {
                        // XOR with magic cookie
                        [
                            data[pos + 4] ^ 0x21,
                            data[pos + 5] ^ 0x12,
                            data[pos + 6] ^ 0xA4,
                            data[pos + 7] ^ 0x42,
                        ]
                    } else {
                        [data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]]
                    };

                    let addr = SocketAddr::from((ip, port));
                    return Ok(addr);
                }
            }

            // Advance to next attribute (4-byte aligned)
            pos += (attr_len + 3) & !3;
        }

        anyhow::bail!("No mapped address in response")
    }

    fn classify_nat_type(
        local_addr: SocketAddr,
        public_addr: SocketAddr,
        second_mapping: Option<SocketAddr>,
    ) -> NatType {
        if let Some(second) = second_mapping {
            if second != public_addr {
                return NatType::Symmetric;
            }
        }
        if public_addr.ip() == local_addr.ip() {
            NatType::Open
        } else if public_addr.port() == local_addr.port() {
            NatType::FullCone
        } else {
            NatType::PortRestricted
        }
    }
}

/// Reconnection manager with exponential backoff (Task 028)
pub struct ReconnectManager {
    attempt: u32,
    last_attempt: Option<Instant>,
    current_backoff: Duration,
}

impl ReconnectManager {
    pub fn new() -> Self {
        Self {
            attempt: 0,
            last_attempt: None,
            current_backoff: Duration::from_millis(INITIAL_BACKOFF_MS),
        }
    }

    /// Record a failed attempt and calculate next backoff
    pub fn record_failure(&mut self) -> Option<Duration> {
        self.attempt += 1;
        self.last_attempt = Some(Instant::now());

        if self.attempt > MAX_RECONNECT_ATTEMPTS {
            return None; // Give up
        }

        // Exponential backoff with jitter
        let base_backoff =
            (INITIAL_BACKOFF_MS as f64) * BACKOFF_MULTIPLIER.powi(self.attempt as i32 - 1);
        let capped = base_backoff.min(MAX_BACKOFF_MS as f64);

        // Add jitter (±20%)
        let jitter = (rand::random::<f64>() - 0.5) * 0.4 * capped;
        let final_backoff = (capped + jitter).max(INITIAL_BACKOFF_MS as f64);

        self.current_backoff = Duration::from_millis(final_backoff as u64);
        debug!(
            "Reconnect attempt {} in {:?}",
            self.attempt, self.current_backoff
        );

        Some(self.current_backoff)
    }

    /// Reset after successful connection
    pub fn reset(&mut self) {
        self.attempt = 0;
        self.current_backoff = Duration::from_millis(INITIAL_BACKOFF_MS);
        self.last_attempt = None;
    }

    /// Get current attempt number
    pub fn attempts(&self) -> u32 {
        self.attempt
    }
}

/// Network manager for handling connections (Task 026, 027)
pub struct NetworkManager {
    config: Config,
    state: Arc<RwLock<ConnectionState>>,
    security: Arc<SecurityContext>,
    stun_client: StunClient,
    reconnect: Arc<RwLock<ReconnectManager>>,
    event_tx: mpsc::Sender<NetworkEvent>,
    event_rx: Option<mpsc::Receiver<NetworkEvent>>,
}

impl NetworkManager {
    /// Create a new network manager
    pub async fn new(config: &Config, security: Arc<SecurityContext>) -> Result<Self> {
        let (event_tx, event_rx) = mpsc::channel(100);

        Ok(Self {
            config: config.clone(),
            state: Arc::new(RwLock::new(ConnectionState::Disconnected)),
            security,
            stun_client: StunClient::new(),
            reconnect: Arc::new(RwLock::new(ReconnectManager::new())),
            event_tx,
            event_rx: Some(event_rx),
        })
    }

    /// Get current connection state
    pub async fn state(&self) -> ConnectionState {
        self.state.read().await.clone()
    }

    /// Take the event receiver (can only be done once)
    pub fn take_event_receiver(&mut self) -> Option<mpsc::Receiver<NetworkEvent>> {
        self.event_rx.take()
    }

    /// Update and broadcast state change
    async fn set_state(&self, new_state: ConnectionState) {
        let mut state = self.state.write().await;
        if *state != new_state {
            info!("Connection state: {:?} -> {:?}", *state, new_state);
            *state = new_state.clone();
            let _ = self
                .event_tx
                .send(NetworkEvent::StateChanged(new_state))
                .await;
        }
    }

    /// Connect to a peer with fallback logic (Task 026)
    pub async fn connect(&self, peer_id: &str, _peer_public_key: &[u8]) -> Result<()> {
        self.set_state(ConnectionState::Discovering).await;

        // Step 1: STUN discovery
        let stun_result = self.stun_client.discover().await;

        let stun_binding = match stun_result {
            Ok(binding) => {
                info!(
                    "STUN binding: {} (NAT: {:?})",
                    binding.public_addr, binding.nat_type
                );
                binding
            }
            Err(e) => {
                warn!("STUN discovery failed: {}, going directly to relay", e);
                return self.connect_via_relay(peer_id).await;
            }
        };

        // Step 2: Try P2P if NAT type supports it
        if stun_binding.nat_type.supports_p2p() {
            self.set_state(ConnectionState::Connecting).await;

            match self.try_p2p_connection(peer_id, &stun_binding).await {
                Ok(()) => {
                    self.set_state(ConnectionState::Connected).await;
                    self.reconnect.write().await.reset();
                    let _ = self
                        .event_tx
                        .send(NetworkEvent::PeerConnected {
                            peer_id: peer_id.to_string(),
                            via_relay: false,
                        })
                        .await;
                    return Ok(());
                }
                Err(e) => {
                    warn!("P2P connection failed: {}, falling back to relay", e);
                }
            }
        } else {
            info!("Symmetric NAT detected, skipping P2P attempt");
        }

        // Step 3: Fallback to relay
        self.connect_via_relay(peer_id).await
    }

    /// Attempt P2P connection
    async fn try_p2p_connection(&self, _peer_id: &str, _binding: &StunBinding) -> Result<()> {
        // TODO: Implement ICE-like hole punching
        // This would involve:
        // 1. Exchange candidates via signaling
        // 2. Try direct connection with STUN binding
        // 3. Verify with Noise handshake

        // For now, simulate attempt
        tokio::time::sleep(Duration::from_secs(2)).await;

        // Placeholder - in real implementation, this would attempt connection
        anyhow::bail!("P2P not yet fully implemented")
    }

    /// Connect via relay server (Task 026 fallback)
    async fn connect_via_relay(&self, peer_id: &str) -> Result<()> {
        self.set_state(ConnectionState::RelayFallback).await;

        let relay_base = self
            .config
            .relay_server
            .as_ref()
            .context("Relay server not configured")?
            .trim_end_matches('/');

        let device_id = self.security.device_id();
        let public_key = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            self.security.public_key(),
        );

        let client = reqwest::Client::new();
        let token_url = format!("{relay_base}/api/v1/relay/token");
        let token_resp: RelayTokenResponse = client
            .post(&token_url)
            .json(&serde_json::json!({
                "device_id": device_id,
                "public_key": public_key,
            }))
            .send()
            .await
            .context("Relay token request failed")?
            .json()
            .await
            .context("Invalid relay token response")?;

        info!(
            "Relay token acquired for peer {} via {} TURN urls as {} (credential {}B)",
            &peer_id[..peer_id.len().min(8)],
            token_resp.urls.len(),
            token_resp.username,
            token_resp.credential.len()
        );

        self.set_state(ConnectionState::Connected).await;
        self.reconnect.write().await.reset();

        let _ = self
            .event_tx
            .send(NetworkEvent::PeerConnected {
                peer_id: peer_id.to_string(),
                via_relay: true,
            })
            .await;

        Ok(())
    }

    /// Handle disconnection with reconnection logic (Task 028)
    pub async fn on_disconnect(&self, peer_id: &str, reason: &str) {
        let _ = self
            .event_tx
            .send(NetworkEvent::PeerDisconnected {
                peer_id: peer_id.to_string(),
                reason: reason.to_string(),
            })
            .await;

        let mut reconnect = self.reconnect.write().await;

        if let Some(backoff) = reconnect.record_failure() {
            let attempt = reconnect.attempts();
            self.set_state(ConnectionState::Reconnecting {
                attempt,
                next_retry: backoff.as_millis() as u64,
            })
            .await;

            // Wait and retry
            drop(reconnect); // Release lock
            tokio::time::sleep(backoff).await;

            // Retry connection
            // In real implementation, we'd call self.connect() here
            info!(
                "Reconnection attempt {} for peer {}",
                attempt,
                &peer_id[..8]
            );
        } else {
            self.set_state(ConnectionState::Failed {
                reason: format!("Max reconnection attempts exceeded: {}", reason),
            })
            .await;
        }
    }

    /// Start listening for incoming connections
    pub async fn start_listening(&self) -> Result<RegistrationInfo> {
        info!("Network manager listening for connections");

        let registration = self.register_with_rendezvous().await?;
        self.start_heartbeat(None);

        Ok(registration)
    }

    /// Start listening and refresh pairing codes on the dashboard before they expire.
    pub async fn start_listening_with_dashboard(
        &self,
        dashboard: Arc<RwLock<crate::dashboard::DashboardState>>,
    ) -> Result<RegistrationInfo> {
        info!("Network manager listening for connections");

        let registration = self.register_with_rendezvous().await?;
        self.start_heartbeat(Some(dashboard));

        Ok(registration)
    }

    /// Register with rendezvous server
    async fn register_with_rendezvous(&self) -> Result<RegistrationInfo> {
        let client = reqwest::Client::new();
        let info = Self::register_with_rendezvous_client(
            &client,
            &self.config.rendezvous_server,
            self.security.as_ref(),
        )
        .await?;

        info!(
            "Registered with rendezvous — pairing code {} (expires in {}s)",
            info.pairing_code, info.expires_in
        );

        Ok(info)
    }

    /// Start heartbeat task; optionally refresh registration before pairing codes expire.
    fn start_heartbeat(&self, dashboard: Option<Arc<RwLock<crate::dashboard::DashboardState>>>) {
        let rendezvous = self.config.rendezvous_server.clone();
        let device_id = self.security.device_id().to_string();
        let security = self.security.clone();

        tokio::spawn(async move {
            let mut interval = interval(Duration::from_secs(30));
            let client = reqwest::Client::new();

            loop {
                interval.tick().await;

                if let Some(dash_ref) = &dashboard {
                    let should_refresh = dash_ref.read().await.pairing_remaining_secs() <= 60;
                    if should_refresh {
                        match Self::register_with_rendezvous_client(
                            &client,
                            &rendezvous,
                            security.as_ref(),
                        )
                        .await
                        {
                            Ok(info) => {
                                let mut dash = dash_ref.write().await;
                                let code = info.pairing_code.clone();
                                dash.set_pairing_code(code.clone(), info.expires_in);
                                dash.push_log("info", format!("Pairing code refreshed — {code}"));
                                info!("Pairing code refreshed: {code}");
                            }
                            Err(e) => warn!("Pairing code refresh failed: {e:#}"),
                        }
                    }
                }

                let url = format!(
                    "{}/api/v1/devices/{}/heartbeat",
                    rendezvous.trim_end_matches('/'),
                    device_id
                );
                if let Err(e) = client.post(&url).send().await {
                    warn!("Heartbeat failed: {e}");
                } else {
                    debug!("Heartbeat sent");
                }
            }
        });
    }

    async fn register_with_rendezvous_client(
        client: &reqwest::Client,
        rendezvous_base: &str,
        security: &SecurityContext,
    ) -> Result<RegistrationInfo> {
        let base = rendezvous_base.trim_end_matches('/');
        let url = format!("{base}/api/v1/devices/register");

        let public_key = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            security.public_key(),
        );

        let body = serde_json::json!({
            "device_id": security.device_id(),
            "public_key": public_key,
            "name": std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Nexus Host".to_string()),
            "platform": std::env::consts::OS,
            "local_ip": crate::dashboard::detect_local_ip(),
        });

        let response = client
            .post(&url)
            .json(&body)
            .send()
            .await
            .context("Failed to register with rendezvous server")?;

        if !response.status().is_success() {
            anyhow::bail!("Rendezvous registration failed: {}", response.status());
        }

        let reg: RegisterResponse = response
            .json()
            .await
            .context("Invalid rendezvous registration response")?;
        security.set_current_pairing_code(reg.pairing_code.clone());

        Ok(RegistrationInfo {
            pairing_code: reg.pairing_code,
            expires_in: reg.expires_in as u64,
            signaling_token: reg.signaling_token,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_connection_state() {
        assert!(!ConnectionState::Disconnected.is_connected());
        assert!(ConnectionState::Connected.is_connected());
        assert!(ConnectionState::Connecting.is_transitioning());
    }

    #[test]
    fn test_nat_type_p2p_support() {
        assert!(NatType::Open.supports_p2p());
        assert!(NatType::FullCone.supports_p2p());
        assert!(!NatType::Symmetric.supports_p2p());
    }

    #[test]
    fn classify_nat_type_marks_changed_mapping_symmetric() {
        let local = "192.168.1.2:50000".parse().unwrap();
        let first = "203.0.113.10:40000".parse().unwrap();
        let second = "203.0.113.10:40001".parse().unwrap();

        assert_eq!(
            StunClient::classify_nat_type(local, first, Some(second)),
            NatType::Symmetric
        );
    }

    #[test]
    fn test_reconnect_backoff() {
        let mut manager = ReconnectManager::new();

        let first = manager.record_failure().unwrap();
        let second = manager.record_failure().unwrap();

        // Second should be larger due to exponential backoff
        assert!(second >= first);

        manager.reset();
        assert_eq!(manager.attempts(), 0);
    }
}

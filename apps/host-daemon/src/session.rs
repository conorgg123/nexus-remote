//! Session orchestrator — signaling, WebRTC (host as answerer), capture, input

use anyhow::{Context, Result};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use image::codecs::jpeg::JpegEncoder;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Write;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use tokio::sync::{Mutex, RwLock};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{debug, error, info, warn};
use url::Url;

use webrtc::api::interceptor_registry::register_default_interceptors;
use webrtc::api::media_engine::{MediaEngine, MIME_TYPE_H264, MIME_TYPE_VP8};
use webrtc::api::setting_engine::SettingEngine;
use webrtc::api::APIBuilder;
use webrtc::data_channel::data_channel_init::RTCDataChannelInit;
use webrtc::data_channel::data_channel_message::DataChannelMessage;
use webrtc::data_channel::RTCDataChannel;
use webrtc::ice_transport::ice_candidate::{RTCIceCandidate, RTCIceCandidateInit};
use webrtc::ice_transport::ice_connection_state::RTCIceConnectionState;
use webrtc::ice_transport::ice_credential_type::RTCIceCredentialType;
use webrtc::ice_transport::ice_server::RTCIceServer;
use webrtc::interceptor::registry::Registry;
use webrtc::media::Sample;
use webrtc::peer_connection::configuration::RTCConfiguration;
use webrtc::peer_connection::peer_connection_state::RTCPeerConnectionState;
use webrtc::peer_connection::sdp::session_description::RTCSessionDescription;
use webrtc::peer_connection::RTCPeerConnection;
use webrtc::rtp_transceiver::rtp_codec::RTCRtpCodecCapability;
use webrtc::stats::StatsReportType;
use webrtc::track::track_local::track_local_static_sample::TrackLocalStaticSample;
use webrtc::track::track_local::TrackLocal;

use crate::capture::{CaptureConfig, ScreenCapturer};
use crate::config::{Config, SecurityConfig, SecurityMode};
use crate::dashboard::{format_sas_for_display, DashboardState};
use crate::encoder::{VideoCodec, VideoEncoder};
use crate::input::InputHandler;
use crate::security::{
    decode_app_data_frame, decode_secure_frame, derive_sas, encode_app_data_frame,
    encode_secure_frame, require_matching_noise_remote_static, require_noise_remote_static,
    AppDataKind, NoiseHandshake, SecureFrameType, SecureTransport, SecurityContext,
};
use crate::session_control::{SessionControl, StreamRegion};

const SIGNALING_PATH: &str = "/api/v1/signaling";
const FALLBACK_FRAME_DEFAULT_FPS: u32 = 0;
const FALLBACK_FRAME_DEFAULT_MAX_WIDTH: u32 = 640;
const FALLBACK_FRAME_DEFAULT_QUALITY: u8 = 60;
const SECURE_AUTH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Debug, Deserialize)]
struct SignalingMessage {
    #[serde(rename = "type")]
    msg_type: String,
    from: Option<String>,
    to: Option<String>,
    payload: serde_json::Value,
}

#[derive(Debug, Serialize)]
struct OutgoingSignaling {
    #[serde(rename = "type")]
    msg_type: String,
    to: String,
    payload: serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct RelayTokenResponse {
    urls: Vec<String>,
    username: String,
    credential: String,
}

#[derive(Debug, Deserialize)]
struct SecureAuthMessage {
    version: u8,
    device_id: String,
    pairing_proof: String,
    mobile_static_public_key: String,
}

struct ActiveSession {
    peer_id: String,
    pc: Arc<RTCPeerConnection>,
    secure_state: Arc<Mutex<HostSecureState>>,
    /// Set when this session is superseded or torn down so the video thread
    /// releases its DXGI handle before the next session tries to capture.
    video_cancel: Arc<AtomicBool>,
}

struct HostSecureState {
    handshake: Option<NoiseHandshake>,
    transport: Option<SecureTransport>,
    handshake_hash: Option<Vec<u8>>,
    peer_static_key: Option<Vec<u8>>,
    sas: Option<String>,
    pairing_verified: bool,
}

struct SessionPolicyRuntime {
    policy: SecurityConfig,
    created_at: std::time::Instant,
    last_activity_at: std::time::Instant,
}

impl SessionPolicyRuntime {
    fn new(policy: SecurityConfig) -> Self {
        let now = std::time::Instant::now();
        Self {
            policy,
            created_at: now,
            last_activity_at: now,
        }
    }

    fn reject_reason_at(&self, now: std::time::Instant) -> Option<&'static str> {
        if timeout_expired(self.created_at, now, self.policy.session_timeout_mins) {
            return Some("absolute session timeout expired");
        }
        if timeout_expired(self.last_activity_at, now, self.policy.idle_timeout_mins) {
            return Some("idle session timeout expired");
        }
        None
    }

    fn record_activity_at(&mut self, now: std::time::Instant) {
        self.last_activity_at = now;
    }
}

fn timeout_expired(start: std::time::Instant, now: std::time::Instant, minutes: u32) -> bool {
    minutes > 0 && now.duration_since(start) >= std::time::Duration::from_secs(minutes as u64 * 60)
}

impl HostSecureState {
    fn new(handshake: NoiseHandshake) -> Self {
        Self {
            handshake: Some(handshake),
            transport: None,
            handshake_hash: None,
            peer_static_key: None,
            sas: None,
            pairing_verified: false,
        }
    }

    fn is_ready(&self) -> bool {
        self.pairing_verified && self.transport.is_some()
    }
}

pub async fn run_session_loop(
    config: Config,
    security: Arc<SecurityContext>,
    capture_config: CaptureConfig,
    input: Arc<Mutex<InputHandler>>,
    dashboard: Option<Arc<RwLock<DashboardState>>>,
    signaling_token: String,
) -> Result<()> {
    {
        let mut handler = input.lock().await;
        handler.set_policy(config.security.clone());
    }

    let device_id = security.device_id().to_string();
    let signaling_url =
        build_signaling_url_with_token(&config.rendezvous_server, &device_id, &signaling_token)?;

    info!("Connecting signaling WebSocket: {signaling_url}");
    let (ws_stream, _) = connect_async(signaling_url.as_str())
        .await
        .context("Failed to connect signaling WebSocket")?;
    if let Some(dash) = &dashboard {
        let mut d = dash.write().await;
        d.signaling_connected = true;
        d.push_log("info", "Signaling WebSocket connected");
    }
    let (write, mut read) = ws_stream.split();
    let write = Arc::new(Mutex::new(write));
    let active: Arc<Mutex<Option<ActiveSession>>> = Arc::new(Mutex::new(None));

    while let Some(msg) = read.next().await {
        let msg = msg.context("Signaling WebSocket error")?;
        if !msg.is_text() {
            continue;
        }

        let text = msg.to_text().context("Invalid signaling text")?;
        let parsed: SignalingMessage = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) => {
                warn!("Ignoring invalid signaling JSON: {e}");
                continue;
            }
        };

        match parsed.msg_type.as_str() {
            "offer" => {
                let peer_id = parsed.from.clone().unwrap_or_default();
                info!("WebRTC offer from {}", short_id(&peer_id));

                let previous = {
                    let mut guard = active.lock().await;
                    guard.take()
                };
                if let Some(prev) = previous {
                    let peer = prev.peer_id.clone();
                    prev.video_cancel.store(true, Ordering::SeqCst);
                    if let Some(dash) = &dashboard {
                        dash.write().await.push_log(
                            "info",
                            format!("Closing previous session {}", short_id(&peer)),
                        );
                    }
                    match tokio::time::timeout(std::time::Duration::from_secs(3), prev.pc.close())
                        .await
                    {
                        Ok(Ok(())) => info!("Previous session closed"),
                        Ok(Err(e)) => warn!("Previous peer connection close failed: {e}"),
                        Err(_) => warn!("Timed out closing previous peer connection"),
                    }
                    // Give the old video thread a moment to drop its capture handle before
                    // the replacement session opens a new one.
                    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                    if let Some(dash) = &dashboard {
                        dash.write().await.record_session_end(&peer);
                    }
                }

                match start_session(
                    &parsed.payload,
                    &peer_id,
                    &device_id,
                    config.clone(),
                    write.clone(),
                    security.clone(),
                    capture_config.clone(),
                    input.clone(),
                    dashboard.clone(),
                )
                .await
                {
                    Ok(session) => {
                        *active.lock().await = Some(session);
                    }
                    Err(e) => error!("Failed to start session: {e:#}"),
                }
            }
            msg_type if is_ice_restart_offer(msg_type) => {
                let peer_id = parsed.from.clone().unwrap_or_default();
                let session = active.lock().await;
                if let Some(s) = session.as_ref() {
                    if s.peer_id == peer_id {
                        if let Err(e) =
                            answer_ice_restart_offer(s, &parsed.payload, write.clone()).await
                        {
                            warn!("ICE restart offer failed: {e:#}");
                        }
                    }
                }
            }
            "ice-candidate" => {
                let session = active.lock().await;
                if let Some(s) = session.as_ref() {
                    if let Ok(init) = parse_ice_candidate(&parsed.payload) {
                        let _ = s.pc.add_ice_candidate(init).await;
                    }
                }
            }
            other => debug!("Signaling ignored: {other}"),
        }
    }

    Ok(())
}

fn is_ice_restart_offer(msg_type: &str) -> bool {
    msg_type == "ice-restart-offer"
}

async fn answer_ice_restart_offer(
    session: &ActiveSession,
    offer_payload: &serde_json::Value,
    write: Arc<
        Mutex<
            futures_util::stream::SplitSink<
                tokio_tungstenite::WebSocketStream<
                    tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
                >,
                Message,
            >,
        >,
    >,
) -> Result<()> {
    let sdp = offer_payload["sdp"]
        .as_str()
        .context("Missing SDP in ICE restart offer")?
        .to_string();
    let offer = RTCSessionDescription::offer(sdp)?;
    session.pc.set_remote_description(offer).await?;
    let answer = session.pc.create_answer(None).await?;
    session.pc.set_local_description(answer.clone()).await?;
    let out = OutgoingSignaling {
        msg_type: "answer".to_string(),
        to: session.peer_id.clone(),
        payload: serde_json::json!({
            "type": "answer",
            "sdp": answer.sdp,
        }),
    };
    let mut w = write.lock().await;
    w.send(Message::Text(serde_json::to_string(&out)?)).await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn start_session(
    offer_payload: &serde_json::Value,
    peer_id: &str,
    device_id: &str,
    config: Config,
    write: Arc<
        Mutex<
            futures_util::stream::SplitSink<
                tokio_tungstenite::WebSocketStream<
                    tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
                >,
                Message,
            >,
        >,
    >,
    security: Arc<SecurityContext>,
    capture_config: CaptureConfig,
    input: Arc<Mutex<InputHandler>>,
    dashboard: Option<Arc<RwLock<DashboardState>>>,
) -> Result<ActiveSession> {
    let sdp = offer_payload["sdp"]
        .as_str()
        .context("Missing SDP in offer")?
        .to_string();

    let offer = RTCSessionDescription::offer(sdp)?;

    let mut media_engine = MediaEngine::default();
    media_engine.register_default_codecs()?;
    let mut registry = Registry::new();
    registry = register_default_interceptors(registry, &mut media_engine)?;

    // Bump ICE keep-alive / disconnect tolerance so a brief idle period
    // (e.g. a static desktop) doesn't tear down the session.
    //   disconnected_timeout — default 5s → 20s
    //   failed_timeout       — default 25s → 35s
    //   keep_alive_interval  — default 2s → 1s (more aggressive pings)
    let mut setting_engine = SettingEngine::default();
    setting_engine.set_ice_timeouts(
        Some(std::time::Duration::from_secs(20)),
        Some(std::time::Duration::from_secs(35)),
        Some(std::time::Duration::from_secs(1)),
    );
    setting_engine.set_interface_filter(Box::new(allowed_ice_interface));
    setting_engine.set_ip_filter(Box::new(allowed_ice_ip));

    let api = APIBuilder::new()
        .with_media_engine(media_engine)
        .with_interceptor_registry(registry)
        .with_setting_engine(setting_engine)
        .build();

    let ice_servers = build_ice_servers(&config, device_id).await;
    let pc = Arc::new(
        api.new_peer_connection(RTCConfiguration {
            ice_servers,
            ..Default::default()
        })
        .await?,
    );
    let security_mode = config.security_mode();
    let secure_state = Arc::new(Mutex::new(HostSecureState::new(
        security
            .create_responder_handshake()
            .context("Failed to create host Noise responder")?,
    )));
    let (secure_ready_tx, secure_ready_rx) = tokio::sync::watch::channel(false);
    let secure_dc = pc
        .create_data_channel(
            "nexus-secure",
            Some(RTCDataChannelInit {
                ordered: Some(true),
                ..Default::default()
            }),
        )
        .await
        .context("Failed to create nexus-secure data channel")?;
    wire_nexus_secure_channel(
        secure_dc,
        security.clone(),
        secure_state.clone(),
        secure_ready_tx,
        dashboard.clone(),
        pc.clone(),
        security_mode,
    );

    let dashboard_for_state = dashboard.clone();
    let peer_id_for_state = peer_id.to_string();
    pc.on_peer_connection_state_change(Box::new(move |state: RTCPeerConnectionState| {
        let dash = dashboard_for_state.clone();
        let peer_id = peer_id_for_state.clone();
        Box::pin(async move {
            info!("Peer connection state: {state:?}");
            if matches!(
                state,
                RTCPeerConnectionState::Failed | RTCPeerConnectionState::Closed
            ) {
                if let Some(d) = dash {
                    d.write().await.record_session_end(&peer_id);
                }
            }
        })
    }));

    pc.on_ice_connection_state_change(Box::new(move |state: RTCIceConnectionState| {
        Box::pin(async move {
            info!("ICE connection state: {state:?}");
        })
    }));

    let peer_id_owned = peer_id.to_string();
    let write_for_ice = write.clone();
    pc.on_ice_candidate(Box::new(move |candidate: Option<RTCIceCandidate>| {
        let write = write_for_ice.clone();
        let peer_id = peer_id_owned.clone();
        Box::pin(async move {
            if let Some(c) = candidate {
                if let Ok(json) = c.to_json() {
                    let out = OutgoingSignaling {
                        msg_type: "ice-candidate".to_string(),
                        to: peer_id,
                        payload: serde_json::to_value(json).unwrap_or_default(),
                    };
                    if let Ok(text) = serde_json::to_string(&out) {
                        let mut w = write.lock().await;
                        let _ = w.send(Message::Text(text)).await;
                    }
                }
            }
        })
    }));

    let video_cancel = Arc::new(AtomicBool::new(false));
    let session_policy = Arc::new(StdMutex::new(SessionPolicyRuntime::new(
        config.security.clone(),
    )));

    let session_control = Arc::new(StdMutex::new(SessionControl::new(
        &capture_config,
        config.display.max_bitrate_kbps,
    )?));
    {
        let mut handler = input.lock().await;
        handler.set_session_control(session_control.clone());
    }

    let input_for_dc = input.clone();
    let dashboard_for_dc = dashboard.clone();
    let security_mode_for_dc = security_mode;
    let secure_state_for_dc = secure_state.clone();
    pc.on_data_channel(Box::new(move |dc| {
        let label = dc.label().to_string();
        info!("Remote data channel received: {label}");
        let input_for_dc = input_for_dc.clone();
        let dashboard_for_dc = dashboard_for_dc.clone();
        let secure_state_for_dc = secure_state_for_dc.clone();
        let dc_for_reply = dc.clone();
        let session_policy = session_policy.clone();
        Box::pin(async move {
            if label == "input" || label.is_empty() {
                // Register the input channel on the handler so the host can push
                // async events (monitors list, host_error) back to the mobile client.
                {
                    let mut handler = input_for_dc.lock().await;
                    handler.set_input_dc(dc.clone());
                }

                // Push initial monitors snapshot once the channel is open, so the
                // mobile coordinate mapper stops using the 1920x1080 default the
                // moment the session starts.
                let dc_for_open = dc_for_reply.clone();
                let input_for_open = input_for_dc.clone();
                dc.on_open(Box::new(move || {
                    let dc_for_open = dc_for_open.clone();
                    let input_for_open = input_for_open.clone();
                    Box::pin(async move {
                        if security_mode_for_dc == SecurityMode::Enforced {
                            debug!("Deferring initial monitor snapshot until E2EE auth completes");
                            return;
                        }
                        let snapshot = {
                            let handler = input_for_open.lock().await;
                            handler.monitors_snapshot_json().map(|v| v.to_string())
                        };
                        if let Some(text) = snapshot {
                            let _ = dc_for_open.send_text(text).await;
                        }
                    })
                }));

                let dc_for_close = dc_for_reply.clone();
                let input_for_close = input_for_dc.clone();
                dc.on_close(Box::new(move || {
                    let _ = dc_for_close.clone();
                    let input_for_close = input_for_close.clone();
                    Box::pin(async move {
                        let mut handler = input_for_close.lock().await;
                        handler.clear_input_dc();
                    })
                }));

                let dashboard_for_message = dashboard_for_dc.clone();
                let session_policy_for_message = session_policy.clone();
                dc.on_message(Box::new(move |msg: DataChannelMessage| {
                    let input_for_dc = input_for_dc.clone();
                    let dc_for_reply = dc_for_reply.clone();
                    let dashboard_for_message = dashboard_for_message.clone();
                    let secure_state_for_message = secure_state_for_dc.clone();
                    let session_policy = session_policy_for_message.clone();
                    Box::pin(async move {
                        match decode_input_payload(
                            security_mode_for_dc,
                            &secure_state_for_message,
                            msg,
                        )
                        .await
                        {
                            Ok(text) => {
                                let now = std::time::Instant::now();
                                {
                                    let mut policy = session_policy.lock().unwrap();
                                    if let Some(reason) = policy.reject_reason_at(now) {
                                        warn!("Input rejected: {reason}");
                                        return;
                                    }
                                    policy.record_activity_at(now);
                                }
                                if let Some(dash) = &dashboard_for_message {
                                    if let Ok(value) =
                                        serde_json::from_str::<serde_json::Value>(&text)
                                    {
                                        if value["type"].as_str() == Some("client_render_state") {
                                            dash.write().await.set_client_render_state(value);
                                        }
                                    }
                                }
                                let mut handler = input_for_dc.lock().await;
                                match handler.process_json(&text) {
                                    Ok(Some(reply)) => {
                                        if let Err(e) = send_host_event_payload(
                                            &dc_for_reply,
                                            security_mode_for_dc,
                                            &secure_state_for_message,
                                            reply,
                                        )
                                        .await
                                        {
                                            warn!("Encrypted input reply failed: {e:#}");
                                        }
                                    }
                                    Ok(None) => {}
                                    Err(e) => warn!("Input failed: {e}"),
                                }
                            }
                            Err(e) => warn!("Input payload rejected: {e:#}"),
                        }
                    })
                }));
            }
        })
    }));

    let video_codec = VideoCodec::from_env();
    info!("WebRTC video codec: {}", video_codec.label());
    let (mime_type, fmtp_line) = match video_codec {
        VideoCodec::H264 => (
            MIME_TYPE_H264.to_owned(),
            "level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42c01f".to_owned(),
        ),
        VideoCodec::Vp8 => (MIME_TYPE_VP8.to_owned(), String::new()),
    };

    let video_track = Arc::new(TrackLocalStaticSample::new(
        RTCRtpCodecCapability {
            mime_type,
            clock_rate: 90_000,
            channels: 0,
            sdp_fmtp_line: fmtp_line,
            ..Default::default()
        },
        "video".to_owned(),
        "nexus-video".to_owned(),
    ));
    let rtp_sender = pc
        .add_track(video_track.clone() as Arc<dyn TrackLocal + Send + Sync>)
        .await
        .context("Failed to add H.264 video track")?;
    info!("add_track: H.264 video track added");
    tokio::spawn(async move {
        let mut buf = vec![0u8; 1500];
        while let Ok((_n, _)) = rtp_sender.read(&mut buf).await {}
    });

    info!("Setting remote offer description");
    pc.set_remote_description(offer)
        .await
        .context("Failed to set remote offer description")?;

    info!("Creating WebRTC answer");
    let answer = pc
        .create_answer(None)
        .await
        .context("Failed to create WebRTC answer")?;
    info!("Setting local answer description");
    pc.set_local_description(answer.clone())
        .await
        .context("Failed to set local answer description")?;

    let out = OutgoingSignaling {
        msg_type: "answer".to_string(),
        to: peer_id.to_string(),
        payload: serde_json::json!({
            "type": "answer",
            "sdp": answer.sdp,
        }),
    };
    {
        let mut w = write.lock().await;
        w.send(Message::Text(serde_json::to_string(&out)?))
            .await
            .context("Failed to send WebRTC answer")?;
    }
    info!("WebRTC answer sent to {}", short_id(peer_id));
    if let Some(dash) = &dashboard {
        dash.write().await.push_log(
            "info",
            format!("WebRTC answer sent to {}", short_id(peer_id)),
        );
    }
    if security_mode == SecurityMode::Demo {
        start_video_stream(
            capture_config,
            session_control.clone(),
            video_track,
            pc.clone(),
            tokio::runtime::Handle::current(),
            input.clone(),
            video_cancel.clone(),
            video_codec,
            dashboard.clone(),
            SecurityMode::Demo,
            None,
        );

        if let Some(dash) = &dashboard {
            dash.write().await.record_session_start(peer_id);
        }
    } else {
        info!("SecurityMode::Enforced active: waiting for nexus-secure auth before capture");
        if let Some(dash) = &dashboard {
            dash.write()
                .await
                .push_log("info", "Waiting for E2EE authentication before capture");
        }
        let mut secure_ready_rx = secure_ready_rx;
        let peer_id_for_ready = peer_id.to_string();
        let dashboard_for_ready = dashboard.clone();
        let pc_for_ready = pc.clone();
        let video_cancel_for_ready = video_cancel.clone();
        let secure_state_for_ready = secure_state.clone();
        tokio::spawn(async move {
            while secure_ready_rx.changed().await.is_ok() {
                if *secure_ready_rx.borrow() {
                    start_video_stream(
                        capture_config.clone(),
                        session_control.clone(),
                        video_track.clone(),
                        pc_for_ready.clone(),
                        tokio::runtime::Handle::current(),
                        input.clone(),
                        video_cancel_for_ready.clone(),
                        video_codec,
                        dashboard_for_ready.clone(),
                        SecurityMode::Enforced,
                        Some(secure_state_for_ready.clone()),
                    );
                    if let Some(dash) = &dashboard_for_ready {
                        dash.write().await.record_session_start(&peer_id_for_ready);
                    }
                    break;
                }
            }
        });
    }

    Ok(ActiveSession {
        peer_id: peer_id.to_string(),
        pc,
        secure_state,
        video_cancel,
    })
}

fn wire_nexus_secure_channel(
    dc: Arc<RTCDataChannel>,
    security: Arc<SecurityContext>,
    secure_state: Arc<Mutex<HostSecureState>>,
    secure_ready_tx: tokio::sync::watch::Sender<bool>,
    dashboard: Option<Arc<RwLock<DashboardState>>>,
    pc: Arc<RTCPeerConnection>,
    security_mode: SecurityMode,
) {
    let dc_for_open = dc.clone();
    let dashboard_for_open = dashboard.clone();
    let secure_state_for_open = secure_state.clone();
    let pc_for_open = pc.clone();
    dc.on_open(Box::new(move || {
        let label = dc_for_open.label().to_string();
        let dashboard = dashboard_for_open.clone();
        let dc = dc_for_open.clone();
        let secure_state = secure_state_for_open.clone();
        let pc = pc_for_open.clone();
        Box::pin(async move {
            info!("{label} data channel open");
            if let Some(dash) = dashboard {
                dash.write()
                    .await
                    .push_log("info", "nexus-secure channel open");
            }
            if security_mode == SecurityMode::Enforced {
                tokio::spawn(async move {
                    tokio::time::sleep(SECURE_AUTH_TIMEOUT).await;
                    let should_drop = {
                        let state = secure_state.lock().await;
                        missing_secure_proof_should_drop(security_mode, &state)
                    };
                    if should_drop {
                        warn!("nexus-secure auth timeout");
                        let payload = serde_json::json!({
                            "version": 1,
                            "type": "host_error",
                            "error": "E2EE auth timeout",
                        })
                        .to_string();
                        let _ = dc
                            .send(&Bytes::from(encode_secure_frame(
                                SecureFrameType::Error,
                                payload.as_bytes(),
                            )))
                            .await;
                        let _ = pc.close().await;
                    }
                });
            }
        })
    }));

    let dc_for_message = dc.clone();
    dc.on_message(Box::new(move |msg: DataChannelMessage| {
        let dc = dc_for_message.clone();
        let security = security.clone();
        let secure_state = secure_state.clone();
        let secure_ready_tx = secure_ready_tx.clone();
        let dashboard = dashboard.clone();
        let pc = pc.clone();
        Box::pin(async move {
            match handle_secure_channel_message(&security, &secure_state, msg.data.as_ref()).await {
                Ok(Some((frame_type, payload))) => {
                    let frame = encode_secure_frame(frame_type, &payload);
                    if let Err(e) = dc.send(&Bytes::from(frame)).await {
                        warn!("nexus-secure send failed: {e}");
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    warn!("nexus-secure message rejected: {e:#}");
                    let payload = serde_json::json!({
                        "version": 1,
                        "type": "host_error",
                        "error": e.to_string(),
                    })
                    .to_string();
                    let _ = dc
                        .send(&Bytes::from(encode_secure_frame(
                            SecureFrameType::Error,
                            payload.as_bytes(),
                        )))
                        .await;
                    if security_mode == SecurityMode::Enforced {
                        let _ = pc.close().await;
                    }
                }
            }

            let (ready, sas) = {
                let state = secure_state.lock().await;
                (state.is_ready(), state.sas.clone())
            };
            if ready {
                let _ = secure_ready_tx.send(true);
                if let Some(ref sas) = sas {
                    info!("E2EE SAS {}", format_sas_for_display(sas));
                }
                if let Some(dash) = dashboard {
                    let mut dash = dash.write().await;
                    if let Some(sas) = sas {
                        dash.set_session_sas(sas);
                    }
                    dash.push_log("info", "E2EE handshake authenticated");
                }
            }
        })
    }));
}

fn missing_secure_proof_should_drop(security_mode: SecurityMode, state: &HostSecureState) -> bool {
    security_mode == SecurityMode::Enforced && !state.is_ready()
}

async fn handle_secure_channel_message(
    security: &SecurityContext,
    secure_state: &Arc<Mutex<HostSecureState>>,
    data: &[u8],
) -> Result<Option<(SecureFrameType, Vec<u8>)>> {
    let (frame_type, payload) = decode_secure_frame(data)?;
    match frame_type {
        SecureFrameType::Handshake => {
            let mut state = secure_state.lock().await;
            let handshake = state
                .handshake
                .as_mut()
                .context("Noise handshake already completed")?;
            let response = handshake.process_message(&payload)?;
            if handshake.is_finished() {
                let handshake_hash = handshake.handshake_hash();
                let peer_static_key =
                    require_noise_remote_static(handshake.get_remote_public_key())?;
                let sas = derive_sas(&handshake_hash);
                let handshake = state.handshake.take().unwrap();
                state.transport = Some(handshake.into_transport()?);
                state.handshake_hash = Some(handshake_hash);
                state.peer_static_key = Some(peer_static_key);
                state.sas = Some(sas);
            }
            Ok(response.map(|payload| (SecureFrameType::Handshake, payload)))
        }
        SecureFrameType::Auth => {
            let mut state = secure_state.lock().await;
            let handshake_hash = state
                .handshake_hash
                .clone()
                .context("Auth received before Noise handshake completed")?;
            let peer_static_key = state
                .peer_static_key
                .clone()
                .context("Auth received before remote static key")?;
            let transport = state
                .transport
                .as_mut()
                .context("Auth received before secure transport")?;
            let plaintext = transport.decrypt(&payload)?;
            let auth: SecureAuthMessage =
                serde_json::from_slice(&plaintext).context("Invalid nexus-secure auth payload")?;
            anyhow::ensure!(
                auth.version == 1,
                "unsupported auth version {}",
                auth.version
            );
            anyhow::ensure!(!auth.device_id.is_empty(), "auth device_id missing");

            let proof = BASE64
                .decode(auth.pairing_proof.as_bytes())
                .context("pairing_proof is not base64")?;
            anyhow::ensure!(
                security.verify_pairing_proof(&proof, &handshake_hash),
                "pairing proof invalid"
            );

            require_matching_noise_remote_static(&auth.mobile_static_public_key, &peer_static_key)?;

            state.pairing_verified = true;
            let ack = serde_json::json!({
                "version": 1,
                "type": "e2ee_ready",
                "sas": state.sas.clone().unwrap_or_default(),
            })
            .to_string();
            let encrypted = state
                .transport
                .as_mut()
                .context("secure transport missing after auth")?
                .encrypt(ack.as_bytes())?;
            Ok(Some((SecureFrameType::Control, encrypted)))
        }
        SecureFrameType::Control => Ok(None),
        SecureFrameType::Error => {
            warn!("Peer reported nexus-secure error: {:?}", payload);
            Ok(None)
        }
    }
}

async fn decode_input_payload(
    security_mode: SecurityMode,
    secure_state: &Arc<Mutex<HostSecureState>>,
    msg: DataChannelMessage,
) -> Result<String> {
    if security_mode == SecurityMode::Demo {
        return String::from_utf8(msg.data.to_vec()).context("Invalid UTF-8 input payload");
    }

    let (kind, ciphertext) = decode_app_data_frame(&msg.data)?;
    anyhow::ensure!(
        kind == AppDataKind::InputJson,
        "unexpected encrypted app-data kind on input channel: {kind:?}"
    );
    let mut state = secure_state.lock().await;
    anyhow::ensure!(state.is_ready(), "secure transport not authenticated");
    let transport = state
        .transport
        .as_mut()
        .context("secure transport missing after auth")?;
    let plaintext = transport.decrypt(&ciphertext)?;
    String::from_utf8(plaintext).context("Invalid UTF-8 decrypted input payload")
}

async fn send_host_event_payload(
    dc: &Arc<RTCDataChannel>,
    security_mode: SecurityMode,
    secure_state: &Arc<Mutex<HostSecureState>>,
    text: String,
) -> Result<()> {
    if security_mode == SecurityMode::Demo {
        dc.send_text(text).await?;
        return Ok(());
    }

    let mut state = secure_state.lock().await;
    anyhow::ensure!(state.is_ready(), "secure transport not authenticated");
    let transport = state
        .transport
        .as_mut()
        .context("secure transport missing after auth")?;
    let ciphertext = transport.encrypt(text.as_bytes())?;
    let frame = encode_app_data_frame(AppDataKind::HostEventJson, &ciphertext);
    dc.send(&Bytes::from(frame)).await?;
    Ok(())
}

/// Spawn the capture/encode/send thread once per session.
#[allow(clippy::too_many_arguments)]
fn start_video_stream(
    capture_config: CaptureConfig,
    session_control: Arc<StdMutex<SessionControl>>,
    video_track: Arc<TrackLocalStaticSample>,
    pc: Arc<RTCPeerConnection>,
    runtime: tokio::runtime::Handle,
    input: Arc<Mutex<InputHandler>>,
    video_cancel: Arc<AtomicBool>,
    video_codec: VideoCodec,
    dashboard: Option<Arc<RwLock<DashboardState>>>,
    security_mode: SecurityMode,
    secure_state: Option<Arc<Mutex<HostSecureState>>>,
) {
    info!("Video track negotiated — starting capture stream");
    std::thread::spawn(move || {
        run_video_loop_with_restart(
            capture_config,
            session_control,
            video_track,
            pc,
            runtime,
            input,
            video_cancel,
            video_codec,
            dashboard,
            security_mode,
            secure_state,
        );
    });
}

/// Run the video capture/send loop, automatically reinitialising the capturer
/// and restarting on transient errors while the peer connection is still live.
/// Errors are also pushed to the input channel as JSON so the mobile client
/// can surface a real reason instead of an indefinite "Waiting for desktop video…".
#[allow(clippy::too_many_arguments)]
fn run_video_loop_with_restart(
    capture_config: CaptureConfig,
    session_control: Arc<StdMutex<SessionControl>>,
    video_track: Arc<TrackLocalStaticSample>,
    pc: Arc<RTCPeerConnection>,
    runtime: tokio::runtime::Handle,
    input: Arc<Mutex<InputHandler>>,
    video_cancel: Arc<AtomicBool>,
    video_codec: VideoCodec,
    dashboard: Option<Arc<RwLock<DashboardState>>>,
    security_mode: SecurityMode,
    secure_state: Option<Arc<Mutex<HostSecureState>>>,
) {
    let mut attempt: u32 = 0;
    loop {
        if video_cancel.load(Ordering::SeqCst) {
            debug!("Video loop cancelled (session replaced)");
            break;
        }

        match stream_video_loop(
            capture_config.clone(),
            session_control.clone(),
            video_track.clone(),
            pc.clone(),
            runtime.clone(),
            input.clone(),
            video_cancel.clone(),
            video_codec,
            dashboard.clone(),
            security_mode,
            secure_state.clone(),
        ) {
            Ok(_) => {
                debug!("Video loop ended cleanly (peer closed)");
                break;
            }
            Err(e) => {
                attempt += 1;
                error!("Video loop error (attempt {attempt}): {e:#}");
                push_error_to_input(&runtime, &input, "video_loop", &format!("{e:#}"));

                if video_cancel.load(Ordering::SeqCst)
                    || matches!(
                        pc.connection_state(),
                        RTCPeerConnectionState::Failed | RTCPeerConnectionState::Closed
                    )
                {
                    break;
                }

                let backoff_ms = (250u64 * (1 << attempt.min(5))).min(5_000);
                std::thread::sleep(std::time::Duration::from_millis(backoff_ms));
            }
        }
    }
}

/// Send a structured error onto the input data channel so the mobile client
/// can show what actually went wrong on the host (capture, encoder, etc.).
fn push_error_to_input(
    runtime: &tokio::runtime::Handle,
    input: &Arc<Mutex<InputHandler>>,
    kind: &str,
    message: &str,
) {
    let payload = serde_json::json!({
        "type": "host_error",
        "kind": kind,
        "message": message,
    })
    .to_string();
    let input = input.clone();
    runtime.spawn(async move {
        let guard = input.lock().await;
        if let Some(dc) = guard.input_dc() {
            let _ = dc.send_text(payload).await;
        }
    });
}

fn push_debug_to_input(
    runtime: &tokio::runtime::Handle,
    input: &Arc<Mutex<InputHandler>>,
    message: &str,
) {
    let payload = serde_json::json!({
        "type": "host_debug",
        "message": message,
    })
    .to_string();
    let input = input.clone();
    runtime.spawn(async move {
        let guard = input.lock().await;
        if let Some(dc) = guard.input_dc() {
            let _ = dc.send_text(payload).await;
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn push_video_stats_to_input(
    runtime: &tokio::runtime::Handle,
    input: &Arc<Mutex<InputHandler>>,
    samples_sent: u64,
    bytes_sent: u64,
    last_sample_bytes: usize,
    raw_frames_submitted: u64,
    raw_frames_dropped: u64,
    repeated_input_frames: u64,
    sample_fps: u32,
    raw_fps: u32,
    drop_fps: u32,
    repeat_fps: u32,
    host_bitrate_kbps: u32,
    webrtc_stats: HostWebrtcStats,
) {
    let payload = serde_json::json!({
        "type": "host_video_stats",
        "samples_sent": samples_sent,
        "bytes_sent": bytes_sent,
        "last_sample_bytes": last_sample_bytes,
        "raw_frames_submitted": raw_frames_submitted,
        "raw_frames_dropped": raw_frames_dropped,
        "repeated_input_frames": repeated_input_frames,
        "host_sample_fps": sample_fps,
        "host_raw_fps": raw_fps,
        "host_drop_fps": drop_fps,
        "host_repeat_fps": repeat_fps,
        "host_bitrate_kbps": host_bitrate_kbps,
        "rtp_packets_sent": webrtc_stats.rtp_packets_sent,
        "rtp_bytes_sent": webrtc_stats.rtp_bytes_sent,
        "ice_path": webrtc_stats.ice_path,
        "ice_rtt_ms": webrtc_stats.ice_rtt_ms,
        "local_candidate": webrtc_stats.local_candidate,
        "remote_candidate": webrtc_stats.remote_candidate,
    })
    .to_string();
    let input = input.clone();
    runtime.spawn(async move {
        let guard = input.lock().await;
        if let Some(dc) = guard.input_dc() {
            let _ = dc.send_text(payload).await;
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn push_host_frame_to_input(
    runtime: &tokio::runtime::Handle,
    input: &Arc<Mutex<InputHandler>>,
    security_mode: SecurityMode,
    secure_state: Option<Arc<Mutex<HostSecureState>>>,
    sequence: u64,
    width: u32,
    height: u32,
    crop_region: Option<StreamRegion>,
    jpeg: Vec<u8>,
) {
    let payload = serde_json::json!({
        "type": "host_frame",
        "seq": sequence,
        "width": width,
        "height": height,
        "crop_x": crop_region.map(|r| r.x).unwrap_or(0),
        "crop_y": crop_region.map(|r| r.y).unwrap_or(0),
        "crop_width": crop_region.map(|r| r.width).unwrap_or(0),
        "crop_height": crop_region.map(|r| r.height).unwrap_or(0),
        "format": "jpeg",
        "bytes": jpeg.len(),
        "data": BASE64.encode(jpeg),
    })
    .to_string();
    let input = input.clone();
    runtime.spawn(async move {
        let guard = input.lock().await;
        if let Some(dc) = guard.input_dc() {
            if security_mode == SecurityMode::Demo {
                let _ = dc.send_text(payload).await;
            } else if let Some(secure_state) = secure_state {
                let mut state = secure_state.lock().await;
                if !state.is_ready() {
                    warn!("Encrypted host_frame dropped: secure transport not ready");
                    return;
                }
                let Some(transport) = state.transport.as_mut() else {
                    warn!("Encrypted host_frame dropped: secure transport missing");
                    return;
                };
                match transport.encrypt(payload.as_bytes()) {
                    Ok(ciphertext) => {
                        let frame = encode_app_data_frame(AppDataKind::VideoFrame, &ciphertext);
                        let _ = dc.send(&Bytes::from(frame)).await;
                    }
                    Err(e) => warn!("Encrypted host_frame failed: {e:#}"),
                }
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn push_pipeline_state_to_input(
    runtime: &tokio::runtime::Handle,
    input: &Arc<Mutex<InputHandler>>,
    pc: &Arc<RTCPeerConnection>,
    video_codec: VideoCodec,
    source_width: u32,
    source_height: u32,
    source_bytes: usize,
    source_mean: u8,
    encoder_width: u32,
    encoder_height: u32,
    encoder_bytes: usize,
    crop_region: Option<StreamRegion>,
    fallback_seq: u64,
    fallback_width: u32,
    fallback_height: u32,
    fallback_bytes: usize,
    fallback_settings: FallbackFrameSettings,
    stats: &VideoSampleStats,
) {
    let webrtc_stats = host_webrtc_stats(runtime, pc);
    let payload = serde_json::json!({
        "type": "host_pipeline_state",
        "codec": video_codec.label(),
        "pc": format!("{:?}", pc.connection_state()),
        "ice": format!("{:?}", pc.ice_connection_state()),
        "source_width": source_width,
        "source_height": source_height,
        "source_bytes": source_bytes,
        "source_mean": source_mean,
        "encoder_width": encoder_width,
        "encoder_height": encoder_height,
        "encoder_bytes": encoder_bytes,
        "crop_x": crop_region.map(|r| r.x).unwrap_or(0),
        "crop_y": crop_region.map(|r| r.y).unwrap_or(0),
        "crop_width": crop_region.map(|r| r.width).unwrap_or(0),
        "crop_height": crop_region.map(|r| r.height).unwrap_or(0),
        "fallback_seq": fallback_seq,
        "fallback_width": fallback_width,
        "fallback_height": fallback_height,
        "fallback_bytes": fallback_bytes,
        "fallback_fps": fallback_settings.fps,
        "fallback_quality": fallback_settings.quality,
        "samples_sent": stats.samples_sent,
        "bytes_sent": stats.bytes_sent,
        "last_sample_bytes": stats.last_sample_bytes,
        "raw_frames_submitted": stats.raw_frames_submitted,
        "raw_frames_dropped": stats.raw_frames_dropped,
        "repeated_input_frames": stats.repeated_input_frames,
        "host_sample_fps": stats.report_sample_fps,
        "host_raw_fps": stats.report_raw_fps,
        "host_drop_fps": stats.report_drop_fps,
        "host_repeat_fps": stats.report_repeat_fps,
        "host_bitrate_kbps": stats.report_bitrate_kbps,
        "rtp_packets_sent": webrtc_stats.rtp_packets_sent,
        "rtp_bytes_sent": webrtc_stats.rtp_bytes_sent,
        "ice_path": webrtc_stats.ice_path,
        "ice_rtt_ms": webrtc_stats.ice_rtt_ms,
        "local_candidate": webrtc_stats.local_candidate,
        "remote_candidate": webrtc_stats.remote_candidate,
    })
    .to_string();
    let input = input.clone();
    runtime.spawn(async move {
        let guard = input.lock().await;
        if let Some(dc) = guard.input_dc() {
            let _ = dc.send_text(payload).await;
        }
    });
}

#[derive(Clone, Copy, Debug)]
struct FallbackFrameSettings {
    fps: u32,
    max_width: u32,
    quality: u8,
}

impl FallbackFrameSettings {
    fn from_env() -> Self {
        Self {
            fps: env_u32("NEXUS_FALLBACK_FRAME_FPS", FALLBACK_FRAME_DEFAULT_FPS).clamp(0, 15),
            max_width: env_u32(
                "NEXUS_FALLBACK_FRAME_MAX_WIDTH",
                FALLBACK_FRAME_DEFAULT_MAX_WIDTH,
            )
            .clamp(480, 1920),
            quality: env_u32(
                "NEXUS_FALLBACK_FRAME_QUALITY",
                FALLBACK_FRAME_DEFAULT_QUALITY as u32,
            )
            .clamp(45, 86) as u8,
        }
    }

    fn interval(self) -> Option<std::time::Duration> {
        if self.fps == 0 {
            return None;
        }
        Some(std::time::Duration::from_millis(1000 / self.fps as u64))
    }
}

fn env_u32(name: &str, default: u32) -> u32 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(default)
}

fn env_bool(name: &str, default: bool) -> bool {
    match std::env::var(name) {
        Ok(value) => matches!(
            value.to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "y" | "on"
        ),
        Err(_) => default,
    }
}

fn encode_fallback_jpeg(
    bgra: &[u8],
    width: u32,
    height: u32,
    max_width: u32,
    quality: u8,
) -> Result<(Vec<u8>, u32, u32)> {
    let (dst_width, dst_height) = fallback_dimensions(width, height, max_width);
    let rgb = downscale_bgra_to_rgb(bgra, width, height, dst_width, dst_height)?;
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, quality).encode(
        &rgb,
        dst_width,
        dst_height,
        image::ColorType::Rgb8,
    )?;
    Ok((jpeg, dst_width, dst_height))
}

fn fallback_dimensions(width: u32, height: u32, max_width: u32) -> (u32, u32) {
    if width == 0 || height == 0 {
        return (1, 1);
    }
    if width <= max_width {
        return (width, height);
    }
    let scaled_height = ((height as u64 * max_width as u64) / width as u64).max(1) as u32;
    (max_width, scaled_height)
}

fn downscale_bgra_to_rgb(
    bgra: &[u8],
    src_width: u32,
    src_height: u32,
    dst_width: u32,
    dst_height: u32,
) -> Result<Vec<u8>> {
    let src_pixels = src_width as usize * src_height as usize;
    anyhow::ensure!(
        bgra.len() >= src_pixels * 4,
        "fallback frame source too small: {} < {}",
        bgra.len(),
        src_pixels * 4
    );

    let mut rgb = vec![0u8; dst_width as usize * dst_height as usize * 3];
    for y in 0..dst_height {
        let src_y = (y as u64 * src_height as u64 / dst_height as u64) as usize;
        for x in 0..dst_width {
            let src_x = (x as u64 * src_width as u64 / dst_width as u64) as usize;
            let src = (src_y * src_width as usize + src_x) * 4;
            let dst = (y as usize * dst_width as usize + x as usize) * 3;
            rgb[dst] = bgra[src + 2];
            rgb[dst + 1] = bgra[src + 1];
            rgb[dst + 2] = bgra[src];
        }
    }
    Ok(rgb)
}

fn encoder_input_dimensions(width: u32, height: u32, max_width: u32) -> (u32, u32) {
    encoder_input_dimensions_with_mode(
        width,
        height,
        max_width,
        env_bool("NEXUS_ENCODER_SCALES_INPUT", true),
    )
}

fn encoder_input_dimensions_with_mode(
    width: u32,
    height: u32,
    max_width: u32,
    encoder_scales_input: bool,
) -> (u32, u32) {
    if width == 0 || height == 0 {
        return (2, 2);
    }

    if encoder_scales_input {
        return (even_dimension(width), even_dimension(height));
    }

    let max_width = even_dimension(max_width.clamp(320, 2560));
    let dst_width = even_dimension(width.min(max_width));
    if width <= max_width {
        return (dst_width, even_dimension(height));
    }

    let scaled_height = ((height as u64 * dst_width as u64) / width as u64).max(2) as u32;
    (dst_width, even_dimension(scaled_height))
}

fn even_dimension(value: u32) -> u32 {
    value.saturating_sub(value % 2).max(2)
}

fn downscale_bgra_to_bgra(
    bgra: &[u8],
    src_width: u32,
    src_height: u32,
    dst_width: u32,
    dst_height: u32,
) -> Result<Vec<u8>> {
    let src_pixels = src_width as usize * src_height as usize;
    anyhow::ensure!(
        bgra.len() >= src_pixels * 4,
        "encoder frame source too small: {} < {}",
        bgra.len(),
        src_pixels * 4
    );

    let mut out = vec![0u8; dst_width as usize * dst_height as usize * 4];
    for y in 0..dst_height {
        let src_y = (y as u64 * src_height as u64 / dst_height as u64) as usize;
        for x in 0..dst_width {
            let src_x = (x as u64 * src_width as u64 / dst_width as u64) as usize;
            let src = (src_y * src_width as usize + src_x) * 4;
            let dst = (y as usize * dst_width as usize + x as usize) * 4;
            out[dst..dst + 4].copy_from_slice(&bgra[src..src + 4]);
        }
    }
    Ok(out)
}

fn crop_bgra(
    bgra: &[u8],
    src_width: u32,
    src_height: u32,
    region: StreamRegion,
) -> Result<Vec<u8>> {
    anyhow::ensure!(src_width > 0 && src_height > 0, "source size is zero");
    anyhow::ensure!(
        bgra.len() >= src_width as usize * src_height as usize * 4,
        "crop source too small: {} < {}",
        bgra.len(),
        src_width as usize * src_height as usize * 4
    );
    anyhow::ensure!(
        region.x < src_width && region.y < src_height,
        "crop origin outside source"
    );
    let right = region.x.saturating_add(region.width).min(src_width);
    let bottom = region.y.saturating_add(region.height).min(src_height);
    let width = right.saturating_sub(region.x);
    let height = bottom.saturating_sub(region.y);
    anyhow::ensure!(width > 0 && height > 0, "crop is empty");

    let mut out = Vec::with_capacity(width as usize * height as usize * 4);
    let row_len = width as usize * 4;
    for y in region.y..bottom {
        let start = (y as usize * src_width as usize + region.x as usize) * 4;
        out.extend_from_slice(&bgra[start..start + row_len]);
    }
    Ok(out)
}

#[cfg(test)]
mod fallback_frame_tests {
    use super::*;

    #[test]
    fn fallback_dimensions_preserve_aspect_ratio() {
        assert_eq!(fallback_dimensions(2560, 1440, 640), (640, 360));
        assert_eq!(fallback_dimensions(800, 600, 960), (800, 600));
        assert_eq!(fallback_dimensions(0, 0, 640), (1, 1));
    }

    #[test]
    fn fallback_settings_default_to_disabled_for_native_video() {
        let settings = FallbackFrameSettings {
            fps: FALLBACK_FRAME_DEFAULT_FPS,
            max_width: FALLBACK_FRAME_DEFAULT_MAX_WIDTH,
            quality: FALLBACK_FRAME_DEFAULT_QUALITY,
        };

        assert_eq!(settings.fps, 0);
        assert_eq!(settings.max_width, 640);
        assert_eq!(settings.quality, 60);
        assert!(settings.interval().is_none());
    }

    #[test]
    fn fallback_settings_interval_exists_when_enabled() {
        let settings = FallbackFrameSettings {
            fps: 5,
            max_width: 640,
            quality: 60,
        };

        assert_eq!(
            settings.interval(),
            Some(std::time::Duration::from_millis(200))
        );
    }

    #[test]
    fn static_video_frame_submission_is_suppressed_between_refreshes() {
        let interval = std::time::Duration::from_secs(2);
        assert!(should_submit_video_frame(
            None,
            1,
            std::time::Duration::ZERO,
            interval
        ));
        assert!(!should_submit_video_frame(
            Some(1),
            1,
            std::time::Duration::from_millis(500),
            interval
        ));
        assert!(should_submit_video_frame(Some(1), 1, interval, interval));
        assert!(should_submit_video_frame(
            Some(1),
            2,
            std::time::Duration::ZERO,
            interval
        ));
    }

    #[test]
    fn downscale_bgra_to_rgb_maps_color_channels() {
        let bgra = vec![
            10, 20, 30, 255, // RGB 30,20,10
            40, 50, 60, 255, // RGB 60,50,40
            70, 80, 90, 255, // RGB 90,80,70
            100, 110, 120, 255, // RGB 120,110,100
        ];

        let rgb = downscale_bgra_to_rgb(&bgra, 2, 2, 1, 1).unwrap();

        assert_eq!(rgb, vec![30, 20, 10]);
    }

    #[test]
    fn encoder_input_dimensions_keep_source_when_encoder_scales() {
        assert_eq!(
            encoder_input_dimensions_with_mode(2560, 1440, 1280, true),
            (2560, 1440)
        );
        assert_eq!(
            encoder_input_dimensions_with_mode(801, 601, 1280, true),
            (800, 600)
        );
        assert_eq!(encoder_input_dimensions_with_mode(0, 0, 1280, true), (2, 2));
    }

    #[test]
    fn encoder_input_dimensions_can_pre_scale_when_disabled() {
        assert_eq!(
            encoder_input_dimensions_with_mode(2560, 1440, 1280, false),
            (1280, 720)
        );
        assert_eq!(
            encoder_input_dimensions_with_mode(2560, 1440, 1920, false),
            (1920, 1080)
        );
        assert_eq!(
            encoder_input_dimensions_with_mode(801, 601, 1280, false),
            (800, 600)
        );
    }

    #[test]
    fn downscale_bgra_to_bgra_preserves_pixel_channels() {
        let bgra = vec![
            10, 20, 30, 255, //
            40, 50, 60, 240, //
            70, 80, 90, 230, //
            100, 110, 120, 220,
        ];

        let downscaled = downscale_bgra_to_bgra(&bgra, 2, 2, 1, 1).unwrap();

        assert_eq!(downscaled, vec![10, 20, 30, 255]);
    }

    #[test]
    fn prepared_frame_refreshes_only_for_new_capture_or_settings() {
        let crop = Some(StreamRegion {
            x: 10,
            y: 20,
            width: 300,
            height: 200,
        });

        assert!(!should_refresh_prepared_frame(None, 0, None, 1280));
        assert!(should_refresh_prepared_frame(None, 1, None, 1280));
        assert!(!should_refresh_prepared_frame(
            Some((7, crop, 1280)),
            7,
            crop,
            1280
        ));
        assert!(should_refresh_prepared_frame(
            Some((7, crop, 1280)),
            8,
            crop,
            1280
        ));
        assert!(should_refresh_prepared_frame(
            Some((7, crop, 1280)),
            7,
            None,
            1280
        ));
        assert!(should_refresh_prepared_frame(
            Some((7, crop, 1280)),
            7,
            crop,
            1920
        ));
    }

    #[test]
    fn crop_bgra_clips_region_and_preserves_bgra_rows() {
        let bgra = vec![
            1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, //
            10, 11, 12, 255, 13, 14, 15, 255, 16, 17, 18, 255, //
            19, 20, 21, 255, 22, 23, 24, 255, 25, 26, 27, 255,
        ];
        let cropped = crop_bgra(
            &bgra,
            3,
            3,
            StreamRegion {
                x: 1,
                y: 1,
                width: 4,
                height: 2,
            },
        )
        .unwrap();

        assert_eq!(
            cropped,
            vec![
                13, 14, 15, 255, 16, 17, 18, 255, //
                22, 23, 24, 255, 25, 26, 27, 255,
            ]
        );
    }
}

struct VideoSampleStats {
    sent_first: bool,
    samples_sent: u64,
    bytes_sent: u64,
    last_sample_bytes: usize,
    raw_frames_submitted: u64,
    raw_frames_dropped: u64,
    repeated_input_frames: u64,
    last_report_at: std::time::Instant,
    last_report_samples_sent: u64,
    last_report_raw_frames_submitted: u64,
    last_report_raw_frames_dropped: u64,
    last_report_repeated_input_frames: u64,
    last_report_bytes_sent: u64,
    report_sample_fps: u32,
    report_raw_fps: u32,
    report_drop_fps: u32,
    report_repeat_fps: u32,
    report_bitrate_kbps: u32,
}

impl VideoSampleStats {
    fn new() -> Self {
        Self {
            sent_first: false,
            samples_sent: 0,
            bytes_sent: 0,
            last_sample_bytes: 0,
            raw_frames_submitted: 0,
            raw_frames_dropped: 0,
            repeated_input_frames: 0,
            last_report_at: std::time::Instant::now(),
            last_report_samples_sent: 0,
            last_report_raw_frames_submitted: 0,
            last_report_raw_frames_dropped: 0,
            last_report_repeated_input_frames: 0,
            last_report_bytes_sent: 0,
            report_sample_fps: 0,
            report_raw_fps: 0,
            report_drop_fps: 0,
            report_repeat_fps: 0,
            report_bitrate_kbps: 0,
        }
    }

    fn record_encoder_input(&mut self, accepted: bool, repeated: bool) {
        if accepted {
            self.raw_frames_submitted += 1;
        } else {
            self.raw_frames_dropped += 1;
        }
        if repeated {
            self.repeated_input_frames += 1;
        }
    }

    fn update_report_rates(&mut self, now: std::time::Instant) {
        let seconds = now.duration_since(self.last_report_at).as_secs_f64();
        if seconds <= 0.0 {
            return;
        }

        self.report_sample_fps =
            ((self.samples_sent - self.last_report_samples_sent) as f64 / seconds).round() as u32;
        self.report_raw_fps =
            ((self.raw_frames_submitted - self.last_report_raw_frames_submitted) as f64 / seconds)
                .round() as u32;
        self.report_drop_fps =
            ((self.raw_frames_dropped - self.last_report_raw_frames_dropped) as f64 / seconds)
                .round() as u32;
        self.report_repeat_fps = ((self.repeated_input_frames
            - self.last_report_repeated_input_frames) as f64
            / seconds)
            .round() as u32;
        self.report_bitrate_kbps =
            (((self.bytes_sent - self.last_report_bytes_sent) as f64 * 8.0) / 1000.0 / seconds)
                .round() as u32;

        self.last_report_samples_sent = self.samples_sent;
        self.last_report_raw_frames_submitted = self.raw_frames_submitted;
        self.last_report_raw_frames_dropped = self.raw_frames_dropped;
        self.last_report_repeated_input_frames = self.repeated_input_frames;
        self.last_report_bytes_sent = self.bytes_sent;
        self.last_report_at = now;
    }
}

#[cfg(test)]
mod video_sample_stats_tests {
    use super::*;

    #[test]
    fn encoder_input_stats_track_submitted_dropped_and_repeated_frames() {
        let mut stats = VideoSampleStats::new();

        stats.record_encoder_input(true, false);
        stats.record_encoder_input(true, true);
        stats.record_encoder_input(false, true);

        assert_eq!(stats.raw_frames_submitted, 2);
        assert_eq!(stats.raw_frames_dropped, 1);
        assert_eq!(stats.repeated_input_frames, 2);
    }

    #[test]
    fn encoder_input_stats_report_recent_rates() {
        let mut stats = VideoSampleStats::new();
        stats.last_report_at = std::time::Instant::now() - std::time::Duration::from_secs(2);
        stats.samples_sent = 120;
        stats.bytes_sent = 2_000_000;
        stats.raw_frames_submitted = 122;
        stats.raw_frames_dropped = 2;
        stats.repeated_input_frames = 10;

        stats.update_report_rates(std::time::Instant::now());

        assert!((59..=61).contains(&stats.report_sample_fps));
        assert!((60..=62).contains(&stats.report_raw_fps));
        assert!((0..=2).contains(&stats.report_drop_fps));
        assert!((4..=6).contains(&stats.report_repeat_fps));
        assert!((7_900..=8_100).contains(&stats.report_bitrate_kbps));
    }
}

fn record_video_sample_written(
    runtime: &tokio::runtime::Handle,
    input: &Arc<Mutex<InputHandler>>,
    pc: &Arc<RTCPeerConnection>,
    stats: &mut VideoSampleStats,
    len: usize,
) {
    stats.samples_sent += 1;
    stats.bytes_sent += len as u64;
    stats.last_sample_bytes = len;

    if !stats.sent_first {
        stats.sent_first = true;
        info!("video track: first sample written ({len} bytes)");
        push_debug_to_input(
            runtime,
            input,
            &format!("video track: first sample written ({len} bytes)"),
        );
    }

    let now = std::time::Instant::now();
    if stats.samples_sent == 1
        || now.duration_since(stats.last_report_at) >= std::time::Duration::from_secs(2)
    {
        stats.update_report_rates(now);
        let webrtc_stats = host_webrtc_stats(runtime, pc);
        debug!(
            "video track stats: sent {} samples ({} bytes), raw submitted/dropped/repeated {}/{}/{}, rates sample/raw/drop/repeat {}/{}/{}/{} fps, host bitrate {} kbps, last {} bytes, outbound RTP {} packets ({} bytes), ice path {}",
            stats.samples_sent,
            stats.bytes_sent,
            stats.raw_frames_submitted,
            stats.raw_frames_dropped,
            stats.repeated_input_frames,
            stats.report_sample_fps,
            stats.report_raw_fps,
            stats.report_drop_fps,
            stats.report_repeat_fps,
            stats.report_bitrate_kbps,
            len,
            webrtc_stats.rtp_packets_sent,
            webrtc_stats.rtp_bytes_sent,
            webrtc_stats.ice_path
        );
        push_video_stats_to_input(
            runtime,
            input,
            stats.samples_sent,
            stats.bytes_sent,
            len,
            stats.raw_frames_submitted,
            stats.raw_frames_dropped,
            stats.repeated_input_frames,
            stats.report_sample_fps,
            stats.report_raw_fps,
            stats.report_drop_fps,
            stats.report_repeat_fps,
            stats.report_bitrate_kbps,
            webrtc_stats,
        );
    }
}

#[derive(Clone, Debug, Default)]
struct HostWebrtcStats {
    rtp_packets_sent: u64,
    rtp_bytes_sent: u64,
    ice_path: String,
    ice_rtt_ms: u64,
    local_candidate: String,
    remote_candidate: String,
}

#[derive(Clone, Debug)]
struct CandidateSummary {
    kind: String,
    ip: String,
    port: u16,
}

impl CandidateSummary {
    fn label(&self) -> String {
        format!("{} {}:{}", self.kind, self.ip, self.port)
    }
}

fn host_webrtc_stats(
    runtime: &tokio::runtime::Handle,
    pc: &Arc<RTCPeerConnection>,
) -> HostWebrtcStats {
    runtime.block_on(async {
        let report = pc.get_stats().await;
        let mut out = HostWebrtcStats {
            ice_path: "unknown".to_string(),
            ..Default::default()
        };
        let mut local_candidates = HashMap::<String, CandidateSummary>::new();
        let mut remote_candidates = HashMap::<String, CandidateSummary>::new();

        for entry in report.reports.values() {
            match entry {
                StatsReportType::OutboundRTP(stats) if stats.kind == "video" => {
                    out.rtp_packets_sent += stats.packets_sent;
                    out.rtp_bytes_sent += stats.bytes_sent;
                }
                StatsReportType::LocalCandidate(stats) => {
                    local_candidates.insert(
                        stats.id.clone(),
                        CandidateSummary {
                            kind: format!("{:?}", stats.candidate_type).to_ascii_lowercase(),
                            ip: stats.ip.clone(),
                            port: stats.port,
                        },
                    );
                }
                StatsReportType::RemoteCandidate(stats) => {
                    remote_candidates.insert(
                        stats.id.clone(),
                        CandidateSummary {
                            kind: format!("{:?}", stats.candidate_type).to_ascii_lowercase(),
                            ip: stats.ip.clone(),
                            port: stats.port,
                        },
                    );
                }
                _ => {}
            }
        }

        let selected_pair = report
            .reports
            .values()
            .filter_map(|entry| match entry {
                StatsReportType::CandidatePair(stats)
                    if stats.nominated && stats.state.to_string() == "succeeded" =>
                {
                    Some(stats)
                }
                _ => None,
            })
            .next()
            .or_else(|| {
                report.reports.values().find_map(|entry| match entry {
                    StatsReportType::CandidatePair(stats)
                        if stats.state.to_string() == "succeeded" =>
                    {
                        Some(stats)
                    }
                    _ => None,
                })
            });

        if let Some(pair) = selected_pair {
            out.ice_rtt_ms = (pair.current_round_trip_time * 1000.0).round().max(0.0) as u64;
            if let Some(local) = local_candidates.get(&pair.local_candidate_id) {
                out.local_candidate = local.label();
            }
            if let Some(remote) = remote_candidates.get(&pair.remote_candidate_id) {
                out.remote_candidate = remote.label();
            }

            let uses_relay = local_candidates
                .get(&pair.local_candidate_id)
                .is_some_and(|candidate| candidate.kind.contains("relay"))
                || remote_candidates
                    .get(&pair.remote_candidate_id)
                    .is_some_and(|candidate| candidate.kind.contains("relay"));
            out.ice_path = if uses_relay {
                "relay".to_string()
            } else {
                "direct".to_string()
            };
        }

        out
    })
}

fn write_debug_h264_dump(dump: &mut Option<std::fs::File>, written: &mut u64, au: &[u8]) {
    const MAX_DUMP_BYTES: u64 = 8 * 1024 * 1024;
    if *written >= MAX_DUMP_BYTES {
        return;
    }
    let Some(file) = dump.as_mut() else {
        return;
    };
    let remaining = (MAX_DUMP_BYTES - *written) as usize;
    let bytes = &au[..au.len().min(remaining)];
    if file.write_all(bytes).is_ok() {
        *written += bytes.len() as u64;
    }
}

fn media_transport_ready(pc: &RTCPeerConnection) -> bool {
    matches!(pc.connection_state(), RTCPeerConnectionState::Connected)
        || matches!(
            pc.ice_connection_state(),
            RTCIceConnectionState::Connected | RTCIceConnectionState::Completed
        )
}

fn media_transport_closed(pc: &RTCPeerConnection) -> bool {
    matches!(
        pc.connection_state(),
        RTCPeerConnectionState::Failed | RTCPeerConnectionState::Closed
    ) || matches!(
        pc.ice_connection_state(),
        RTCIceConnectionState::Failed | RTCIceConnectionState::Closed
    )
}

#[derive(Clone)]
struct CapturedFrameCache {
    bgra: Vec<u8>,
    width: u32,
    height: u32,
    stride: u32,
}

struct CaptureWorker {
    selected_monitor: usize,
    latest: Arc<StdMutex<Option<CapturedFrameCache>>>,
    generation: Arc<AtomicU64>,
    last_error: Arc<StdMutex<Option<String>>>,
    cancel: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl CaptureWorker {
    fn start(capture_config: CaptureConfig, selected_monitor: usize) -> Result<Self> {
        let latest: Arc<StdMutex<Option<CapturedFrameCache>>> = Arc::new(StdMutex::new(None));
        let generation = Arc::new(AtomicU64::new(0));
        let last_error = Arc::new(StdMutex::new(None));
        let cancel = Arc::new(AtomicBool::new(false));
        let (init_tx, init_rx) = std::sync::mpsc::channel::<std::result::Result<(), String>>();

        let latest_for_thread = latest.clone();
        let generation_for_thread = generation.clone();
        let last_error_for_thread = last_error.clone();
        let cancel_for_thread = cancel.clone();

        let handle = std::thread::spawn(move || {
            let mut capturer = match ScreenCapturer::new(capture_config).and_then(|mut capturer| {
                if capturer.selected_monitor_index() != selected_monitor {
                    capturer.select_monitor(selected_monitor)?;
                } else {
                    capturer.initialize()?;
                }
                Ok(capturer)
            }) {
                Ok(capturer) => {
                    let _ = init_tx.send(Ok(()));
                    capturer
                }
                Err(e) => {
                    let _ = init_tx.send(Err(format!("{e:#}")));
                    return;
                }
            };

            let mut consecutive_errors = 0u32;
            while !cancel_for_thread.load(Ordering::SeqCst) {
                match capturer.capture_frame() {
                    Ok(Some(frame)) => {
                        consecutive_errors = 0;
                        *latest_for_thread.lock().unwrap() = Some(CapturedFrameCache {
                            bgra: contiguous_bgra(
                                &frame.data,
                                frame.width,
                                frame.height,
                                frame.stride,
                            ),
                            width: frame.width,
                            height: frame.height,
                            stride: frame.stride,
                        });
                        generation_for_thread.fetch_add(1, Ordering::SeqCst);
                    }
                    Ok(None) => {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                    Err(e) => {
                        consecutive_errors += 1;
                        *last_error_for_thread.lock().unwrap() = Some(format!("{e:#}"));
                        if consecutive_errors.is_multiple_of(10) {
                            warn!(
                                "capture worker saw {} consecutive errors: {e:#}",
                                consecutive_errors
                            );
                        }
                        if consecutive_errors >= 30 {
                            if let Err(init_err) = capturer.initialize() {
                                warn!("capture worker reinitialize failed: {init_err:#}");
                                std::thread::sleep(std::time::Duration::from_millis(100));
                            } else {
                                consecutive_errors = 0;
                            }
                        } else {
                            std::thread::sleep(std::time::Duration::from_millis(10));
                        }
                    }
                }
            }
        });

        match init_rx
            .recv_timeout(std::time::Duration::from_secs(3))
            .context("capture worker did not initialize")?
        {
            Ok(()) => Ok(Self {
                selected_monitor,
                latest,
                generation,
                last_error,
                cancel,
                handle: Some(handle),
            }),
            Err(message) => {
                let _ = handle.join();
                anyhow::bail!(message)
            }
        }
    }

    fn selected_monitor(&self) -> usize {
        self.selected_monitor
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    fn latest_frame_snapshot(&self) -> Option<(CapturedFrameCache, u64)> {
        let generation = self.generation.load(Ordering::SeqCst);
        if generation == 0 {
            return None;
        }
        self.latest
            .lock()
            .unwrap()
            .clone()
            .map(|frame| (frame, generation))
    }

    fn take_error(&self) -> Option<String> {
        self.last_error.lock().unwrap().take()
    }

    fn stop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for CaptureWorker {
    fn drop(&mut self) {
        self.stop();
    }
}

struct PreparedFrameCache {
    generation: u64,
    crop_region: Option<StreamRegion>,
    max_width: u32,
    source_width: u32,
    source_height: u32,
    source_stride: u32,
    source_mean: u8,
    active_crop: Option<StreamRegion>,
    encoder_width: u32,
    encoder_height: u32,
    encoder_bgra: Vec<u8>,
}

fn should_refresh_prepared_frame(
    prepared: Option<(u64, Option<StreamRegion>, u32)>,
    worker_generation: u64,
    crop_region: Option<StreamRegion>,
    max_width: u32,
) -> bool {
    worker_generation > 0
        && prepared.is_none_or(|(generation, prepared_crop_region, prepared_max_width)| {
            generation != worker_generation
                || prepared_crop_region != crop_region
                || prepared_max_width != max_width
        })
}

fn should_submit_video_frame(
    last_submitted_generation: Option<u64>,
    current_generation: u64,
    elapsed_since_forced_refresh: std::time::Duration,
    max_static_refresh_interval: std::time::Duration,
) -> bool {
    last_submitted_generation != Some(current_generation)
        || elapsed_since_forced_refresh >= max_static_refresh_interval
}

fn prepare_stream_frame(
    cached: &CapturedFrameCache,
    generation: u64,
    crop_region: Option<StreamRegion>,
    max_width: u32,
) -> Result<PreparedFrameCache> {
    let mut source_width = cached.width;
    let mut source_height = cached.height;
    let mut active_crop = None;
    let stream_bgra = match crop_region {
        Some(region) => match crop_bgra(&cached.bgra, cached.width, cached.height, region) {
            Ok(cropped) => {
                source_width = region.width;
                source_height = region.height;
                active_crop = Some(region);
                cropped
            }
            Err(e) => {
                warn!("stream crop ignored: {e:#}");
                cached.bgra.clone()
            }
        },
        None => cached.bgra.clone(),
    };

    let (encoder_width, encoder_height) =
        encoder_input_dimensions(source_width, source_height, max_width);
    let encoder_bgra = if encoder_width == source_width && encoder_height == source_height {
        stream_bgra
    } else {
        downscale_bgra_to_bgra(
            &stream_bgra,
            source_width,
            source_height,
            encoder_width,
            encoder_height,
        )?
    };
    if let Some(mut region) = active_crop {
        region.width = region.width.min(encoder_width);
        region.height = region.height.min(encoder_height);
        active_crop = Some(region);
    }
    source_width = encoder_width;
    source_height = encoder_height;
    let source_mean = mean_bgra_brightness(&encoder_bgra);

    Ok(PreparedFrameCache {
        generation,
        crop_region,
        max_width,
        source_width,
        source_height,
        source_stride: cached.stride,
        source_mean,
        active_crop,
        encoder_width,
        encoder_height,
        encoder_bgra,
    })
}

#[allow(clippy::too_many_arguments)]
fn stream_video_loop(
    capture_config: CaptureConfig,
    session_control: Arc<StdMutex<SessionControl>>,
    video_track: Arc<TrackLocalStaticSample>,
    pc: Arc<RTCPeerConnection>,
    runtime: tokio::runtime::Handle,
    input: Arc<Mutex<InputHandler>>,
    video_cancel: Arc<AtomicBool>,
    video_codec: VideoCodec,
    dashboard: Option<Arc<RwLock<DashboardState>>>,
    security_mode: SecurityMode,
    secure_state: Option<Arc<Mutex<HostSecureState>>>,
) -> Result<()> {
    if video_cancel.load(Ordering::SeqCst) {
        return Ok(());
    }

    let initial_settings = session_control.lock().unwrap().stream_settings();
    let mut capture_worker =
        CaptureWorker::start(capture_config.clone(), initial_settings.selected_monitor)?;

    let mut video_sample_stats = VideoSampleStats::new();
    let mut consecutive_capture_errors: u32 = 0;
    let mut encoder: Option<VideoEncoder> = None;
    let mut encoder_shape: Option<(u32, u32, u32, u32, u32)> = None;
    let mut logged_first_source_frame = false;
    let mut logged_transport_ready = false;
    let mut last_wait_log = std::time::Instant::now()
        .checked_sub(std::time::Duration::from_secs(2))
        .unwrap_or_else(std::time::Instant::now);
    let fallback_settings = FallbackFrameSettings::from_env();
    let mut fallback_frame_sequence: u64 = 0;
    let mut last_fallback_frame_at = std::time::Instant::now()
        .checked_sub(
            fallback_settings
                .interval()
                .unwrap_or_else(|| std::time::Duration::from_secs(0)),
        )
        .unwrap_or_else(std::time::Instant::now);
    let mut last_pipeline_state_at = std::time::Instant::now()
        .checked_sub(std::time::Duration::from_secs(1))
        .unwrap_or_else(std::time::Instant::now);
    let mut last_fallback_frame_shape = (0u32, 0u32, 0usize);
    let mut logged_first_fallback_frame = false;
    let mut debug_h264_dump =
        std::env::var_os("NEXUS_DEBUG_H264_DUMP").and_then(|path| std::fs::File::create(path).ok());
    let mut debug_h264_dump_bytes: u64 = 0;
    let mut logged_enforced_rtp_suppressed = false;
    let mut prepared_frame: Option<PreparedFrameCache> = None;
    let mut last_submitted_generation: Option<u64> = None;
    let mut last_forced_static_refresh_at = std::time::Instant::now();
    let mut next_frame_at = std::time::Instant::now();
    const MAX_CONSECUTIVE_CAPTURE_ERRORS: u32 = 30;

    loop {
        if video_cancel.load(Ordering::SeqCst) {
            break;
        }

        if !media_transport_ready(&pc) {
            if media_transport_closed(&pc) || video_cancel.load(Ordering::SeqCst) {
                break;
            }
            if last_wait_log.elapsed() >= std::time::Duration::from_secs(2) {
                last_wait_log = std::time::Instant::now();
                let message = format!(
                    "video loop waiting for media transport: pc={:?} ice={:?}",
                    pc.connection_state(),
                    pc.ice_connection_state()
                );
                debug!("{message}");
                push_debug_to_input(&runtime, &input, &message);
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
            continue;
        }
        if !logged_transport_ready {
            logged_transport_ready = true;
            let message = format!(
                "video loop media transport ready: pc={:?} ice={:?}",
                pc.connection_state(),
                pc.ice_connection_state()
            );
            info!("{message}");
            push_debug_to_input(&runtime, &input, &message);
        }

        let (fps, bitrate_kbps, max_width, selected_monitor, crop_region) = {
            let guard = session_control.lock().unwrap();
            let settings = guard.stream_settings();
            (
                settings.target_fps,
                settings.bitrate_kbps,
                settings.max_width,
                settings.selected_monitor,
                settings.crop_region,
            )
        };
        let frame_delay = std::time::Duration::from_millis(1000 / fps as u64);
        let now = std::time::Instant::now();
        if next_frame_at > now {
            std::thread::sleep(next_frame_at - now);
        }
        let tick_started = std::time::Instant::now();
        if tick_started
            .checked_duration_since(next_frame_at)
            .is_some_and(|lag| lag > frame_delay.saturating_mul(2))
        {
            next_frame_at = tick_started;
        }

        if capture_worker.selected_monitor() != selected_monitor {
            capture_worker.stop();
            capture_worker = CaptureWorker::start(capture_config.clone(), selected_monitor)?;
            prepared_frame = None;
            encoder = None;
            encoder_shape = None;
            last_submitted_generation = None;
        }

        if let Some(err_msg) = capture_worker.take_error() {
            consecutive_capture_errors += 1;
            if consecutive_capture_errors == 1 || consecutive_capture_errors.is_multiple_of(10) {
                warn!(
                    "Capture frame failed ({} consecutive): {err_msg}",
                    consecutive_capture_errors
                );
            }
            if consecutive_capture_errors >= MAX_CONSECUTIVE_CAPTURE_ERRORS {
                anyhow::bail!(
                    "Capture failed {} times in a row — reinitializing capturer",
                    consecutive_capture_errors
                );
            }
        }

        let worker_generation = capture_worker.generation();
        let prepared_descriptor = prepared_frame.as_ref().map(|prepared| {
            (
                prepared.generation,
                prepared.crop_region,
                prepared.max_width,
            )
        });
        if should_refresh_prepared_frame(
            prepared_descriptor,
            worker_generation,
            crop_region,
            max_width,
        ) {
            if let Some((captured, generation)) = capture_worker.latest_frame_snapshot() {
                consecutive_capture_errors = 0;
                prepared_frame = Some(prepare_stream_frame(
                    &captured,
                    generation,
                    crop_region,
                    max_width,
                )?);
                last_submitted_generation = None;
            }
        } else if worker_generation > 0 {
            consecutive_capture_errors = 0;
        } else if prepared_frame.is_none() {
            consecutive_capture_errors += 1;
            if consecutive_capture_errors == 1 || consecutive_capture_errors.is_multiple_of(10) {
                warn!(
                    "Capture worker has no frame yet ({} checks)",
                    consecutive_capture_errors
                );
            }
            if consecutive_capture_errors >= MAX_CONSECUTIVE_CAPTURE_ERRORS {
                anyhow::bail!("Capture worker did not produce an initial frame");
            }
        }

        if let Some(prepared) = prepared_frame.as_ref() {
            if !logged_first_source_frame {
                logged_first_source_frame = true;
                let message = format!(
                    "source frame: {}x{} stride={} bytes={} mean={}",
                    prepared.source_width,
                    prepared.source_height,
                    prepared.source_stride,
                    prepared.encoder_bgra.len(),
                    prepared.source_mean,
                );
                info!("{message}");
                push_debug_to_input(&runtime, &input, &message);
            }
        } else {
            next_frame_at += frame_delay;
            continue;
        }

        if let Some(prepared) = prepared_frame.as_ref() {
            let shape = (
                prepared.encoder_width,
                prepared.encoder_height,
                fps,
                bitrate_kbps,
                max_width,
            );
            if encoder_shape != Some(shape) {
                encoder = Some(VideoEncoder::start(
                    video_codec,
                    prepared.encoder_width,
                    prepared.encoder_height,
                    fps,
                    bitrate_kbps,
                    max_width,
                )?);
                encoder_shape = Some(shape);
                info!(
                    "video encoder configured: {} source {}x{} -> input {}x{} @ {} fps, {} kbps",
                    video_codec.label(),
                    prepared.source_width,
                    prepared.source_height,
                    prepared.encoder_width,
                    prepared.encoder_height,
                    fps,
                    bitrate_kbps
                );
                push_debug_to_input(
                    &runtime,
                    &input,
                    &format!(
                        "video encoder configured: {} source {}x{} -> input {}x{} @ {} fps, {} kbps",
                        video_codec.label(),
                        prepared.source_width,
                        prepared.source_height,
                        prepared.encoder_width,
                        prepared.encoder_height,
                        fps,
                        bitrate_kbps
                    ),
                );
                last_submitted_generation = None;
            }

            if fallback_settings
                .interval()
                .is_some_and(|interval| last_fallback_frame_at.elapsed() >= interval)
            {
                let fallback_max_width = fallback_settings.max_width.max(max_width).min(1920);
                match encode_fallback_jpeg(
                    &prepared.encoder_bgra,
                    prepared.source_width,
                    prepared.source_height,
                    fallback_max_width,
                    fallback_settings.quality,
                ) {
                    Ok((jpeg, fallback_width, fallback_height)) => {
                        fallback_frame_sequence += 1;
                        last_fallback_frame_at = std::time::Instant::now();
                        let fallback_bytes = jpeg.len();
                        last_fallback_frame_shape =
                            (fallback_width, fallback_height, fallback_bytes);
                        if let Some(dash) = &dashboard {
                            let dash = dash.clone();
                            let jpeg_for_dashboard = jpeg.clone();
                            let seq = fallback_frame_sequence;
                            runtime.spawn(async move {
                                dash.write().await.set_latest_frame(
                                    seq,
                                    fallback_width,
                                    fallback_height,
                                    jpeg_for_dashboard,
                                );
                            });
                        }
                        if !logged_first_fallback_frame {
                            logged_first_fallback_frame = true;
                            let message = format!(
                                "fallback frame stream: jpeg {}x{} @ {} fps, q={}, first={}B",
                                fallback_width,
                                fallback_height,
                                fallback_settings.fps,
                                fallback_settings.quality,
                                fallback_bytes
                            );
                            info!("{message}");
                            push_debug_to_input(&runtime, &input, &message);
                        }
                        push_host_frame_to_input(
                            &runtime,
                            &input,
                            security_mode,
                            secure_state.clone(),
                            fallback_frame_sequence,
                            fallback_width,
                            fallback_height,
                            prepared.active_crop,
                            jpeg,
                        );
                    }
                    Err(e) => {
                        warn!("fallback JPEG encode failed: {e:#}");
                    }
                }
            }

            if let Some(enc) = encoder.as_mut() {
                let repeated_input = last_submitted_generation == Some(prepared.generation);
                if !should_submit_video_frame(
                    last_submitted_generation,
                    prepared.generation,
                    last_forced_static_refresh_at.elapsed(),
                    std::time::Duration::from_secs(2),
                ) {
                    video_sample_stats.record_encoder_input(false, true);
                    next_frame_at += frame_delay;
                    continue;
                }
                let accepted = enc.submit_bgra(&prepared.encoder_bgra)?;
                video_sample_stats.record_encoder_input(accepted, repeated_input);
                if accepted {
                    last_submitted_generation = Some(prepared.generation);
                    if repeated_input {
                        last_forced_static_refresh_at = std::time::Instant::now();
                    }
                }
                while let Some(au) = enc.next_sample() {
                    if security_mode == SecurityMode::Enforced {
                        if !logged_enforced_rtp_suppressed {
                            logged_enforced_rtp_suppressed = true;
                            warn!(
                                "Suppressing unwrapped RTP video in SecurityMode::Enforced; enable encrypted fallback frames or implement encrypted RTP transforms"
                            );
                            push_debug_to_input(
                                &runtime,
                                &input,
                                "unwrapped RTP video suppressed in Enforced mode",
                            );
                        }
                        continue;
                    }
                    let len = au.len();
                    write_debug_h264_dump(&mut debug_h264_dump, &mut debug_h264_dump_bytes, &au);
                    let sample = Sample {
                        data: Bytes::from(au.clone()),
                        duration: std::time::Duration::from_secs_f64(1.0 / fps as f64),
                        ..Default::default()
                    };
                    runtime.block_on(async {
                        video_track
                            .write_sample(&sample)
                            .await
                            .map_err(anyhow::Error::from)
                    })?;
                    record_video_sample_written(
                        &runtime,
                        &input,
                        &pc,
                        &mut video_sample_stats,
                        len,
                    );
                }
            }

            if last_pipeline_state_at.elapsed() >= std::time::Duration::from_secs(1) {
                push_pipeline_state_to_input(
                    &runtime,
                    &input,
                    &pc,
                    video_codec,
                    prepared.source_width,
                    prepared.source_height,
                    prepared.encoder_bgra.len(),
                    prepared.source_mean,
                    prepared.encoder_width,
                    prepared.encoder_height,
                    prepared.encoder_bgra.len(),
                    prepared.active_crop,
                    fallback_frame_sequence,
                    last_fallback_frame_shape.0,
                    last_fallback_frame_shape.1,
                    last_fallback_frame_shape.2,
                    fallback_settings,
                    &video_sample_stats,
                );
                last_pipeline_state_at = std::time::Instant::now();
            }
        }

        next_frame_at += frame_delay;
    }

    Ok(())
}

fn contiguous_bgra(data: &[u8], width: u32, height: u32, stride: u32) -> Vec<u8> {
    let row_len = (width * 4) as usize;
    if stride as usize == row_len && data.len() >= row_len * height as usize {
        return data[..row_len * height as usize].to_vec();
    }

    let mut packed = Vec::with_capacity(row_len * height as usize);
    let stride = stride as usize;
    for y in 0..height as usize {
        let start = y * stride;
        let copied = if start < data.len() {
            let end = start.saturating_add(row_len).min(data.len());
            packed.extend_from_slice(&data[start..end]);
            end - start
        } else {
            0
        };
        if copied < row_len {
            packed.resize((y + 1) * row_len, 0);
        }
    }
    packed
}

fn mean_bgra_brightness(data: &[u8]) -> u8 {
    if data.len() < 4 {
        return 0;
    }
    let pixels = data.len() / 4;
    let sample_every = (pixels / 4096).max(1);
    let mut sum = 0u64;
    let mut count = 0u64;
    for pixel in (0..pixels).step_by(sample_every) {
        let offset = pixel * 4;
        let b = data[offset] as u16;
        let g = data[offset + 1] as u16;
        let r = data[offset + 2] as u16;
        sum += ((r + g + b) / 3) as u64;
        count += 1;
    }
    sum.checked_div(count).unwrap_or(0).min(255) as u8
}

#[cfg(target_os = "macos")]
fn allowed_ice_interface(name: &str) -> bool {
    let name = name.to_lowercase();
    if name == "en0" || name == "en1" {
        return true;
    }

    !(name.starts_with("utun")
        || name == "awdl0"
        || name == "llw0"
        || name.starts_with("bridge")
        || name.starts_with("vmnet")
        || name.starts_with("gif")
        || name.starts_with("stf"))
}

#[cfg(not(target_os = "macos"))]
fn allowed_ice_interface(name: &str) -> bool {
    let n = name.to_lowercase();
    !(n.contains("vethernet")
        || n.contains("vmware")
        || n.contains("virtualbox")
        || n.contains("wsl")
        || n.contains("loopback")
        || n.contains("bluetooth")
        || n.contains("hyper-v")
        || n.contains("tailscale")
        || n.contains("zerotier"))
}

#[cfg(target_os = "macos")]
fn allowed_ice_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let octets = v4.octets();
            !v4.is_link_local()
                && !v4.is_loopback()
                && octets[0] == 10
                && octets[1] == 95
                && octets[2] == 16
        }
        IpAddr::V6(_) => false,
    }
}

#[cfg(not(target_os = "macos"))]
fn allowed_ice_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => !(v4.is_link_local() || v4.is_loopback() || v4.octets()[0] == 172),
        IpAddr::V6(_) => false,
    }
}

async fn build_ice_servers(config: &Config, device_id: &str) -> Vec<RTCIceServer> {
    let mut ice_servers: Vec<RTCIceServer> = if config.stun_servers.is_empty() {
        vec![RTCIceServer {
            urls: vec!["stun:stun.l.google.com:19302".to_string()],
            ..Default::default()
        }]
    } else {
        config
            .stun_servers
            .iter()
            .map(|url| RTCIceServer {
                urls: vec![url.clone()],
                ..Default::default()
            })
            .collect()
    };

    if config.network.enable_relay {
        if let Some(turn) = fetch_turn_ice_server(config, device_id).await {
            ice_servers.push(turn);
        }
    }

    ice_servers
}

async fn fetch_turn_ice_server(config: &Config, device_id: &str) -> Option<RTCIceServer> {
    let relay_base = config.relay_server.as_deref()?.trim_end_matches('/');
    let url = format!("{relay_base}/api/v1/relay/token");
    let client = reqwest::Client::new();
    let response = match client
        .post(&url)
        .json(&serde_json::json!({ "device_id": device_id }))
        .send()
        .await
    {
        Ok(response) => response,
        Err(e) => {
            warn!("TURN credential fetch failed from {url}: {e}");
            return None;
        }
    };

    if !response.status().is_success() {
        warn!("TURN credential fetch returned {}", response.status());
        return None;
    }

    let token = match response.json::<RelayTokenResponse>().await {
        Ok(token) => token,
        Err(e) => {
            warn!("TURN credential response parse failed: {e}");
            return None;
        }
    };

    if token.urls.is_empty() {
        warn!("TURN credential response did not include urls");
        return None;
    }

    Some(RTCIceServer {
        urls: token.urls,
        username: token.username,
        credential: token.credential,
        credential_type: RTCIceCredentialType::Password,
    })
}

fn parse_ice_candidate(payload: &serde_json::Value) -> Result<RTCIceCandidateInit> {
    Ok(RTCIceCandidateInit {
        candidate: payload["candidate"].as_str().unwrap_or("").to_string(),
        sdp_mid: payload["sdpMid"].as_str().map(|s| s.to_string()),
        sdp_mline_index: payload["sdpMLineIndex"].as_i64().map(|v| v as u16),
        ..Default::default()
    })
}

fn short_id(id: &str) -> String {
    id.chars().take(8).collect()
}

pub fn build_signaling_url(rendezvous_base: &str, device_id: &str) -> Result<Url> {
    build_signaling_url_with_token(rendezvous_base, device_id, "")
}

pub fn build_signaling_url_with_token(
    rendezvous_base: &str,
    device_id: &str,
    signaling_token: &str,
) -> Result<Url> {
    let base = rendezvous_base.trim_end_matches('/');
    let ws_base = base
        .replacen("https://", "wss://", 1)
        .replacen("http://", "ws://", 1);
    let mut url = Url::parse(&format!("{ws_base}{SIGNALING_PATH}/{device_id}"))?;
    if !signaling_token.is_empty() {
        url.query_pairs_mut().append_pair("token", signaling_token);
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::security::{pairing_proof, SecurityContext};

    #[test]
    fn test_signaling_url() {
        let url = build_signaling_url("http://127.0.0.1:18080", "abc").unwrap();
        assert!(url.as_str().contains("/api/v1/signaling/abc"));
    }

    #[test]
    fn signaling_url_includes_auth_token() {
        let url = build_signaling_url_with_token("http://127.0.0.1:18080", "abc", "signed token")
            .unwrap();
        assert_eq!(
            url.query_pairs().find(|(key, _)| key == "token").unwrap().1,
            "signed token"
        );
    }

    #[test]
    fn ice_restart_offer_is_handled_without_replacing_session() {
        assert!(is_ice_restart_offer("ice-restart-offer"));
        assert!(!is_ice_restart_offer("offer"));
    }

    #[test]
    fn session_policy_timeout_predicate_honors_zero_disabled() {
        let start = std::time::Instant::now();
        let later = start + std::time::Duration::from_secs(3600);
        assert!(!timeout_expired(start, later, 0));
        assert!(timeout_expired(start, later, 1));
    }

    #[test]
    fn session_policy_runtime_reports_idle_before_activity_refresh() {
        let mut runtime = SessionPolicyRuntime::new(SecurityConfig {
            idle_timeout_mins: 1,
            ..Default::default()
        });
        let start = runtime.created_at;
        let expired_at = start + std::time::Duration::from_secs(61);
        assert_eq!(
            runtime.reject_reason_at(expired_at),
            Some("idle session timeout expired")
        );
        runtime.record_activity_at(expired_at);
        assert_eq!(runtime.reject_reason_at(expired_at), None);
    }

    #[tokio::test]
    async fn swapped_mobile_static_key_aborts_host_auth() {
        let mut host = SecurityContext::new_for_test("host-device");
        let mobile = SecurityContext::new_for_test("mobile-device");
        let attacker = SecurityContext::new_for_test("attacker-device");
        let pairing_code = host.generate_pairing_code().code.clone();

        let secure_state = Arc::new(Mutex::new(HostSecureState::new(
            host.create_responder_handshake().unwrap(),
        )));
        let mut initiator = mobile.create_initiator_handshake().unwrap();

        let msg1 = initiator.start_handshake().unwrap();
        let (_, msg2) = handle_secure_channel_message(
            &host,
            &secure_state,
            &encode_secure_frame(SecureFrameType::Handshake, &msg1),
        )
        .await
        .unwrap()
        .unwrap();

        let msg3 = initiator.process_message(&msg2).unwrap().unwrap();
        assert!(handle_secure_channel_message(
            &host,
            &secure_state,
            &encode_secure_frame(SecureFrameType::Handshake, &msg3),
        )
        .await
        .unwrap()
        .is_none());

        let handshake_hash = initiator.handshake_hash();
        let proof = pairing_proof(pairing_code.as_bytes(), &handshake_hash);
        let mut initiator_transport = initiator.into_transport().unwrap();
        let auth = serde_json::json!({
            "version": 1,
            "device_id": "mobile-device",
            "pairing_proof": BASE64.encode(proof),
            "mobile_static_public_key": attacker.public_key(),
        });
        let auth_ciphertext = initiator_transport
            .encrypt(auth.to_string().as_bytes())
            .unwrap();

        let err = handle_secure_channel_message(
            &host,
            &secure_state,
            &encode_secure_frame(SecureFrameType::Auth, &auth_ciphertext),
        )
        .await
        .unwrap_err();

        assert!(err
            .to_string()
            .contains("mobile static key does not match Noise remote static"));
        assert!(!secure_state.lock().await.is_ready());
    }

    #[tokio::test]
    async fn valid_pairing_proof_marks_secure_state_ready() {
        let (host, secure_state, initiator, pairing_code) = complete_test_noise_handshake().await;
        let handshake_hash = initiator.handshake_hash();
        let proof = pairing_proof(pairing_code.as_bytes(), &handshake_hash);
        let mut initiator_transport = initiator.into_transport().unwrap();
        let auth = serde_json::json!({
            "version": 1,
            "device_id": "mobile-device",
            "pairing_proof": BASE64.encode(proof),
            "mobile_static_public_key": BASE64.encode(
                secure_state.lock().await.peer_static_key.clone().unwrap(),
            ),
        });
        let auth_ciphertext = initiator_transport
            .encrypt(auth.to_string().as_bytes())
            .unwrap();

        let response = handle_secure_channel_message(
            &host,
            &secure_state,
            &encode_secure_frame(SecureFrameType::Auth, &auth_ciphertext),
        )
        .await
        .unwrap();

        assert!(matches!(response, Some((SecureFrameType::Control, _))));
        assert!(secure_state.lock().await.is_ready());
    }

    #[tokio::test]
    async fn wrong_pairing_proof_keeps_secure_state_unauthenticated() {
        let (host, secure_state, initiator, _pairing_code) = complete_test_noise_handshake().await;
        let proof = pairing_proof(b"WRONG0", &initiator.handshake_hash());
        let mut initiator_transport = initiator.into_transport().unwrap();
        let auth = serde_json::json!({
            "version": 1,
            "device_id": "mobile-device",
            "pairing_proof": BASE64.encode(proof),
            "mobile_static_public_key": BASE64.encode(
                secure_state.lock().await.peer_static_key.clone().unwrap(),
            ),
        });
        let auth_ciphertext = initiator_transport
            .encrypt(auth.to_string().as_bytes())
            .unwrap();

        let err = handle_secure_channel_message(
            &host,
            &secure_state,
            &encode_secure_frame(SecureFrameType::Auth, &auth_ciphertext),
        )
        .await
        .unwrap_err();

        assert!(err.to_string().contains("pairing proof invalid"));
        assert!(!secure_state.lock().await.is_ready());
    }

    #[test]
    fn missing_pairing_proof_timeout_drops_enforced_session_only() {
        let host = SecurityContext::new_for_test("host-device");
        let state = HostSecureState::new(host.create_responder_handshake().unwrap());

        assert!(missing_secure_proof_should_drop(
            SecurityMode::Enforced,
            &state
        ));
        assert!(!missing_secure_proof_should_drop(
            SecurityMode::Demo,
            &state
        ));
    }

    async fn complete_test_noise_handshake() -> (
        SecurityContext,
        Arc<Mutex<HostSecureState>>,
        NoiseHandshake,
        String,
    ) {
        let mut host = SecurityContext::new_for_test("host-device");
        let mobile = SecurityContext::new_for_test("mobile-device");
        let pairing_code = host.generate_pairing_code().code.clone();
        let secure_state = Arc::new(Mutex::new(HostSecureState::new(
            host.create_responder_handshake().unwrap(),
        )));
        let mut initiator = mobile.create_initiator_handshake().unwrap();

        let msg1 = initiator.start_handshake().unwrap();
        let (_, msg2) = handle_secure_channel_message(
            &host,
            &secure_state,
            &encode_secure_frame(SecureFrameType::Handshake, &msg1),
        )
        .await
        .unwrap()
        .unwrap();
        let msg3 = initiator.process_message(&msg2).unwrap().unwrap();
        assert!(handle_secure_channel_message(
            &host,
            &secure_state,
            &encode_secure_frame(SecureFrameType::Handshake, &msg3),
        )
        .await
        .unwrap()
        .is_none());

        (host, secure_state, initiator, pairing_code)
    }
}

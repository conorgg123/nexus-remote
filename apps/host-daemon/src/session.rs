//! Session orchestrator — signaling, WebRTC (host as answerer), capture, input

use anyhow::{Context, Result};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use image::codecs::jpeg::JpegEncoder;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashMap;
use std::io::Write;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use tokio::sync::{Mutex, RwLock};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{debug, error, info, warn};
use url::Url;

use webrtc::api::interceptor_registry::register_default_interceptors;
use webrtc::api::media_engine::{MediaEngine, MIME_TYPE_H264, MIME_TYPE_VP8};
use webrtc::api::setting_engine::SettingEngine;
use webrtc::api::APIBuilder;
use webrtc::data_channel::data_channel_message::DataChannelMessage;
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

use crate::capture::{
    BgraFrameLayout, CaptureConfig, CapturedFrame, FramePacer, RegionDiffer, ScreenCapturer,
};
use crate::config::{Config, SecurityMode};
use crate::dashboard::DashboardState;
use crate::encoder::{VideoCodec, VideoEncoder};
use crate::file_transfer::{FileTransferManager, FileTransferMessage};
use crate::input::InputHandler;
use crate::security::SecurityContext;
use crate::security::{
    derive_sas, verify_pairing_proof, AppDataFrame, NoiseHandshake, SecureFrame, SecureTransport,
    APP_FRAME_FILE, APP_FRAME_INPUT_JSON, APP_FRAME_VIDEO, APP_FRAME_VIDEO_CONTROL,
    NEXUS_SECURE_CHANNEL, SECURE_FRAME_AUTH, SECURE_FRAME_ERROR, SECURE_FRAME_HANDSHAKE,
};
use crate::session_control::{SessionControl, StreamRegion};

const SIGNALING_PATH: &str = "/api/v1/signaling";
const FALLBACK_FRAME_DEFAULT_FPS: u32 = 0;
const FALLBACK_FRAME_DEFAULT_MAX_WIDTH: u32 = 640;
const FALLBACK_FRAME_DEFAULT_QUALITY: u8 = 60;
const VIDEO_SAMPLE_QUEUE: usize = 4;
const MAX_ENCODED_BACKLOG_MS: u64 = 250;
const SECURE_AUTH_TIMEOUT_SECS: u64 = 8;
const STATIC_DESKTOP_REFRESH_SECS: u64 = 2;
const NEXUS_FILE_CHANNEL: &str = "nexus-file";

type SignalingWrite = Arc<
    Mutex<
        futures_util::stream::SplitSink<
            tokio_tungstenite::WebSocketStream<
                tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
            >,
            Message,
        >,
    >,
>;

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

struct ActiveSession {
    peer_id: String,
    pc: Arc<RTCPeerConnection>,
    /// Set when this session is superseded or torn down so the video thread
    /// releases its DXGI handle before the next session tries to capture.
    video_cancel: Arc<AtomicBool>,
}

pub async fn run_session_loop(
    config: Config,
    security: Arc<SecurityContext>,
    capture_config: CaptureConfig,
    input: Arc<Mutex<InputHandler>>,
    dashboard: Option<Arc<RwLock<DashboardState>>>,
    signaling_token: Option<String>,
) -> Result<()> {
    let device_id = security.device_id().to_string();
    let base = config.rendezvous_server.trim_end_matches('/');
    let ws_base = base
        .replacen("https://", "wss://", 1)
        .replacen("http://", "ws://", 1);
    let signaling_url = match signaling_token {
        Some(token) if !token.is_empty() => {
            format!("{ws_base}{SIGNALING_PATH}/{device_id}?token={token}")
        }
        _ => format!("{ws_base}{SIGNALING_PATH}/{device_id}"),
    };

    info!("Connecting signaling WebSocket: {signaling_url}");
    let (ws_stream, _) = connect_async(&signaling_url)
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

                if is_ice_restart_offer(&parsed.payload) {
                    let existing = active.lock().await;
                    if let Some(session) = existing.as_ref() {
                        if session.peer_id == peer_id {
                            match answer_ice_restart(
                                &session.pc,
                                &parsed.payload,
                                &peer_id,
                                write.clone(),
                            )
                            .await
                            {
                                Ok(()) => {
                                    if let Some(dash) = &dashboard {
                                        dash.write().await.push_log(
                                            "info",
                                            format!(
                                                "ICE restart answered for {}",
                                                short_id(&peer_id)
                                            ),
                                        );
                                    }
                                    continue;
                                }
                                Err(e) => warn!("ICE restart failed; replacing session: {e:#}"),
                            }
                        }
                    }
                }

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
                    capture_config.clone(),
                    input.clone(),
                    dashboard.clone(),
                    security.clone(),
                )
                .await
                {
                    Ok(session) => {
                        *active.lock().await = Some(session);
                    }
                    Err(e) => error!("Failed to start session: {e:#}"),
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

#[allow(clippy::too_many_arguments)]
async fn start_session(
    offer_payload: &serde_json::Value,
    peer_id: &str,
    device_id: &str,
    config: Config,
    write: SignalingWrite,
    capture_config: CaptureConfig,
    input: Arc<Mutex<InputHandler>>,
    dashboard: Option<Arc<RwLock<DashboardState>>>,
    security: Arc<SecurityContext>,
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
    spawn_session_timeouts(
        &config,
        pc.clone(),
        video_cancel.clone(),
        input.clone(),
        dashboard.clone(),
        peer_id.to_string(),
    );

    let session_control = Arc::new(StdMutex::new(SessionControl::new(
        &capture_config,
        config.display.max_bitrate_kbps,
    )?));
    {
        let mut handler = input.lock().await;
        handler.set_session_control(session_control.clone());
    }

    let secure_mode = config.security_mode();
    let secure_transport: Arc<Mutex<Option<SecureTransport>>> = Arc::new(Mutex::new(None));
    let secure_transport_ready = Arc::new(AtomicBool::new(false));
    let secure_auth_ok = Arc::new(AtomicBool::new(false));
    let secure_video_started = Arc::new(AtomicBool::new(false));

    let input_for_dc = input.clone();
    let dashboard_for_dc = dashboard.clone();
    let input_secure_transport = secure_transport.clone();
    let input_secure_ready = secure_transport_ready.clone();
    let transfer_root = directories::ProjectDirs::from("com", "nexus", "host-daemon")
        .map(|d| d.data_local_dir().join("transfers"))
        .unwrap_or_else(|| std::env::temp_dir().join("nexus-host-transfers"));
    let file_transfers = Arc::new(Mutex::new(FileTransferManager::new(transfer_root)?));
    let file_transfers_for_dc = file_transfers.clone();
    pc.on_data_channel(Box::new(move |dc| {
        let label = dc.label().to_string();
        info!("Remote data channel received: {label}");
        let input_for_dc = input_for_dc.clone();
        let dashboard_for_dc = dashboard_for_dc.clone();
        let input_secure_transport = input_secure_transport.clone();
        let input_secure_ready = input_secure_ready.clone();
        let file_transfers_for_dc = file_transfers_for_dc.clone();
        let dc_for_reply = dc.clone();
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
                        if secure_mode == SecurityMode::Enforced {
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
                dc.on_message(Box::new(move |msg: DataChannelMessage| {
                    let input_for_dc = input_for_dc.clone();
                    let dc_for_reply = dc_for_reply.clone();
                    let dashboard_for_message = dashboard_for_message.clone();
                    let input_secure_transport = input_secure_transport.clone();
                    let input_secure_ready = input_secure_ready.clone();
                    Box::pin(async move {
                        let plaintext = if secure_mode == SecurityMode::Enforced {
                            if !input_secure_ready.load(Ordering::SeqCst) {
                                warn!("Encrypted input rejected before nexus-secure auth");
                                return;
                            }
                            let mut guard = input_secure_transport.lock().await;
                            let Some(transport) = guard.as_mut() else {
                                warn!("Encrypted input rejected before secure transport");
                                return;
                            };
                            let frame = match AppDataFrame::decode(&msg.data) {
                                Ok(frame) if frame.content_type == APP_FRAME_INPUT_JSON => frame,
                                Ok(frame) => {
                                    warn!(
                                        "Encrypted input rejected: unexpected app frame type {:#x}",
                                        frame.content_type
                                    );
                                    return;
                                }
                                Err(e) => {
                                    warn!("Encrypted input rejected: invalid app frame: {e:#}");
                                    return;
                                }
                            };
                            match transport.decrypt(&frame.ciphertext) {
                                Ok(bytes) => bytes,
                                Err(e) => {
                                    warn!("Encrypted input decrypt failed: {e:#}");
                                    return;
                                }
                            }
                        } else {
                            msg.data.to_vec()
                        };
                        if let Ok(text) = String::from_utf8(plaintext) {
                            if let Some(dash) = &dashboard_for_message {
                                if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text)
                                {
                                    if value["type"].as_str() == Some("client_render_state") {
                                        dash.write().await.set_client_render_state(value);
                                    }
                                }
                            }
                            let mut handler = input_for_dc.lock().await;
                            match handler.process_json(&text) {
                                Ok(Some(reply)) => {
                                    if secure_mode == SecurityMode::Enforced {
                                        let encrypted = {
                                            let mut guard = input_secure_transport.lock().await;
                                            guard.as_mut().and_then(|transport| {
                                                match transport.encrypt(reply.as_bytes()) {
                                                    Ok(ciphertext) => AppDataFrame::new(
                                                        APP_FRAME_INPUT_JSON,
                                                        ciphertext,
                                                    )
                                                    .and_then(|f| f.encode())
                                                    .ok(),
                                                    Err(_) => None,
                                                }
                                            })
                                        };
                                        if let Some(encrypted) = encrypted {
                                            let _ = dc_for_reply
                                                .send(&bytes::Bytes::from(encrypted))
                                                .await;
                                        }
                                    } else {
                                        let _ = dc_for_reply.send_text(reply).await;
                                    }
                                }
                                Ok(None) => {}
                                Err(e) => warn!("Input failed: {e}"),
                            }
                        }
                    })
                }));
            } else if label == NEXUS_FILE_CHANNEL {
                let file_secure_transport = input_secure_transport.clone();
                let file_secure_ready = input_secure_ready.clone();
                let transfers = file_transfers_for_dc.clone();
                let dc_for_file_reply = dc.clone();
                dc.on_message(Box::new(move |msg: DataChannelMessage| {
                    let file_secure_transport = file_secure_transport.clone();
                    let file_secure_ready = file_secure_ready.clone();
                    let transfers = transfers.clone();
                    let dc_for_file_reply = dc_for_file_reply.clone();
                    Box::pin(async move {
                        let plaintext = if secure_mode == SecurityMode::Enforced {
                            if !file_secure_ready.load(Ordering::SeqCst) {
                                warn!("encrypted file transfer rejected before auth");
                                return;
                            }
                            let mut guard = file_secure_transport.lock().await;
                            let Some(transport) = guard.as_mut() else {
                                return;
                            };
                            let frame = match AppDataFrame::decode(&msg.data) {
                                Ok(frame) if frame.content_type == APP_FRAME_FILE => frame,
                                Ok(frame) => {
                                    warn!(
                                        "file frame rejected: unexpected type {:#x}",
                                        frame.content_type
                                    );
                                    return;
                                }
                                Err(e) => {
                                    warn!("file frame rejected: {e:#}");
                                    return;
                                }
                            };
                            match transport.decrypt(&frame.ciphertext) {
                                Ok(bytes) => bytes,
                                Err(e) => {
                                    warn!("file frame decrypt failed: {e:#}");
                                    return;
                                }
                            }
                        } else {
                            msg.data.to_vec()
                        };
                        let response =
                            match handle_file_transfer_message(&plaintext, &transfers).await {
                                Ok(message) => message,
                                Err(e) => FileTransferMessage::Error {
                                    id: String::new(),
                                    message: format!("{e:#}"),
                                },
                            };
                        if let Ok(payload) = serde_json::to_string(&response) {
                            send_app_json(
                                dc_for_file_reply,
                                payload,
                                APP_FRAME_FILE,
                                secure_mode,
                                file_secure_transport,
                            )
                            .await;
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

    let secure_video_capture_config = capture_config.clone();
    let secure_video_session_control = session_control.clone();
    let secure_video_track = video_track.clone();
    let secure_video_pc = pc.clone();
    let secure_video_runtime = tokio::runtime::Handle::current();
    let secure_video_input = input.clone();
    let secure_video_cancel = video_cancel.clone();
    let secure_video_codec = video_codec;
    let secure_video_dashboard = dashboard.clone();

    let secure_dc = pc
        .create_data_channel(NEXUS_SECURE_CHANNEL, None)
        .await
        .context("Failed to create nexus-secure data channel")?;
    let secure_handshake: Arc<Mutex<Option<NoiseHandshake>>> = Arc::new(Mutex::new(None));
    let secure_handshake_hash: Arc<Mutex<Option<Vec<u8>>>> = Arc::new(Mutex::new(None));
    let security_for_secure_open = security.clone();
    let handshake_for_open = secure_handshake.clone();
    secure_dc.on_open(Box::new(move || {
        let security = security_for_secure_open.clone();
        let handshake = handshake_for_open.clone();
        Box::pin(async move {
            info!("{NEXUS_SECURE_CHANNEL} data channel open");
            match security.create_responder_handshake() {
                Ok(responder) => {
                    *handshake.lock().await = Some(responder);
                }
                Err(e) => warn!("failed to create Noise responder: {e:#}"),
            }
        })
    }));
    let dc_for_secure_reply = secure_dc.clone();
    let handshake_for_message = secure_handshake.clone();
    let hash_for_message = secure_handshake_hash.clone();
    let transport_for_message = secure_transport.clone();
    let security_for_message = security.clone();
    let transport_ready_for_message = secure_transport_ready.clone();
    let auth_ok_for_message = secure_auth_ok.clone();
    let video_started_for_message = secure_video_started.clone();
    let peer_for_secure_message = peer_id.to_string();
    secure_dc.on_message(Box::new(move |msg: DataChannelMessage| {
        let dc_for_secure_reply = dc_for_secure_reply.clone();
        let handshake_for_message = handshake_for_message.clone();
        let hash_for_message = hash_for_message.clone();
        let transport_for_message = transport_for_message.clone();
        let security_for_message = security_for_message.clone();
        let transport_ready_for_message = transport_ready_for_message.clone();
        let auth_ok_for_message = auth_ok_for_message.clone();
        let video_started_for_message = video_started_for_message.clone();
        let peer_for_secure_message = peer_for_secure_message.clone();
        let video_capture_config = secure_video_capture_config.clone();
        let video_session_control = secure_video_session_control.clone();
        let video_track = secure_video_track.clone();
        let video_pc = secure_video_pc.clone();
        let video_runtime = secure_video_runtime.clone();
        let video_input = secure_video_input.clone();
        let video_cancel = secure_video_cancel.clone();
        let video_dashboard = secure_video_dashboard.clone();
        Box::pin(async move {
            match SecureFrame::decode(&msg.data) {
                Ok(frame) if frame.frame_type == SECURE_FRAME_HANDSHAKE => {
                    let mut guard = handshake_for_message.lock().await;
                    if guard.is_none() {
                        warn!("nexus-secure handshake frame arrived before responder was ready");
                        return;
                    }
                    let handshake = guard.as_mut().expect("checked Some");
                    match handshake.process_message(&frame.payload) {
                        Ok(Some(response)) => {
                            match SecureFrame::new(SECURE_FRAME_HANDSHAKE, response)
                                .and_then(|f| f.encode())
                            {
                                Ok(bytes) => {
                                    let _ = dc_for_secure_reply.send(&bytes::Bytes::from(bytes)).await;
                                }
                                Err(e) => warn!("failed to encode Noise response: {e:#}"),
                            }
                        }
                        Ok(None) => {
                            let Some(handshake) = guard.take() else {
                                return;
                            };
                            let hash = handshake.handshake_hash();
                            let sas = derive_sas(&hash);
                            if let Some(dash) = &video_dashboard {
                                dash.write().await.set_security_sas(sas.clone());
                            }
                            let peer_key = handshake.get_remote_public_key();
                            let peer_key_present = peer_key.is_some();
                            if secure_mode == SecurityMode::Enforced && !peer_key_present {
                                warn!("Noise responder rejected: missing peer static key");
                                send_secure_error_and_close(
                                    dc_for_secure_reply.clone(),
                                    "Missing peer static key",
                                )
                                .await;
                                return;
                            }
                            if let Some(peer_key) = &peer_key {
                                match security_for_message
                                    .verify_or_trust_peer_static(&peer_for_secure_message, peer_key)
                                {
                                    Ok(true) => {}
                                    Ok(false) => {
                                        warn!("Noise responder rejected: peer static key changed");
                                        send_secure_error_and_close(
                                            dc_for_secure_reply.clone(),
                                            "Peer identity mismatch",
                                        )
                                        .await;
                                        return;
                                    }
                                    Err(e) => {
                                        warn!("failed to verify trusted peer key: {e:#}");
                                        send_secure_error_and_close(
                                            dc_for_secure_reply.clone(),
                                            "Peer trust check failed",
                                        )
                                        .await;
                                        return;
                                    }
                                }
                            }
                            match handshake.into_transport() {
                                Ok(transport) => {
                                    info!(
                                        "Noise responder completed: sas={sas} peer_static={peer_key_present}"
                                    );
                                    *hash_for_message.lock().await = Some(hash);
                                    *transport_for_message.lock().await = Some(transport);
                                    transport_ready_for_message.store(true, Ordering::SeqCst);
                                }
                                Err(e) => warn!("failed to enter secure transport: {e:#}"),
                            }
                        }
                        Err(e) => warn!("Noise responder failed: {e:#}"),
                    }
                }
                Ok(frame) if frame.frame_type == SECURE_FRAME_AUTH => {
                    if !transport_ready_for_message.load(Ordering::SeqCst) {
                        warn!("nexus-secure auth arrived before Noise transport");
                        return;
                    }
                    let Some(code) = security_for_message.current_pairing_code_value() else {
                        warn!("nexus-secure auth rejected: no current pairing code");
                        send_secure_error_and_close(
                            dc_for_secure_reply.clone(),
                            "No current pairing code",
                        )
                        .await;
                        return;
                    };
                    let Some(handshake_hash) = hash_for_message.lock().await.clone() else {
                        warn!("nexus-secure auth rejected: missing handshake hash");
                        send_secure_error_and_close(
                            dc_for_secure_reply.clone(),
                            "Missing Noise handshake hash",
                        )
                        .await;
                        return;
                    };
                    if verify_pairing_proof(&code, &handshake_hash, &frame.payload) {
                        info!("nexus-secure pairing proof accepted");
                        auth_ok_for_message.store(true, Ordering::SeqCst);
                        if secure_mode == SecurityMode::Enforced
                            && !video_started_for_message.swap(true, Ordering::SeqCst)
                        {
            start_video_stream(
                video_capture_config,
                video_session_control,
                video_track,
                video_pc,
                                video_runtime,
                                video_input,
                video_cancel,
                secure_video_codec,
                video_dashboard,
                secure_mode,
                transport_for_message.clone(),
            );
                        }
                    } else {
                        warn!("nexus-secure pairing proof rejected");
                        send_secure_error_and_close(
                            dc_for_secure_reply.clone(),
                            "Pairing proof rejected",
                        )
                        .await;
                    }
                }
                Ok(frame) => {
                    debug!(
                        "received nexus-secure frame type={:#x} bytes={}",
                        frame.frame_type,
                        frame.payload.len()
                    );
                }
                Err(e) => {
                    warn!("invalid nexus-secure frame: {e}");
                }
            }
        })
    }));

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
    if config.security_mode() == SecurityMode::Demo {
        secure_video_started.store(true, Ordering::SeqCst);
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
            secure_transport.clone(),
        );
    } else {
        info!("SecurityMode::Enforced: waiting for nexus-secure auth before capture starts");
        let auth_ok = secure_auth_ok.clone();
        let pc_for_timeout = pc.clone();
        let video_cancel_for_timeout = video_cancel.clone();
        let dashboard_for_timeout = dashboard.clone();
        let peer_for_timeout = peer_id.to_string();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(SECURE_AUTH_TIMEOUT_SECS)).await;
            if auth_ok.load(Ordering::SeqCst) {
                return;
            }
            warn!("nexus-secure auth timeout; closing unauthenticated session");
            video_cancel_for_timeout.store(true, Ordering::SeqCst);
            let _ = pc_for_timeout.close().await;
            if let Some(dash) = &dashboard_for_timeout {
                let mut dash = dash.write().await;
                dash.push_log(
                    "warn",
                    format!("Secure auth timeout for {}", short_id(&peer_for_timeout)),
                );
                dash.record_session_end(&peer_for_timeout);
            }
        });
    }

    if let Some(dash) = &dashboard {
        dash.write().await.record_session_start(peer_id);
    }

    Ok(ActiveSession {
        peer_id: peer_id.to_string(),
        pc,
        video_cancel,
    })
}

fn spawn_session_timeouts(
    config: &Config,
    pc: Arc<RTCPeerConnection>,
    video_cancel: Arc<AtomicBool>,
    input: Arc<Mutex<InputHandler>>,
    dashboard: Option<Arc<RwLock<DashboardState>>>,
    peer_id: String,
) {
    let absolute_mins = config.security.session_timeout_mins;
    if absolute_mins > 0 {
        let pc_for_timeout = pc.clone();
        let cancel = video_cancel.clone();
        let dashboard_for_timeout = dashboard.clone();
        let peer = peer_id.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(absolute_mins as u64 * 60)).await;
            if matches!(
                pc_for_timeout.connection_state(),
                RTCPeerConnectionState::Closed
            ) {
                return;
            }
            warn!("absolute session timeout reached for {}", short_id(&peer));
            cancel.store(true, Ordering::SeqCst);
            let _ = pc_for_timeout.close().await;
            if let Some(dash) = dashboard_for_timeout {
                let mut dash = dash.write().await;
                dash.push_log("warn", "Session closed by absolute timeout");
                dash.record_session_end(&peer);
            }
        });
    }

    let idle_mins = config.security.idle_timeout_mins;
    if idle_mins > 0 {
        tokio::spawn(async move {
            let timeout = std::time::Duration::from_secs(idle_mins as u64 * 60);
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                if matches!(pc.connection_state(), RTCPeerConnectionState::Closed) {
                    return;
                }
                let idle_for = {
                    let handler = input.lock().await;
                    handler.last_activity().elapsed()
                };
                if idle_for < timeout {
                    continue;
                }
                warn!("idle session timeout reached for {}", short_id(&peer_id));
                video_cancel.store(true, Ordering::SeqCst);
                let _ = pc.close().await;
                if let Some(dash) = dashboard {
                    let mut dash = dash.write().await;
                    dash.push_log("warn", "Session closed by idle timeout");
                    dash.record_session_end(&peer_id);
                }
                return;
            }
        });
    }
}

async fn handle_file_transfer_message(
    plaintext: &[u8],
    transfers: &Arc<Mutex<FileTransferManager>>,
) -> Result<FileTransferMessage> {
    let message: FileTransferMessage =
        serde_json::from_slice(plaintext).context("parse file transfer message")?;
    match message {
        FileTransferMessage::Offer {
            id,
            name,
            size,
            sha256,
        } => {
            let next = transfers
                .lock()
                .await
                .offer(id.clone(), name, size, sha256)
                .context("accept file offer")?;
            Ok(FileTransferMessage::Ack {
                id,
                next_offset: next,
            })
        }
        FileTransferMessage::Chunk {
            id,
            offset,
            data_b64,
        } => {
            let data = BASE64.decode(data_b64).context("decode file chunk")?;
            let next = transfers
                .lock()
                .await
                .chunk(&id, offset, &data)
                .context("write file chunk")?;
            Ok(FileTransferMessage::Ack {
                id,
                next_offset: next,
            })
        }
        FileTransferMessage::Complete { id } => {
            transfers
                .lock()
                .await
                .complete(&id)
                .context("complete file transfer")?;
            Ok(FileTransferMessage::Ack { id, next_offset: 0 })
        }
        FileTransferMessage::Ack { .. } | FileTransferMessage::Error { .. } => {
            anyhow::bail!("unexpected file transfer response")
        }
    }
}

fn is_ice_restart_offer(payload: &serde_json::Value) -> bool {
    payload
        .get("iceRestart")
        .or_else(|| payload.get("ice_restart"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

async fn answer_ice_restart(
    pc: &RTCPeerConnection,
    offer_payload: &serde_json::Value,
    peer_id: &str,
    write: SignalingWrite,
) -> Result<()> {
    let sdp = offer_payload["sdp"]
        .as_str()
        .context("Missing SDP in ICE restart offer")?
        .to_string();
    let offer = RTCSessionDescription::offer(sdp)?;
    pc.set_remote_description(offer)
        .await
        .context("Failed to apply ICE restart offer")?;
    let answer = pc
        .create_answer(None)
        .await
        .context("Failed to create ICE restart answer")?;
    pc.set_local_description(answer.clone())
        .await
        .context("Failed to set ICE restart answer")?;
    let out = OutgoingSignaling {
        msg_type: "answer".to_string(),
        to: peer_id.to_string(),
        payload: serde_json::json!({
            "type": "answer",
            "sdp": answer.sdp,
            "iceRestart": true,
        }),
    };
    write
        .lock()
        .await
        .send(Message::Text(serde_json::to_string(&out)?))
        .await
        .context("Failed to send ICE restart answer")?;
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
    secure_transport: Arc<Mutex<Option<SecureTransport>>>,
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
            secure_transport,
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
    secure_transport: Arc<Mutex<Option<SecureTransport>>>,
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
            secure_transport.clone(),
        ) {
            Ok(_) => {
                debug!("Video loop ended cleanly (peer closed)");
                break;
            }
            Err(e) => {
                attempt += 1;
                error!("Video loop error (attempt {attempt}): {e:#}");
                push_error_to_input(
                    &runtime,
                    &input,
                    "video_loop",
                    &format!("{e:#}"),
                    security_mode,
                    secure_transport.clone(),
                );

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
    security_mode: SecurityMode,
    secure_transport: Arc<Mutex<Option<SecureTransport>>>,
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
            send_app_json(
                dc,
                payload,
                APP_FRAME_INPUT_JSON,
                security_mode,
                secure_transport,
            )
            .await;
        }
    });
}

async fn send_secure_error_and_close(dc: Arc<webrtc::data_channel::RTCDataChannel>, message: &str) {
    match SecureFrame::new(SECURE_FRAME_ERROR, message.as_bytes().to_vec()).and_then(|f| f.encode())
    {
        Ok(bytes) => {
            let _ = dc.send(&bytes::Bytes::from(bytes)).await;
        }
        Err(e) => warn!("failed to encode secure error: {e:#}"),
    }
    let _ = dc.close().await;
}

fn push_debug_to_input(
    runtime: &tokio::runtime::Handle,
    input: &Arc<Mutex<InputHandler>>,
    message: &str,
    security_mode: SecurityMode,
    secure_transport: Arc<Mutex<Option<SecureTransport>>>,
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
            send_app_json(
                dc,
                payload,
                APP_FRAME_INPUT_JSON,
                security_mode,
                secure_transport,
            )
            .await;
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
    static_frames_skipped: u64,
    sample_fps: u32,
    raw_fps: u32,
    drop_fps: u32,
    repeat_fps: u32,
    host_bitrate_kbps: u32,
    webrtc_stats: HostWebrtcStats,
    security_mode: SecurityMode,
    secure_transport: Arc<Mutex<Option<SecureTransport>>>,
) {
    let payload = serde_json::json!({
        "type": "host_video_stats",
        "samples_sent": samples_sent,
        "bytes_sent": bytes_sent,
        "last_sample_bytes": last_sample_bytes,
        "raw_frames_submitted": raw_frames_submitted,
        "raw_frames_dropped": raw_frames_dropped,
        "repeated_input_frames": repeated_input_frames,
        "static_frames_skipped": static_frames_skipped,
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
            send_app_json(
                dc,
                payload,
                APP_FRAME_VIDEO_CONTROL,
                security_mode,
                secure_transport,
            )
            .await;
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn push_host_frame_to_input(
    runtime: &tokio::runtime::Handle,
    input: &Arc<Mutex<InputHandler>>,
    sequence: u64,
    width: u32,
    height: u32,
    crop_region: Option<StreamRegion>,
    jpeg: Vec<u8>,
    security_mode: SecurityMode,
    secure_transport: Arc<Mutex<Option<SecureTransport>>>,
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
            send_app_json(
                dc,
                payload,
                APP_FRAME_VIDEO,
                security_mode,
                secure_transport,
            )
            .await;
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
    security_mode: SecurityMode,
    secure_transport: Arc<Mutex<Option<SecureTransport>>>,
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
        "static_frames_skipped": stats.static_frames_skipped,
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
            send_app_json(
                dc,
                payload,
                APP_FRAME_VIDEO_CONTROL,
                security_mode,
                secure_transport,
            )
            .await;
        }
    });
}

async fn send_app_json(
    dc: Arc<webrtc::data_channel::RTCDataChannel>,
    payload: String,
    content_type: u8,
    security_mode: SecurityMode,
    secure_transport: Arc<Mutex<Option<SecureTransport>>>,
) {
    if security_mode == SecurityMode::Demo {
        let _ = dc.send_text(payload).await;
        return;
    }
    let encoded = {
        let mut guard = secure_transport.lock().await;
        let Some(transport) = guard.as_mut() else {
            warn!("dropping app data before secure transport is ready");
            return;
        };
        match transport
            .encrypt(payload.as_bytes())
            .and_then(|ciphertext| AppDataFrame::new(content_type, ciphertext))
            .and_then(|frame| frame.encode())
        {
            Ok(encoded) => encoded,
            Err(e) => {
                warn!("failed to encrypt app data: {e:#}");
                return;
            }
        }
    };
    let _ = dc.send(&bytes::Bytes::from(encoded)).await;
}

#[derive(Clone, Copy, Debug)]
struct FallbackFrameSettings {
    fps: u32,
    max_width: u32,
    quality: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MediaMode {
    Track,
    LowCompat,
}

impl MediaMode {
    fn from_env() -> Self {
        match std::env::var("NEXUS_MEDIA_MODE")
            .or_else(|_| std::env::var("NEXUS_VIDEO_MODE"))
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "lowcompat" | "low_compat" | "compat" | "jpeg" | "fallback" => Self::LowCompat,
            _ => Self::Track,
        }
    }

    fn uses_track(self) -> bool {
        self == Self::Track
    }

    fn uses_jpeg_fallback(self) -> bool {
        self == Self::LowCompat
    }
}

impl FallbackFrameSettings {
    fn from_env(media_mode: MediaMode) -> Self {
        let default_fps = if media_mode.uses_jpeg_fallback() {
            10
        } else {
            FALLBACK_FRAME_DEFAULT_FPS
        };
        Self {
            fps: env_u32("NEXUS_FALLBACK_FRAME_FPS", default_fps).clamp(0, 15),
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

    fn for_media_mode(media_mode: MediaMode) -> Self {
        Self::from_env(media_mode)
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
        env_bool("NEXUS_ENCODER_SCALES_INPUT", false),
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

pub struct EncodedBgraFrame {
    pub width: usize,
    pub height: usize,
    pub stride_bytes: usize,
    pub pixels: Vec<u8>,
    pub capture_seq: u64,
    pub capture_ts: std::time::Instant,
}

impl EncodedBgraFrame {
    pub fn expected_len(width: usize, height: usize) -> usize {
        width * height * 4
    }

    fn new(
        width: u32,
        height: u32,
        pixels: Vec<u8>,
        capture_seq: u64,
        capture_ts: std::time::Instant,
    ) -> Result<Self> {
        let width = width as usize;
        let height = height as usize;
        let stride_bytes = width
            .checked_mul(4)
            .context("encoded BGRA stride overflow")?;
        let expected = stride_bytes
            .checked_mul(height)
            .context("encoded BGRA byte count overflow")?;
        anyhow::ensure!(
            pixels.len() == expected,
            "encoded BGRA frame size mismatch: got={} expected={} dims={}x{} stride={}",
            pixels.len(),
            expected,
            width,
            height,
            stride_bytes
        );
        Ok(Self {
            width,
            height,
            stride_bytes,
            pixels,
            capture_seq,
            capture_ts,
        })
    }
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

    let src_width = src_width as usize;
    let src_height = src_height as usize;
    let dst_width = dst_width as usize;
    let dst_height = dst_height as usize;
    let dst_stride = dst_width * 4;
    let x_offsets: Vec<usize> = (0..dst_width)
        .map(|x| (x * src_width / dst_width) * 4)
        .collect();

    let mut out = vec![0u8; dst_stride * dst_height];
    for y in 0..dst_height {
        let src_y = y * src_height / dst_height;
        let src_row = &bgra[src_y * src_width * 4..(src_y + 1) * src_width * 4];
        let dst_row = &mut out[y * dst_stride..(y + 1) * dst_stride];
        for (x, src_x) in x_offsets.iter().copied().enumerate() {
            let dst = x * 4;
            dst_row[dst..dst + 4].copy_from_slice(&src_row[src_x..src_x + 4]);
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
        let settings = FallbackFrameSettings::from_env(MediaMode::Track);

        assert_eq!(settings.fps, 0);
        assert_eq!(settings.max_width, 640);
        assert_eq!(settings.quality, 60);
        assert!(settings.interval().is_none());
    }

    #[test]
    fn lowcompat_mode_enables_jpeg_fallback() {
        let settings = FallbackFrameSettings::from_env(MediaMode::LowCompat);

        assert_eq!(settings.fps, 10);
        assert_eq!(
            settings.interval(),
            Some(std::time::Duration::from_millis(100))
        );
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
    fn normalized_encoder_frame_is_exact_tightly_packed_bgra() {
        let target_w = 960usize;
        let target_h = 540usize;
        let pixels = vec![0u8; target_w * target_h * 4];

        let frame = EncodedBgraFrame::new(
            target_w as u32,
            target_h as u32,
            pixels,
            7,
            std::time::Instant::now(),
        )
        .unwrap();

        assert_eq!(frame.stride_bytes, target_w * 4);
        assert_eq!(frame.pixels.len(), target_w * target_h * 4);
    }

    #[test]
    fn copy_path_does_not_use_allocation_len_as_stride() {
        let width = 64usize;
        let height = 32usize;
        let stride = width * 4;
        let visible = stride * height;

        let mut src = vec![0u8; visible + 13];

        for y in 0..height {
            for x in 0..width {
                let i = y * stride + x * 4;
                src[i] = y as u8;
                src[i + 1] = x as u8;
                src[i + 2] = 0xAA;
                src[i + 3] = 0xFF;
            }
        }

        let out = contiguous_bgra(src, width as u32, height as u32, stride as u32).unwrap();

        assert_eq!(out.len(), visible);
        for y in 0..height {
            for x in 0..width {
                let i = y * stride + x * 4;
                assert_eq!(out[i], y as u8);
                assert_eq!(out[i + 1], x as u8);
                assert_eq!(out[i + 2], 0xAA);
                assert_eq!(out[i + 3], 0xFF);
            }
        }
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
    static_frames_skipped: u64,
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
            static_frames_skipped: 0,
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

    fn record_static_skip(&mut self) {
        self.static_frames_skipped += 1;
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

struct VideoLoopTimingStats {
    last_report_at: std::time::Instant,
    last_report_capture_generation: u64,
    ticks: u64,
    refreshes: u64,
    submits: u64,
    encoder_outs: u64,
    drains: u64,
    writes: u64,
    snapshot_us: u128,
    prepare_us: u128,
    submit_us: u128,
    drain_us: u128,
    write_us: u128,
    loop_us: u128,
}

impl VideoLoopTimingStats {
    fn new() -> Self {
        Self {
            last_report_at: std::time::Instant::now(),
            last_report_capture_generation: 0,
            ticks: 0,
            refreshes: 0,
            submits: 0,
            encoder_outs: 0,
            drains: 0,
            writes: 0,
            snapshot_us: 0,
            prepare_us: 0,
            submit_us: 0,
            drain_us: 0,
            write_us: 0,
            loop_us: 0,
        }
    }

    fn record_loop(&mut self, elapsed: std::time::Duration) {
        self.ticks += 1;
        self.loop_us += elapsed.as_micros();
    }

    fn record_refresh(
        &mut self,
        snapshot_elapsed: std::time::Duration,
        prepare_elapsed: std::time::Duration,
    ) {
        self.refreshes += 1;
        self.snapshot_us += snapshot_elapsed.as_micros();
        self.prepare_us += prepare_elapsed.as_micros();
    }

    fn record_submit(&mut self, elapsed: std::time::Duration) {
        self.submits += 1;
        self.submit_us += elapsed.as_micros();
    }

    fn record_encoder_out(&mut self) {
        self.encoder_outs += 1;
    }

    fn record_drain(&mut self, elapsed: std::time::Duration) {
        self.drains += 1;
        self.drain_us += elapsed.as_micros();
    }

    fn record_write(&mut self, elapsed: std::time::Duration) {
        self.writes += 1;
        self.write_us += elapsed.as_micros();
    }

    fn maybe_report(
        &mut self,
        runtime: &tokio::runtime::Handle,
        input: &Arc<Mutex<InputHandler>>,
        context: Option<VideoPerfContext<'_>>,
        security_mode: SecurityMode,
        secure_transport: Arc<Mutex<Option<SecureTransport>>>,
    ) {
        let now = std::time::Instant::now();
        let elapsed = now.duration_since(self.last_report_at);
        if elapsed < std::time::Duration::from_secs(1) {
            return;
        }

        let seconds = elapsed.as_secs_f64().max(0.001);
        let refresh_rate = self.refreshes as f64 / seconds;
        let submit_rate = self.submits as f64 / seconds;
        let encoder_out_rate = self.encoder_outs as f64 / seconds;
        let message = if let Some(ctx) = context {
            let capture_fps =
                ctx.capture_generation
                    .saturating_sub(self.last_report_capture_generation) as f64
                    / seconds;
            self.last_report_capture_generation = ctx.capture_generation;
            format!(
                "video perf: target={} capture_fps={capture_fps:.0} prepared_fps={refresh_rate:.0} encoder_in_fps={submit_rate:.0} encoder_out_fps={encoder_out_rate:.0} webrtc_write_fps={} capture_ms_p50/p95={:.1}/{:.1} prepare_ms_p50/p95={:.1}/{:.1} stdin_write_ms_p50/p95={:.1}/{:.1} encode_latency_ms_p50/p95={:.1}/{:.1} write_sample_ms_p50/p95={:.1}/{:.1} raw_dropped={} encoded_queue_depth={} encoded_backlog_ms={} bitrate_kbps={} source={}x{} stride={} alloc={} tail={} target={}x{} stride={}",
                ctx.target_fps,
                ctx.stats.report_sample_fps,
                avg_ms(self.snapshot_us, self.refreshes),
                avg_ms(self.snapshot_us, self.refreshes),
                avg_ms(self.prepare_us, self.refreshes),
                avg_ms(self.prepare_us, self.refreshes),
                avg_ms(self.submit_us, self.submits),
                avg_ms(self.submit_us, self.submits),
                avg_ms(self.drain_us, self.encoder_outs.max(1)),
                avg_ms(self.drain_us, self.encoder_outs.max(1)),
                avg_ms(self.write_us, self.writes),
                avg_ms(self.write_us, self.writes),
                ctx.stats.raw_frames_dropped,
                ctx.encoded_queue_depth,
                ctx.encoded_backlog_ms,
                ctx.bitrate_kbps,
                ctx.prepared.source_width,
                ctx.prepared.source_height,
                ctx.prepared.source_stride,
                ctx.prepared.source_allocation_len,
                ctx.prepared.source_tail_bytes,
                ctx.prepared.encoded.width,
                ctx.prepared.encoded.height,
                ctx.prepared.encoded.stride_bytes
            )
        } else {
            format!(
                "video perf: target=0 capture_fps=0 prepared_fps={refresh_rate:.0} encoder_in_fps={submit_rate:.0} encoder_out_fps={encoder_out_rate:.0} webrtc_write_fps=0 capture_ms_p50/p95={:.1}/{:.1} prepare_ms_p50/p95={:.1}/{:.1} stdin_write_ms_p50/p95={:.1}/{:.1} encode_latency_ms_p50/p95=0.0/0.0 write_sample_ms_p50/p95={:.1}/{:.1} raw_dropped=0 encoded_queue_depth=0 encoded_backlog_ms=0 bitrate_kbps=0 source=0x0 stride=0 alloc=0 tail=0 target=0x0 stride=0",
                avg_ms(self.snapshot_us, self.refreshes),
                avg_ms(self.snapshot_us, self.refreshes),
                avg_ms(self.prepare_us, self.refreshes),
                avg_ms(self.prepare_us, self.refreshes),
                avg_ms(self.submit_us, self.submits),
                avg_ms(self.submit_us, self.submits),
                avg_ms(self.write_us, self.writes),
                avg_ms(self.write_us, self.writes)
            )
        };
        debug!("{message}");
        push_debug_to_input(runtime, input, &message, security_mode, secure_transport);
        let last_generation = self.last_report_capture_generation;
        *self = Self::new();
        self.last_report_capture_generation = last_generation;
    }
}

struct VideoPerfContext<'a> {
    target_fps: u32,
    bitrate_kbps: u32,
    capture_generation: u64,
    prepared: &'a PreparedFrameCache,
    stats: &'a VideoSampleStats,
    encoded_queue_depth: usize,
    encoded_backlog_ms: u64,
}

fn avg_ms(total_us: u128, count: u64) -> f64 {
    if count == 0 {
        0.0
    } else {
        total_us as f64 / count as f64 / 1000.0
    }
}

fn should_submit_frame(
    repeated_input: bool,
    last_submitted_at: std::time::Instant,
    now: std::time::Instant,
) -> bool {
    !repeated_input
        || now.duration_since(last_submitted_at)
            >= std::time::Duration::from_secs(STATIC_DESKTOP_REFRESH_SECS)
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
        stats.record_static_skip();

        assert_eq!(stats.raw_frames_submitted, 2);
        assert_eq!(stats.raw_frames_dropped, 1);
        assert_eq!(stats.repeated_input_frames, 2);
        assert_eq!(stats.static_frames_skipped, 1);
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

    #[test]
    fn static_desktop_frames_are_skipped_until_idle_refresh() {
        let now = std::time::Instant::now();

        assert!(should_submit_frame(false, now, now));
        assert!(!should_submit_frame(
            true,
            now,
            now + std::time::Duration::from_millis(500)
        ));
        assert!(should_submit_frame(
            true,
            now,
            now + std::time::Duration::from_secs(STATIC_DESKTOP_REFRESH_SECS)
        ));
    }
}

fn record_video_sample_written(
    runtime: &tokio::runtime::Handle,
    input: &Arc<Mutex<InputHandler>>,
    pc: &Arc<RTCPeerConnection>,
    stats: &mut VideoSampleStats,
    len: usize,
    security_mode: SecurityMode,
    secure_transport: Arc<Mutex<Option<SecureTransport>>>,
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
            security_mode,
            secure_transport.clone(),
        );
    }

    let now = std::time::Instant::now();
    if stats.samples_sent == 1
        || now.duration_since(stats.last_report_at) >= std::time::Duration::from_secs(2)
    {
        stats.update_report_rates(now);
        let webrtc_stats = host_webrtc_stats(runtime, pc);
        debug!(
            "video track stats: sent {} samples ({} bytes), raw submitted/dropped/repeated/static {}/{}/{}/{}, rates sample/raw/drop/repeat {}/{}/{}/{} fps, host bitrate {} kbps, last {} bytes, outbound RTP {} packets ({} bytes), ice path {}",
            stats.samples_sent,
            stats.bytes_sent,
            stats.raw_frames_submitted,
            stats.raw_frames_dropped,
            stats.repeated_input_frames,
            stats.static_frames_skipped,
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
            stats.static_frames_skipped,
            stats.report_sample_fps,
            stats.report_raw_fps,
            stats.report_drop_fps,
            stats.report_repeat_fps,
            stats.report_bitrate_kbps,
            webrtc_stats,
            security_mode,
            secure_transport,
        );
    }
}

struct EncodedVideoSample {
    data: Vec<u8>,
    fps: u32,
    enqueued_at: std::time::Instant,
}

struct VideoSampleWriter {
    tx: Option<std::sync::mpsc::SyncSender<EncodedVideoSample>>,
    cancel: Arc<AtomicBool>,
    dropped_samples: Arc<AtomicU64>,
    queue_depth: Arc<AtomicUsize>,
    oldest_queued_at: Arc<StdMutex<Option<std::time::Instant>>>,
    last_error: Arc<StdMutex<Option<String>>>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl VideoSampleWriter {
    fn start(
        video_track: Arc<TrackLocalStaticSample>,
        pc: Arc<RTCPeerConnection>,
        runtime: tokio::runtime::Handle,
        input: Arc<Mutex<InputHandler>>,
        stats: Arc<StdMutex<VideoSampleStats>>,
        security_mode: SecurityMode,
        secure_transport: Arc<Mutex<Option<SecureTransport>>>,
    ) -> Self {
        let (tx, rx) = std::sync::mpsc::sync_channel::<EncodedVideoSample>(VIDEO_SAMPLE_QUEUE);
        let cancel = Arc::new(AtomicBool::new(false));
        let dropped_samples = Arc::new(AtomicU64::new(0));
        let queue_depth = Arc::new(AtomicUsize::new(0));
        let oldest_queued_at = Arc::new(StdMutex::new(None));
        let last_error = Arc::new(StdMutex::new(None));

        let cancel_for_thread = cancel.clone();
        let dropped_for_thread = dropped_samples.clone();
        let queue_depth_for_thread = queue_depth.clone();
        let oldest_for_thread = oldest_queued_at.clone();
        let last_error_for_thread = last_error.clone();
        let handle = std::thread::spawn(move || {
            let mut timing = VideoWriterTimingStats::new();
            while !cancel_for_thread.load(Ordering::SeqCst) {
                let sample = match rx.recv_timeout(std::time::Duration::from_millis(50)) {
                    Ok(sample) => sample,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        timing.maybe_report(
                            &runtime,
                            &input,
                            dropped_for_thread.load(Ordering::SeqCst),
                            security_mode,
                            secure_transport.clone(),
                        );
                        continue;
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                };

                let depth_after_recv = queue_depth_for_thread
                    .fetch_sub(1, Ordering::SeqCst)
                    .saturating_sub(1);
                if depth_after_recv == 0 {
                    *oldest_for_thread.lock().unwrap() = None;
                }
                let len = sample.data.len();
                let media_sample = Sample {
                    data: Bytes::from(sample.data),
                    duration: std::time::Duration::from_secs_f64(1.0 / sample.fps as f64),
                    ..Default::default()
                };
                let write_started = std::time::Instant::now();
                let result = runtime.block_on(async {
                    video_track
                        .write_sample(&media_sample)
                        .await
                        .map_err(anyhow::Error::from)
                });
                timing.record_write(write_started.elapsed());
                if let Err(e) = result {
                    let message = format!("video writer failed: {e:#}");
                    warn!("{message}");
                    *last_error_for_thread.lock().unwrap() = Some(message);
                    break;
                }

                {
                    let mut stats = stats.lock().unwrap();
                    record_video_sample_written(
                        &runtime,
                        &input,
                        &pc,
                        &mut stats,
                        len,
                        security_mode,
                        secure_transport.clone(),
                    );
                }
                timing.maybe_report(
                    &runtime,
                    &input,
                    dropped_for_thread.load(Ordering::SeqCst),
                    security_mode,
                    secure_transport.clone(),
                );
            }
        });

        Self {
            tx: Some(tx),
            cancel,
            dropped_samples,
            queue_depth,
            oldest_queued_at,
            last_error,
            handle: Some(handle),
        }
    }

    fn enqueue(&self, data: Vec<u8>, fps: u32) -> bool {
        let Some(tx) = &self.tx else {
            return false;
        };
        let enqueued_at = std::time::Instant::now();
        match tx.try_send(EncodedVideoSample {
            data,
            fps,
            enqueued_at,
        }) {
            Ok(()) => {
                if self.queue_depth.fetch_add(1, Ordering::SeqCst) == 0 {
                    *self.oldest_queued_at.lock().unwrap() = Some(enqueued_at);
                }
                true
            }
            Err(std::sync::mpsc::TrySendError::Full(_)) => {
                self.dropped_samples.fetch_add(1, Ordering::Relaxed);
                false
            }
            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => false,
        }
    }

    fn take_error(&self) -> Option<String> {
        self.last_error.lock().unwrap().take()
    }

    fn queue_depth(&self) -> usize {
        self.queue_depth.load(Ordering::SeqCst)
    }

    fn backlog_ms(&self) -> u64 {
        self.oldest_queued_at
            .lock()
            .unwrap()
            .map(|at| at.elapsed().as_millis().min(u64::MAX as u128) as u64)
            .unwrap_or(0)
    }

    fn dropped_samples(&self) -> u64 {
        self.dropped_samples.load(Ordering::SeqCst)
    }
}

impl Drop for VideoSampleWriter {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        let _ = self.tx.take();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

struct VideoWriterTimingStats {
    last_report_at: std::time::Instant,
    writes: u64,
    write_us: u128,
    last_report_dropped: u64,
}

impl VideoWriterTimingStats {
    fn new() -> Self {
        Self {
            last_report_at: std::time::Instant::now(),
            writes: 0,
            write_us: 0,
            last_report_dropped: 0,
        }
    }

    fn record_write(&mut self, elapsed: std::time::Duration) {
        self.writes += 1;
        self.write_us += elapsed.as_micros();
    }

    fn maybe_report(
        &mut self,
        runtime: &tokio::runtime::Handle,
        input: &Arc<Mutex<InputHandler>>,
        dropped_total: u64,
        security_mode: SecurityMode,
        secure_transport: Arc<Mutex<Option<SecureTransport>>>,
    ) {
        let now = std::time::Instant::now();
        let elapsed = now.duration_since(self.last_report_at);
        if elapsed < std::time::Duration::from_secs(2) {
            return;
        }

        let seconds = elapsed.as_secs_f64().max(0.001);
        let write_rate = self.writes as f64 / seconds;
        let dropped = dropped_total.saturating_sub(self.last_report_dropped);
        let drop_rate = dropped as f64 / seconds;
        let message = format!(
            "video writer perf: write={write_rate:.0}/s drop={drop_rate:.0}/s avg_ms write={:.1} dropped_total={dropped_total}",
            avg_ms(self.write_us, self.writes)
        );
        debug!("{message}");
        push_debug_to_input(runtime, input, &message, security_mode, secure_transport);
        self.last_report_at = now;
        self.writes = 0;
        self.write_us = 0;
        self.last_report_dropped = dropped_total;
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
    visible_bytes: usize,
    allocation_len: usize,
    tail_bytes: usize,
    capture_ts: std::time::Instant,
}

struct CaptureWorker {
    selected_monitor: usize,
    latest: Arc<StdMutex<Option<Arc<CapturedFrameCache>>>>,
    generation: Arc<AtomicU64>,
    last_error: Arc<StdMutex<Option<String>>>,
    cancel: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl CaptureWorker {
    fn start(capture_config: CaptureConfig, selected_monitor: usize) -> Result<Self> {
        let latest: Arc<StdMutex<Option<Arc<CapturedFrameCache>>>> = Arc::new(StdMutex::new(None));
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
            let mut pacer = FramePacer::new(capturer.config().target_fps);
            while !cancel_for_thread.load(Ordering::SeqCst) {
                pacer.wait_until_next_frame();
                match capturer.capture_frame() {
                    Ok(Some(frame)) => {
                        consecutive_errors = 0;
                        let width = frame.width;
                        let height = frame.height;
                        let stride = frame.stride;
                        let allocation_len = frame.data.len();
                        let capture_ts = frame.timestamp;
                        let bgra = match captured_frame_to_contiguous_bgra(frame) {
                            Ok(bgra) => bgra,
                            Err(e) => {
                                *last_error_for_thread.lock().unwrap() = Some(format!("{e:#}"));
                                continue;
                            }
                        };
                        let visible_bytes = bgra.len();
                        let tail_bytes = allocation_len.saturating_sub(visible_bytes);
                        *latest_for_thread.lock().unwrap() = Some(Arc::new(CapturedFrameCache {
                            bgra,
                            width,
                            height,
                            stride,
                            visible_bytes,
                            allocation_len,
                            tail_bytes,
                            capture_ts,
                        }));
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

    fn latest_frame_snapshot(&self) -> Option<(Arc<CapturedFrameCache>, u64)> {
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
    source_visible_bytes: usize,
    source_allocation_len: usize,
    source_tail_bytes: usize,
    source_mean: u8,
    active_crop: Option<StreamRegion>,
    encoder_width: u32,
    encoder_height: u32,
    encoded: EncodedBgraFrame,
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

fn prepare_stream_frame(
    cached: &CapturedFrameCache,
    generation: u64,
    crop_region: Option<StreamRegion>,
    max_width: u32,
) -> Result<PreparedFrameCache> {
    let mut source_width = cached.width;
    let mut source_height = cached.height;
    let mut active_crop = None;
    let stream_bgra: Cow<'_, [u8]> = match crop_region {
        Some(region) => match crop_bgra(&cached.bgra, cached.width, cached.height, region) {
            Ok(cropped) => {
                source_width = region.width;
                source_height = region.height;
                active_crop = Some(region);
                Cow::Owned(cropped)
            }
            Err(e) => {
                warn!("stream crop ignored: {e:#}");
                Cow::Borrowed(&cached.bgra)
            }
        },
        None => Cow::Borrowed(&cached.bgra),
    };

    let (encoder_width, encoder_height) =
        encoder_input_dimensions(source_width, source_height, max_width);
    let encoder_pixels = if encoder_width == source_width && encoder_height == source_height {
        let bytes = stream_bgra.as_ref();
        let expected =
            EncodedBgraFrame::expected_len(encoder_width as usize, encoder_height as usize);
        anyhow::ensure!(
            bytes.len() >= expected,
            "encoder frame source too small: {} < {}",
            bytes.len(),
            expected
        );
        bytes[..expected].to_vec()
    } else {
        downscale_bgra_to_bgra(
            stream_bgra.as_ref(),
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
    let encoded = EncodedBgraFrame::new(
        encoder_width,
        encoder_height,
        encoder_pixels,
        generation,
        cached.capture_ts,
    )?;
    let source_mean = mean_bgra_brightness(&encoded.pixels);

    Ok(PreparedFrameCache {
        generation,
        crop_region,
        max_width,
        source_width,
        source_height,
        source_stride: cached.stride,
        source_visible_bytes: cached.visible_bytes,
        source_allocation_len: cached.allocation_len,
        source_tail_bytes: cached.tail_bytes,
        source_mean,
        active_crop,
        encoder_width,
        encoder_height,
        encoded,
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
    secure_transport: Arc<Mutex<Option<SecureTransport>>>,
) -> Result<()> {
    if video_cancel.load(Ordering::SeqCst) {
        return Ok(());
    }

    let initial_settings = session_control.lock().unwrap().stream_settings();
    let mut capture_worker =
        CaptureWorker::start(capture_config.clone(), initial_settings.selected_monitor)?;

    let video_sample_stats = Arc::new(StdMutex::new(VideoSampleStats::new()));
    let media_mode = MediaMode::from_env();
    let sample_writer = media_mode.uses_track().then(|| {
        VideoSampleWriter::start(
            video_track,
            pc.clone(),
            runtime.clone(),
            input.clone(),
            video_sample_stats.clone(),
            security_mode,
            secure_transport.clone(),
        )
    });
    let mut consecutive_capture_errors: u32 = 0;
    let mut encoder: Option<VideoEncoder> = None;
    let mut encoder_shape: Option<(u32, u32, u32, u32, u32)> = None;
    let mut logged_first_source_frame = false;
    let mut logged_transport_ready = false;
    let mut last_wait_log = std::time::Instant::now()
        .checked_sub(std::time::Duration::from_secs(2))
        .unwrap_or_else(std::time::Instant::now);
    let fallback_settings = FallbackFrameSettings::for_media_mode(media_mode);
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
    let mut prepared_frame: Option<PreparedFrameCache> = None;
    let mut last_submitted_generation: Option<u64> = None;
    let mut last_submitted_at = std::time::Instant::now()
        .checked_sub(std::time::Duration::from_secs(STATIC_DESKTOP_REFRESH_SECS))
        .unwrap_or_else(std::time::Instant::now);
    let mut region_differ: Option<RegionDiffer> = None;
    let mut frame_pacer = FramePacer::new(initial_settings.target_fps);
    let mut pacing_fps = initial_settings.target_fps;
    let mut loop_timing = VideoLoopTimingStats::new();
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
                push_debug_to_input(
                    &runtime,
                    &input,
                    &message,
                    security_mode,
                    secure_transport.clone(),
                );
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
            push_debug_to_input(
                &runtime,
                &input,
                &message,
                security_mode,
                secure_transport.clone(),
            );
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
        if let Some(sample_writer) = &sample_writer {
            if let Some(message) = sample_writer.take_error() {
                anyhow::bail!(message);
            }
        }

        if pacing_fps != fps {
            frame_pacer = FramePacer::new(fps);
            pacing_fps = fps;
        }
        frame_pacer.wait_until_next_frame();
        let tick_started = std::time::Instant::now();

        if capture_worker.selected_monitor() != selected_monitor {
            capture_worker.stop();
            capture_worker = CaptureWorker::start(capture_config.clone(), selected_monitor)?;
            prepared_frame = None;
            encoder = None;
            encoder_shape = None;
            last_submitted_generation = None;
            region_differ = None;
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
            let snapshot_started = std::time::Instant::now();
            let latest_frame = capture_worker.latest_frame_snapshot();
            let snapshot_elapsed = snapshot_started.elapsed();
            if let Some((captured, generation)) = latest_frame {
                consecutive_capture_errors = 0;
                let diff_frame = captured_frame_cache_to_captured_frame(&captured);
                let differ = region_differ.get_or_insert_with(|| {
                    RegionDiffer::new(diff_frame.width, diff_frame.height, 64)
                });
                if differ.width() != diff_frame.width || differ.height() != diff_frame.height {
                    *differ = RegionDiffer::new(diff_frame.width, diff_frame.height, 64);
                }
                let changed_regions = differ.find_changes(&diff_frame);
                if changed_regions.is_empty() && prepared_frame.is_some() {
                    loop_timing.record_refresh(snapshot_elapsed, std::time::Duration::ZERO);
                } else {
                    let prepare_started = std::time::Instant::now();
                    let prepared =
                        prepare_stream_frame(&captured, generation, crop_region, max_width)?;
                    let prepare_elapsed = prepare_started.elapsed();
                    loop_timing.record_refresh(snapshot_elapsed, prepare_elapsed);
                    prepared_frame = Some(prepared);
                    last_submitted_generation = None;
                }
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
                    "source frame: {}x{} stride={} visible_bytes={} allocation_len={} tail_bytes={} target={}x{} stride={} bytes={} mean={}",
                    prepared.source_width,
                    prepared.source_height,
                    prepared.source_stride,
                    prepared.source_visible_bytes,
                    prepared.source_allocation_len,
                    prepared.source_tail_bytes,
                    prepared.encoded.width,
                    prepared.encoded.height,
                    prepared.encoded.stride_bytes,
                    prepared.encoded.pixels.len(),
                    prepared.source_mean,
                );
                info!("{message}");
                push_debug_to_input(
                    &runtime,
                    &input,
                    &message,
                    security_mode,
                    secure_transport.clone(),
                );
            }
        } else {
            loop_timing.record_loop(tick_started.elapsed());
            loop_timing.maybe_report(
                &runtime,
                &input,
                None,
                security_mode,
                secure_transport.clone(),
            );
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
            if media_mode.uses_track() && encoder_shape != Some(shape) {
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
                    security_mode,
                    secure_transport.clone(),
                );
                last_submitted_generation = None;
            }

            if fallback_settings
                .interval()
                .is_some_and(|interval| last_fallback_frame_at.elapsed() >= interval)
            {
                let fallback_max_width = fallback_settings.max_width.max(max_width).min(1920);
                match encode_fallback_jpeg(
                    &prepared.encoded.pixels,
                    prepared.encoded.width as u32,
                    prepared.encoded.height as u32,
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
                            push_debug_to_input(
                                &runtime,
                                &input,
                                &message,
                                security_mode,
                                secure_transport.clone(),
                            );
                        }
                        push_host_frame_to_input(
                            &runtime,
                            &input,
                            fallback_frame_sequence,
                            fallback_width,
                            fallback_height,
                            prepared.active_crop,
                            jpeg,
                            security_mode,
                            secure_transport.clone(),
                        );
                    }
                    Err(e) => {
                        warn!("fallback JPEG encode failed: {e:#}");
                    }
                }
            }

            if media_mode.uses_track() {
                if let (Some(enc), Some(sample_writer)) = (encoder.as_mut(), sample_writer.as_ref())
                {
                    let repeated_input = last_submitted_generation == Some(prepared.generation);
                    if should_submit_frame(
                        repeated_input,
                        last_submitted_at,
                        std::time::Instant::now(),
                    ) {
                        let submit_started = std::time::Instant::now();
                        let accepted = enc.submit_bgra(&prepared.encoded.pixels)?;
                        loop_timing.record_submit(submit_started.elapsed());
                        {
                            let mut stats = video_sample_stats.lock().unwrap();
                            stats.record_encoder_input(accepted, repeated_input);
                        }
                        if accepted {
                            last_submitted_generation = Some(prepared.generation);
                            last_submitted_at = std::time::Instant::now();
                        }
                        let drain_started = std::time::Instant::now();
                        while let Some(au) = enc.next_sample() {
                            loop_timing.record_encoder_out();
                            write_debug_h264_dump(
                                &mut debug_h264_dump,
                                &mut debug_h264_dump_bytes,
                                &au,
                            );
                            if sample_writer.enqueue(au, fps) {
                                loop_timing.record_write(std::time::Duration::ZERO);
                            } else {
                                debug!(
                                    "dropping stale encoded sample; WebRTC writer queue is full"
                                );
                            }
                        }
                        loop_timing.record_drain(drain_started.elapsed());
                        let backlog_ms = sample_writer.backlog_ms();
                        if backlog_ms > MAX_ENCODED_BACKLOG_MS {
                            warn!(
                            "encoded sample queue backlog {}ms exceeds {}ms; restarting encoder for keyframe recovery",
                            backlog_ms, MAX_ENCODED_BACKLOG_MS
                        );
                            encoder = None;
                            encoder_shape = None;
                            last_submitted_generation = None;
                        }
                    } else {
                        let mut stats = video_sample_stats.lock().unwrap();
                        stats.record_static_skip();
                    }
                }
            }

            if last_pipeline_state_at.elapsed() >= std::time::Duration::from_secs(1) {
                let stats = video_sample_stats.lock().unwrap();
                push_pipeline_state_to_input(
                    &runtime,
                    &input,
                    &pc,
                    video_codec,
                    prepared.source_width,
                    prepared.source_height,
                    prepared.source_visible_bytes,
                    prepared.source_mean,
                    prepared.encoder_width,
                    prepared.encoder_height,
                    prepared.encoded.pixels.len(),
                    prepared.active_crop,
                    fallback_frame_sequence,
                    last_fallback_frame_shape.0,
                    last_fallback_frame_shape.1,
                    last_fallback_frame_shape.2,
                    fallback_settings,
                    &stats,
                    security_mode,
                    secure_transport.clone(),
                );
                last_pipeline_state_at = std::time::Instant::now();
            }
        }

        loop_timing.record_loop(tick_started.elapsed());
        if let Some(prepared) = prepared_frame.as_ref() {
            let stats = video_sample_stats.lock().unwrap();
            loop_timing.maybe_report(
                &runtime,
                &input,
                Some(VideoPerfContext {
                    target_fps: fps,
                    bitrate_kbps,
                    capture_generation: capture_worker.generation(),
                    prepared,
                    stats: &stats,
                    encoded_queue_depth: sample_writer
                        .as_ref()
                        .map(VideoSampleWriter::queue_depth)
                        .unwrap_or(0),
                    encoded_backlog_ms: sample_writer
                        .as_ref()
                        .map(VideoSampleWriter::backlog_ms)
                        .unwrap_or(0),
                }),
                security_mode,
                secure_transport.clone(),
            );
        } else {
            loop_timing.maybe_report(
                &runtime,
                &input,
                None,
                security_mode,
                secure_transport.clone(),
            );
        }
    }

    Ok(())
}

fn captured_frame_to_contiguous_bgra(frame: CapturedFrame) -> Result<Vec<u8>> {
    contiguous_bgra(frame.data, frame.width, frame.height, frame.stride)
}

fn captured_frame_cache_to_captured_frame(cache: &CapturedFrameCache) -> CapturedFrame {
    CapturedFrame {
        width: cache.width,
        height: cache.height,
        stride: cache.stride,
        data: cache.bgra.clone(),
        timestamp: cache.capture_ts,
        monitor_index: 0,
        cursor_position: None,
        cursor_visible: false,
    }
}

fn contiguous_bgra(data: Vec<u8>, width: u32, height: u32, stride: u32) -> Result<Vec<u8>> {
    let layout = BgraFrameLayout::macos_visible(width as usize, height as usize, data.len())
        .map_err(anyhow::Error::msg)?;
    let row_len = layout.stride_bytes;
    if stride as usize == row_len && data.len() >= row_len * height as usize {
        if data.len() == row_len * height as usize {
            return Ok(data);
        }
        return Ok(data[..layout.visible_bytes].to_vec());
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
    Ok(packed)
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
    let base = rendezvous_base.trim_end_matches('/');
    let ws_base = base
        .replacen("https://", "wss://", 1)
        .replacen("http://", "ws://", 1);
    Ok(Url::parse(&format!(
        "{ws_base}{SIGNALING_PATH}/{device_id}"
    ))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_signaling_url() {
        let url = build_signaling_url("http://127.0.0.1:18080", "abc").unwrap();
        assert!(url.as_str().contains("/api/v1/signaling/abc"));
    }
}

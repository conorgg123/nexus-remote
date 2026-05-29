//! Session orchestrator — signaling, WebRTC (host as answerer), capture, input

use anyhow::{Context, Result};
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use tokio::sync::{Mutex, RwLock};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{debug, error, info, warn};
use url::Url;

use webrtc::api::interceptor_registry::register_default_interceptors;
use webrtc::api::media_engine::{MediaEngine, MIME_TYPE_H264};
use webrtc::api::setting_engine::SettingEngine;
use webrtc::api::APIBuilder;
use webrtc::data_channel::data_channel_message::DataChannelMessage;
use webrtc::ice_transport::ice_candidate::{RTCIceCandidate, RTCIceCandidateInit};
use webrtc::ice_transport::ice_server::RTCIceServer;
use webrtc::interceptor::registry::Registry;
use webrtc::media::Sample;
use webrtc::peer_connection::configuration::RTCConfiguration;
use webrtc::peer_connection::peer_connection_state::RTCPeerConnectionState;
use webrtc::peer_connection::sdp::session_description::RTCSessionDescription;
use webrtc::peer_connection::RTCPeerConnection;
use webrtc::rtp_transceiver::rtp_codec::RTCRtpCodecCapability;
use webrtc::track::track_local::track_local_static_sample::TrackLocalStaticSample;
use webrtc::track::track_local::TrackLocal;

use crate::capture::{CaptureConfig, ScreenCapturer};
use crate::config::Config;
use crate::dashboard::DashboardState;
use crate::encoder::H264Encoder;
use crate::input::InputHandler;
use crate::security::SecurityContext;
use crate::session_control::SessionControl;

const SIGNALING_PATH: &str = "/api/v1/signaling";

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
    _security: Arc<SecurityContext>,
    capture_config: CaptureConfig,
    input: Arc<Mutex<InputHandler>>,
    dashboard: Option<Arc<RwLock<DashboardState>>>,
) -> Result<()> {
    let device_id = _security.device_id().to_string();
    let base = config.rendezvous_server.trim_end_matches('/');
    let ws_base = base
        .replacen("https://", "wss://", 1)
        .replacen("http://", "ws://", 1);
    let signaling_url = format!("{ws_base}{SIGNALING_PATH}/{device_id}");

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

                {
                    let mut guard = active.lock().await;
                    if let Some(prev) = guard.take() {
                        let peer = prev.peer_id.clone();
                        prev.video_cancel.store(true, Ordering::SeqCst);
                        prev.pc.close().await;
                        // Give the old video thread a moment to drop DXGI before
                        // the replacement session opens a new duplication handle.
                        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                        if let Some(dash) = &dashboard {
                            dash.write().await.record_session_end(&peer);
                        }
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
    setting_engine.set_interface_filter(Box::new(|name: &str| {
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
    }));
    setting_engine.set_ip_filter(Box::new(|ip: IpAddr| match ip {
        IpAddr::V4(v4) => !(v4.is_link_local() || v4.is_loopback() || v4.octets()[0] == 172),
        IpAddr::V6(_) => false,
    }));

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

    let session_control = Arc::new(StdMutex::new(SessionControl::new(ScreenCapturer::new(
        capture_config.clone(),
    )?)));
    {
        let mut handler = input.lock().await;
        handler.set_session_control(session_control.clone());
    }

    let input_for_dc = input.clone();
    pc.on_data_channel(Box::new(move |dc| {
        let label = dc.label().to_string();
        info!("Remote data channel received: {label}");
        let input_for_dc = input_for_dc.clone();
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

                dc.on_message(Box::new(move |msg: DataChannelMessage| {
                    let input_for_dc = input_for_dc.clone();
                    let dc_for_reply = dc_for_reply.clone();
                    Box::pin(async move {
                        if let Ok(text) = String::from_utf8(msg.data.to_vec()) {
                            let mut handler = input_for_dc.lock().await;
                            match handler.process_json(&text) {
                                Ok(Some(reply)) => {
                                    let _ = dc_for_reply.send_text(reply).await;
                                }
                                Ok(None) => {}
                                Err(e) => warn!("Input failed: {e}"),
                            }
                        }
                    })
                }));
            }
        })
    }));

    pc.set_remote_description(offer).await?;

    let video_track = Arc::new(TrackLocalStaticSample::new(
        RTCRtpCodecCapability {
            mime_type: MIME_TYPE_H264.to_owned(),
            clock_rate: 90_000,
            channels: 0,
            sdp_fmtp_line:
                "level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42e028"
                    .to_owned(),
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
    start_video_stream(
        session_control.clone(),
        video_track,
        pc.clone(),
        tokio::runtime::Handle::current(),
        input.clone(),
        video_cancel.clone(),
    );

    let answer = pc.create_answer(None).await?;
    pc.set_local_description(answer.clone()).await?;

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
        w.send(Message::Text(serde_json::to_string(&out)?)).await?;
    }

    if let Some(dash) = &dashboard {
        dash.write().await.record_session_start(peer_id);
    }

    let dashboard_for_state = dashboard.clone();
    let peer_id_for_state = peer_id.to_string();
    pc.on_peer_connection_state_change(Box::new(move |state: RTCPeerConnectionState| {
        let dash = dashboard_for_state.clone();
        let peer_id = peer_id_for_state.clone();
        Box::pin(async move {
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

    Ok(ActiveSession {
        peer_id: peer_id.to_string(),
        pc,
        video_cancel,
    })
}

/// Spawn the capture/encode/send thread once per session.
fn start_video_stream(
    session_control: Arc<StdMutex<SessionControl>>,
    video_track: Arc<TrackLocalStaticSample>,
    pc: Arc<RTCPeerConnection>,
    runtime: tokio::runtime::Handle,
    input: Arc<Mutex<InputHandler>>,
    video_cancel: Arc<AtomicBool>,
) {
    info!("Video track negotiated — starting capture stream");
    std::thread::spawn(move || {
        run_video_loop_with_restart(
            session_control,
            video_track,
            pc,
            runtime,
            input,
            video_cancel,
        );
    });
}

/// Run the video capture/send loop, automatically reinitialising the capturer
/// and restarting on transient errors while the peer connection is still live.
/// Errors are also pushed to the input channel as JSON so the mobile client
/// can surface a real reason instead of an indefinite "Waiting for desktop video…".
fn run_video_loop_with_restart(
    session_control: Arc<StdMutex<SessionControl>>,
    video_track: Arc<TrackLocalStaticSample>,
    pc: Arc<RTCPeerConnection>,
    runtime: tokio::runtime::Handle,
    input: Arc<Mutex<InputHandler>>,
    video_cancel: Arc<AtomicBool>,
) {
    let mut attempt: u32 = 0;
    loop {
        if video_cancel.load(Ordering::SeqCst) {
            debug!("Video loop cancelled (session replaced)");
            break;
        }

        match stream_video_loop(
            session_control.clone(),
            video_track.clone(),
            pc.clone(),
            runtime.clone(),
            video_cancel.clone(),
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

    session_control
        .lock()
        .unwrap()
        .capturer_mut()
        .release_capturer();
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

fn stream_video_loop(
    session_control: Arc<StdMutex<SessionControl>>,
    video_track: Arc<TrackLocalStaticSample>,
    pc: Arc<RTCPeerConnection>,
    runtime: tokio::runtime::Handle,
    video_cancel: Arc<AtomicBool>,
) -> Result<()> {
    if video_cancel.load(Ordering::SeqCst) {
        return Ok(());
    }

    {
        let mut guard = session_control.lock().unwrap();
        guard.capturer_mut().initialize()?;
    }

    let mut sent_first = false;
    let mut consecutive_capture_errors: u32 = 0;
    let mut encoder: Option<H264Encoder> = None;
    let mut encoder_shape: Option<(u32, u32, u32, u32, u32)> = None;
    const MAX_CONSECUTIVE_CAPTURE_ERRORS: u32 = 30;

    loop {
        if video_cancel.load(Ordering::SeqCst) {
            break;
        }

        if !matches!(pc.connection_state(), RTCPeerConnectionState::Connected) {
            if matches!(
                pc.connection_state(),
                RTCPeerConnectionState::Failed | RTCPeerConnectionState::Closed
            ) || video_cancel.load(Ordering::SeqCst)
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
            continue;
        }

        let (fps, bitrate_kbps, max_width) = {
            let guard = session_control.lock().unwrap();
            (
                guard.target_fps(),
                guard.bitrate_kbps(),
                guard.max_width(),
            )
        };
        let frame_delay = std::time::Duration::from_millis(1000 / fps as u64);

        {
            let mut guard = session_control.lock().unwrap();
            if !guard.capturer_mut().is_capturer_initialized() {
                if let Err(e) = guard.capturer_mut().initialize() {
                    warn!("Capturer reinitialize before capture failed: {e:#}");
                } else {
                    consecutive_capture_errors = 0;
                }
            }
        }

        let frame_result = session_control
            .lock()
            .unwrap()
            .capturer_mut()
            .capture_frame();
        match frame_result {
            Ok(Some(frame)) => {
                consecutive_capture_errors = 0;

                let shape = (frame.width, frame.height, fps, bitrate_kbps, max_width);
                if encoder_shape != Some(shape) {
                    encoder = Some(H264Encoder::start(
                        frame.width,
                        frame.height,
                        fps,
                        bitrate_kbps,
                        max_width,
                    )?);
                    encoder_shape = Some(shape);
                    info!(
                        "video encoder configured: {}x{} -> max {} wide @ {} fps, {} kbps",
                        frame.width, frame.height, max_width, fps, bitrate_kbps
                    );
                }

                let bgra = contiguous_bgra(&frame.data, frame.width, frame.height, frame.stride);
                if let Some(enc) = encoder.as_mut() {
                    enc.submit_bgra(&bgra)?;
                    while let Some(au) = enc.next_access_unit() {
                        let len = au.len();
                        let sample = Sample {
                            data: Bytes::from(au),
                            duration: std::time::Duration::from_secs_f64(1.0 / fps as f64),
                            ..Default::default()
                        };
                        runtime.block_on(async {
                            video_track.write_sample(&sample).await.map_err(anyhow::Error::from)
                        })?;
                        if !sent_first {
                            sent_first = true;
                            info!("video track: first sample written ({len} bytes)");
                        }
                    }
                }
            }
            Ok(None) => {
                if let Some(enc) = encoder.as_mut() {
                    while let Some(au) = enc.next_access_unit() {
                        let len = au.len();
                        let sample = Sample {
                            data: Bytes::from(au),
                            duration: std::time::Duration::from_secs_f64(1.0 / fps as f64),
                            ..Default::default()
                        };
                        runtime.block_on(async {
                            video_track.write_sample(&sample).await.map_err(anyhow::Error::from)
                        })?;
                        if !sent_first {
                            sent_first = true;
                            info!("video track: first sample written ({len} bytes)");
                        }
                    }
                }
            }
            Err(e) => {
                let err_msg = format!("{e:#}");
                if err_msg.contains("Capturer not initialized") {
                    if let Ok(mut guard) = session_control.lock() {
                        if let Err(init_err) = guard.capturer_mut().initialize() {
                            warn!("Capturer reinitialize after monitor switch failed: {init_err:#}");
                        } else {
                            consecutive_capture_errors = 0;
                        }
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    continue;
                }
                consecutive_capture_errors += 1;
                if consecutive_capture_errors == 1 || consecutive_capture_errors % 10 == 0 {
                    warn!(
                        "Capture frame failed ({} consecutive): {e}",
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
        }

        std::thread::sleep(frame_delay);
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
        ..Default::default()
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

//! Session orchestrator — signaling, WebRTC (host as answerer), capture, input

use anyhow::{Context, Result};
use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use tokio::sync::{Mutex, RwLock};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{debug, error, info, warn};
use url::Url;

use webrtc::api::interceptor_registry::register_default_interceptors;
use webrtc::api::media_engine::MediaEngine;
use webrtc::api::setting_engine::SettingEngine;
use webrtc::api::APIBuilder;
use webrtc::data_channel::data_channel_init::RTCDataChannelInit;
use webrtc::data_channel::data_channel_message::DataChannelMessage;
use webrtc::ice_transport::ice_candidate::{RTCIceCandidate, RTCIceCandidateInit};
use webrtc::ice_transport::ice_server::RTCIceServer;
use webrtc::interceptor::registry::Registry;
use webrtc::peer_connection::configuration::RTCConfiguration;
use webrtc::peer_connection::peer_connection_state::RTCPeerConnectionState;
use webrtc::peer_connection::sdp::session_description::RTCSessionDescription;
use webrtc::peer_connection::RTCPeerConnection;

use crate::capture::{CaptureConfig, CapturedFrame, ScreenCapturer};
use crate::config::Config;
use crate::dashboard::DashboardState;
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

    let api = APIBuilder::new()
        .with_media_engine(media_engine)
        .with_interceptor_registry(registry)
        .with_setting_engine(setting_engine)
        .build();

    let pc = Arc::new(
        api.new_peer_connection(RTCConfiguration {
            ice_servers: vec![RTCIceServer {
                urls: vec!["stun:stun.l.google.com:19302".to_string()],
                ..Default::default()
            }],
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
    let video_loop_started = Arc::new(AtomicBool::new(false));

    let session_control = Arc::new(StdMutex::new(SessionControl::new(ScreenCapturer::new(
        capture_config.clone(),
    )?)));
    {
        let mut handler = input.lock().await;
        handler.set_session_control(session_control.clone());
    }

    let input_for_dc = input.clone();
    let session_control_video = session_control.clone();
    let runtime = tokio::runtime::Handle::current();
    let pc_for_dc = pc.clone();
    let video_cancel_for_dc = video_cancel.clone();
    let video_loop_started_for_dc = video_loop_started.clone();
    pc.on_data_channel(Box::new(move |dc| {
        let label = dc.label().to_string();
        info!("Remote data channel received: {label}");
        let video_cancel_loop = video_cancel_for_dc.clone();
        let input_for_dc = input_for_dc.clone();
        let dc_for_reply = dc.clone();
        let session_control_video = session_control_video.clone();
        let pc_for_video = pc_for_dc.clone();
        let runtime = runtime.clone();
        let video_loop_started = video_loop_started_for_dc.clone();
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
            } else if label == "nexus-video" {
                // Legacy mobile clients created this channel in the offer; prefer the
                // host-created channel in the answer when both exist.
                start_video_stream(
                    &video_loop_started,
                    session_control_video,
                    dc,
                    pc_for_video,
                    runtime,
                    input_for_dc,
                    video_cancel_loop,
                );
            }
        })
    }));

    pc.set_remote_description(offer).await?;

    // Host sends video — create the channel in the answer SDP so mobile receives it
    // via onDataChannel as soon as the answer is applied (before in-band SCTP
    // negotiation for a second offerer-created channel can stall or miss the
    // 15s mobile ICE-disconnected reconnect window).
    let host_video_dc = pc
        .create_data_channel(
            "nexus-video",
            Some(RTCDataChannelInit {
                ordered: Some(true),
                ..Default::default()
            }),
        )
        .await
        .context("Failed to create nexus-video data channel")?;
    info!("Host nexus-video data channel created (answer SDP)");
    start_video_stream(
        &video_loop_started,
        session_control.clone(),
        host_video_dc,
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

/// Spawn the capture/send thread once per session (guards against duplicate
/// channels when legacy mobile clients also offer `nexus-video`).
fn start_video_stream(
    video_loop_started: &Arc<AtomicBool>,
    session_control: Arc<StdMutex<SessionControl>>,
    video_dc: Arc<webrtc::data_channel::RTCDataChannel>,
    pc: Arc<RTCPeerConnection>,
    runtime: tokio::runtime::Handle,
    input: Arc<Mutex<InputHandler>>,
    video_cancel: Arc<AtomicBool>,
) {
    if video_loop_started.swap(true, Ordering::SeqCst) {
        debug!("Video stream already started — ignoring duplicate nexus-video channel");
        return;
    }
    info!("Video channel negotiated — starting capture stream");
    std::thread::spawn(move || {
        run_video_loop_with_restart(
            session_control,
            video_dc,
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
    video_dc: Arc<webrtc::data_channel::RTCDataChannel>,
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
            video_dc.clone(),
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
    video_dc: Arc<webrtc::data_channel::RTCDataChannel>,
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
    let mut frame_id: u32 = 0;
    let mut logged_send_error_once = false;
    let mut last_sent: Option<std::time::Instant> = None;
    let mut last_frame: Option<CapturedFrame> = None;
    const MAX_CONSECUTIVE_CAPTURE_ERRORS: u32 = 30;
    // Force at least one frame per IDLE_REFRESH so the data channel keeps
    // generating SCTP traffic and ICE doesn't time out on a static screen.
    const IDLE_REFRESH: std::time::Duration = std::time::Duration::from_secs(2);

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

        if video_dc.ready_state()
            != webrtc::data_channel::data_channel_state::RTCDataChannelState::Open
        {
            std::thread::sleep(std::time::Duration::from_millis(50));
            continue;
        }

        let (fps, max_width, quality) = {
            let guard = session_control.lock().unwrap();
            (
                guard.target_fps(),
                guard.max_jpeg_width(),
                guard.jpeg_quality(),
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
                if let Ok(jpeg) = frame_to_jpeg(&frame, max_width, quality) {
                    frame_id = frame_id.wrapping_add(1);
                    let len = jpeg.len();
                    match send_jpeg_chunked(&video_dc, &runtime, &jpeg, frame_id) {
                        Ok(()) => {
                            last_sent = Some(std::time::Instant::now());
                            if !sent_first {
                                sent_first = true;
                                info!(
                                    "Video stream active — first frame sent ({len} bytes, {max_width}px max)"
                                );
                            }
                        }
                        Err(e) => {
                            if !logged_send_error_once {
                                logged_send_error_once = true;
                                warn!("Video frame send failed ({len} bytes): {e}");
                            }
                        }
                    }
                }
                last_frame = Some(frame);
            }
            Ok(None) => {
                // No new frame from DXGI (screen idle). If it's been too long
                // since we sent anything, resend the last known frame so the
                // data channel keeps emitting SCTP traffic — this prevents
                // ICE keepalive starvation when the desktop is static.
                let should_refresh = sent_first
                    && last_sent
                        .map(|t| t.elapsed() >= IDLE_REFRESH)
                        .unwrap_or(false);
                if should_refresh {
                    if let Some(frame) = last_frame.as_ref() {
                        if let Ok(jpeg) = frame_to_jpeg(frame, max_width, quality) {
                            frame_id = frame_id.wrapping_add(1);
                            if send_jpeg_chunked(&video_dc, &runtime, &jpeg, frame_id).is_ok() {
                                last_sent = Some(std::time::Instant::now());
                            }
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

/// 16-byte header + payload — keeps each binary message comfortably under any
/// real-world SCTP `max-message-size` (browsers / mobile WebRTC stacks
/// negotiate anywhere from 16 KB to 256 KB; 14 KB payload is universally safe).
const NXVJ_MAGIC: &[u8; 4] = b"NXVJ";
const NXVJ_CHUNK_PAYLOAD: usize = 14 * 1024;

/// Split a JPEG frame into NXVJ-framed binary chunks and send them all over
/// the video data channel in a single `block_on` (one async task that awaits
/// each chunk sequentially). The mobile client reassembles by `frame_id`.
fn send_jpeg_chunked(
    video_dc: &Arc<webrtc::data_channel::RTCDataChannel>,
    runtime: &tokio::runtime::Handle,
    jpeg: &[u8],
    frame_id: u32,
) -> Result<()> {
    let total = jpeg.len().div_ceil(NXVJ_CHUNK_PAYLOAD).max(1);
    if total > u16::MAX as usize {
        anyhow::bail!("JPEG too large to chunk ({} bytes)", jpeg.len());
    }
    let total_u16 = total as u16;

    let mut chunk_bufs: Vec<Bytes> = Vec::with_capacity(total);
    for (i, chunk) in jpeg.chunks(NXVJ_CHUNK_PAYLOAD).enumerate() {
        let mut buf = Vec::with_capacity(16 + chunk.len());
        buf.extend_from_slice(NXVJ_MAGIC);
        buf.extend_from_slice(&frame_id.to_be_bytes());
        buf.extend_from_slice(&(i as u16).to_be_bytes());
        buf.extend_from_slice(&total_u16.to_be_bytes());
        buf.extend_from_slice(&(chunk.len() as u32).to_be_bytes());
        buf.extend_from_slice(chunk);
        chunk_bufs.push(Bytes::from(buf));
    }

    let dc = video_dc.clone();
    // Cap how long one frame may block the (single-threaded) video loop. The
    // chunks are driven with `block_on`, so a stalled SCTP send — a congested
    // path or a full send buffer — would otherwise hang the capture thread
    // indefinitely, freezing video with no way to recover. On timeout we drop
    // this frame and return an error; the caller logs it and moves on to the
    // next capture, and the connection-state checks still tear things down if
    // the peer is genuinely gone.
    const SEND_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);
    runtime.block_on(async move {
        match tokio::time::timeout(SEND_TIMEOUT, async {
            for buf in chunk_bufs {
                dc.send(&buf).await?;
            }
            Ok::<(), webrtc::Error>(())
        })
        .await
        {
            Ok(inner) => inner.map_err(anyhow::Error::from),
            Err(_elapsed) => Err(anyhow::anyhow!(
                "video frame send timed out after {SEND_TIMEOUT:?}"
            )),
        }
    })?;
    Ok(())
}

fn frame_to_jpeg(frame: &CapturedFrame, max_width: u32, quality: u8) -> Result<Vec<u8>> {
    use jpeg_encoder::{ColorType, Encoder};

    let scale = if frame.width > max_width {
        max_width as f32 / frame.width as f32
    } else {
        1.0
    };
    let out_w = ((frame.width as f32) * scale).max(1.0) as u16;
    let out_h = ((frame.height as f32) * scale).max(1.0) as u16;
    let rgb = frame.to_rgb();
    let mut scaled = vec![0u8; out_w as usize * out_h as usize * 3];

    for y in 0..out_h as u32 {
        for x in 0..out_w as u32 {
            let src_x = ((x as f32 / scale) as u32).min(frame.width.saturating_sub(1));
            let src_y = ((y as f32 / scale) as u32).min(frame.height.saturating_sub(1));
            let src_i = ((src_y * frame.width + src_x) * 3) as usize;
            let dst_i = ((y * out_w as u32 + x) * 3) as usize;
            if src_i + 2 < rgb.len() && dst_i + 2 < scaled.len() {
                scaled[dst_i..dst_i + 3].copy_from_slice(&rgb[src_i..src_i + 3]);
            }
        }
    }

    let mut jpeg = Vec::new();
    Encoder::new(&mut jpeg, quality.clamp(40, 95)).encode(&scaled, out_w, out_h, ColorType::Rgb)?;
    Ok(jpeg)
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

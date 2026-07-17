//! Low-latency H.264 encoder backed by ffmpeg.

use anyhow::{Context, Result};
use std::env;
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::thread::{self, JoinHandle};
use tracing::{debug, info, warn};

const FRAME_QUEUE: usize = 1;
const AU_QUEUE: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VideoCodec {
    H264,
    Vp8,
}

impl VideoCodec {
    pub fn from_env() -> Self {
        match env::var("NEXUS_VIDEO_CODEC")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "vp8" => Self::Vp8,
            _ => Self::H264,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::H264 => "h264",
            Self::Vp8 => "vp8",
        }
    }
}

pub enum VideoEncoder {
    H264(H264Encoder),
    Vp8(Vp8Encoder),
}

impl VideoEncoder {
    pub fn start(
        codec: VideoCodec,
        width: u32,
        height: u32,
        fps: u32,
        bitrate_kbps: u32,
        max_width: u32,
    ) -> Result<Self> {
        match codec {
            VideoCodec::H264 => {
                H264Encoder::start(width, height, fps, bitrate_kbps, max_width).map(Self::H264)
            }
            VideoCodec::Vp8 => {
                Vp8Encoder::start(width, height, fps, bitrate_kbps, max_width).map(Self::Vp8)
            }
        }
    }

    pub fn submit_bgra(&mut self, bgra: &[u8]) -> Result<bool> {
        match self {
            Self::H264(encoder) => encoder.submit_bgra(bgra),
            Self::Vp8(encoder) => encoder.submit_bgra(bgra),
        }
    }

    pub fn next_sample(&mut self) -> Option<Vec<u8>> {
        match self {
            Self::H264(encoder) => encoder.next_access_unit(),
            Self::Vp8(encoder) => encoder.next_frame(),
        }
    }
}

pub struct H264Encoder {
    child: Child,
    frame_tx: Option<SyncSender<Vec<u8>>>,
    au_rx: Receiver<Vec<u8>>,
    input_frame_bytes: usize,
    writer: Option<JoinHandle<()>>,
    reader: Option<JoinHandle<()>>,
    stderr_reader: Option<JoinHandle<()>>,
}

impl H264Encoder {
    pub fn selected_encoder_name() -> String {
        choose_encoder()
    }

    /// Auto-detect encoder, spawn ffmpeg.
    pub fn start(
        width: u32,
        height: u32,
        fps: u32,
        bitrate_kbps: u32,
        max_width: u32,
    ) -> Result<Self> {
        let chosen = choose_encoder();
        info!("ffmpeg encoder: {chosen}");

        let fps = fps.clamp(1, 120);
        let bitrate_kbps = bitrate_kbps.max(500);
        let bufsize = (bitrate_kbps / 2).max(250);
        let _ = max_width;
        let input_frame_bytes = expected_bgra_len(width, height)?;
        let args = h264_ffmpeg_args(&chosen, width, height, fps, bitrate_kbps, bufsize);

        let mut child = spawn_ffmpeg(&args)?;

        let mut stdin = child.stdin.take().context("ffmpeg stdin unavailable")?;
        let mut stdout = child.stdout.take().context("ffmpeg stdout unavailable")?;
        let stderr = child.stderr.take().context("ffmpeg stderr unavailable")?;

        let (frame_tx, frame_rx) = mpsc::sync_channel::<Vec<u8>>(FRAME_QUEUE);
        let (au_tx, au_rx) = mpsc::sync_channel::<Vec<u8>>(AU_QUEUE);

        let writer = thread::spawn(move || {
            while let Ok(frame) = frame_rx.recv() {
                if frame.len() != input_frame_bytes {
                    warn!(
                        "ffmpeg stdin frame rejected: got={} expected={}",
                        frame.len(),
                        input_frame_bytes
                    );
                    continue;
                }
                if let Err(e) = stdin.write_all(&frame) {
                    warn!("ffmpeg stdin write failed: {e}");
                    break;
                }
            }
        });

        let reader = thread::spawn(move || {
            let mut pending = Vec::with_capacity(256 * 1024);
            let mut current_au = Vec::with_capacity(256 * 1024);
            let mut scratch = [0u8; 32 * 1024];
            let mut sample_seq = 0u64;

            loop {
                match stdout.read(&mut scratch) {
                    Ok(0) => break,
                    Ok(n) => {
                        pending.extend_from_slice(&scratch[..n]);
                        drain_annex_b(&mut pending, &mut current_au, &au_tx, &mut sample_seq);
                    }
                    Err(e) => {
                        warn!("ffmpeg stdout read failed: {e}");
                        break;
                    }
                }
            }

            drain_last_annex_b(&mut pending, &mut current_au, &au_tx, &mut sample_seq);
            if !current_au.is_empty() {
                log_h264_sample(sample_seq, &current_au, 0);
                let _ = au_tx.try_send(current_au);
            }
        });

        let stderr_reader = drain_ffmpeg_stderr(stderr);

        Ok(Self {
            child,
            frame_tx: Some(frame_tx),
            au_rx,
            input_frame_bytes,
            writer: Some(writer),
            reader: Some(reader),
            stderr_reader: Some(stderr_reader),
        })
    }

    /// Feed one exact tightly packed raw BGRA frame to ffmpeg stdin.
    pub fn submit_bgra(&mut self, bgra: &[u8]) -> Result<bool> {
        anyhow::ensure!(
            bgra.len() == self.input_frame_bytes,
            "ffmpeg stdin frame size mismatch: got={} expected={}",
            bgra.len(),
            self.input_frame_bytes
        );
        let Some(frame_tx) = &self.frame_tx else {
            anyhow::bail!("ffmpeg input thread disconnected");
        };
        match frame_tx.try_send(bgra.to_vec()) {
            Ok(()) => Ok(true),
            Err(TrySendError::Full(_)) => {
                debug!("dropping stale raw frame; ffmpeg input queue is full");
                Ok(false)
            }
            Err(TrySendError::Disconnected(_)) => {
                anyhow::bail!("ffmpeg input thread disconnected")
            }
        }
    }

    /// Receive the next complete H.264 access unit (Annex-B).
    pub fn next_access_unit(&mut self) -> Option<Vec<u8>> {
        self.au_rx.try_recv().ok()
    }
}

fn h264_ffmpeg_args(
    chosen: &str,
    width: u32,
    height: u32,
    fps: u32,
    bitrate_kbps: u32,
    bufsize: u32,
) -> Vec<String> {
    let mut args = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "warning".to_string(),
        "-f".to_string(),
        "rawvideo".to_string(),
        "-pix_fmt".to_string(),
        "bgra".to_string(),
        "-s:v".to_string(),
        format!("{width}x{height}"),
        "-r".to_string(),
        fps.to_string(),
        "-i".to_string(),
        "pipe:0".to_string(),
        "-an".to_string(),
    ];

    match chosen {
        "h264_videotoolbox" => args.extend(videotoolbox_args(fps, bitrate_kbps, bufsize)),
        "h264_nvenc" => args.extend([
            "-c:v".into(),
            "h264_nvenc".into(),
            "-preset".into(),
            "p1".into(),
            "-tune".into(),
            "ll".into(),
            "-profile:v".into(),
            "baseline".into(),
            "-level".into(),
            "4.0".into(),
            "-bf".into(),
            "0".into(),
            "-g".into(),
            fps.to_string(),
            "-rc".into(),
            "cbr".into(),
            "-b:v".into(),
            format!("{bitrate_kbps}k"),
            "-maxrate".into(),
            format!("{bitrate_kbps}k"),
            "-bufsize".into(),
            format!("{bufsize}k"),
            "-aud".into(),
            "1".into(),
        ]),
        "h264_qsv" => args.extend([
            "-c:v".into(),
            "h264_qsv".into(),
            "-preset".into(),
            "veryfast".into(),
            "-profile:v".into(),
            "baseline".into(),
            "-level".into(),
            "4.0".into(),
            "-bf".into(),
            "0".into(),
            "-g".into(),
            fps.to_string(),
            "-b:v".into(),
            format!("{bitrate_kbps}k"),
            "-maxrate".into(),
            format!("{bitrate_kbps}k"),
            "-bufsize".into(),
            format!("{bufsize}k"),
        ]),
        "h264_amf" => args.extend([
            "-c:v".into(),
            "h264_amf".into(),
            "-quality".into(),
            "speed".into(),
            "-profile:v".into(),
            "baseline".into(),
            "-level".into(),
            "4.0".into(),
            "-bf".into(),
            "0".into(),
            "-g".into(),
            fps.to_string(),
            "-rc".into(),
            "cbr".into(),
            "-b:v".into(),
            format!("{bitrate_kbps}k"),
            "-maxrate".into(),
            format!("{bitrate_kbps}k"),
            "-bufsize".into(),
            format!("{bufsize}k"),
        ]),
        _ => args.extend([
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "ultrafast".into(),
            "-tune".into(),
            "zerolatency".into(),
            "-profile:v".into(),
            "baseline".into(),
            "-level".into(),
            "4.0".into(),
            "-bf".into(),
            "0".into(),
            "-g".into(),
            fps.to_string(),
            "-b:v".into(),
            format!("{bitrate_kbps}k"),
            "-maxrate".into(),
            format!("{bitrate_kbps}k"),
            "-bufsize".into(),
            format!("{bufsize}k"),
            "-x264-params".into(),
            "aud=1".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
        ]),
    }

    args.extend([
        "-bsf:v".into(),
        "h264_metadata=aud=insert".into(),
        "-f".into(),
        "h264".into(),
        "pipe:1".into(),
    ]);
    args
}

fn expected_bgra_len(width: u32, height: u32) -> Result<usize> {
    let pixels = (width as usize)
        .checked_mul(height as usize)
        .context("BGRA frame pixel count overflow")?;
    pixels
        .checked_mul(4)
        .context("BGRA frame byte count overflow")
}

fn spawn_ffmpeg(args: &[String]) -> Result<Child> {
    Command::new("ffmpeg")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("failed to spawn ffmpeg; install ffmpeg and ensure it is on PATH")
}

fn drain_ffmpeg_stderr(mut stderr: impl Read + Send + 'static) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut scratch = [0u8; 8 * 1024];
        loop {
            match stderr.read(&mut scratch) {
                Ok(0) => break,
                Ok(n) => {
                    let text = String::from_utf8_lossy(&scratch[..n]);
                    for line in text.lines().filter(|line| !line.trim().is_empty()) {
                        debug!("ffmpeg stderr: {line}");
                    }
                }
                Err(e) => {
                    warn!("ffmpeg stderr read failed: {e}");
                    break;
                }
            }
        }
    })
}

fn videotoolbox_args(fps: u32, bitrate_kbps: u32, bufsize: u32) -> Vec<String> {
    let gpu_performance = env_bool("NEXUS_GPU_PERFORMANCE_MODE", true);
    let allow_sw = env_bool("NEXUS_VIDEOTOOLBOX_ALLOW_SW", !gpu_performance);
    videotoolbox_args_with_mode(fps, bitrate_kbps, bufsize, gpu_performance, allow_sw)
}

fn encoder_output_dimensions(width: u32, height: u32, max_width: u32) -> (u32, u32) {
    if width == 0 || height == 0 {
        return (2, 2);
    }

    let output_width = even_dimension(width.min(max_width.clamp(320, 2560)));
    if width <= output_width {
        return (even_dimension(width), even_dimension(height));
    }

    let scaled_height = ((height as u64 * output_width as u64) / width as u64).max(2) as u32;
    (output_width, even_dimension(scaled_height))
}

fn encoder_scale_filter(
    output_width: u32,
    output_height: u32,
    use_videotoolbox_scale: bool,
) -> String {
    if use_videotoolbox_scale {
        format!("format=nv12,hwupload,scale_vt=w={output_width}:h={output_height}")
    } else {
        format!("scale={output_width}:{output_height}:flags=fast_bilinear")
    }
}

fn even_dimension(value: u32) -> u32 {
    value.saturating_sub(value % 2).max(2)
}

fn videotoolbox_args_with_mode(
    fps: u32,
    bitrate_kbps: u32,
    bufsize: u32,
    _gpu_performance: bool,
    allow_sw: bool,
) -> Vec<String> {
    vec![
        "-c:v".into(),
        "h264_videotoolbox".into(),
        "-profile:v".into(),
        "baseline".into(),
        "-realtime".into(),
        "1".into(),
        "-constant_bit_rate".into(),
        "1".into(),
        "-b:v".into(),
        format!("{bitrate_kbps}k"),
        "-maxrate".into(),
        format!("{bitrate_kbps}k"),
        "-bufsize".into(),
        format!("{bufsize}k"),
        "-g".into(),
        fps.to_string(),
        "-keyint_min".into(),
        fps.to_string(),
        "-bf".into(),
        "0".into(),
        "-allow_sw".into(),
        if allow_sw { "1" } else { "0" }.into(),
    ]
}

fn env_bool(name: &str, default: bool) -> bool {
    match env::var(name) {
        Ok(value) => matches!(
            value.to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "y" | "on"
        ),
        Err(_) => default,
    }
}

pub fn probe_ffmpeg_encoder() -> Result<String> {
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-encoders"])
        .output()
        .context("failed to run ffmpeg -encoders; install ffmpeg and ensure it is on PATH")?;
    let encoders = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let Some(chosen) = encoder_preferences()
        .iter()
        .find(|name| encoders.contains(**name))
    else {
        anyhow::bail!("ffmpeg has no supported H.264 encoder");
    };

    info!("ffmpeg encoder: {chosen}");
    Ok((*chosen).to_string())
}

pub struct Vp8Encoder {
    child: Child,
    frame_tx: Option<SyncSender<Vec<u8>>>,
    frame_rx: Receiver<Vec<u8>>,
    input_frame_bytes: usize,
    writer: Option<JoinHandle<()>>,
    reader: Option<JoinHandle<()>>,
    stderr_reader: Option<JoinHandle<()>>,
}

impl Vp8Encoder {
    pub fn start(
        width: u32,
        height: u32,
        fps: u32,
        bitrate_kbps: u32,
        max_width: u32,
    ) -> Result<Self> {
        let fps = fps.clamp(1, 120);
        let bitrate_kbps = bitrate_kbps.max(500);
        let bufsize = (bitrate_kbps / 2).max(250);
        let _ = max_width;
        let input_frame_bytes = expected_bgra_len(width, height)?;

        let args = vec![
            "-hide_banner".to_string(),
            "-loglevel".to_string(),
            "warning".to_string(),
            "-f".to_string(),
            "rawvideo".to_string(),
            "-pix_fmt".to_string(),
            "bgra".to_string(),
            "-s:v".to_string(),
            format!("{width}x{height}"),
            "-r".to_string(),
            fps.to_string(),
            "-i".to_string(),
            "pipe:0".to_string(),
            "-c:v".to_string(),
            "libvpx".to_string(),
            "-deadline".to_string(),
            "realtime".to_string(),
            "-cpu-used".to_string(),
            "8".to_string(),
            "-lag-in-frames".to_string(),
            "0".to_string(),
            "-auto-alt-ref".to_string(),
            "0".to_string(),
            "-error-resilient".to_string(),
            "1".to_string(),
            "-g".to_string(),
            fps.to_string(),
            "-b:v".to_string(),
            format!("{bitrate_kbps}k"),
            "-maxrate".to_string(),
            format!("{bitrate_kbps}k"),
            "-bufsize".to_string(),
            format!("{bufsize}k"),
            "-f".to_string(),
            "ivf".to_string(),
            "pipe:1".to_string(),
        ];

        info!("ffmpeg encoder: libvpx-vp8");
        let mut child = spawn_ffmpeg(&args)?;

        let mut stdin = child.stdin.take().context("ffmpeg stdin unavailable")?;
        let mut stdout = child.stdout.take().context("ffmpeg stdout unavailable")?;
        let stderr = child.stderr.take().context("ffmpeg stderr unavailable")?;

        let (frame_tx, input_rx) = mpsc::sync_channel::<Vec<u8>>(FRAME_QUEUE);
        let (sample_tx, frame_rx) = mpsc::sync_channel::<Vec<u8>>(AU_QUEUE);

        let writer = thread::spawn(move || {
            while let Ok(frame) = input_rx.recv() {
                if frame.len() != input_frame_bytes {
                    warn!(
                        "ffmpeg stdin frame rejected: got={} expected={}",
                        frame.len(),
                        input_frame_bytes
                    );
                    continue;
                }
                if let Err(e) = stdin.write_all(&frame) {
                    warn!("ffmpeg stdin write failed: {e}");
                    break;
                }
            }
        });

        let reader = thread::spawn(move || {
            let mut pending = Vec::with_capacity(256 * 1024);
            let mut ivf_header_read = false;
            let mut scratch = [0u8; 32 * 1024];

            loop {
                match stdout.read(&mut scratch) {
                    Ok(0) => break,
                    Ok(n) => {
                        pending.extend_from_slice(&scratch[..n]);
                        drain_ivf_frames(&mut pending, &mut ivf_header_read, &sample_tx);
                    }
                    Err(e) => {
                        warn!("ffmpeg stdout read failed: {e}");
                        break;
                    }
                }
            }
        });
        let stderr_reader = drain_ffmpeg_stderr(stderr);

        Ok(Self {
            child,
            frame_tx: Some(frame_tx),
            frame_rx,
            input_frame_bytes,
            writer: Some(writer),
            reader: Some(reader),
            stderr_reader: Some(stderr_reader),
        })
    }

    pub fn submit_bgra(&mut self, bgra: &[u8]) -> Result<bool> {
        anyhow::ensure!(
            bgra.len() == self.input_frame_bytes,
            "ffmpeg stdin frame size mismatch: got={} expected={}",
            bgra.len(),
            self.input_frame_bytes
        );
        let Some(frame_tx) = &self.frame_tx else {
            anyhow::bail!("ffmpeg input thread disconnected");
        };
        match frame_tx.try_send(bgra.to_vec()) {
            Ok(()) => Ok(true),
            Err(TrySendError::Full(_)) => {
                debug!("dropping stale raw frame; ffmpeg input queue is full");
                Ok(false)
            }
            Err(TrySendError::Disconnected(_)) => {
                anyhow::bail!("ffmpeg input thread disconnected")
            }
        }
    }

    pub fn next_frame(&mut self) -> Option<Vec<u8>> {
        self.frame_rx.try_recv().ok()
    }
}

impl Drop for Vp8Encoder {
    fn drop(&mut self) {
        let _ = self.frame_tx.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
        if let Some(stderr_reader) = self.stderr_reader.take() {
            let _ = stderr_reader.join();
        }
    }
}

impl Drop for H264Encoder {
    fn drop(&mut self) {
        let _ = self.frame_tx.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
        if let Some(stderr_reader) = self.stderr_reader.take() {
            let _ = stderr_reader.join();
        }
    }
}

fn choose_encoder() -> String {
    let encoders = Command::new("ffmpeg")
        .args(["-hide_banner", "-encoders"])
        .output()
        .ok()
        .map(|output| {
            let mut text = String::from_utf8_lossy(&output.stdout).to_string();
            text.push_str(&String::from_utf8_lossy(&output.stderr));
            text
        })
        .unwrap_or_default();

    encoder_preferences()
        .iter()
        .find(|name| encoders.contains(**name))
        .unwrap_or(&"libx264")
        .to_string()
}

#[cfg(target_os = "macos")]
fn encoder_preferences() -> &'static [&'static str] {
    &["h264_videotoolbox", "libx264"]
}

#[cfg(not(target_os = "macos"))]
fn encoder_preferences() -> &'static [&'static str] {
    &["h264_nvenc", "h264_qsv", "h264_amf", "libx264"]
}

fn drain_annex_b(
    pending: &mut Vec<u8>,
    current_au: &mut Vec<u8>,
    au_tx: &SyncSender<Vec<u8>>,
    sample_seq: &mut u64,
) {
    loop {
        let Some((first, first_len)) = find_start_code(pending, 0) else {
            let keep = pending.len().min(3);
            let tail = pending[pending.len().saturating_sub(keep)..].to_vec();
            pending.clear();
            pending.extend_from_slice(&tail);
            return;
        };
        if first > 0 {
            pending.drain(..first);
        }

        let next_search = first_len;
        let Some((second, _)) = find_start_code(pending, next_search) else {
            return;
        };

        let nal = pending[..second].to_vec();
        pending.drain(..second);
        push_nal(nal, current_au, au_tx, sample_seq);
    }
}

fn drain_last_annex_b(
    pending: &mut Vec<u8>,
    current_au: &mut Vec<u8>,
    au_tx: &SyncSender<Vec<u8>>,
    sample_seq: &mut u64,
) {
    if let Some((first, _)) = find_start_code(pending, 0) {
        if first > 0 {
            pending.drain(..first);
        }
        if !pending.is_empty() {
            push_nal(std::mem::take(pending), current_au, au_tx, sample_seq);
        }
    }
}

fn push_nal(
    nal: Vec<u8>,
    current_au: &mut Vec<u8>,
    au_tx: &SyncSender<Vec<u8>>,
    sample_seq: &mut u64,
) {
    let Some(header_index) = nal_header_index(&nal) else {
        return;
    };
    let nal_type = nal[header_index] & 0x1f;
    let starts_new_au = nal_type == 9
        || ((nal_type == 7 || nal_type == 5) && has_vcl(current_au) && !has_aud(current_au));
    if starts_new_au && !current_au.is_empty() {
        let completed = std::mem::replace(current_au, nal);
        log_h264_sample(*sample_seq, &completed, 0);
        *sample_seq += 1;
        let _ = au_tx.try_send(completed);
    } else {
        current_au.extend_from_slice(&nal);
    }
}

fn log_h264_sample(seq: u64, sample: &[u8], queue_depth: usize) {
    debug!(
        "h264 parser: sample seq={} bytes={} keyframe={} nal_count={} queue_depth={}",
        seq,
        sample.len(),
        has_nal_type(sample, |nal_type| nal_type == 5),
        nal_count(sample),
        queue_depth
    );
}

fn nal_count(au: &[u8]) -> usize {
    let mut count = 0;
    let mut from = 0;
    while let Some((index, len)) = find_start_code(au, from) {
        let header = index + len;
        if header < au.len() {
            count += 1;
        }
        from = header.saturating_add(1);
    }
    count
}

fn has_aud(au: &[u8]) -> bool {
    has_nal_type(au, |nal_type| nal_type == 9)
}

fn has_vcl(au: &[u8]) -> bool {
    has_nal_type(au, |nal_type| (1..=5).contains(&nal_type))
}

fn has_nal_type(au: &[u8], matches: impl Fn(u8) -> bool) -> bool {
    let mut from = 0;
    while let Some((index, len)) = find_start_code(au, from) {
        let header = index + len;
        if header < au.len() && matches(au[header] & 0x1f) {
            return true;
        }
        from = header.saturating_add(1);
    }
    false
}

fn nal_header_index(nal: &[u8]) -> Option<usize> {
    if nal.starts_with(&[0, 0, 0, 1]) && nal.len() > 4 {
        Some(4)
    } else if nal.starts_with(&[0, 0, 1]) && nal.len() > 3 {
        Some(3)
    } else {
        None
    }
}

fn find_start_code(buf: &[u8], from: usize) -> Option<(usize, usize)> {
    let mut i = from;
    while i + 3 <= buf.len() {
        if i + 4 <= buf.len() && buf[i..i + 4] == [0, 0, 0, 1] {
            return Some((i, 4));
        }
        if buf[i..i + 3] == [0, 0, 1] {
            return Some((i, 3));
        }
        i += 1;
    }
    None
}

fn drain_ivf_frames(
    pending: &mut Vec<u8>,
    ivf_header_read: &mut bool,
    sample_tx: &SyncSender<Vec<u8>>,
) {
    if !*ivf_header_read {
        if pending.len() < 32 {
            return;
        }
        pending.drain(..32);
        *ivf_header_read = true;
    }

    loop {
        if pending.len() < 12 {
            return;
        }

        let frame_len =
            u32::from_le_bytes([pending[0], pending[1], pending[2], pending[3]]) as usize;
        if pending.len() < 12 + frame_len {
            return;
        }

        let frame = pending[12..12 + frame_len].to_vec();
        pending.drain(..12 + frame_len);
        let _ = sample_tx.try_send(frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option_value<'a>(args: &'a [String], option: &str) -> Option<&'a str> {
        args.windows(2)
            .find(|pair| pair[0] == option)
            .map(|pair| pair[1].as_str())
    }

    #[test]
    fn videotoolbox_gpu_performance_mode_forces_hardware_speed() {
        let args = videotoolbox_args_with_mode(60, 8_000, 4_000, true, false);

        assert_eq!(option_value(&args, "-c:v"), Some("h264_videotoolbox"));
        assert_eq!(option_value(&args, "-realtime"), Some("1"));
        assert_eq!(option_value(&args, "-constant_bit_rate"), Some("1"));
        assert_eq!(option_value(&args, "-allow_sw"), Some("0"));
    }

    #[test]
    fn encoder_output_dimensions_preserve_even_aspect_ratio() {
        assert_eq!(encoder_output_dimensions(2560, 1440, 960), (960, 540));
        assert_eq!(encoder_output_dimensions(1920, 1080, 1280), (1280, 720));
        assert_eq!(encoder_output_dimensions(801, 601, 1280), (800, 600));
        assert_eq!(encoder_output_dimensions(0, 0, 960), (2, 2));
    }

    #[test]
    fn videotoolbox_scale_filter_uses_hardware_upload_chain() {
        assert_eq!(
            encoder_scale_filter(960, 540, true),
            "format=nv12,hwupload,scale_vt=w=960:h=540"
        );
        assert_eq!(
            encoder_scale_filter(960, 540, false),
            "scale=960:540:flags=fast_bilinear"
        );
    }

    #[test]
    fn h264_rawvideo_args_match_normalized_input_dimensions() {
        let args = h264_ffmpeg_args("h264_videotoolbox", 960, 540, 60, 8_000, 4_000);

        assert_eq!(option_value(&args, "-f"), Some("rawvideo"));
        assert_eq!(option_value(&args, "-pix_fmt"), Some("bgra"));
        assert_eq!(option_value(&args, "-s:v"), Some("960x540"));
        assert_eq!(option_value(&args, "-r"), Some("60"));
        assert!(args.windows(2).any(|pair| pair == ["-i", "pipe:0"]));
        assert!(!args.iter().any(|arg| arg == "-re"));
        assert!(!args.iter().any(|arg| arg == "-vf"));
    }

    #[test]
    fn h264_parser_handles_start_codes_split_across_stdout_chunks() {
        let chunks = vec![
            vec![0x00, 0x00],
            vec![0x00, 0x01, 0x67],
            vec![0x11, 0x22, 0x00],
            vec![0x00, 0x00],
            vec![0x01, 0x68, 0x33],
            vec![0x00, 0x00, 0x00, 0x01, 0x65, 0x44, 0x55],
        ];
        let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(8);
        let mut pending = Vec::new();
        let mut current_au = Vec::new();
        let mut seq = 0;

        for chunk in chunks {
            pending.extend_from_slice(&chunk);
            drain_annex_b(&mut pending, &mut current_au, &tx, &mut seq);
        }
        drain_last_annex_b(&mut pending, &mut current_au, &tx, &mut seq);
        if !current_au.is_empty() {
            tx.try_send(current_au).unwrap();
        }

        let samples: Vec<Vec<u8>> = rx.try_iter().collect();
        assert!(!samples.is_empty());
        assert!(samples
            .iter()
            .any(|s| has_nal_type(s, |nal_type| nal_type == 5)));
    }
}

//! Low-latency H.264 encoder backed by ffmpeg.

use anyhow::{Context, Result};
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::thread::{self, JoinHandle};
use tracing::{debug, info, warn};

const FRAME_QUEUE: usize = 2;
const AU_QUEUE: usize = 8;

pub struct H264Encoder {
    child: Child,
    frame_tx: Option<SyncSender<Vec<u8>>>,
    au_rx: Receiver<Vec<u8>>,
    writer: Option<JoinHandle<()>>,
    reader: Option<JoinHandle<()>>,
}

impl H264Encoder {
    /// Auto-detect encoder (nvenc->qsv->amf->libx264), spawn ffmpeg.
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
        let max_width = max_width.clamp(320, 2560);

        let mut args = vec![
            "-hide_banner".to_string(),
            "-loglevel".to_string(),
            "warning".to_string(),
            "-f".to_string(),
            "rawvideo".to_string(),
            "-pixel_format".to_string(),
            "bgra".to_string(),
            "-video_size".to_string(),
            format!("{width}x{height}"),
            "-framerate".to_string(),
            fps.to_string(),
            "-i".to_string(),
            "-".to_string(),
            "-vf".to_string(),
            format!("scale={max_width}:-2:flags=fast_bilinear"),
        ];

        match chosen.as_str() {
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
            "-".into(),
        ]);

        let mut child = Command::new("ffmpeg")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .context("failed to spawn ffmpeg; install ffmpeg and ensure it is on PATH")?;

        let mut stdin = child.stdin.take().context("ffmpeg stdin unavailable")?;
        let mut stdout = child.stdout.take().context("ffmpeg stdout unavailable")?;

        let (frame_tx, frame_rx) = mpsc::sync_channel::<Vec<u8>>(FRAME_QUEUE);
        let (au_tx, au_rx) = mpsc::sync_channel::<Vec<u8>>(AU_QUEUE);

        let writer = thread::spawn(move || {
            while let Ok(frame) = frame_rx.recv() {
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

            loop {
                match stdout.read(&mut scratch) {
                    Ok(0) => break,
                    Ok(n) => {
                        pending.extend_from_slice(&scratch[..n]);
                        drain_annex_b(&mut pending, &mut current_au, &au_tx);
                    }
                    Err(e) => {
                        warn!("ffmpeg stdout read failed: {e}");
                        break;
                    }
                }
            }

            drain_last_annex_b(&mut pending, &mut current_au, &au_tx);
            if !current_au.is_empty() {
                let _ = au_tx.try_send(current_au);
            }
        });

        Ok(Self {
            child,
            frame_tx: Some(frame_tx),
            au_rx,
            writer: Some(writer),
            reader: Some(reader),
        })
    }

    /// Feed one raw BGRA frame to ffmpeg stdin.
    pub fn submit_bgra(&mut self, bgra: &[u8]) -> Result<()> {
        let Some(frame_tx) = &self.frame_tx else {
            anyhow::bail!("ffmpeg input thread disconnected");
        };
        match frame_tx.try_send(bgra.to_vec()) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => {
                debug!("dropping stale raw frame; ffmpeg input queue is full");
                Ok(())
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

    ["h264_nvenc", "h264_qsv", "h264_amf", "libx264"]
        .iter()
        .find(|name| encoders.contains(**name))
        .unwrap_or(&"libx264")
        .to_string()
}

fn drain_annex_b(pending: &mut Vec<u8>, current_au: &mut Vec<u8>, au_tx: &SyncSender<Vec<u8>>) {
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
        push_nal(nal, current_au, au_tx);
    }
}

fn drain_last_annex_b(
    pending: &mut Vec<u8>,
    current_au: &mut Vec<u8>,
    au_tx: &SyncSender<Vec<u8>>,
) {
    if let Some((first, _)) = find_start_code(pending, 0) {
        if first > 0 {
            pending.drain(..first);
        }
        if !pending.is_empty() {
            push_nal(std::mem::take(pending), current_au, au_tx);
        }
    }
}

fn push_nal(nal: Vec<u8>, current_au: &mut Vec<u8>, au_tx: &SyncSender<Vec<u8>>) {
    let Some(header_index) = nal_header_index(&nal) else {
        return;
    };
    let nal_type = nal[header_index] & 0x1f;
    if nal_type == 9 && !current_au.is_empty() {
        let completed = std::mem::replace(current_au, nal);
        let _ = au_tx.try_send(completed);
    } else {
        current_au.extend_from_slice(&nal);
    }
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

//! ffmpeg-backed H.264 encoder for the WebRTC video track.

use anyhow::{Context, Result};
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::thread::JoinHandle;
use tracing::info;

const FRAME_QUEUE_DEPTH: usize = 2;
const AU_QUEUE_DEPTH: usize = 16;

static FFMPEG_ENCODER: OnceLock<String> = OnceLock::new();

pub struct H264Encoder {
    child: Child,
    frame_tx: Option<SyncSender<Vec<u8>>>,
    au_rx: Receiver<Vec<u8>>,
    writer_thread: Option<JoinHandle<()>>,
    reader_thread: Option<JoinHandle<()>>,
}

impl H264Encoder {
    /// Auto-detect encoder (nvenc -> qsv -> amf -> libx264), spawn ffmpeg.
    pub fn start(width: u32, height: u32, fps: u32, bitrate_kbps: u32) -> Result<Self> {
        let chosen = cached_ffmpeg_encoder()?;

        let mut child = Command::new("ffmpeg")
            .args(ffmpeg_args(
                chosen,
                width,
                height,
                fps.max(1),
                bitrate_kbps.max(250),
            ))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("Failed to spawn ffmpeg")?;

        let mut stdin = child.stdin.take().context("ffmpeg stdin unavailable")?;
        let mut stdout = child.stdout.take().context("ffmpeg stdout unavailable")?;
        let (frame_tx, frame_rx) = mpsc::sync_channel::<Vec<u8>>(FRAME_QUEUE_DEPTH);
        let (au_tx, au_rx) = mpsc::sync_channel::<Vec<u8>>(AU_QUEUE_DEPTH);

        let writer_thread = std::thread::spawn(move || {
            for frame in frame_rx {
                if stdin.write_all(&frame).is_err() {
                    break;
                }
            }
        });

        let reader_thread = std::thread::spawn(move || {
            let mut framer = H264AccessUnitFramer::default();
            let mut buf = [0u8; 16 * 1024];
            loop {
                match stdout.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        let mut units = Vec::new();
                        framer.push(&buf[..n], &mut units);
                        for au in units {
                            let _ = au_tx.try_send(au);
                        }
                    }
                    Err(_) => break,
                }
            }

            let mut units = Vec::new();
            framer.finish(&mut units);
            for au in units {
                let _ = au_tx.try_send(au);
            }
        });

        Ok(Self {
            child,
            frame_tx: Some(frame_tx),
            au_rx,
            writer_thread: Some(writer_thread),
            reader_thread: Some(reader_thread),
        })
    }

    /// Feed one raw BGRA frame to ffmpeg stdin.
    pub fn submit_bgra(&mut self, bgra: &[u8]) -> Result<()> {
        let Some(frame_tx) = &self.frame_tx else {
            anyhow::bail!("ffmpeg frame writer is closed");
        };

        match frame_tx.try_send(bgra.to_vec()) {
            Ok(()) | Err(TrySendError::Full(_)) => Ok(()),
            Err(TrySendError::Disconnected(_)) => {
                anyhow::bail!("ffmpeg frame writer disconnected")
            }
        }
    }

    /// Receive the next complete H.264 access unit.
    pub fn next_access_unit(&mut self) -> Option<Vec<u8>> {
        self.au_rx.try_recv().ok()
    }
}

impl Drop for H264Encoder {
    fn drop(&mut self) {
        drop(self.frame_tx.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(handle) = self.writer_thread.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.reader_thread.take() {
            let _ = handle.join();
        }
    }
}

pub fn probe_ffmpeg_encoder() -> Result<&'static str> {
    let chosen = cached_ffmpeg_encoder()?;
    info!("ffmpeg encoder: {chosen}");
    Ok(chosen)
}

fn cached_ffmpeg_encoder() -> Result<&'static str> {
    if let Some(chosen) = FFMPEG_ENCODER.get() {
        return Ok(chosen.as_str());
    }

    let chosen = choose_ffmpeg_encoder()?;
    let _ = FFMPEG_ENCODER.set(chosen);
    Ok(FFMPEG_ENCODER
        .get()
        .expect("ffmpeg encoder cache initialized")
        .as_str())
}

fn choose_ffmpeg_encoder() -> Result<String> {
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-encoders"])
        .output()
        .context("Failed to run ffmpeg -encoders; install ffmpeg and ensure it is on PATH")?;
    let encoders = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    for candidate in ["h264_nvenc", "h264_qsv", "h264_amf", "libx264"] {
        if encoders.contains(candidate) {
            return Ok(candidate.to_string());
        }
    }

    anyhow::bail!("ffmpeg has no supported H.264 encoder")
}

fn ffmpeg_args(encoder: &str, width: u32, height: u32, fps: u32, bitrate_kbps: u32) -> Vec<String> {
    let bitrate = bitrate_kbps.to_string();
    let bufsize = (bitrate_kbps / 2).max(250).to_string();
    let fps_s = fps.to_string();
    let size = format!("{width}x{height}");

    let mut args = vec![
        "-hide_banner",
        "-loglevel",
        "warning",
        "-f",
        "rawvideo",
        "-pixel_format",
        "bgra",
        "-video_size",
        &size,
        "-framerate",
        &fps_s,
        "-i",
        "-",
        "-vf",
        "scale=1280:-2:flags=fast_bilinear",
        "-c:v",
        encoder,
    ]
    .into_iter()
    .map(str::to_string)
    .collect::<Vec<_>>();

    match encoder {
        "h264_nvenc" => args.extend(
            [
                "-preset",
                "p1",
                "-tune",
                "ll",
                "-profile:v",
                "baseline",
                "-level",
                "4.0",
                "-bf",
                "0",
                "-g",
                &fps_s,
                "-rc",
                "cbr",
                "-b:v",
                &format!("{bitrate}k"),
                "-maxrate",
                &format!("{bitrate}k"),
                "-bufsize",
                &format!("{bufsize}k"),
                "-aud",
                "1",
                "-f",
                "h264",
                "-",
            ]
            .into_iter()
            .map(str::to_string),
        ),
        "libx264" => args.extend(
            [
                "-preset",
                "ultrafast",
                "-tune",
                "zerolatency",
                "-profile:v",
                "baseline",
                "-level",
                "4.0",
                "-bf",
                "0",
                "-g",
                &fps_s,
                "-b:v",
                &format!("{bitrate}k"),
                "-maxrate",
                &format!("{bitrate}k"),
                "-bufsize",
                &format!("{bufsize}k"),
                "-x264-params",
                "aud=1",
                "-pix_fmt",
                "yuv420p",
                "-f",
                "h264",
                "-",
            ]
            .into_iter()
            .map(str::to_string),
        ),
        _ => args.extend(
            [
                "-profile:v",
                "baseline",
                "-level",
                "4.0",
                "-bf",
                "0",
                "-g",
                &fps_s,
                "-b:v",
                &format!("{bitrate}k"),
                "-maxrate",
                &format!("{bitrate}k"),
                "-bufsize",
                &format!("{bufsize}k"),
                "-f",
                "h264",
                "-",
            ]
            .into_iter()
            .map(str::to_string),
        ),
    }

    args
}

#[derive(Default)]
pub(crate) struct H264AccessUnitFramer {
    pending: Vec<u8>,
    current_au: Vec<u8>,
}

impl H264AccessUnitFramer {
    pub(crate) fn push(&mut self, data: &[u8], out: &mut Vec<Vec<u8>>) {
        self.pending.extend_from_slice(data);
        self.consume_complete_nals(out);
    }

    pub(crate) fn finish(&mut self, out: &mut Vec<Vec<u8>>) {
        if let Some(first) = find_start_code(&self.pending, 0) {
            if first > 0 {
                self.pending.drain(..first);
            }
            if !self.pending.is_empty() {
                let nal = std::mem::take(&mut self.pending);
                self.process_nal(&nal, out);
            }
        }
        if !self.current_au.is_empty() {
            out.push(std::mem::take(&mut self.current_au));
        }
    }

    fn consume_complete_nals(&mut self, out: &mut Vec<Vec<u8>>) {
        loop {
            let Some(first) = find_start_code(&self.pending, 0) else {
                retain_possible_split_start_code(&mut self.pending);
                return;
            };
            if first > 0 {
                self.pending.drain(..first);
            }

            let prefix_len = start_code_len_at(&self.pending, 0).unwrap_or(0);
            let Some(next) = find_start_code(&self.pending, prefix_len) else {
                return;
            };

            let nal = self.pending[..next].to_vec();
            self.pending.drain(..next);
            self.process_nal(&nal, out);
        }
    }

    fn process_nal(&mut self, nal: &[u8], out: &mut Vec<Vec<u8>>) {
        let Some(prefix_len) = start_code_len_at(nal, 0) else {
            return;
        };
        if nal.len() <= prefix_len {
            return;
        }

        let nal_type = nal[prefix_len] & 0x1f;
        if nal_type == 9 && !self.current_au.is_empty() {
            out.push(std::mem::take(&mut self.current_au));
        }
        self.current_au.extend_from_slice(nal);
    }
}

fn retain_possible_split_start_code(buf: &mut Vec<u8>) {
    if buf.len() > 3 {
        let keep_from = buf.len() - 3;
        buf.drain(..keep_from);
    }
}

fn find_start_code(data: &[u8], from: usize) -> Option<usize> {
    let mut i = from;
    while i + 3 <= data.len() {
        if start_code_len_at(data, i).is_some() {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn start_code_len_at(data: &[u8], index: usize) -> Option<usize> {
    if index + 4 <= data.len() && data[index..index + 4] == [0, 0, 0, 1] {
        Some(4)
    } else if index + 3 <= data.len() && data[index..index + 3] == [0, 0, 1] {
        Some(3)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn access_unit_framer_splits_annex_b_stream_on_aud_nals() {
        let mut framer = H264AccessUnitFramer::default();
        let mut out = Vec::new();

        framer.push(
            &[
                0, 0, 0, 1, 0x09, 0xf0, // AUD
                0, 0, 1, 0x67, 0x01, // SPS
                0, 0, 1, 0x68, 0x02, // PPS
                0, 0, 1, 0x65, 0x03, // IDR
                0, 0, 0, 1, 0x09, 0xf0, // next AUD
                0, 0, 1, 0x41, 0x04, // non-IDR
            ],
            &mut out,
        );
        framer.finish(&mut out);

        assert_eq!(out.len(), 2);
        assert_eq!(&out[0][..6], &[0, 0, 0, 1, 0x09, 0xf0]);
        assert!(out[0].windows(5).any(|w| w == [0, 0, 1, 0x65, 0x03]));
        assert_eq!(&out[1][..6], &[0, 0, 0, 1, 0x09, 0xf0]);
        assert!(out[1].windows(5).any(|w| w == [0, 0, 1, 0x41, 0x04]));
    }

    #[test]
    fn access_unit_framer_handles_split_start_codes_across_reads() {
        let mut framer = H264AccessUnitFramer::default();
        let mut out = Vec::new();

        framer.push(&[0, 0], &mut out);
        framer.push(&[0, 1, 0x09, 0xf0, 0, 0], &mut out);
        framer.push(&[1, 0x65, 0x01, 0, 0, 1, 0x09, 0xf0], &mut out);
        framer.finish(&mut out);

        assert_eq!(out.len(), 2);
        assert!(out[0].windows(5).any(|w| w == [0, 0, 1, 0x65, 0x01]));
        assert_eq!(&out[1][..5], &[0, 0, 1, 0x09, 0xf0]);
    }
}

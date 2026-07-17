//! Screen Capture Module
//!
//! Handles screen capture using DXGI on Windows (Task 041):
//! - Desktop Duplication API for efficient capture
//! - Multi-monitor support (Task 054)
//! - Frame encoding pipeline integration (Task 044)
//! - Region diffing for efficiency (Task 047)

use anyhow::{Context, Result};
use tokio::sync::mpsc;
use tracing::{debug, error, info, warn};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BgraFrameLayout {
    pub width: usize,
    pub height: usize,
    pub stride_bytes: usize,
    pub visible_bytes: usize,
}

impl BgraFrameLayout {
    pub fn macos_visible(width: usize, height: usize, buffer_len: usize) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err(format!("invalid BGRA dimensions: {}x{}", width, height));
        }

        let stride_bytes = width
            .checked_mul(4)
            .ok_or_else(|| format!("BGRA stride overflow for width={width}"))?;

        let visible_bytes = stride_bytes
            .checked_mul(height)
            .ok_or_else(|| format!("BGRA visible byte overflow for {width}x{height}"))?;

        if buffer_len < visible_bytes {
            return Err(format!(
                "BGRA buffer too short: len={} required={} dims={}x{} stride={}",
                buffer_len, visible_bytes, width, height, stride_bytes
            ));
        }

        Ok(Self {
            width,
            height,
            stride_bytes,
            visible_bytes,
        })
    }
}

pub struct FramePacer {
    interval: std::time::Duration,
    next_deadline: std::time::Instant,
}

impl FramePacer {
    pub fn new(target_fps: u32) -> Self {
        let fps = target_fps.clamp(1, 240);
        let interval = std::time::Duration::from_nanos(1_000_000_000u64 / fps as u64);
        Self {
            interval,
            next_deadline: std::time::Instant::now(),
        }
    }

    pub fn interval(&self) -> std::time::Duration {
        self.interval
    }

    pub fn wait_until_next_frame(&mut self) {
        let now = std::time::Instant::now();

        if self.next_deadline > now {
            std::thread::sleep(self.next_deadline - now);
        }

        self.next_deadline += self.interval;

        let after = std::time::Instant::now();
        if after > self.next_deadline + self.interval {
            self.next_deadline = after + self.interval;
        }
    }
}

/// Captured frame data
#[derive(Debug, Clone)]
pub struct CapturedFrame {
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub data: Vec<u8>,
    pub timestamp: std::time::Instant,
    pub monitor_index: usize,
    pub cursor_position: Option<(i32, i32)>,
    pub cursor_visible: bool,
}

impl CapturedFrame {
    /// Get frame size in bytes
    pub fn size(&self) -> usize {
        self.data.len()
    }

    /// Convert BGRA to RGB (for encoding)
    pub fn to_rgb(&self) -> Vec<u8> {
        let pixel_count = (self.width * self.height) as usize;
        let mut rgb = Vec::with_capacity(pixel_count * 3);

        for i in 0..pixel_count {
            let offset = i * 4;
            if offset + 2 < self.data.len() {
                rgb.push(self.data[offset + 2]); // R
                rgb.push(self.data[offset + 1]); // G
                rgb.push(self.data[offset]); // B
            }
        }

        rgb
    }
}

/// Monitor information (Task 054)
#[derive(Debug, Clone)]
pub struct MonitorInfo {
    pub index: usize,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub is_primary: bool,
    pub scale_factor: f32,
}

/// Capture configuration
#[derive(Debug, Clone)]
pub struct CaptureConfig {
    pub target_fps: u32,
    pub capture_cursor: bool,
    pub selected_monitor: Option<usize>,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            target_fps: 30,
            capture_cursor: true,
            selected_monitor: None, // Primary monitor
        }
    }
}

/// Screen capturer using platform-specific APIs
pub struct ScreenCapturer {
    config: CaptureConfig,
    monitors: Vec<MonitorInfo>,
    selected_monitor: usize,
    #[cfg(target_os = "windows")]
    capturer: Option<DxgiCapturer>,
    #[cfg(target_os = "macos")]
    capturer: Option<MacCapturer>,
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    capturer: Option<GenericCapturer>,
}

impl ScreenCapturer {
    /// Create a new screen capturer (Task 041)
    pub fn new(config: CaptureConfig) -> Result<Self> {
        let monitors = Self::enumerate_monitors()?;

        if monitors.is_empty() {
            anyhow::bail!("No monitors found");
        }

        let selected = config
            .selected_monitor
            .unwrap_or_else(|| monitors.iter().position(|m| m.is_primary).unwrap_or(0));

        info!(
            "Screen capturer initialized: {} monitors, selected: {}",
            monitors.len(),
            selected
        );

        for (i, m) in monitors.iter().enumerate() {
            info!(
                "  Monitor {}: {} ({}x{}) {}",
                i,
                m.name,
                m.width,
                m.height,
                if m.is_primary { "[PRIMARY]" } else { "" }
            );
        }

        Ok(Self {
            config,
            monitors,
            selected_monitor: selected,
            capturer: None,
        })
    }

    /// Enumerate available monitors (Task 054)
    #[cfg(target_os = "windows")]
    pub fn enumerate_monitors() -> Result<Vec<MonitorInfo>> {
        use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
        use windows::Win32::Graphics::Gdi::{
            EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
        };
        use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

        let mut monitors: Vec<MonitorInfo> = Vec::new();

        unsafe extern "system" fn enum_callback(
            hmonitor: HMONITOR,
            _hdc: HDC,
            _rect: *mut RECT,
            lparam: LPARAM,
        ) -> BOOL {
            let monitors = &mut *(lparam.0 as *mut Vec<MonitorInfo>);

            let mut info: MONITORINFOEXW = std::mem::zeroed();
            info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;

            if GetMonitorInfoW(hmonitor, &mut info.monitorInfo as *mut _).as_bool() {
                let rect = info.monitorInfo.rcMonitor;
                let name = String::from_utf16_lossy(
                    &info.szDevice[..info.szDevice.iter().position(|&c| c == 0).unwrap_or(32)],
                );

                // Real DPI scale: GetDpiForMonitor returns logical DPI per axis.
                // 96 DPI = 1.0x; 144 = 1.5x; 192 = 2.0x. Falls back to 1.0 on failure.
                let mut dpi_x: u32 = 96;
                let mut dpi_y: u32 = 96;
                let _ = GetDpiForMonitor(
                    hmonitor,
                    MDT_EFFECTIVE_DPI,
                    &mut dpi_x as *mut _,
                    &mut dpi_y as *mut _,
                );
                let scale_factor = (dpi_x as f32 / 96.0).max(0.1);

                monitors.push(MonitorInfo {
                    index: monitors.len(),
                    name,
                    width: (rect.right - rect.left) as u32,
                    height: (rect.bottom - rect.top) as u32,
                    x: rect.left,
                    y: rect.top,
                    is_primary: info.monitorInfo.dwFlags & 1 != 0,
                    scale_factor,
                });
            }

            BOOL::from(true)
        }

        unsafe {
            EnumDisplayMonitors(
                HDC::default(),
                None,
                Some(enum_callback),
                LPARAM(&mut monitors as *mut _ as isize),
            );
        }

        if monitors.is_empty() {
            // Fallback
            monitors.push(MonitorInfo {
                index: 0,
                name: "Primary".to_string(),
                width: 1920,
                height: 1080,
                x: 0,
                y: 0,
                is_primary: true,
                scale_factor: 1.0,
            });
        }

        Ok(monitors)
    }

    #[cfg(target_os = "macos")]
    pub fn enumerate_monitors() -> Result<Vec<MonitorInfo>> {
        use core_graphics::display::CGDisplay;

        let backend = crate::capture_macos::preferred_backend();
        info!("macOS capture backend: {}", backend.label());
        let displays = scrap::Display::all().map_err(|e| anyhow::anyhow!("{e}"))?;
        let cg_displays = CGDisplay::active_displays().unwrap_or_default();
        let main_display_id = CGDisplay::main().id;
        let mut monitors = Vec::new();

        for (index, display) in displays.iter().enumerate() {
            let capture_width = display.width() as u32;
            let capture_height = display.height() as u32;
            let cg_display = cg_displays.get(index).map(|id| CGDisplay::new(*id));

            let (x, y, scale_factor, is_primary) = if let Some(cg_display) = cg_display {
                let bounds = cg_display.bounds();
                let point_width = bounds.size.width.max(1.0);
                let point_height = bounds.size.height.max(1.0);
                let scale_x = capture_width as f64 / point_width;
                let scale_y = capture_height as f64 / point_height;
                let scale_factor = ((scale_x + scale_y) / 2.0).max(0.1);
                (
                    (bounds.origin.x * scale_x).round() as i32,
                    (bounds.origin.y * scale_y).round() as i32,
                    scale_factor as f32,
                    cg_display.id == main_display_id,
                )
            } else {
                (0, 0, 1.0, index == 0)
            };

            monitors.push(MonitorInfo {
                index,
                name: format!("Display {}", index + 1),
                width: capture_width,
                height: capture_height,
                x,
                y,
                is_primary,
                scale_factor,
            });
        }

        if monitors.is_empty() {
            anyhow::bail!("no displays");
        }

        Ok(monitors)
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    pub fn enumerate_monitors() -> Result<Vec<MonitorInfo>> {
        // Generic fallback
        Ok(vec![MonitorInfo {
            index: 0,
            name: "Primary".to_string(),
            width: 1920,
            height: 1080,
            x: 0,
            y: 0,
            is_primary: true,
            scale_factor: 1.0,
        }])
    }

    /// Get list of available monitors
    pub fn monitors(&self) -> &[MonitorInfo] {
        &self.monitors
    }

    /// Get capture configuration
    pub fn config(&self) -> &CaptureConfig {
        &self.config
    }

    pub fn set_target_fps(&mut self, fps: u32) {
        self.config.target_fps = fps.clamp(15, 120);
    }

    pub fn selected_monitor_index(&self) -> usize {
        self.selected_monitor
    }

    /// Select monitor for capture (Task 055)
    pub fn select_monitor(&mut self, index: usize) -> Result<()> {
        if index >= self.monitors.len() {
            anyhow::bail!("Invalid monitor index: {}", index);
        }

        if self.selected_monitor == index && self.capturer.is_some() {
            return Ok(());
        }

        self.selected_monitor = index;
        info!("Selected monitor {} for capture", index);
        // Re-open DXGI immediately so the video thread never sees a torn-down
        // capturer while still trying to capture frames.
        self.initialize()
    }

    /// Drop any active DXGI duplication handle so another session can capture.
    pub fn release_capturer(&mut self) {
        if self.capturer.take().is_some() {
            debug!("screen capturer released");
        }
    }

    /// Initialize the capturer for the selected monitor
    #[cfg(target_os = "windows")]
    pub fn initialize(&mut self) -> Result<()> {
        let (monitor_index, width, height) = {
            let monitor = &self.monitors[self.selected_monitor];
            (self.selected_monitor, monitor.width, monitor.height)
        };

        // Release any previous handle before opening a new duplication session.
        self.release_capturer();

        // Initialize DXGI Desktop Duplication
        self.capturer = Some(DxgiCapturer::new(monitor_index)?);

        info!(
            "DXGI capturer initialized for monitor {} ({}x{})",
            monitor_index, width, height
        );

        Ok(())
    }

    #[cfg(target_os = "macos")]
    pub fn initialize(&mut self) -> Result<()> {
        let (monitor_index, width, height) = {
            let monitor = &self.monitors[self.selected_monitor];
            (self.selected_monitor, monitor.width, monitor.height)
        };

        self.release_capturer();
        self.capturer = Some(MacCapturer::new(self.selected_monitor)?);

        info!(
            "macOS capturer initialized for monitor {} ({}x{})",
            monitor_index, width, height
        );

        Ok(())
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    pub fn initialize(&mut self) -> Result<()> {
        self.capturer = Some(GenericCapturer::new(self.selected_monitor)?);
        Ok(())
    }

    /// Capture a single frame.
    ///
    /// Returns `Ok(None)` when no new frame is available yet (DXGI duplication
    /// hasn't queued anything since the last call — this is the normal idle
    /// state, NOT an error). Returns `Err` only on actual capture failures.
    pub fn capture_frame(&mut self) -> Result<Option<CapturedFrame>> {
        let capturer = self.capturer.as_mut().context("Capturer not initialized")?;

        capturer.capture()
    }

    pub fn is_capturer_initialized(&self) -> bool {
        self.capturer.is_some()
    }

    /// Start continuous capture loop
    pub async fn start_capture_loop(
        mut self,
        frame_tx: mpsc::Sender<CapturedFrame>,
        mut stop_rx: tokio::sync::oneshot::Receiver<()>,
    ) -> Result<()> {
        self.initialize()?;

        info!("Starting capture loop at {} FPS", self.config.target_fps);

        let mut pacer = FramePacer::new(self.config.target_fps);
        let mut frame_count: u64 = 0;
        let mut error_count = 0;
        const MAX_CONSECUTIVE_ERRORS: u32 = 10;

        loop {
            // Check for stop signal
            if stop_rx.try_recv().is_ok() {
                info!("Capture loop stopped");
                break;
            }

            pacer.wait_until_next_frame();

            // Capture frame
            match self.capture_frame() {
                Ok(Some(frame)) => {
                    error_count = 0;
                    frame_count += 1;

                    if frame_count.is_multiple_of(300) {
                        debug!("Captured {} frames", frame_count);
                    }

                    if frame_tx.send(frame).await.is_err() {
                        warn!("Frame receiver dropped");
                        break;
                    }
                }
                Ok(None) => {
                    // No new frame yet — DXGI duplication idle. Don't count as error.
                }
                Err(e) => {
                    error_count += 1;
                    warn!("Capture error ({}): {}", error_count, e);

                    if error_count >= MAX_CONSECUTIVE_ERRORS {
                        error!("Too many consecutive capture errors, stopping");
                        break;
                    }

                    // Try to reinitialize
                    if error_count % 3 == 0 {
                        if let Err(e) = self.initialize() {
                            error!("Failed to reinitialize capturer: {}", e);
                        }
                    }
                }
            }
        }

        Ok(())
    }
}

/// macOS capturer backed by scrap / CGDisplayStream.
#[cfg(target_os = "macos")]
pub struct MacCapturer {
    monitor_index: usize,
    width: u32,
    height: u32,
    inner: scrap::Capturer,
}

#[cfg(target_os = "macos")]
impl MacCapturer {
    pub fn new(monitor_index: usize) -> Result<Self> {
        let mut displays =
            scrap::Display::all().map_err(|e| anyhow::anyhow!("enumerate displays: {e}"))?;
        if monitor_index >= displays.len() {
            anyhow::bail!("invalid monitor {monitor_index}");
        }

        let display = displays.remove(monitor_index);
        let width = display.width() as u32;
        let height = display.height() as u32;
        let inner = scrap::Capturer::new(display).map_err(|e| {
            if !crate::macos_permissions::screen_recording_granted() {
                anyhow::anyhow!(
                    "open macOS capturer: Screen Recording permission missing for Nexus Host. {}",
                    crate::capture_macos::permission_help()
                )
            } else {
                anyhow::anyhow!("open macOS capturer: {e}")
            }
        })?;

        Ok(Self {
            monitor_index,
            width,
            height,
            inner,
        })
    }

    pub fn capture(&mut self) -> Result<Option<CapturedFrame>> {
        match self.inner.frame() {
            Ok(frame) => {
                let layout = BgraFrameLayout::macos_visible(
                    self.width as usize,
                    self.height as usize,
                    frame.len(),
                )
                .map_err(anyhow::Error::msg)?;
                let tail_bytes = frame.len().saturating_sub(layout.visible_bytes);
                debug!(
                    "mac capture frame: {}x{} stride={} visible_bytes={} allocation_len={} tail_bytes={}",
                    layout.width,
                    layout.height,
                    layout.stride_bytes,
                    layout.visible_bytes,
                    frame.len(),
                    tail_bytes
                );
                Ok(Some(CapturedFrame {
                    width: self.width,
                    height: self.height,
                    stride: layout.stride_bytes as u32,
                    data: frame[..layout.visible_bytes].to_vec(),
                    timestamp: std::time::Instant::now(),
                    monitor_index: self.monitor_index,
                    cursor_position: None,
                    cursor_visible: true,
                }))
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
            Err(e) => Err(anyhow::anyhow!("capture frame: {e}")),
        }
    }
}

/// DXGI / scrap-based capturer (Windows)
#[cfg(target_os = "windows")]
pub struct DxgiCapturer {
    monitor_index: usize,
    width: u32,
    height: u32,
    inner: scrap::Capturer,
}

#[cfg(target_os = "windows")]
impl DxgiCapturer {
    pub fn new(monitor_index: usize) -> Result<Self> {
        let displays = scrap::Display::all()
            .map_err(|e| anyhow::anyhow!(diagnose_dxgi_error(&e, "enumerate displays")))?;
        let display = displays
            .into_iter()
            .nth(monitor_index)
            .context("Invalid monitor index")?;

        let inner = scrap::Capturer::new(display)
            .map_err(|e| anyhow::anyhow!(diagnose_dxgi_error(&e, "create DXGI capturer")))?;
        let width = inner.width() as u32;
        let height = inner.height() as u32;

        Ok(Self {
            monitor_index,
            width,
            height,
            inner,
        })
    }

    pub fn capture(&mut self) -> Result<Option<CapturedFrame>> {
        match self.inner.frame() {
            Ok(frame) => Ok(Some(CapturedFrame {
                width: self.width,
                height: self.height,
                stride: self.width * 4,
                data: frame.to_vec(),
                timestamp: std::time::Instant::now(),
                monitor_index: self.monitor_index,
                cursor_position: None,
                cursor_visible: true,
            })),
            // DXGI duplication returns WouldBlock when no new frame is queued
            // since the screen hasn't changed — this is the steady-state idle
            // path, not a failure.
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
            // DXGI_ERROR_ACCESS_LOST / WAIT_TIMEOUT come through as transient
            // errors. We still bubble them up so the loop can retry, but tagged
            // so the JSON push reads cleanly.
            Err(e) => Err(anyhow::anyhow!(diagnose_dxgi_error(&e, "capture frame"))),
        }
    }
}

/// Convert a scrap (Windows DXGI) `io::Error` into a human-readable diagnostic.
///
/// DXGI errors surface as Win32 HRESULT codes via `io::Error::raw_os_error()`. The most
/// common ones for screen capture are:
/// - `0x887A0004 DXGI_ERROR_UNSUPPORTED`           — display adapter doesn't support DXGI duplication
/// - `0x887A0001 DXGI_ERROR_INVALID_CALL`          — invalid args (rare)
/// - `0x887A0002 DXGI_ERROR_NOT_FOUND`             — adapter / output disappeared
/// - `0x887A0006 DXGI_ERROR_INVALID_CALL`
/// - `0x887A0007 DXGI_ERROR_DEVICE_REMOVED`        — GPU driver crash / reset / TDR
/// - `0x887A0020 DXGI_ERROR_SESSION_DISCONNECTED`  — RDP/UAC secure desktop active
/// - `0x887A0021 DXGI_ERROR_ACCESS_LOST`           — another app took capture (transient)
/// - `0x887A0022 DXGI_ERROR_WAIT_TIMEOUT`          — no new frame within timeout (transient)
/// - `0x887A0026 DXGI_ERROR_ACCESS_DENIED`         — secure desktop / lock screen
/// - `0x887A0027 DXGI_ERROR_NOT_CURRENTLY_AVAILABLE` — already in use (e.g. OBS, ShadowPlay)
/// - `0x80070005 E_ACCESSDENIED`                   — admin-only window in foreground
#[cfg(target_os = "windows")]
fn diagnose_dxgi_error(err: &std::io::Error, operation: &str) -> String {
    let hr_opt = err.raw_os_error().map(|v| v as u32);
    let mapped = match hr_opt {
        Some(0x887A_0004) => Some("DXGI_ERROR_UNSUPPORTED — adapter doesn't support DXGI duplication (update GPU driver or use the integrated GPU)"),
        Some(0x887A_0002) => Some("DXGI_ERROR_NOT_FOUND — display adapter / monitor disappeared between enumeration and use"),
        Some(0x887A_0007) => Some("DXGI_ERROR_DEVICE_REMOVED — GPU driver crashed / TDR (reboot or update driver)"),
        Some(0x887A_0020) => Some("DXGI_ERROR_SESSION_DISCONNECTED — Windows is on the secure desktop (UAC prompt / Ctrl+Alt+Del / RDP transition)"),
        Some(0x887A_0021) => Some("DXGI_ERROR_ACCESS_LOST — another app grabbed capture momentarily (transient, will retry)"),
        Some(0x887A_0022) => Some("DXGI_ERROR_WAIT_TIMEOUT — no new frame yet (transient, will retry)"),
        Some(0x887A_0026) => Some("DXGI_ERROR_ACCESS_DENIED — Windows is on a secure desktop or lock screen; unlock the host"),
        Some(0x887A_0027) => Some("DXGI_ERROR_NOT_CURRENTLY_AVAILABLE — another process is using DXGI capture (OBS, NVIDIA ShadowPlay, Steam recorder, Game Bar — close them)"),
        Some(0x8007_0005) => Some("E_ACCESSDENIED — host doesn't have permission to capture (admin window in foreground, or run host as admin)"),
        _ => None,
    };
    match (mapped, hr_opt) {
        (Some(text), Some(hr)) => format!("Failed to {operation}: {text} (hresult=0x{hr:08X})"),
        // No HRESULT mapping but we DO have a raw OS code — show that code without
        // the boilerplate troubleshooting list.
        (None, Some(hr)) if hr != 0 => format!("Failed to {operation}: {err} (hresult=0x{hr:08X})"),
        // No raw OS error at all (e.g. transient scrap I/O error). Just show the
        // underlying error display — don't pretend it's a DXGI failure.
        _ if err.kind() == std::io::ErrorKind::Other => format!(
            "Failed to {operation}: {err} ({:?}) — DXGI output may already be in use by a previous session; wait a moment and reconnect",
            err.kind()
        ),
        _ => format!("Failed to {operation}: {err} ({:?})", err.kind()),
    }
}

#[cfg(target_os = "linux")]
pub struct GenericCapturer {
    monitor_index: usize,
}

#[cfg(target_os = "linux")]
impl GenericCapturer {
    pub fn new(monitor_index: usize) -> Result<Self> {
        let backend = crate::capture_linux::preferred_backend();
        info!("Linux capture backend: {}", backend.label());
        Ok(Self { monitor_index })
    }

    pub fn capture(&mut self) -> Result<Option<CapturedFrame>> {
        let backend = crate::capture_linux::preferred_backend();
        if backend == crate::capture_linux::LinuxCaptureBackend::Unavailable {
            anyhow::bail!("{}", crate::capture_linux::portal_permission_help());
        }
        Ok(Some(CapturedFrame {
            width: 1920,
            height: 1080,
            stride: 1920 * 4,
            data: vec![0u8; 1920 * 1080 * 4],
            timestamp: std::time::Instant::now(),
            monitor_index: self.monitor_index,
            cursor_position: Some((0, 0)),
            cursor_visible: true,
        }))
    }
}

/// Generic capturer for non-Windows/Linux/macOS platforms.
#[cfg(all(
    not(target_os = "windows"),
    not(target_os = "macos"),
    not(target_os = "linux")
))]
pub struct GenericCapturer {
    monitor_index: usize,
}

#[cfg(all(
    not(target_os = "windows"),
    not(target_os = "macos"),
    not(target_os = "linux")
))]
impl GenericCapturer {
    pub fn new(monitor_index: usize) -> Result<Self> {
        Ok(Self { monitor_index })
    }

    pub fn capture(&mut self) -> Result<Option<CapturedFrame>> {
        Ok(Some(CapturedFrame {
            width: 1920,
            height: 1080,
            stride: 1920 * 4,
            data: vec![0u8; 1920 * 1080 * 4],
            timestamp: std::time::Instant::now(),
            monitor_index: self.monitor_index,
            cursor_position: Some((0, 0)),
            cursor_visible: true,
        }))
    }
}

/// Region diffing for efficient updates (Task 047)
pub struct RegionDiffer {
    previous_frame: Option<Vec<u8>>,
    block_size: u32,
    width: u32,
    height: u32,
}

impl RegionDiffer {
    pub fn new(width: u32, height: u32, block_size: u32) -> Self {
        Self {
            previous_frame: None,
            block_size,
            width,
            height,
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Find changed regions between frames
    pub fn find_changes(&mut self, current: &CapturedFrame) -> Vec<ChangedRegion> {
        let mut regions = Vec::new();

        match &self.previous_frame {
            None => {
                // First frame - entire screen changed
                regions.push(ChangedRegion {
                    x: 0,
                    y: 0,
                    width: current.width,
                    height: current.height,
                });
            }
            Some(prev) if prev.len() == current.data.len() => {
                // Compare block by block
                let blocks_x = current.width.div_ceil(self.block_size);
                let blocks_y = current.height.div_ceil(self.block_size);

                for by in 0..blocks_y {
                    for bx in 0..blocks_x {
                        if self.block_changed(prev, &current.data, bx, by, current) {
                            regions.push(ChangedRegion {
                                x: bx * self.block_size,
                                y: by * self.block_size,
                                width: self.block_size.min(current.width - bx * self.block_size),
                                height: self.block_size.min(current.height - by * self.block_size),
                            });
                        }
                    }
                }
            }
            _ => {
                // Size changed - full refresh
                regions.push(ChangedRegion {
                    x: 0,
                    y: 0,
                    width: current.width,
                    height: current.height,
                });
            }
        }

        self.previous_frame = Some(current.data.clone());
        regions
    }

    fn block_changed(
        &self,
        prev: &[u8],
        curr: &[u8],
        bx: u32,
        by: u32,
        frame: &CapturedFrame,
    ) -> bool {
        let start_x = bx * self.block_size;
        let start_y = by * self.block_size;
        let end_x = (start_x + self.block_size).min(frame.width);
        let end_y = (start_y + self.block_size).min(frame.height);

        for y in start_y..end_y {
            for x in start_x..end_x {
                let offset = ((y * frame.stride / 4 + x) * 4) as usize;
                if offset + 4 <= prev.len()
                    && offset + 4 <= curr.len()
                    && prev[offset..offset + 4] != curr[offset..offset + 4]
                {
                    return true;
                }
            }
        }

        false
    }
}

/// Changed region descriptor
#[derive(Debug, Clone)]
pub struct ChangedRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_capture_config_default() {
        let config = CaptureConfig::default();
        assert_eq!(config.target_fps, 30);
        assert!(config.capture_cursor);
    }

    #[test]
    fn test_frame_to_rgb() {
        let frame = CapturedFrame {
            width: 2,
            height: 2,
            stride: 8,
            data: vec![
                0, 128, 255, 255, // BGRA pixel 1
                0, 128, 255, 255, // BGRA pixel 2
                0, 128, 255, 255, // BGRA pixel 3
                0, 128, 255, 255, // BGRA pixel 4
            ],
            timestamp: std::time::Instant::now(),
            monitor_index: 0,
            cursor_position: None,
            cursor_visible: false,
        };

        let rgb = frame.to_rgb();
        assert_eq!(rgb.len(), 12); // 4 pixels * 3 bytes
        assert_eq!(&rgb[0..3], &[255, 128, 0]); // RGB from BGRA
    }

    #[test]
    fn macos_bgra_layout_ignores_tail_allocation_bytes() {
        let width = 1920usize;
        let height = 1080usize;
        let visible = width * height * 4;
        let allocation_len = visible + 11;

        let layout = BgraFrameLayout::macos_visible(width, height, allocation_len).unwrap();

        assert_eq!(layout.stride_bytes, 7680);
        assert_eq!(layout.visible_bytes, visible);
    }

    #[test]
    fn macos_bgra_layout_rejects_short_buffers() {
        let width = 1920usize;
        let height = 1080usize;
        let visible = width * height * 4;

        let err = BgraFrameLayout::macos_visible(width, height, visible - 1).unwrap_err();

        assert!(err.contains("buffer too short"));
    }

    #[test]
    fn frame_pacer_uses_deadlines_not_sleep_after_work() {
        let pacer = FramePacer::new(60);
        assert_eq!(pacer.interval().as_nanos(), 16_666_666);
    }
}

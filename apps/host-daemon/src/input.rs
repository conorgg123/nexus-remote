//! Input injection module
//!
//! Handles mouse and keyboard input injection (Tasks 048-049):
//! - Mouse movement, clicks, scrolling
//! - Keyboard key presses
//! - Clipboard sync (Task 053)

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Instant;
use tracing::{debug, warn};

use crate::session_control::{view_point_to_normalized_video, SessionControl};

#[derive(Debug, Clone, Copy)]
pub struct InputPolicy {
    pub view_only: bool,
    pub require_control_confirmation: bool,
    pub input_rate_limit_per_sec: u32,
    pub input_burst: u32,
    pub max_clipboard_bytes: usize,
}

impl Default for InputPolicy {
    fn default() -> Self {
        Self {
            view_only: false,
            require_control_confirmation: false,
            input_rate_limit_per_sec: 120,
            input_burst: 240,
            max_clipboard_bytes: 1024 * 1024,
        }
    }
}

impl InputPolicy {
    pub fn from_security(security: &crate::config::SecurityConfig) -> Self {
        Self {
            view_only: security.view_only,
            require_control_confirmation: security.require_control_confirmation,
            input_rate_limit_per_sec: security.input_rate_limit_per_sec.max(1),
            input_burst: security.input_burst.max(1),
            max_clipboard_bytes: security.max_clipboard_bytes,
        }
    }
}

#[derive(Debug, Clone)]
struct InputRateLimiter {
    capacity: f64,
    tokens: f64,
    refill_per_sec: f64,
    last_refill: Instant,
}

impl InputRateLimiter {
    fn new(rate_per_sec: u32, burst: u32) -> Self {
        let capacity = burst.max(1) as f64;
        Self {
            capacity,
            tokens: capacity,
            refill_per_sec: rate_per_sec.max(1) as f64,
            last_refill: Instant::now(),
        }
    }

    fn reconfigure(&mut self, rate_per_sec: u32, burst: u32) {
        self.capacity = burst.max(1) as f64;
        self.refill_per_sec = rate_per_sec.max(1) as f64;
        self.tokens = self.tokens.min(self.capacity);
        self.last_refill = Instant::now();
    }

    fn allow(&mut self) -> bool {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_refill).as_secs_f64();
        self.last_refill = now;
        self.tokens = (self.tokens + elapsed * self.refill_per_sec).min(self.capacity);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

/// Input event types
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum InputEvent {
    // Mouse events (Task 048)
    MouseMove { x: i32, y: i32, relative: bool },
    MouseDown { button: MouseButton },
    MouseUp { button: MouseButton },
    MouseScroll { delta_x: i32, delta_y: i32 },

    // Keyboard events (Task 049)
    KeyDown { key: KeyCode, modifiers: Modifiers },
    KeyUp { key: KeyCode, modifiers: Modifiers },
    KeyPress { key: KeyCode, modifiers: Modifiers }, // Down + Up

    // Text input
    TypeText { text: String },

    // Clipboard (Task 053)
    ClipboardSet { text: String },
    ClipboardGet,
}

/// Mouse button types
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    X1,
    X2,
}

/// Keyboard modifiers
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool, // Windows key / Command key
}

impl Modifiers {
    pub fn none() -> Self {
        Self::default()
    }

    pub fn ctrl() -> Self {
        Self {
            ctrl: true,
            ..Default::default()
        }
    }

    pub fn alt() -> Self {
        Self {
            alt: true,
            ..Default::default()
        }
    }

    pub fn shift() -> Self {
        Self {
            shift: true,
            ..Default::default()
        }
    }
}

/// Key codes (virtual key codes)
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[repr(u8)]
pub enum KeyCode {
    // Letters
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,

    // Numbers
    Num0,
    Num1,
    Num2,
    Num3,
    Num4,
    Num5,
    Num6,
    Num7,
    Num8,
    Num9,

    // Function keys
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,

    // Special keys
    Escape,
    Tab,
    CapsLock,
    Space,
    Backspace,
    Enter,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,

    // Arrow keys
    Up,
    Down,
    Left,
    Right,

    // Modifiers
    LeftShift,
    RightShift,
    LeftCtrl,
    RightCtrl,
    LeftAlt,
    RightAlt,
    LeftMeta,
    RightMeta,

    // Punctuation
    Minus,
    Equals,
    LeftBracket,
    RightBracket,
    Backslash,
    Semicolon,
    Quote,
    Grave,
    Comma,
    Period,
    Slash,

    // Numpad
    NumLock,
    Numpad0,
    Numpad1,
    Numpad2,
    Numpad3,
    Numpad4,
    Numpad5,
    Numpad6,
    Numpad7,
    Numpad8,
    Numpad9,
    NumpadAdd,
    NumpadSubtract,
    NumpadMultiply,
    NumpadDivide,
    NumpadEnter,
    NumpadDecimal,

    // Media
    VolumeUp,
    VolumeDown,
    VolumeMute,
    MediaPlayPause,
    MediaStop,
    MediaNext,
    MediaPrev,

    // Other
    PrintScreen,
    ScrollLock,
    Pause,
}

/// Input handler for injecting inputs
pub struct InputHandler {
    #[cfg(target_os = "windows")]
    last_mouse_pos: (i32, i32),
    session_control: Option<Arc<StdMutex<SessionControl>>>,
    /// The input data channel for the active session, used to push async
    /// host events (monitors list, host errors) back to the mobile client.
    input_dc: Option<Arc<webrtc::data_channel::RTCDataChannel>>,
    policy: InputPolicy,
    rate_limiter: InputRateLimiter,
    control_confirmed: bool,
    last_activity: Instant,
}

impl InputHandler {
    /// Create a new input handler
    pub fn new() -> Result<Self> {
        Ok(Self {
            #[cfg(target_os = "windows")]
            last_mouse_pos: (0, 0),
            session_control: None,
            input_dc: None,
            policy: InputPolicy::default(),
            rate_limiter: InputRateLimiter::new(
                InputPolicy::default().input_rate_limit_per_sec,
                InputPolicy::default().input_burst,
            ),
            control_confirmed: false,
            last_activity: Instant::now(),
        })
    }

    pub fn set_policy(&mut self, policy: InputPolicy) {
        self.policy = policy;
        self.rate_limiter
            .reconfigure(policy.input_rate_limit_per_sec, policy.input_burst);
        self.control_confirmed = !policy.require_control_confirmation;
    }

    pub fn apply_session_policy(
        &mut self,
        view_only: Option<bool>,
        require_confirmation: Option<bool>,
    ) {
        if let Some(view_only) = view_only {
            self.policy.view_only = self.policy.view_only || view_only;
        }
        if let Some(require_confirmation) = require_confirmation {
            self.policy.require_control_confirmation =
                self.policy.require_control_confirmation || require_confirmation;
            if self.policy.require_control_confirmation {
                self.control_confirmed = false;
            }
        }
    }

    pub fn last_activity(&self) -> Instant {
        self.last_activity
    }

    pub fn set_session_control(&mut self, control: Arc<StdMutex<SessionControl>>) {
        self.session_control = Some(control);
    }

    pub fn set_input_dc(&mut self, dc: Arc<webrtc::data_channel::RTCDataChannel>) {
        self.input_dc = Some(dc);
    }

    pub fn clear_input_dc(&mut self) {
        self.input_dc = None;
    }

    pub fn input_dc(&self) -> Option<Arc<webrtc::data_channel::RTCDataChannel>> {
        self.input_dc.clone()
    }

    /// Snapshot of the current monitors list as a JSON value suitable for
    /// sending to the mobile client. Returns None if session control is not
    /// yet attached. The SessionControl lock is acquired and released
    /// synchronously so this is safe to call from async contexts.
    pub fn monitors_snapshot_json(&self) -> Option<serde_json::Value> {
        let control = self.session_control.as_ref()?;
        let guard = control.lock().ok()?;
        Some(guard.list_monitors_json())
    }

    /// Process an input event
    pub fn process(&mut self, event: InputEvent) -> Result<Option<String>> {
        let is_mutating = !matches!(event, InputEvent::ClipboardGet);
        if is_mutating {
            self.enforce_policy("input")?;
        }
        if let InputEvent::ClipboardSet { text } = &event {
            self.enforce_clipboard_limit(text)?;
        }
        self.last_activity = Instant::now();
        match event {
            // Mouse events
            InputEvent::MouseMove { x, y, relative } => {
                self.mouse_move(x, y, relative)?;
            }
            InputEvent::MouseDown { button } => {
                self.focus_selected_window_once();
                self.mouse_down(button)?;
            }
            InputEvent::MouseUp { button } => {
                self.mouse_up(button)?;
            }
            InputEvent::MouseScroll { delta_x, delta_y } => {
                self.mouse_scroll(delta_x, delta_y)?;
            }

            // Keyboard events
            InputEvent::KeyDown { key, modifiers } => {
                self.focus_selected_window_once();
                self.key_down(key, modifiers)?;
            }
            InputEvent::KeyUp { key, modifiers } => {
                self.key_up(key, modifiers)?;
            }
            InputEvent::KeyPress { key, modifiers } => {
                self.focus_selected_window_once();
                self.key_down(key, modifiers)?;
                self.key_up(key, modifiers)?;
            }
            InputEvent::TypeText { text } => {
                self.focus_selected_window_once();
                self.type_text(&text)?;
            }

            // Clipboard
            InputEvent::ClipboardSet { text } => {
                self.clipboard_set(&text)?;
            }
            InputEvent::ClipboardGet => {
                return Ok(Some(
                    serde_json::json!({
                        "type": "clipboard",
                        "text": self.clipboard_get()?,
                    })
                    .to_string(),
                ));
            }
        }

        Ok(None)
    }

    /// Process JSON input event from mobile WebRTC data channel
    pub fn process_json(&mut self, json: &str) -> Result<Option<String>> {
        let value: serde_json::Value = serde_json::from_str(json).context("Invalid input JSON")?;
        let event_type = value["type"].as_str().unwrap_or("");

        match event_type {
            "control_confirmed" => {
                if !self.policy.view_only {
                    self.control_confirmed = true;
                    self.last_activity = Instant::now();
                }
                Ok(Some(
                    serde_json::json!({
                        "type": "host_policy",
                        "control_confirmed": self.control_confirmed,
                        "view_only": self.policy.view_only,
                    })
                    .to_string(),
                ))
            }
            "host_policy" => {
                self.apply_session_policy(
                    value["view_only"].as_bool(),
                    value["require_confirmation"].as_bool(),
                );
                Ok(Some(
                    serde_json::json!({
                        "type": "host_policy",
                        "view_only": self.policy.view_only,
                        "require_confirmation": self.policy.require_control_confirmation,
                        "control_confirmed": self.control_confirmed,
                    })
                    .to_string(),
                ))
            }
            "action_api" => {
                let action_value = value
                    .get("action")
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!({"type":"read_window_list"}));
                let action: crate::action_api::HostAction =
                    serde_json::from_value(action_value).context("Invalid action_api action")?;
                let confirmed = value["confirmed"].as_bool().unwrap_or(false);
                let requires_confirmation =
                    crate::action_api::action_requires_confirmation(&action);
                if requires_confirmation && !confirmed {
                    let audit = crate::action_api::audit_entry(&action, false);
                    return Ok(Some(
                        serde_json::json!({
                            "type": "action_preview_required",
                            "audit": audit,
                        })
                        .to_string(),
                    ));
                }
                let reply = crate::action_api::execute_action(self, action.clone())?;
                let audit = crate::action_api::audit_entry(&action, true);
                Ok(Some(
                    serde_json::json!({
                        "type": "action_result",
                        "audit": audit,
                        "reply": reply,
                    })
                    .to_string(),
                ))
            }
            "mouse_move" => {
                let relative = value["relative"].as_bool().unwrap_or(false);
                let (x, y) = if relative {
                    (
                        value["x"].as_i64().unwrap_or(0) as i32,
                        value["y"].as_i64().unwrap_or(0) as i32,
                    )
                } else {
                    self.pointer_coordinates_from_json(&value)
                };
                self.process(InputEvent::MouseMove { x, y, relative })
            }
            "mouse_down" => self.process(InputEvent::MouseDown {
                button: parse_mouse_button(value["button"].as_str().unwrap_or("left")),
            }),
            "mouse_up" => self.process(InputEvent::MouseUp {
                button: parse_mouse_button(value["button"].as_str().unwrap_or("left")),
            }),
            "mouse_scroll" => self.process(InputEvent::MouseScroll {
                delta_x: value["delta_x"].as_i64().unwrap_or(0) as i32,
                delta_y: value["delta_y"].as_i64().unwrap_or(0) as i32,
            }),
            "key_down" => self.process(InputEvent::KeyDown {
                key: parse_key_code(value["key"].as_str().unwrap_or("")),
                modifiers: parse_modifiers(&value["modifiers"]),
            }),
            "key_up" => self.process(InputEvent::KeyUp {
                key: parse_key_code(value["key"].as_str().unwrap_or("")),
                modifiers: parse_modifiers(&value["modifiers"]),
            }),
            "type_text" => self.process(InputEvent::TypeText {
                text: value["text"].as_str().unwrap_or("").to_string(),
            }),
            "session_config" => {
                self.apply_session_policy(
                    value["view_only"].as_bool(),
                    value["require_confirmation"].as_bool(),
                );
                if let Some(control) = &self.session_control {
                    let mut guard = control.lock().unwrap();
                    guard.apply_session_config(&value)?;
                    let settings = guard.stream_settings();
                    debug!(
                        "Session config applied: fps={} max_width={} bitrate={} monitor={} crop={:?}",
                        settings.target_fps,
                        settings.max_width,
                        settings.bitrate_kbps,
                        settings.selected_monitor,
                        settings.crop_region
                    );
                }
                Ok(None)
            }
            "list_monitors" => {
                if let Some(control) = &self.session_control {
                    let guard = control.lock().unwrap();
                    return Ok(Some(guard.list_monitors_json().to_string()));
                }
                Ok(None)
            }
            "select_monitor" => {
                if let Some(control) = &self.session_control {
                    let index = value["index"].as_u64().unwrap_or(0) as usize;
                    let mut guard = control.lock().unwrap();
                    guard.select_monitor(index)?;
                }
                Ok(None)
            }
            "system_command" => {
                self.system_command(value["command"].as_str().unwrap_or(""))?;
                Ok(None)
            }
            "list_windows" => Ok(Some(crate::window_list::windows_json().to_string())),
            "focus_window" => {
                let hwnd = value["hwnd"].as_i64().unwrap_or(0);
                if hwnd != 0 {
                    crate::window_list::focus_window(hwnd as isize)?;
                    if let Some(control) = &self.session_control {
                        if let Ok(mut guard) = control.lock() {
                            guard.set_selected_window(hwnd as isize);
                            let _ = guard.selected_window_to_focus();
                        }
                    }
                }
                Ok(None)
            }
            _ => Ok(None),
        }
    }

    fn enforce_policy(&mut self, kind: &str) -> Result<()> {
        if self.policy.view_only {
            warn!("blocked {kind}: host is view-only");
            anyhow::bail!("host is in view-only mode");
        }
        if self.policy.require_control_confirmation && !self.control_confirmed {
            warn!("blocked {kind}: control confirmation required");
            anyhow::bail!("control confirmation required");
        }
        if !self.rate_limiter.allow() {
            warn!("blocked {kind}: input rate limit exceeded");
            anyhow::bail!("input rate limit exceeded");
        }
        Ok(())
    }

    fn enforce_clipboard_limit(&self, text: &str) -> Result<()> {
        let bytes = text.len();
        if bytes > self.policy.max_clipboard_bytes {
            warn!(
                "blocked clipboard_set: {} bytes exceeds cap {}",
                bytes, self.policy.max_clipboard_bytes
            );
            anyhow::bail!("clipboard exceeds max size");
        }
        Ok(())
    }

    #[cfg(target_os = "windows")]
    fn system_command(&mut self, command: &str) -> Result<()> {
        match command {
            "spotlight" | "start" => {
                self.process(InputEvent::KeyPress {
                    key: KeyCode::LeftMeta,
                    modifiers: Modifiers::default(),
                })?;
            }
            "app_switcher" => {
                self.process(InputEvent::KeyPress {
                    key: KeyCode::Tab,
                    modifiers: Modifiers {
                        alt: true,
                        ..Modifiers::default()
                    },
                })?;
            }
            "mission_control" | "task_view" => {
                self.process(InputEvent::KeyPress {
                    key: KeyCode::Tab,
                    modifiers: Modifiers {
                        meta: true,
                        ..Modifiers::default()
                    },
                })?;
            }
            "finder" | "explorer" => {
                self.process(InputEvent::KeyPress {
                    key: KeyCode::E,
                    modifiers: Modifiers {
                        meta: true,
                        ..Modifiers::default()
                    },
                })?;
            }
            "show_desktop" => {
                self.process(InputEvent::KeyPress {
                    key: KeyCode::D,
                    modifiers: Modifiers {
                        meta: true,
                        ..Modifiers::default()
                    },
                })?;
            }
            _ => {}
        }
        Ok(())
    }

    fn pointer_coordinates_from_json(&self, value: &serde_json::Value) -> (i32, i32) {
        if let Some((nx, ny)) = self.normalized_video_point_from_json(value) {
            if let Some((x, y)) = self.normalized_to_monitor_local(nx, ny) {
                return (x, y);
            }
        }
        (
            value["x"].as_i64().unwrap_or(0) as i32,
            value["y"].as_i64().unwrap_or(0) as i32,
        )
    }

    fn normalized_video_point_from_json(&self, value: &serde_json::Value) -> Option<(f64, f64)> {
        let nx = value
            .get("normalized_x")
            .or_else(|| value.get("nx"))
            .and_then(|v| v.as_f64());
        let ny = value
            .get("normalized_y")
            .or_else(|| value.get("ny"))
            .and_then(|v| v.as_f64());
        if let (Some(nx), Some(ny)) = (nx, ny) {
            return Some((nx, ny));
        }

        let view_x = value.get("view_x").and_then(|v| v.as_f64())?;
        let view_y = value.get("view_y").and_then(|v| v.as_f64())?;
        let view_w = value.get("view_w").and_then(|v| v.as_f64())?;
        let view_h = value.get("view_h").and_then(|v| v.as_f64())?;
        let video_w = value.get("video_w").and_then(|v| v.as_f64())?;
        let video_h = value.get("video_h").and_then(|v| v.as_f64())?;
        view_point_to_normalized_video(view_x, view_y, view_w, view_h, video_w, video_h)
    }

    fn normalized_to_monitor_local(&self, nx: f64, ny: f64) -> Option<(i32, i32)> {
        let control = self.session_control.as_ref()?;
        let guard = control.lock().ok()?;
        let monitor = guard.selected_monitor()?;
        let geometry = guard.stream_geometry(monitor.width as f64, monitor.height as f64)?;
        let (desktop_x, desktop_y) = geometry.normalized_to_desktop(nx, ny);
        Some((
            (desktop_x - monitor.x as f64).round() as i32,
            (desktop_y - monitor.y as f64).round() as i32,
        ))
    }

    fn focus_selected_window_once(&self) {
        let Some(control) = &self.session_control else {
            return;
        };
        let window_id = {
            let Ok(mut guard) = control.lock() else {
                return;
            };
            guard.selected_window_to_focus()
        };
        if let Some(window_id) = window_id {
            match crate::window_list::focus_window(window_id) {
                Ok(()) => debug!("focused selected window before input: {window_id}"),
                Err(e) => debug!("selected window focus skipped: {e:#}"),
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn system_command(&mut self, command: &str) -> Result<()> {
        match command {
            "spotlight" | "start" => macos_key_code(49, true)?,
            "app_switcher" => macos_key_code(48, true)?,
            "mission_control" | "task_view" => macos_key_code(99, false)?,
            "show_desktop" => macos_key_code(103, true)?,
            "finder" | "explorer" => {
                std::process::Command::new("open")
                    .args(["-a", "Finder"])
                    .status()
                    .map_err(|e| anyhow::anyhow!("open Finder: {e}"))?;
            }
            "launchpad" => {
                std::process::Command::new("open")
                    .args(["-a", "Launchpad"])
                    .status()
                    .map_err(|e| anyhow::anyhow!("open Launchpad: {e}"))?;
            }
            _ => {}
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn system_command(&mut self, command: &str) -> Result<()> {
        match command {
            "spotlight" | "start" => std::process::Command::new("sh")
                .arg("-c")
                .arg("command -v rofi >/dev/null && rofi -show drun || command -v wofi >/dev/null && wofi --show drun || true")
                .status()
                .map(|_| ())
                .map_err(|e| anyhow::anyhow!("Linux launcher: {e}"))?,
            "app_switcher" => self.process(InputEvent::KeyPress {
                key: KeyCode::Tab,
                modifiers: Modifiers {
                    alt: true,
                    ..Modifiers::default()
                },
            })?,
            "show_desktop" => self.process(InputEvent::KeyPress {
                key: KeyCode::D,
                modifiers: Modifiers {
                    meta: true,
                    ..Modifiers::default()
                },
            })?,
            _ => {}
        }
        Ok(())
    }

    #[cfg(all(
        not(target_os = "windows"),
        not(target_os = "macos"),
        not(target_os = "linux")
    ))]
    fn system_command(&mut self, _command: &str) -> Result<()> {
        Ok(())
    }

    /// Move mouse cursor (Task 048)
    #[cfg(target_os = "windows")]
    fn mouse_move(&mut self, x: i32, y: i32, relative: bool) -> Result<()> {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_MOVE,
            MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
            SM_YVIRTUALSCREEN,
        };

        let (abs_x, abs_y) = if relative {
            (self.last_mouse_pos.0 + x, self.last_mouse_pos.1 + y)
        } else {
            // Mobile sends monitor-local pixels; translate to virtual-desktop coords.
            let (offset_x, offset_y) = self.selected_monitor_offset();
            (x + offset_x, y + offset_y)
        };

        self.last_mouse_pos = (abs_x, abs_y);

        unsafe {
            let virt_left = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let virt_top = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let screen_width = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let screen_height = GetSystemMetrics(SM_CYVIRTUALSCREEN);

            // Normalized 0–65535 across the full virtual desktop (MOUSEEVENTF_VIRTUALDESK).
            let norm_x = ((abs_x - virt_left) as f64 / screen_width as f64 * 65535.0) as i32;
            let norm_y = ((abs_y - virt_top) as f64 / screen_height as f64 * 65535.0) as i32;

            let input = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: norm_x,
                        dy: norm_y,
                        mouseData: 0,
                        dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };

            SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
        }

        debug!("Mouse move: ({}, {})", abs_x, abs_y);
        Ok(())
    }

    /// Virtual-desktop origin offset for the monitor currently being captured.
    #[cfg(target_os = "windows")]
    fn selected_monitor_offset(&self) -> (i32, i32) {
        let Some(control) = &self.session_control else {
            return (0, 0);
        };
        let Ok(guard) = control.lock() else {
            return (0, 0);
        };
        guard
            .selected_monitor()
            .map(|m| (m.x, m.y))
            .unwrap_or((0, 0))
    }

    #[cfg(target_os = "macos")]
    fn mouse_move(&mut self, x: i32, y: i32, relative: bool) -> Result<()> {
        use enigo::{Coordinate, Mouse};

        let mut enigo = macos_enigo()?;
        let (target_x, target_y, coordinate) = if relative {
            (x, y, Coordinate::Rel)
        } else {
            let (point_x, point_y) = self.macos_remote_pixel_to_display_point(x, y);
            (point_x, point_y, Coordinate::Abs)
        };
        enigo
            .move_mouse(target_x, target_y, coordinate)
            .map_err(|e| anyhow::anyhow!("macOS mouse move: {e}"))?;
        debug!(
            "Mouse move: ({}, {}) {:?} from ({}, {})",
            target_x, target_y, coordinate, x, y
        );
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn macos_remote_pixel_to_display_point(&self, x: i32, y: i32) -> (i32, i32) {
        let Some(control) = &self.session_control else {
            return (x, y);
        };
        let Ok(guard) = control.lock() else {
            return (x, y);
        };
        let Some(monitor) = guard.selected_monitor() else {
            return (x, y);
        };
        let scale = if monitor.scale_factor.is_finite() && monitor.scale_factor > 0.1 {
            monitor.scale_factor as f64
        } else {
            1.0
        };
        (
            ((monitor.x + x) as f64 / scale).round() as i32,
            ((monitor.y + y) as f64 / scale).round() as i32,
        )
    }

    #[cfg(target_os = "linux")]
    fn mouse_move(&mut self, x: i32, y: i32, relative: bool) -> Result<()> {
        crate::input_linux::move_mouse(x, y, relative)
    }

    #[cfg(all(
        not(target_os = "windows"),
        not(target_os = "macos"),
        not(target_os = "linux")
    ))]
    fn mouse_move(&mut self, x: i32, y: i32, _relative: bool) -> Result<()> {
        debug!("Mouse move: ({}, {}) [stub]", x, y);
        Ok(())
    }

    /// Mouse button down
    #[cfg(target_os = "windows")]
    fn mouse_down(&mut self, button: MouseButton) -> Result<()> {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_MIDDLEDOWN,
            MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_XDOWN, MOUSEINPUT,
        };

        let (flags, data) = match button {
            MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, 0),
            MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, 0),
            MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, 0),
            MouseButton::X1 => (MOUSEEVENTF_XDOWN, 1),
            MouseButton::X2 => (MOUSEEVENTF_XDOWN, 2),
        };

        unsafe {
            let input = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: 0,
                        dy: 0,
                        mouseData: data,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };

            SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
        }

        debug!("Mouse down: {:?}", button);
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn mouse_down(&mut self, button: MouseButton) -> Result<()> {
        use enigo::{Direction, Mouse};

        if let Some(button) = map_macos_button(button) {
            let mut enigo = macos_enigo()?;
            enigo
                .button(button, Direction::Press)
                .map_err(|e| anyhow::anyhow!("macOS mouse down: {e}"))?;
        } else {
            debug!("Mouse down unsupported on macOS: {:?}", button);
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn mouse_down(&mut self, button: MouseButton) -> Result<()> {
        crate::input_linux::mouse_button(button, true)
    }

    #[cfg(all(
        not(target_os = "windows"),
        not(target_os = "macos"),
        not(target_os = "linux")
    ))]
    fn mouse_down(&mut self, button: MouseButton) -> Result<()> {
        debug!("Mouse down: {:?} [stub]", button);
        Ok(())
    }

    /// Mouse button up
    #[cfg(target_os = "windows")]
    fn mouse_up(&mut self, button: MouseButton) -> Result<()> {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEUP,
            MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_XUP, MOUSEINPUT,
        };

        let (flags, data) = match button {
            MouseButton::Left => (MOUSEEVENTF_LEFTUP, 0),
            MouseButton::Right => (MOUSEEVENTF_RIGHTUP, 0),
            MouseButton::Middle => (MOUSEEVENTF_MIDDLEUP, 0),
            MouseButton::X1 => (MOUSEEVENTF_XUP, 1),
            MouseButton::X2 => (MOUSEEVENTF_XUP, 2),
        };

        unsafe {
            let input = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: 0,
                        dy: 0,
                        mouseData: data,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };

            SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
        }

        debug!("Mouse up: {:?}", button);
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn mouse_up(&mut self, button: MouseButton) -> Result<()> {
        use enigo::{Direction, Mouse};

        if let Some(button) = map_macos_button(button) {
            let mut enigo = macos_enigo()?;
            enigo
                .button(button, Direction::Release)
                .map_err(|e| anyhow::anyhow!("macOS mouse up: {e}"))?;
        } else {
            debug!("Mouse up unsupported on macOS: {:?}", button);
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn mouse_up(&mut self, button: MouseButton) -> Result<()> {
        crate::input_linux::mouse_button(button, false)
    }

    #[cfg(all(
        not(target_os = "windows"),
        not(target_os = "macos"),
        not(target_os = "linux")
    ))]
    fn mouse_up(&mut self, button: MouseButton) -> Result<()> {
        debug!("Mouse up: {:?} [stub]", button);
        Ok(())
    }

    /// Mouse scroll
    #[cfg(target_os = "windows")]
    fn mouse_scroll(&mut self, delta_x: i32, delta_y: i32) -> Result<()> {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_WHEEL,
            MOUSEINPUT,
        };

        // Vertical scroll
        if delta_y != 0 {
            unsafe {
                let input = INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dx: 0,
                            dy: 0,
                            mouseData: (delta_y * 120) as u32, // WHEEL_DELTA = 120
                            dwFlags: MOUSEEVENTF_WHEEL,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                };

                SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
            }
        }

        // Horizontal scroll
        if delta_x != 0 {
            unsafe {
                let input = INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dx: 0,
                            dy: 0,
                            mouseData: (delta_x * 120) as u32,
                            dwFlags: MOUSEEVENTF_HWHEEL,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                };

                SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
            }
        }

        debug!("Mouse scroll: ({}, {})", delta_x, delta_y);
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn mouse_scroll(&mut self, delta_x: i32, delta_y: i32) -> Result<()> {
        use enigo::{Axis, Mouse};

        let mut enigo = macos_enigo()?;
        if delta_y != 0 {
            enigo
                .scroll(delta_y, Axis::Vertical)
                .map_err(|e| anyhow::anyhow!("macOS vertical scroll: {e}"))?;
        }
        if delta_x != 0 {
            enigo
                .scroll(delta_x, Axis::Horizontal)
                .map_err(|e| anyhow::anyhow!("macOS horizontal scroll: {e}"))?;
        }
        debug!("Mouse scroll: ({}, {})", delta_x, delta_y);
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn mouse_scroll(&mut self, delta_x: i32, delta_y: i32) -> Result<()> {
        crate::input_linux::scroll(delta_x, delta_y)
    }

    #[cfg(all(
        not(target_os = "windows"),
        not(target_os = "macos"),
        not(target_os = "linux")
    ))]
    fn mouse_scroll(&mut self, delta_x: i32, delta_y: i32) -> Result<()> {
        debug!("Mouse scroll: ({}, {}) [stub]", delta_x, delta_y);
        Ok(())
    }

    /// Key down (Task 049)
    #[cfg(target_os = "windows")]
    fn key_down(&mut self, key: KeyCode, modifiers: Modifiers) -> Result<()> {
        use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT};

        // Send modifier keys first
        let mut inputs = Vec::new();

        if modifiers.ctrl {
            inputs.push(self.create_key_input(0x11, false)); // VK_CONTROL
        }
        if modifiers.alt {
            inputs.push(self.create_key_input(0x12, false)); // VK_MENU
        }
        if modifiers.shift {
            inputs.push(self.create_key_input(0x10, false)); // VK_SHIFT
        }
        if modifiers.meta {
            inputs.push(self.create_key_input(0x5B, false)); // VK_LWIN
        }

        // Send the main key
        inputs.push(self.create_key_input(self.key_to_vk(key), false));

        unsafe {
            SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }

        debug!("Key down: {:?} {:?}", key, modifiers);
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn key_down(&mut self, key: KeyCode, modifiers: Modifiers) -> Result<()> {
        use enigo::{Direction, Keyboard};

        self.apply_macos_modifiers(modifiers, Direction::Press)?;
        if let Some(key) = map_macos_key(key) {
            let mut enigo = macos_enigo()?;
            enigo
                .key(key, Direction::Press)
                .map_err(|e| anyhow::anyhow!("macOS key down: {e}"))?;
        } else {
            debug!("Key down unsupported on macOS: {:?}", key);
        }
        debug!("input event: key code={:?} modifiers={:?}", key, modifiers);
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn key_down(&mut self, key: KeyCode, modifiers: Modifiers) -> Result<()> {
        crate::input_linux::key(key, modifiers, true)
    }

    #[cfg(all(
        not(target_os = "windows"),
        not(target_os = "macos"),
        not(target_os = "linux")
    ))]
    fn key_down(&mut self, key: KeyCode, modifiers: Modifiers) -> Result<()> {
        debug!("Key down: {:?} {:?} [stub]", key, modifiers);
        Ok(())
    }

    /// Key up
    #[cfg(target_os = "windows")]
    fn key_up(&mut self, key: KeyCode, modifiers: Modifiers) -> Result<()> {
        use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT};

        let mut inputs = Vec::new();

        // Release the main key first
        inputs.push(self.create_key_input(self.key_to_vk(key), true));

        // Then release modifiers
        if modifiers.meta {
            inputs.push(self.create_key_input(0x5B, true));
        }
        if modifiers.shift {
            inputs.push(self.create_key_input(0x10, true));
        }
        if modifiers.alt {
            inputs.push(self.create_key_input(0x12, true));
        }
        if modifiers.ctrl {
            inputs.push(self.create_key_input(0x11, true));
        }

        unsafe {
            SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }

        debug!("Key up: {:?} {:?}", key, modifiers);
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn key_up(&mut self, key: KeyCode, modifiers: Modifiers) -> Result<()> {
        use enigo::{Direction, Keyboard};

        if let Some(key) = map_macos_key(key) {
            let mut enigo = macos_enigo()?;
            enigo
                .key(key, Direction::Release)
                .map_err(|e| anyhow::anyhow!("macOS key up: {e}"))?;
        } else {
            debug!("Key up unsupported on macOS: {:?}", key);
        }
        self.apply_macos_modifiers(modifiers, Direction::Release)?;
        debug!("Key up: {:?} {:?}", key, modifiers);
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn key_up(&mut self, key: KeyCode, modifiers: Modifiers) -> Result<()> {
        crate::input_linux::key(key, modifiers, false)
    }

    #[cfg(all(
        not(target_os = "windows"),
        not(target_os = "macos"),
        not(target_os = "linux")
    ))]
    fn key_up(&mut self, key: KeyCode, modifiers: Modifiers) -> Result<()> {
        debug!("Key up: {:?} {:?} [stub]", key, modifiers);
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn apply_macos_modifiers(
        &mut self,
        modifiers: Modifiers,
        direction: enigo::Direction,
    ) -> Result<()> {
        use enigo::{Key, Keyboard};

        let mut enigo = macos_enigo()?;
        if modifiers.ctrl {
            enigo
                .key(Key::Control, direction)
                .map_err(|e| anyhow::anyhow!("macOS control modifier: {e}"))?;
        }
        if modifiers.alt {
            enigo
                .key(Key::Option, direction)
                .map_err(|e| anyhow::anyhow!("macOS option modifier: {e}"))?;
        }
        if modifiers.shift {
            enigo
                .key(Key::Shift, direction)
                .map_err(|e| anyhow::anyhow!("macOS shift modifier: {e}"))?;
        }
        if modifiers.meta {
            enigo
                .key(Key::Meta, direction)
                .map_err(|e| anyhow::anyhow!("macOS meta modifier: {e}"))?;
        }

        Ok(())
    }

    /// Type text (simulates typing)
    #[cfg(target_os = "macos")]
    fn type_text(&mut self, text: &str) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        debug!("input event: text len={}", text.chars().count());

        let previous_clipboard = self.clipboard_get().ok();
        self.clipboard_set(text)?;
        std::thread::sleep(std::time::Duration::from_millis(20));

        let paste_result = macos_send_paste_shortcut();
        std::thread::sleep(std::time::Duration::from_millis(100));

        if let Some(previous_clipboard) = previous_clipboard {
            let _ = self.clipboard_set(&previous_clipboard);
        }

        paste_result
    }

    #[cfg(all(not(target_os = "macos"), not(target_os = "linux")))]
    fn type_text(&mut self, text: &str) -> Result<()> {
        for c in text.chars() {
            self.type_char(c)?;
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn type_text(&mut self, text: &str) -> Result<()> {
        crate::input_linux::type_text(text)
    }

    #[cfg(target_os = "windows")]
    fn type_char(&mut self, c: char) -> Result<()> {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
            KEYEVENTF_UNICODE,
        };

        unsafe {
            let inputs = [
                INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(0),
                            wScan: c as u16,
                            dwFlags: KEYEVENTF_UNICODE,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                },
                INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(0),
                            wScan: c as u16,
                            dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                },
            ];

            SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }

        Ok(())
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    fn type_char(&mut self, c: char) -> Result<()> {
        debug!("Type char: {} [stub]", c);
        Ok(())
    }

    /// Set clipboard content (Task 053)
    #[cfg(target_os = "windows")]
    fn clipboard_set(&self, text: &str) -> Result<()> {
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
        };
        use windows::Win32::System::Memory::{
            GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
        };

        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let size = wide.len() * 2;

        unsafe {
            OpenClipboard(None)?;
            EmptyClipboard()?;

            let hmem = GlobalAlloc(GMEM_MOVEABLE, size)?;
            let ptr = GlobalLock(hmem);
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr as *mut u16, wide.len());
            GlobalUnlock(hmem)?;

            SetClipboardData(13, HANDLE(hmem.0 as isize))?; // CF_UNICODETEXT = 13
            CloseClipboard()?;
        }

        debug!("Clipboard set: {} chars", text.len());
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn clipboard_set(&self, text: &str) -> Result<()> {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let mut child = Command::new("pbcopy")
            .stdin(Stdio::piped())
            .spawn()
            .context("start pbcopy")?;
        child
            .stdin
            .as_mut()
            .context("open pbcopy stdin")?
            .write_all(text.as_bytes())
            .context("write pbcopy stdin")?;
        let status = child.wait().context("wait for pbcopy")?;
        if !status.success() {
            anyhow::bail!("pbcopy exited with {status}");
        }

        debug!("Clipboard set: {} chars", text.len());
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn clipboard_set(&self, text: &str) -> Result<()> {
        crate::input_linux::set_clipboard(text)
    }

    #[cfg(all(
        not(target_os = "windows"),
        not(target_os = "macos"),
        not(target_os = "linux")
    ))]
    fn clipboard_set(&self, text: &str) -> Result<()> {
        debug!("Clipboard set: {} chars [stub]", text.len());
        Ok(())
    }

    /// Get clipboard content
    #[cfg(target_os = "windows")]
    fn clipboard_get(&self) -> Result<String> {
        use windows::Win32::System::DataExchange::{
            CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
        };
        use windows::Win32::System::Memory::GlobalLock;

        unsafe {
            if IsClipboardFormatAvailable(13).is_err() {
                // CF_UNICODETEXT
                return Ok(String::new());
            }

            OpenClipboard(None)?;

            let handle = GetClipboardData(13)?;
            let hglobal = windows::Win32::Foundation::HGLOBAL(handle.0 as *mut std::ffi::c_void);
            let ptr = GlobalLock(hglobal);

            let mut len = 0;
            let p = ptr as *const u16;
            while *p.add(len) != 0 {
                len += 1;
            }

            let slice = std::slice::from_raw_parts(p, len);
            let text = String::from_utf16_lossy(slice);

            CloseClipboard()?;

            debug!("Clipboard get: {} chars", text.len());
            Ok(text)
        }
    }

    #[cfg(target_os = "macos")]
    fn clipboard_get(&self) -> Result<String> {
        let output = std::process::Command::new("pbpaste")
            .output()
            .context("run pbpaste")?;
        if !output.status.success() {
            anyhow::bail!("pbpaste exited with {}", output.status);
        }
        let text = String::from_utf8(output.stdout).context("decode pbpaste output as UTF-8")?;
        debug!("Clipboard get: {} chars", text.len());
        Ok(text)
    }

    #[cfg(target_os = "linux")]
    fn clipboard_get(&self) -> Result<String> {
        crate::input_linux::get_clipboard()
    }

    #[cfg(all(
        not(target_os = "windows"),
        not(target_os = "macos"),
        not(target_os = "linux")
    ))]
    fn clipboard_get(&self) -> Result<String> {
        debug!("Clipboard get [stub]");
        Ok(String::new())
    }

    /// Helper to create keyboard input
    #[cfg(target_os = "windows")]
    fn create_key_input(
        &self,
        vk: u16,
        key_up: bool,
    ) -> windows::Win32::UI::Input::KeyboardAndMouse::INPUT {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
        };

        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: 0,
                    dwFlags: if key_up {
                        KEYEVENTF_KEYUP
                    } else {
                        windows::Win32::UI::Input::KeyboardAndMouse::KEYBD_EVENT_FLAGS(0)
                    },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    /// Convert KeyCode to Windows virtual key code
    #[cfg(target_os = "windows")]
    fn key_to_vk(&self, key: KeyCode) -> u16 {
        match key {
            KeyCode::A => 0x41,
            KeyCode::B => 0x42,
            KeyCode::C => 0x43,
            KeyCode::D => 0x44,
            KeyCode::E => 0x45,
            KeyCode::F => 0x46,
            KeyCode::G => 0x47,
            KeyCode::H => 0x48,
            KeyCode::I => 0x49,
            KeyCode::J => 0x4A,
            KeyCode::K => 0x4B,
            KeyCode::L => 0x4C,
            KeyCode::M => 0x4D,
            KeyCode::N => 0x4E,
            KeyCode::O => 0x4F,
            KeyCode::P => 0x50,
            KeyCode::Q => 0x51,
            KeyCode::R => 0x52,
            KeyCode::S => 0x53,
            KeyCode::T => 0x54,
            KeyCode::U => 0x55,
            KeyCode::V => 0x56,
            KeyCode::W => 0x57,
            KeyCode::X => 0x58,
            KeyCode::Y => 0x59,
            KeyCode::Z => 0x5A,

            KeyCode::Num0 => 0x30,
            KeyCode::Num1 => 0x31,
            KeyCode::Num2 => 0x32,
            KeyCode::Num3 => 0x33,
            KeyCode::Num4 => 0x34,
            KeyCode::Num5 => 0x35,
            KeyCode::Num6 => 0x36,
            KeyCode::Num7 => 0x37,
            KeyCode::Num8 => 0x38,
            KeyCode::Num9 => 0x39,

            KeyCode::F1 => 0x70,
            KeyCode::F2 => 0x71,
            KeyCode::F3 => 0x72,
            KeyCode::F4 => 0x73,
            KeyCode::F5 => 0x74,
            KeyCode::F6 => 0x75,
            KeyCode::F7 => 0x76,
            KeyCode::F8 => 0x77,
            KeyCode::F9 => 0x78,
            KeyCode::F10 => 0x79,
            KeyCode::F11 => 0x7A,
            KeyCode::F12 => 0x7B,

            KeyCode::Escape => 0x1B,
            KeyCode::Tab => 0x09,
            KeyCode::CapsLock => 0x14,
            KeyCode::Space => 0x20,
            KeyCode::Backspace => 0x08,
            KeyCode::Enter => 0x0D,
            KeyCode::Delete => 0x2E,
            KeyCode::Insert => 0x2D,
            KeyCode::Home => 0x24,
            KeyCode::End => 0x23,
            KeyCode::PageUp => 0x21,
            KeyCode::PageDown => 0x22,

            KeyCode::Up => 0x26,
            KeyCode::Down => 0x28,
            KeyCode::Left => 0x25,
            KeyCode::Right => 0x27,

            KeyCode::LeftShift => 0xA0,
            KeyCode::RightShift => 0xA1,
            KeyCode::LeftCtrl => 0xA2,
            KeyCode::RightCtrl => 0xA3,
            KeyCode::LeftAlt => 0xA4,
            KeyCode::RightAlt => 0xA5,
            KeyCode::LeftMeta => 0x5B,
            KeyCode::RightMeta => 0x5C,

            _ => 0x00,
        }
    }
}

#[cfg(target_os = "macos")]
fn macos_enigo() -> Result<enigo::Enigo> {
    enigo::Enigo::new(&enigo::Settings::default())
        .map_err(|e| anyhow::anyhow!("initialize macOS input: {e}"))
}

#[cfg(target_os = "macos")]
fn macos_send_paste_shortcut() -> Result<()> {
    use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation};
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};

    const KEYCODE_V: u16 = 9;

    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
        .map_err(|_| anyhow::anyhow!("create macOS event source"))?;
    for key_down in [true, false] {
        let event = CGEvent::new_keyboard_event(source.clone(), KEYCODE_V, key_down)
            .map_err(|_| anyhow::anyhow!("create macOS paste event"))?;
        event.set_flags(CGEventFlags::CGEventFlagCommand);
        event.post(CGEventTapLocation::HID);
    }

    Ok(())
}

#[cfg(target_os = "macos")]
fn macos_key_code(key_code: u16, command: bool) -> Result<()> {
    use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation};
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};

    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
        .map_err(|_| anyhow::anyhow!("create macOS event source"))?;
    for key_down in [true, false] {
        let event = CGEvent::new_keyboard_event(source.clone(), key_code, key_down)
            .map_err(|_| anyhow::anyhow!("create macOS key event"))?;
        if command {
            event.set_flags(CGEventFlags::CGEventFlagCommand);
        }
        event.post(CGEventTapLocation::HID);
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn map_macos_button(button: MouseButton) -> Option<enigo::Button> {
    match button {
        MouseButton::Left => Some(enigo::Button::Left),
        MouseButton::Right => Some(enigo::Button::Right),
        MouseButton::Middle => Some(enigo::Button::Middle),
        MouseButton::X1 | MouseButton::X2 => None,
    }
}

#[cfg(target_os = "macos")]
fn map_macos_key(key: KeyCode) -> Option<enigo::Key> {
    use enigo::Key;

    let key = match key {
        KeyCode::A => Key::Unicode('a'),
        KeyCode::B => Key::Unicode('b'),
        KeyCode::C => Key::Unicode('c'),
        KeyCode::D => Key::Unicode('d'),
        KeyCode::E => Key::Unicode('e'),
        KeyCode::F => Key::Unicode('f'),
        KeyCode::G => Key::Unicode('g'),
        KeyCode::H => Key::Unicode('h'),
        KeyCode::I => Key::Unicode('i'),
        KeyCode::J => Key::Unicode('j'),
        KeyCode::K => Key::Unicode('k'),
        KeyCode::L => Key::Unicode('l'),
        KeyCode::M => Key::Unicode('m'),
        KeyCode::N => Key::Unicode('n'),
        KeyCode::O => Key::Unicode('o'),
        KeyCode::P => Key::Unicode('p'),
        KeyCode::Q => Key::Unicode('q'),
        KeyCode::R => Key::Unicode('r'),
        KeyCode::S => Key::Unicode('s'),
        KeyCode::T => Key::Unicode('t'),
        KeyCode::U => Key::Unicode('u'),
        KeyCode::V => Key::Unicode('v'),
        KeyCode::W => Key::Unicode('w'),
        KeyCode::X => Key::Unicode('x'),
        KeyCode::Y => Key::Unicode('y'),
        KeyCode::Z => Key::Unicode('z'),

        KeyCode::Num0 | KeyCode::Numpad0 => Key::Unicode('0'),
        KeyCode::Num1 | KeyCode::Numpad1 => Key::Unicode('1'),
        KeyCode::Num2 | KeyCode::Numpad2 => Key::Unicode('2'),
        KeyCode::Num3 | KeyCode::Numpad3 => Key::Unicode('3'),
        KeyCode::Num4 | KeyCode::Numpad4 => Key::Unicode('4'),
        KeyCode::Num5 | KeyCode::Numpad5 => Key::Unicode('5'),
        KeyCode::Num6 | KeyCode::Numpad6 => Key::Unicode('6'),
        KeyCode::Num7 | KeyCode::Numpad7 => Key::Unicode('7'),
        KeyCode::Num8 | KeyCode::Numpad8 => Key::Unicode('8'),
        KeyCode::Num9 | KeyCode::Numpad9 => Key::Unicode('9'),

        KeyCode::F1 => Key::F1,
        KeyCode::F2 => Key::F2,
        KeyCode::F3 => Key::F3,
        KeyCode::F4 => Key::F4,
        KeyCode::F5 => Key::F5,
        KeyCode::F6 => Key::F6,
        KeyCode::F7 => Key::F7,
        KeyCode::F8 => Key::F8,
        KeyCode::F9 => Key::F9,
        KeyCode::F10 => Key::F10,
        KeyCode::F11 => Key::F11,
        KeyCode::F12 => Key::F12,

        KeyCode::Escape => Key::Escape,
        KeyCode::Tab => Key::Tab,
        KeyCode::CapsLock => Key::CapsLock,
        KeyCode::Space => Key::Space,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Enter | KeyCode::NumpadEnter => Key::Return,
        KeyCode::Delete => Key::Delete,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,

        KeyCode::Up => Key::UpArrow,
        KeyCode::Down => Key::DownArrow,
        KeyCode::Left => Key::LeftArrow,
        KeyCode::Right => Key::RightArrow,

        KeyCode::LeftShift => Key::LShift,
        KeyCode::RightShift => Key::RShift,
        KeyCode::LeftCtrl => Key::LControl,
        KeyCode::RightCtrl => Key::RControl,
        KeyCode::LeftAlt => Key::Option,
        KeyCode::RightAlt => Key::ROption,
        KeyCode::LeftMeta => Key::Meta,
        KeyCode::RightMeta => Key::RCommand,

        KeyCode::Minus | KeyCode::NumpadSubtract => Key::Unicode('-'),
        KeyCode::Equals => Key::Unicode('='),
        KeyCode::LeftBracket => Key::Unicode('['),
        KeyCode::RightBracket => Key::Unicode(']'),
        KeyCode::Backslash => Key::Unicode('\\'),
        KeyCode::Semicolon => Key::Unicode(';'),
        KeyCode::Quote => Key::Unicode('\''),
        KeyCode::Grave => Key::Unicode('`'),
        KeyCode::Comma => Key::Unicode(','),
        KeyCode::Period | KeyCode::NumpadDecimal => Key::Unicode('.'),
        KeyCode::Slash | KeyCode::NumpadDivide => Key::Unicode('/'),
        KeyCode::NumpadAdd => Key::Unicode('+'),
        KeyCode::NumpadMultiply => Key::Unicode('*'),

        KeyCode::VolumeUp => Key::VolumeUp,
        KeyCode::VolumeDown => Key::VolumeDown,
        KeyCode::VolumeMute => Key::VolumeMute,
        KeyCode::MediaPlayPause => Key::MediaPlayPause,
        KeyCode::MediaNext => Key::MediaNextTrack,
        KeyCode::MediaPrev => Key::MediaPrevTrack,

        KeyCode::Insert
        | KeyCode::NumLock
        | KeyCode::MediaStop
        | KeyCode::PrintScreen
        | KeyCode::ScrollLock
        | KeyCode::Pause => return None,
    };

    Some(key)
}

fn parse_mouse_button(value: &str) -> MouseButton {
    match value.to_lowercase().as_str() {
        "right" => MouseButton::Right,
        "middle" => MouseButton::Middle,
        "x1" => MouseButton::X1,
        "x2" => MouseButton::X2,
        _ => MouseButton::Left,
    }
}

fn parse_modifiers(value: &serde_json::Value) -> Modifiers {
    Modifiers {
        ctrl: value["ctrl"].as_bool().unwrap_or(false),
        alt: value["alt"].as_bool().unwrap_or(false),
        shift: value["shift"].as_bool().unwrap_or(false),
        meta: value["meta"].as_bool().unwrap_or(false),
    }
}

fn parse_key_code(value: &str) -> KeyCode {
    match value.to_uppercase().as_str() {
        "A" => KeyCode::A,
        "B" => KeyCode::B,
        "C" => KeyCode::C,
        "D" => KeyCode::D,
        "E" => KeyCode::E,
        "F" => KeyCode::F,
        "G" => KeyCode::G,
        "H" => KeyCode::H,
        "I" => KeyCode::I,
        "J" => KeyCode::J,
        "K" => KeyCode::K,
        "L" => KeyCode::L,
        "M" => KeyCode::M,
        "N" => KeyCode::N,
        "O" => KeyCode::O,
        "P" => KeyCode::P,
        "Q" => KeyCode::Q,
        "R" => KeyCode::R,
        "S" => KeyCode::S,
        "T" => KeyCode::T,
        "U" => KeyCode::U,
        "V" => KeyCode::V,
        "W" => KeyCode::W,
        "X" => KeyCode::X,
        "Y" => KeyCode::Y,
        "Z" => KeyCode::Z,
        "0" => KeyCode::Num0,
        "1" => KeyCode::Num1,
        "2" => KeyCode::Num2,
        "3" => KeyCode::Num3,
        "4" => KeyCode::Num4,
        "5" => KeyCode::Num5,
        "6" => KeyCode::Num6,
        "7" => KeyCode::Num7,
        "8" => KeyCode::Num8,
        "9" => KeyCode::Num9,
        "ESC" | "ESCAPE" => KeyCode::Escape,
        "TAB" => KeyCode::Tab,
        "ENTER" => KeyCode::Enter,
        "BACKSPACE" => KeyCode::Backspace,
        "DELETE" => KeyCode::Delete,
        "HOME" => KeyCode::Home,
        "END" => KeyCode::End,
        "PAGEUP" => KeyCode::PageUp,
        "PAGEDOWN" => KeyCode::PageDown,
        "UP" | "ARROWUP" => KeyCode::Up,
        "DOWN" | "ARROWDOWN" => KeyCode::Down,
        "LEFT" | "ARROWLEFT" => KeyCode::Left,
        "RIGHT" | "ARROWRIGHT" => KeyCode::Right,
        "F1" => KeyCode::F1,
        "F2" => KeyCode::F2,
        "F3" => KeyCode::F3,
        "F4" => KeyCode::F4,
        "F5" => KeyCode::F5,
        "F6" => KeyCode::F6,
        "F7" => KeyCode::F7,
        "F8" => KeyCode::F8,
        "F9" => KeyCode::F9,
        "F10" => KeyCode::F10,
        "F11" => KeyCode::F11,
        "F12" => KeyCode::F12,
        "SPACE" => KeyCode::Space,
        _ => KeyCode::Space,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_modifiers() {
        let mods = Modifiers::ctrl();
        assert!(mods.ctrl);
        assert!(!mods.alt);
    }

    #[test]
    fn test_input_event_serialization() {
        let event = InputEvent::MouseMove {
            x: 100,
            y: 200,
            relative: false,
        };
        let json = serde_json::to_string(&event).unwrap();
        assert!(json.contains("MouseMove"));
    }

    #[test]
    fn view_only_and_confirmation_block_mutating_input() {
        let mut handler = InputHandler::new().unwrap();
        handler.set_policy(InputPolicy {
            view_only: true,
            ..InputPolicy::default()
        });
        assert!(handler.enforce_policy("mouse").is_err());

        handler.set_policy(InputPolicy {
            require_control_confirmation: true,
            ..InputPolicy::default()
        });
        assert!(handler.enforce_policy("mouse").is_err());
        handler
            .process_json(r#"{"type":"control_confirmed"}"#)
            .unwrap();
        assert!(handler.enforce_policy("mouse").is_ok());
    }

    #[test]
    fn input_rate_limiter_throttles_burst() {
        let mut handler = InputHandler::new().unwrap();
        handler.set_policy(InputPolicy {
            input_rate_limit_per_sec: 1,
            input_burst: 1,
            ..InputPolicy::default()
        });
        assert!(handler.enforce_policy("mouse").is_ok());
        assert!(handler.enforce_policy("mouse").is_err());
    }

    #[test]
    fn clipboard_cap_rejects_oversized_text() {
        let mut handler = InputHandler::new().unwrap();
        handler.set_policy(InputPolicy {
            max_clipboard_bytes: 3,
            ..InputPolicy::default()
        });
        assert!(handler.enforce_clipboard_limit("abc").is_ok());
        assert!(handler.enforce_clipboard_limit("abcd").is_err());
    }
}

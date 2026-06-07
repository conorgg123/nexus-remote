//! Visible top-level window/app enumeration and focus.

#[cfg(target_os = "windows")]
use anyhow::Context;
use anyhow::Result;
use serde::Serialize;
#[cfg(target_os = "macos")]
use std::process::Command;
#[cfg(target_os = "macos")]
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Serialize)]
pub struct WindowEntry {
    pub hwnd: isize,
    pub title: String,
    pub app: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<i32>,
}

#[cfg(target_os = "windows")]
pub fn list_visible_windows() -> Vec<WindowEntry> {
    use std::sync::Mutex;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowTextW, IsWindowVisible,
    };

    static COLLECT: Mutex<Vec<WindowEntry>> = Mutex::new(Vec::new());

    unsafe extern "system" fn enum_proc(hwnd: HWND, _: LPARAM) -> BOOL {
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return BOOL(1);
            }
            let mut buf = vec![0u16; (len + 1) as usize];
            let read = GetWindowTextW(hwnd, &mut buf);
            if read == 0 {
                return BOOL(1);
            }
            let title = String::from_utf16_lossy(&buf[..read as usize])
                .trim()
                .to_string();
            if title.is_empty() {
                return BOOL(1);
            }
            if let Ok(mut list) = COLLECT.lock() {
                list.push(WindowEntry {
                    hwnd: hwnd.0,
                    title,
                    app: String::new(),
                    kind: "window".to_string(),
                    x: None,
                    y: None,
                    width: None,
                    height: None,
                });
            }
        }
        BOOL(1)
    }

    if let Ok(mut list) = COLLECT.lock() {
        list.clear();
    }

    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(0));
    }

    COLLECT
        .lock()
        .map(|v| v.clone())
        .unwrap_or_default()
        .into_iter()
        .take(40)
        .collect()
}

#[cfg(target_os = "macos")]
#[derive(Debug, Clone)]
struct MacWindowTarget {
    id: isize,
    app: String,
    title: Option<String>,
    kind: String,
}

#[cfg(target_os = "macos")]
fn mac_window_targets() -> &'static Mutex<Vec<MacWindowTarget>> {
    static TARGETS: OnceLock<Mutex<Vec<MacWindowTarget>>> = OnceLock::new();
    TARGETS.get_or_init(|| Mutex::new(Vec::new()))
}

#[cfg(target_os = "macos")]
pub fn list_visible_windows() -> Vec<WindowEntry> {
    let script = r#"
set sep to (ASCII character 31)
set outputRows to ""
tell application "System Events"
  repeat with p in (application processes whose background only is false)
    set appName to name of p
    set sawWindow to false
    repeat with w in windows of p
      try
        set windowName to name of w
        if windowName is "" then set windowName to appName
        set {xPos, yPos} to position of w
        set {wWidth, wHeight} to size of w
        if wWidth > 20 and wHeight > 20 then
          set sawWindow to true
          set outputRows to outputRows & appName & sep & "window" & sep & windowName & sep & xPos & sep & yPos & sep & wWidth & sep & wHeight & linefeed
        end if
      end try
    end repeat
    if sawWindow is false then
      set outputRows to outputRows & appName & sep & "app" & sep & appName & sep & "" & sep & "" & sep & "" & sep & "" & linefeed
    end if
  end repeat
end tell
return outputRows
"#;

    let output = Command::new("osascript").arg("-e").arg(script).output();
    let Ok(output) = output else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut targets = Vec::new();
    let mut entries = Vec::new();
    for (idx, line) in stdout.lines().filter(|l| !l.trim().is_empty()).enumerate() {
        let mut parts = line.split('\x1f');
        let app = parts.next().unwrap_or("").trim();
        let kind = parts.next().unwrap_or("window").trim();
        let title = parts.next().unwrap_or("").trim();
        if app.is_empty() || title.is_empty() {
            continue;
        }
        let x = parse_optional_i32(parts.next());
        let y = parse_optional_i32(parts.next());
        let width = parse_optional_i32(parts.next());
        let height = parse_optional_i32(parts.next());
        let id = idx as isize + 1;
        targets.push(MacWindowTarget {
            id,
            app: app.to_string(),
            title: (kind == "window").then(|| title.to_string()),
            kind: kind.to_string(),
        });
        entries.push(WindowEntry {
            hwnd: id,
            title: if kind == "window" {
                format!("{app} — {title}")
            } else {
                app.to_string()
            },
            app: app.to_string(),
            kind: kind.to_string(),
            x,
            y,
            width,
            height,
        });
    }

    if let Ok(mut cache) = mac_window_targets().lock() {
        *cache = targets;
    }
    entries.into_iter().take(40).collect()
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
pub fn list_visible_windows() -> Vec<WindowEntry> {
    Vec::new()
}

#[cfg(target_os = "windows")]
pub fn focus_window(hwnd: isize) -> Result<()> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    unsafe {
        let target = HWND(hwnd);
        let _ = ShowWindow(target, SW_RESTORE);
        let _ = AllowSetForegroundWindow(0xFFFFFFFF);
        SetForegroundWindow(target)
            .as_bool()
            .then_some(())
            .context("SetForegroundWindow failed")?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn focus_window(hwnd: isize) -> Result<()> {
    let target = mac_window_targets()
        .lock()
        .ok()
        .and_then(|targets| targets.iter().find(|t| t.id == hwnd).cloned());
    let Some(target) = target else {
        return Ok(());
    };

    let raise_window = if target.kind == "window" {
        let title = target.title.as_deref().unwrap_or("");
        format!(
            r#"
  try
    perform action "AXRaise" of first window of targetApp whose name is {}
  end try
"#,
            applescript_string(title),
        )
    } else {
        String::new()
    };

    let script = format!(
        r#"
tell application "System Events"
  set targetApp to first application process whose name is {}
  set frontmost of targetApp to true
{}
end tell
"#,
        applescript_string(&target.app),
        raise_window,
    );
    let status = Command::new("osascript").arg("-e").arg(script).status()?;
    if !status.success() {
        anyhow::bail!("macOS window focus failed");
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn applescript_string(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(target_os = "macos")]
fn parse_optional_i32(value: Option<&str>) -> Option<i32> {
    value.and_then(|v| {
        let trimmed = v.trim();
        if trimmed.is_empty() {
            None
        } else {
            trimmed.parse::<i32>().ok()
        }
    })
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
pub fn focus_window(_hwnd: isize) -> Result<()> {
    Ok(())
}

pub fn windows_json() -> serde_json::Value {
    serde_json::json!({
        "type": "windows",
        "windows": list_visible_windows(),
    })
}

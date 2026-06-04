//! Visible top-level window enumeration and focus (Windows).

#[cfg(target_os = "windows")]
use anyhow::Context;
use anyhow::Result;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct WindowEntry {
    pub hwnd: isize,
    pub title: String,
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

#[cfg(not(target_os = "windows"))]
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

#[cfg(not(target_os = "windows"))]
pub fn focus_window(_hwnd: isize) -> Result<()> {
    Ok(())
}

pub fn windows_json() -> serde_json::Value {
    serde_json::json!({
        "type": "windows",
        "windows": list_visible_windows(),
    })
}

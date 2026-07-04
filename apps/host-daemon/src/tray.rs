//! System Tray Module
//!
//! Provides Windows system tray functionality (Task 056):
//! - System tray icon with context menu
//! - Status notifications
//! - Quick access to settings
//! - Auto-start on boot (Task 058)
//! - Unattended access mode (Task 059)

use anyhow::{Context, Result};
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tracing::{debug, info};

/// Tray icon state
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayStatus {
    Idle,
    Connected,
    Connecting,
    Error,
}

/// System tray manager
pub struct SystemTray {
    status: TrayStatus,
    is_visible: bool,
    unattended_mode: Arc<AtomicBool>,
    #[cfg(target_os = "windows")]
    tray: Option<WindowsTray>,
}

impl SystemTray {
    /// Create a new system tray (Task 056)
    pub fn new() -> Result<Self> {
        info!("Initializing system tray");

        Ok(Self {
            status: TrayStatus::Idle,
            is_visible: true,
            unattended_mode: Arc::new(AtomicBool::new(false)),
            #[cfg(target_os = "windows")]
            tray: None,
        })
    }

    /// Initialize and show the tray icon
    #[cfg(target_os = "windows")]
    pub fn show(&mut self) -> Result<()> {
        self.tray = Some(WindowsTray::new()?);
        self.is_visible = true;
        info!("System tray icon visible");
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    pub fn show(&mut self) -> Result<()> {
        self.is_visible = true;
        info!("System tray icon visible [stub]");
        Ok(())
    }

    /// Hide the tray icon
    pub fn hide(&mut self) {
        #[cfg(target_os = "windows")]
        {
            self.tray = None;
        }
        self.is_visible = false;
        info!("System tray icon hidden");
    }

    /// Update tray status
    pub fn set_status(&mut self, status: TrayStatus) {
        if self.status != status {
            debug!("Tray status: {:?} -> {:?}", self.status, status);
            self.status = status;

            #[cfg(target_os = "windows")]
            {
                let tooltip = self.get_tooltip();
                if let Some(ref mut tray) = self.tray {
                    tray.update_icon(status);
                    tray.update_tooltip(&tooltip);
                }
            }
        }
    }

    /// Get tooltip text based on status
    fn get_tooltip(&self) -> String {
        match self.status {
            TrayStatus::Idle => "Nexus Remote - Ready".to_string(),
            TrayStatus::Connected => "Nexus Remote - Connected".to_string(),
            TrayStatus::Connecting => "Nexus Remote - Connecting...".to_string(),
            TrayStatus::Error => "Nexus Remote - Error".to_string(),
        }
    }

    /// Show notification balloon
    #[cfg(target_os = "windows")]
    pub fn show_notification(&self, title: &str, message: &str) {
        if let Some(ref tray) = self.tray {
            tray.show_balloon(title, message);
        }
    }

    #[cfg(not(target_os = "windows"))]
    pub fn show_notification(&self, title: &str, message: &str) {
        info!("Notification: {} - {}", title, message);
    }

    /// Enable/disable unattended access (Task 059)
    pub fn set_unattended_mode(&self, enabled: bool) {
        self.unattended_mode.store(enabled, Ordering::SeqCst);
        info!(
            "Unattended mode: {}",
            if enabled { "enabled" } else { "disabled" }
        );
    }

    /// Check if unattended mode is enabled
    pub fn is_unattended(&self) -> bool {
        self.unattended_mode.load(Ordering::SeqCst)
    }
}

/// Windows-specific tray implementation
#[cfg(target_os = "windows")]
pub struct WindowsTray {
    // In real implementation, this would hold NOTIFYICONDATA
    // and window handle for messages
}

#[cfg(target_os = "windows")]
impl WindowsTray {
    pub fn new() -> Result<Self> {
        // Real implementation would:
        // 1. Create a hidden window for messages
        // 2. Create NOTIFYICONDATA structure
        // 3. Call Shell_NotifyIcon(NIM_ADD, ...)

        info!("Windows tray created");
        Ok(Self {})
    }

    pub fn update_icon(&mut self, status: TrayStatus) {
        // Update icon based on status
        let icon_id = match status {
            TrayStatus::Idle => 1,
            TrayStatus::Connected => 1,
            TrayStatus::Connecting => 2,
            TrayStatus::Error => 3,
        };
        debug!("Tray icon updated: {}", icon_id);
    }

    pub fn update_tooltip(&mut self, tooltip: &str) {
        debug!("Tray tooltip: {}", tooltip);
    }

    pub fn show_balloon(&self, title: &str, message: &str) {
        // Shell_NotifyIcon with NIF_INFO
        info!("Balloon notification: {} - {}", title, message);
    }
}

#[cfg(target_os = "windows")]
impl Drop for WindowsTray {
    fn drop(&mut self) {
        // Shell_NotifyIcon(NIM_DELETE, ...)
        debug!("Windows tray destroyed");
    }
}

/// Auto-start manager (Task 058)
pub struct AutoStart {
    backend: Box<dyn AutoStartBackend + Send + Sync>,
}

impl AutoStart {
    pub fn new(app_name: &str) -> Result<Self> {
        let app_path = std::env::current_exe()?.to_string_lossy().to_string();

        Ok(Self {
            backend: platform_autostart_backend(app_name.to_string(), app_path),
        })
    }

    /// Check if auto-start is enabled
    pub fn is_enabled(&self) -> bool {
        self.backend.is_enabled()
    }

    /// Enable auto-start on boot
    pub fn enable(&self) -> Result<()> {
        self.backend.enable()
    }

    /// Disable auto-start
    pub fn disable(&self) -> Result<()> {
        self.backend.disable()
    }
}

trait AutoStartBackend {
    fn is_enabled(&self) -> bool;
    fn enable(&self) -> Result<()>;
    fn disable(&self) -> Result<()>;
}

#[cfg(target_os = "windows")]
fn platform_autostart_backend(
    app_name: String,
    app_path: String,
) -> Box<dyn AutoStartBackend + Send + Sync> {
    Box::new(WindowsRegistryAutoStart { app_name, app_path })
}

#[cfg(target_os = "windows")]
struct WindowsRegistryAutoStart {
    app_name: String,
    app_path: String,
}

#[cfg(target_os = "windows")]
impl AutoStartBackend for WindowsRegistryAutoStart {
    fn is_enabled(&self) -> bool {
        use winreg::enums::*;
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(run_key) = hkcu.open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run") {
            if let Ok(_path) = run_key.get_value::<String, _>(&self.app_name) {
                return true;
            }
        }
        false
    }

    fn enable(&self) -> Result<()> {
        use winreg::enums::*;
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (run_key, _) =
            hkcu.create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run")?;

        run_key.set_value(&self.app_name, &self.app_path)?;

        info!("Auto-start enabled for: {}", self.app_name);
        Ok(())
    }

    #[cfg(target_os = "windows")]
    fn disable(&self) -> Result<()> {
        use winreg::enums::*;
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(run_key) = hkcu.open_subkey_with_flags(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            KEY_WRITE,
        ) {
            let _ = run_key.delete_value(&self.app_name);
        }

        info!("Auto-start disabled for: {}", self.app_name);
        Ok(())
    }
}

#[cfg(not(target_os = "windows"))]
fn platform_autostart_backend(
    app_name: String,
    app_path: String,
) -> Box<dyn AutoStartBackend + Send + Sync> {
    Box::new(FileAutoStart { app_name, app_path })
}

#[cfg(not(target_os = "windows"))]
struct FileAutoStart {
    app_name: String,
    app_path: String,
}

#[cfg(not(target_os = "windows"))]
impl AutoStartBackend for FileAutoStart {
    fn is_enabled(&self) -> bool {
        self.autostart_file_path().is_some_and(|path| path.exists())
    }

    fn enable(&self) -> Result<()> {
        let Some(path) = self.autostart_file_path() else {
            tracing::warn!("Auto-start not supported on this platform");
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create auto-start dir {}", parent.display()))?;
        }
        let content = self.autostart_file_content();
        std::fs::write(&path, content)
            .with_context(|| format!("write auto-start file {}", path.display()))?;
        info!(
            "Auto-start enabled for {} via {}",
            self.app_name,
            path.display()
        );
        Ok(())
    }

    fn disable(&self) -> Result<()> {
        if let Some(path) = self.autostart_file_path() {
            match std::fs::remove_file(&path) {
                Ok(()) => info!(
                    "Auto-start disabled for {} via {}",
                    self.app_name,
                    path.display()
                ),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(e)
                        .with_context(|| format!("remove auto-start file {}", path.display()))
                }
            }
        }
        Ok(())
    }
}

#[cfg(not(target_os = "windows"))]
impl FileAutoStart {
    #[cfg(not(target_os = "windows"))]
    fn autostart_file_path(&self) -> Option<PathBuf> {
        #[cfg(target_os = "macos")]
        {
            let home = std::env::var_os("HOME").map(PathBuf::from)?;
            return Some(home.join("Library/LaunchAgents/com.nexus.remote.plist"));
        }
        #[cfg(all(not(target_os = "macos"), target_os = "linux"))]
        {
            let config_home = std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| {
                    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config"))
                })?;
            return Some(config_home.join("systemd/user/nexus-remote.service"));
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            None
        }
    }

    #[cfg(not(target_os = "windows"))]
    fn autostart_file_content(&self) -> String {
        #[cfg(target_os = "macos")]
        {
            return launchd_plist_content("com.nexus.remote", &self.app_path);
        }
        #[cfg(all(not(target_os = "macos"), target_os = "linux"))]
        {
            return systemd_user_service_content(&self.app_name, &self.app_path);
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            String::new()
        }
    }
}

fn launchd_plist_content(label: &str, app_path: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{label}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{app_path}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <false/>
</dict>
</plist>
"#
    )
}

fn systemd_user_service_content(description: &str, app_path: &str) -> String {
    format!(
        r#"[Unit]
Description={description}
After=network-online.target

[Service]
Type=simple
ExecStart={app_path}
Restart=on-failure
RestartSec=5

[Install]
WantedBy=default.target
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tray_status() {
        assert_ne!(TrayStatus::Idle, TrayStatus::Connected);
    }

    #[test]
    fn test_unattended_mode() {
        let tray = SystemTray::new().unwrap();
        assert!(!tray.is_unattended());
        tray.set_unattended_mode(true);
        assert!(tray.is_unattended());
    }

    #[test]
    fn macos_launchd_autostart_content_points_at_app() {
        let content = launchd_plist_content(
            "com.nexus.remote",
            "/Applications/Nexus Host.app/Contents/MacOS/nexus-host-daemon",
        );
        assert!(content.contains("<key>Label</key>"));
        assert!(content.contains("com.nexus.remote"));
        assert!(content.contains("/Applications/Nexus Host.app/Contents/MacOS/nexus-host-daemon"));
        assert!(content.contains("<key>RunAtLoad</key>"));
    }

    #[test]
    fn linux_systemd_autostart_content_points_at_app() {
        let content = systemd_user_service_content("Nexus Remote", "/usr/bin/nexus-host-daemon");
        assert!(content.contains("[Unit]"));
        assert!(content.contains("Description=Nexus Remote"));
        assert!(content.contains("ExecStart=/usr/bin/nexus-host-daemon"));
        assert!(content.contains("WantedBy=default.target"));
    }
}

//! System Tray Module
//!
//! Provides Windows system tray functionality (Task 056):
//! - System tray icon with context menu
//! - Status notifications
//! - Quick access to settings
//! - Auto-start on boot (Task 058)
//! - Unattended access mode (Task 059)

use anyhow::{Context, Result};
use std::fs;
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
    backend: Box<dyn TrayBackend + Send>,
    #[cfg(target_os = "windows")]
    tray: Option<WindowsTray>,
}

pub trait TrayBackend {
    fn show(&mut self) -> Result<()>;
    fn hide(&mut self);
    fn notify(&self, title: &str, message: &str);
}

struct LogTrayBackend;

impl TrayBackend for LogTrayBackend {
    fn show(&mut self) -> Result<()> {
        info!("System tray icon visible");
        Ok(())
    }

    fn hide(&mut self) {
        info!("System tray icon hidden");
    }

    fn notify(&self, title: &str, message: &str) {
        info!("Notification: {} - {}", title, message);
    }
}

impl SystemTray {
    /// Create a new system tray (Task 056)
    pub fn new() -> Result<Self> {
        info!("Initializing system tray");

        Ok(Self {
            status: TrayStatus::Idle,
            is_visible: true,
            unattended_mode: Arc::new(AtomicBool::new(false)),
            backend: Box::new(LogTrayBackend),
            #[cfg(target_os = "windows")]
            tray: None,
        })
    }

    /// Initialize and show the tray icon
    #[cfg(target_os = "windows")]
    pub fn show(&mut self) -> Result<()> {
        self.backend.show()?;
        self.tray = Some(WindowsTray::new()?);
        self.is_visible = true;
        info!("System tray icon visible");
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    pub fn show(&mut self) -> Result<()> {
        self.backend.show()?;
        self.is_visible = true;
        Ok(())
    }

    /// Hide the tray icon
    pub fn hide(&mut self) {
        #[cfg(target_os = "windows")]
        {
            self.tray = None;
        }
        self.backend.hide();
        self.is_visible = false;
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
        self.backend.notify(title, message);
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
    app_name: String,
    app_path: String,
    backend: Box<dyn AutoStartBackend + Send + Sync>,
}

pub trait AutoStartBackend {
    fn is_enabled(&self, app_name: &str) -> bool;
    fn enable(&self, app_name: &str, app_path: &str) -> Result<()>;
    fn disable(&self, app_name: &str) -> Result<()>;
}

impl AutoStart {
    pub fn new(app_name: &str) -> Result<Self> {
        let app_path = std::env::current_exe()?.to_string_lossy().to_string();

        Ok(Self {
            app_name: app_name.to_string(),
            app_path,
            backend: platform_autostart_backend()?,
        })
    }

    /// Check if auto-start is enabled
    pub fn is_enabled(&self) -> bool {
        self.backend.is_enabled(&self.app_name)
    }

    pub fn enable(&self) -> Result<()> {
        self.backend.enable(&self.app_name, &self.app_path)
    }

    pub fn disable(&self) -> Result<()> {
        self.backend.disable(&self.app_name)
    }
}

#[cfg(target_os = "windows")]
struct WindowsRegistryAutoStart;

#[cfg(target_os = "windows")]
impl AutoStartBackend for WindowsRegistryAutoStart {
    fn is_enabled(&self, app_name: &str) -> bool {
        use winreg::enums::*;
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(run_key) = hkcu.open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run") {
            if let Ok(_path) = run_key.get_value::<String, _>(app_name) {
                return true;
            }
        }
        false
    }

    fn enable(&self, app_name: &str, app_path: &str) -> Result<()> {
        use winreg::enums::*;
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (run_key, _) =
            hkcu.create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run")?;

        run_key.set_value(app_name, &app_path)?;

        info!("Auto-start enabled for: {}", app_name);
        Ok(())
    }

    fn disable(&self, app_name: &str) -> Result<()> {
        use winreg::enums::*;
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(run_key) = hkcu.open_subkey_with_flags(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            KEY_WRITE,
        ) {
            let _ = run_key.delete_value(app_name);
        }

        info!("Auto-start disabled for: {}", app_name);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
struct LaunchdAutoStart {
    plist_dir: PathBuf,
}

#[cfg(target_os = "macos")]
impl AutoStartBackend for LaunchdAutoStart {
    fn is_enabled(&self, app_name: &str) -> bool {
        self.plist_path(app_name).exists()
    }

    fn enable(&self, app_name: &str, app_path: &str) -> Result<()> {
        fs::create_dir_all(&self.plist_dir)?;
        fs::write(self.plist_path(app_name), launchd_plist(app_name, app_path))?;
        info!("launchd auto-start enabled for: {}", app_name);
        Ok(())
    }

    fn disable(&self, app_name: &str) -> Result<()> {
        let _ = fs::remove_file(self.plist_path(app_name));
        info!("launchd auto-start disabled for: {}", app_name);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
impl LaunchdAutoStart {
    fn plist_path(&self, app_name: &str) -> PathBuf {
        self.plist_dir
            .join(format!("com.nexus.{}.plist", app_name.to_ascii_lowercase()))
    }
}

#[cfg(target_os = "linux")]
struct SystemdUserAutoStart {
    unit_dir: PathBuf,
}

#[cfg(target_os = "linux")]
impl AutoStartBackend for SystemdUserAutoStart {
    fn is_enabled(&self, app_name: &str) -> bool {
        self.unit_path(app_name).exists()
    }

    fn enable(&self, app_name: &str, app_path: &str) -> Result<()> {
        fs::create_dir_all(&self.unit_dir)?;
        fs::write(self.unit_path(app_name), systemd_unit(app_name, app_path))?;
        let _ = std::process::Command::new("systemctl")
            .args(["--user", "enable", "--now", &format!("{app_name}.service")])
            .status();
        info!("systemd user auto-start enabled for: {}", app_name);
        Ok(())
    }

    fn disable(&self, app_name: &str) -> Result<()> {
        let _ = std::process::Command::new("systemctl")
            .args(["--user", "disable", "--now", &format!("{app_name}.service")])
            .status();
        let _ = fs::remove_file(self.unit_path(app_name));
        info!("systemd user auto-start disabled for: {}", app_name);
        Ok(())
    }
}

#[cfg(target_os = "linux")]
impl SystemdUserAutoStart {
    fn unit_path(&self, app_name: &str) -> PathBuf {
        self.unit_dir.join(format!("{app_name}.service"))
    }
}

#[cfg(target_os = "windows")]
fn platform_autostart_backend() -> Result<Box<dyn AutoStartBackend + Send + Sync>> {
    Ok(Box::new(WindowsRegistryAutoStart))
}

#[cfg(target_os = "macos")]
fn platform_autostart_backend() -> Result<Box<dyn AutoStartBackend + Send + Sync>> {
    let home = std::env::var_os("HOME").context("HOME missing for launchd auto-start")?;
    Ok(Box::new(LaunchdAutoStart {
        plist_dir: PathBuf::from(home).join("Library/LaunchAgents"),
    }))
}

#[cfg(target_os = "linux")]
fn platform_autostart_backend() -> Result<Box<dyn AutoStartBackend + Send + Sync>> {
    let dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .context("HOME missing for systemd user auto-start")?
        .join("systemd/user");
    Ok(Box::new(SystemdUserAutoStart { unit_dir: dir }))
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
fn platform_autostart_backend() -> Result<Box<dyn AutoStartBackend + Send + Sync>> {
    struct NoopAutoStart;
    impl AutoStartBackend for NoopAutoStart {
        fn is_enabled(&self, _app_name: &str) -> bool {
            false
        }
        fn enable(&self, _app_name: &str, _app_path: &str) -> Result<()> {
            Ok(())
        }
        fn disable(&self, _app_name: &str) -> Result<()> {
            Ok(())
        }
    }
    Ok(Box::new(NoopAutoStart))
}

fn launchd_plist(app_name: &str, app_path: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>com.nexus.{}</string>
  <key>ProgramArguments</key><array><string>{}</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><false/>
</dict></plist>
"#,
        app_name.to_ascii_lowercase(),
        app_path
    )
}

fn systemd_unit(app_name: &str, app_path: &str) -> String {
    format!(
        "[Unit]\nDescription=Nexus Remote Host ({app_name})\n\n[Service]\nExecStart={app_path}\nRestart=on-failure\n\n[Install]\nWantedBy=default.target\n"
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
}

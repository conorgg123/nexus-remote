//! System Tray Module
//!
//! Provides Windows system tray functionality (Task 056):
//! - System tray icon with context menu
//! - Status notifications
//! - Quick access to settings
//! - Auto-start on boot (Task 058)
//! - Unattended access mode (Task 059)

use anyhow::{Result, Context};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use tracing::{info, debug, warn, error};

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
        info!("Unattended mode: {}", if enabled { "enabled" } else { "disabled" });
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
}

impl AutoStart {
    pub fn new(app_name: &str) -> Result<Self> {
        let app_path = std::env::current_exe()?
            .to_string_lossy()
            .to_string();
        
        Ok(Self {
            app_name: app_name.to_string(),
            app_path,
        })
    }

    /// Check if auto-start is enabled
    #[cfg(target_os = "windows")]
    pub fn is_enabled(&self) -> bool {
        use winreg::RegKey;
        use winreg::enums::*;
        
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(run_key) = hkcu.open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run") {
            if let Ok(_path) = run_key.get_value::<String, _>(&self.app_name) {
                return true;
            }
        }
        false
    }

    #[cfg(not(target_os = "windows"))]
    pub fn is_enabled(&self) -> bool {
        false
    }

    /// Enable auto-start on boot
    #[cfg(target_os = "windows")]
    pub fn enable(&self) -> Result<()> {
        use winreg::RegKey;
        use winreg::enums::*;
        
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (run_key, _) = hkcu.create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run")?;
        
        run_key.set_value(&self.app_name, &self.app_path)?;
        
        info!("Auto-start enabled for: {}", self.app_name);
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    pub fn enable(&self) -> Result<()> {
        warn!("Auto-start not supported on this platform");
        Ok(())
    }

    /// Disable auto-start
    #[cfg(target_os = "windows")]
    pub fn disable(&self) -> Result<()> {
        use winreg::RegKey;
        use winreg::enums::*;
        
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(run_key) = hkcu.open_subkey_with_flags(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            KEY_WRITE
        ) {
            let _ = run_key.delete_value(&self.app_name);
        }
        
        info!("Auto-start disabled for: {}", self.app_name);
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    pub fn disable(&self) -> Result<()> {
        Ok(())
    }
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

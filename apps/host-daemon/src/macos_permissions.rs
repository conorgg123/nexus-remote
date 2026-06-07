use core_foundation::base::TCFType;
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::CFDictionary;
use core_foundation::string::CFString;
use tracing::{info, warn};

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    static kAXTrustedCheckOptionPrompt: *const std::ffi::c_void;
    fn AXIsProcessTrustedWithOptions(options: *const std::ffi::c_void) -> bool;
}

pub fn request_macos_privacy_permissions() {
    request_screen_recording();
    request_accessibility();
}

pub fn screen_recording_granted() -> bool {
    unsafe { CGPreflightScreenCaptureAccess() }
}

fn request_screen_recording() {
    let allowed = unsafe { CGPreflightScreenCaptureAccess() };
    if allowed {
        info!("macOS Screen Recording permission granted");
        return;
    }

    warn!("macOS Screen Recording permission missing; requesting user approval");
    let granted_now = unsafe { CGRequestScreenCaptureAccess() };
    if granted_now {
        info!("macOS Screen Recording permission granted");
    } else {
        warn!(
            "macOS Screen Recording permission still missing; enable Nexus Host in System Settings"
        );
    }
}

fn request_accessibility() {
    let prompt_key = unsafe { CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt as _) };
    let prompt_value = CFBoolean::true_value();
    let options =
        CFDictionary::from_CFType_pairs(&[(prompt_key.as_CFType(), prompt_value.as_CFType())]);

    let trusted = unsafe { AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef() as _) };
    if trusted {
        info!("macOS Accessibility permission granted");
    } else {
        warn!("macOS Accessibility permission missing; enable Nexus Host in System Settings");
    }
}

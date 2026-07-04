use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TelemetryConfig {
    pub enabled: bool,
    pub retain_ip_addresses: bool,
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            retain_ip_addresses: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TelemetryEvent {
    pub event: String,
    pub session_content_included: bool,
    pub ip_address_included: bool,
}

pub fn sanitize_event(event: &str, config: &TelemetryConfig) -> Option<TelemetryEvent> {
    if !config.enabled {
        return None;
    }
    Some(TelemetryEvent {
        event: event.to_string(),
        session_content_included: false,
        ip_address_included: config.retain_ip_addresses,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telemetry_is_off_by_default() {
        assert!(sanitize_event("connect", &TelemetryConfig::default()).is_none());
    }

    #[test]
    fn telemetry_never_includes_session_content() {
        let event = sanitize_event(
            "connect",
            &TelemetryConfig {
                enabled: true,
                retain_ip_addresses: false,
            },
        )
        .unwrap();
        assert!(!event.session_content_included);
        assert!(!event.ip_address_included);
    }
}

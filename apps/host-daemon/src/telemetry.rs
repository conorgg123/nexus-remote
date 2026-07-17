use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TelemetryConfig {
    pub enabled: bool,
    pub endpoint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TelemetryEvent {
    pub name: String,
    pub schema_version: u8,
    pub session_content_included: bool,
    pub ip_address_included: bool,
}

pub fn privacy_safe_event(name: impl Into<String>) -> TelemetryEvent {
    TelemetryEvent {
        name: name.into(),
        schema_version: 1,
        session_content_included: false,
        ip_address_included: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telemetry_is_off_and_content_free_by_default() {
        assert!(!TelemetryConfig::default().enabled);
        let event = privacy_safe_event("session_connected");
        assert!(!event.session_content_included);
        assert!(!event.ip_address_included);
    }
}

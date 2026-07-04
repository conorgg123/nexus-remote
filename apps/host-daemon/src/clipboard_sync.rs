use anyhow::Result;
use serde::{Deserialize, Serialize};

pub const MAX_SYNC_CLIPBOARD_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClipboardSyncMessage {
    pub version: u64,
    pub text: String,
}

#[derive(Debug, Default, Clone)]
pub struct ClipboardSyncState {
    version: u64,
    text: String,
}

impl ClipboardSyncState {
    pub fn update_from_host(&mut self, text: String) -> Result<Option<ClipboardSyncMessage>> {
        update_clipboard_text(&mut self.version, &mut self.text, text)
    }

    pub fn update_from_remote(&mut self, text: String) -> Result<Option<ClipboardSyncMessage>> {
        update_clipboard_text(&mut self.version, &mut self.text, text)
    }

    pub fn current(&self) -> ClipboardSyncMessage {
        ClipboardSyncMessage {
            version: self.version,
            text: self.text.clone(),
        }
    }
}

fn update_clipboard_text(
    version: &mut u64,
    current: &mut String,
    next: String,
) -> Result<Option<ClipboardSyncMessage>> {
    anyhow::ensure!(
        next.len() <= MAX_SYNC_CLIPBOARD_BYTES,
        "clipboard sync payload too large"
    );
    if *current == next {
        return Ok(None);
    }
    *version = version.saturating_add(1);
    *current = next.clone();
    Ok(Some(ClipboardSyncMessage {
        version: *version,
        text: next,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_sync_versions_distinct_content() {
        let mut state = ClipboardSyncState::default();
        let first = state.update_from_host("one".to_string()).unwrap().unwrap();
        assert_eq!(first.version, 1);
        assert!(state
            .update_from_remote("one".to_string())
            .unwrap()
            .is_none());
        let second = state
            .update_from_remote("two".to_string())
            .unwrap()
            .unwrap();
        assert_eq!(second.version, 2);
    }

    #[test]
    fn clipboard_sync_rejects_large_payload() {
        let mut state = ClipboardSyncState::default();
        let payload = "a".repeat(MAX_SYNC_CLIPBOARD_BYTES + 1);
        assert!(state.update_from_remote(payload).is_err());
    }
}

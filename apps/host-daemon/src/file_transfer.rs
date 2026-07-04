use anyhow::{Context, Result};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileChunkMessage {
    pub transfer_id: String,
    pub file_name: String,
    pub offset: u64,
    pub total_size: u64,
    pub data_base64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileTransferProgress {
    pub transfer_id: String,
    pub received_bytes: u64,
    pub total_size: u64,
    pub complete: bool,
    pub path: String,
}

#[derive(Debug)]
struct TransferState {
    file_name: String,
    total_size: u64,
    received_bytes: u64,
}

#[derive(Debug)]
pub struct FileTransferManager {
    root: PathBuf,
    transfers: HashMap<String, TransferState>,
}

impl FileTransferManager {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            transfers: HashMap::new(),
        }
    }

    pub fn default_root() -> PathBuf {
        std::env::temp_dir().join("nexus-remote-transfers")
    }

    pub fn accept_chunk(&mut self, message: FileChunkMessage) -> Result<FileTransferProgress> {
        anyhow::ensure!(!message.transfer_id.is_empty(), "missing transfer id");
        anyhow::ensure!(message.total_size > 0, "missing total size");
        let data = base64::engine::general_purpose::STANDARD
            .decode(message.data_base64.as_bytes())
            .context("decode file chunk")?;
        anyhow::ensure!(
            message.offset + data.len() as u64 <= message.total_size,
            "file chunk exceeds declared transfer size"
        );

        std::fs::create_dir_all(&self.root).context("create transfer directory")?;
        let safe_name = safe_file_name(&message.file_name);
        let part_path = self.part_path(&message.transfer_id);
        let final_path = self.root.join(&safe_name);
        let state = self
            .transfers
            .entry(message.transfer_id.clone())
            .or_insert_with(|| TransferState {
                file_name: safe_name,
                total_size: message.total_size,
                received_bytes: 0,
            });
        anyhow::ensure!(
            state.total_size == message.total_size,
            "transfer total size changed"
        );

        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .open(&part_path)
            .with_context(|| format!("open transfer {}", part_path.display()))?;
        file.seek(SeekFrom::Start(message.offset))
            .context("seek transfer chunk offset")?;
        file.write_all(&data).context("write transfer chunk")?;

        state.received_bytes = state
            .received_bytes
            .max(message.offset.saturating_add(data.len() as u64));

        let complete = state.received_bytes >= state.total_size;
        if complete {
            std::fs::rename(&part_path, &final_path)
                .with_context(|| format!("finalize transfer {}", final_path.display()))?;
        }

        Ok(FileTransferProgress {
            transfer_id: message.transfer_id,
            received_bytes: state.received_bytes,
            total_size: state.total_size,
            complete,
            path: final_path.to_string_lossy().to_string(),
        })
    }

    fn part_path(&self, transfer_id: &str) -> PathBuf {
        self.root
            .join(format!("{}.part", safe_file_name(transfer_id)))
    }
}

fn safe_file_name(value: &str) -> String {
    let cleaned: String = Path::new(value)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("transfer.bin")
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "transfer.bin".to_string()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_root(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("nexus-transfer-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    #[test]
    fn accepts_chunked_transfer_and_finalizes_file() {
        let root = test_root("complete");
        let mut manager = FileTransferManager::new(root.clone());
        let first = manager
            .accept_chunk(FileChunkMessage {
                transfer_id: "abc".to_string(),
                file_name: "hello.txt".to_string(),
                offset: 0,
                total_size: 11,
                data_base64: base64::engine::general_purpose::STANDARD.encode(b"hello "),
            })
            .unwrap();
        assert!(!first.complete);

        let second = manager
            .accept_chunk(FileChunkMessage {
                transfer_id: "abc".to_string(),
                file_name: "hello.txt".to_string(),
                offset: 6,
                total_size: 11,
                data_base64: base64::engine::general_purpose::STANDARD.encode(b"world"),
            })
            .unwrap();
        assert!(second.complete);
        assert_eq!(
            std::fs::read(root.join("hello.txt")).unwrap(),
            b"hello world"
        );
    }

    #[test]
    fn rejects_chunk_past_declared_size() {
        let root = test_root("overflow");
        let mut manager = FileTransferManager::new(root);
        let result = manager.accept_chunk(FileChunkMessage {
            transfer_id: "abc".to_string(),
            file_name: "hello.txt".to_string(),
            offset: 10,
            total_size: 11,
            data_base64: base64::engine::general_purpose::STANDARD.encode(b"overflow"),
        });
        assert!(result.is_err());
    }
}

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Seek, SeekFrom, Write};
use std::path::PathBuf;

pub const FILE_CHUNK_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FileTransferMessage {
    #[serde(rename = "file_offer")]
    Offer {
        id: String,
        name: String,
        size: u64,
        sha256: String,
    },
    #[serde(rename = "file_chunk")]
    Chunk {
        id: String,
        offset: u64,
        data_b64: String,
    },
    #[serde(rename = "file_complete")]
    Complete { id: String },
    #[serde(rename = "file_ack")]
    Ack { id: String, next_offset: u64 },
    #[serde(rename = "file_error")]
    Error { id: String, message: String },
}

#[derive(Debug)]
struct IncomingFile {
    name: String,
    size: u64,
    sha256: String,
    next_offset: u64,
    path: PathBuf,
}

#[derive(Debug)]
pub struct FileTransferManager {
    root: PathBuf,
    incoming: HashMap<String, IncomingFile>,
}

impl FileTransferManager {
    pub fn new(root: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&root).context("create file transfer root")?;
        Ok(Self {
            root,
            incoming: HashMap::new(),
        })
    }

    pub fn offer(&mut self, id: String, name: String, size: u64, sha256: String) -> Result<u64> {
        anyhow::ensure!(size <= 1_100_000_000, "file exceeds 1GB transfer limit");
        let path = self.root.join(safe_file_name(&name));
        self.incoming.insert(
            id,
            IncomingFile {
                name,
                size,
                sha256,
                next_offset: 0,
                path,
            },
        );
        Ok(0)
    }

    pub fn chunk(&mut self, id: &str, offset: u64, data: &[u8]) -> Result<u64> {
        anyhow::ensure!(data.len() <= FILE_CHUNK_BYTES, "file chunk too large");
        let file = self
            .incoming
            .get_mut(id)
            .context("unknown file transfer id")?;
        anyhow::ensure!(offset == file.next_offset, "file chunk offset mismatch");
        anyhow::ensure!(
            offset + data.len() as u64 <= file.size,
            "file chunk exceeds declared size"
        );
        let mut out = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&file.path)
            .context("open incoming transfer file")?;
        out.seek(SeekFrom::Start(offset))
            .context("seek transfer file")?;
        out.write_all(data).context("write transfer chunk")?;
        file.next_offset += data.len() as u64;
        Ok(file.next_offset)
    }

    pub fn complete(&mut self, id: &str) -> Result<PathBuf> {
        let file = self
            .incoming
            .remove(id)
            .context("unknown file transfer id")?;
        anyhow::ensure!(
            file.next_offset == file.size,
            "file incomplete: expected {} bytes, got {}",
            file.size,
            file.next_offset
        );
        let bytes = std::fs::read(&file.path).context("read completed transfer")?;
        let actual = hex::encode(Sha256::digest(bytes));
        anyhow::ensure!(
            actual.eq_ignore_ascii_case(&file.sha256),
            "file transfer SHA-256 mismatch for {}",
            file.name
        );
        Ok(file.path)
    }
}

fn safe_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "nexus-transfer.bin".to_string()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn resumes_chunks_and_verifies_hash() {
        let dir = TempDir::new().unwrap();
        let mut manager = FileTransferManager::new(dir.path().to_path_buf()).unwrap();
        let bytes = b"hello file transfer";
        let hash = hex::encode(Sha256::digest(bytes));
        assert_eq!(
            manager
                .offer(
                    "f1".to_string(),
                    "../x.txt".to_string(),
                    bytes.len() as u64,
                    hash
                )
                .unwrap(),
            0
        );
        assert_eq!(manager.chunk("f1", 0, &bytes[..5]).unwrap(), 5);
        assert_eq!(
            manager.chunk("f1", 5, &bytes[5..]).unwrap(),
            bytes.len() as u64
        );
        let path = manager.complete("f1").unwrap();
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}

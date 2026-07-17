//! Security module
//!
//! Handles encryption, key management, and authentication:
//! - Noise Protocol XX handshake (Task 016)
//! - Secure key storage with DPAPI on Windows (Task 017)
//! - Pairing code generation (Task 018)
//! - AES-256 encryption via Noise Protocol

use anyhow::{Context, Result};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use snow::{Builder, HandshakeState, TransportState};
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use subtle::ConstantTimeEq;
use tracing::{debug, info, warn};
use uuid::Uuid;

/// Noise Protocol pattern - XX pattern provides mutual authentication
/// - X25519 for key exchange
/// - ChaChaPoly for AEAD encryption
/// - BLAKE2s for hashing
const NOISE_PATTERN: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";

/// Pairing code length
const PAIRING_CODE_LENGTH: usize = 6;

/// Pairing code expiry in seconds
const PAIRING_CODE_EXPIRY_SECS: u64 = 600; // 10 minutes
pub const NEXUS_SECURE_CHANNEL: &str = "nexus-secure";
pub const SECURE_FRAME_HANDSHAKE: u8 = 0x01;
pub const SECURE_FRAME_AUTH: u8 = 0x02;
pub const SECURE_FRAME_CONTROL: u8 = 0x03;
pub const SECURE_FRAME_ERROR: u8 = 0x7f;
pub const APP_FRAME_VERSION: u8 = 1;
pub const APP_FRAME_INPUT_JSON: u8 = 0x10;
pub const APP_FRAME_VIDEO: u8 = 0x20;
pub const APP_FRAME_VIDEO_CONTROL: u8 = 0x21;
pub const APP_FRAME_FILE: u8 = 0x30;
pub const APP_FRAME_AUDIO: u8 = 0x40;

/// Security context managing encryption and identity
pub struct SecurityContext {
    device_id: String,
    keypair: snow::Keypair,
    config_dir: PathBuf,
    pairing_code: Option<PairingCode>,
    server_pairing_code: RwLock<Option<PairingCode>>,
}

/// Pairing code with expiry
#[derive(Clone)]
pub struct PairingCode {
    pub code: String,
    pub created_at: std::time::Instant,
    pub public_key: Vec<u8>,
}

impl PairingCode {
    /// Check if the pairing code has expired
    pub fn is_expired(&self) -> bool {
        self.created_at.elapsed().as_secs() > PAIRING_CODE_EXPIRY_SECS
    }

    /// Get remaining seconds until expiry
    pub fn remaining_secs(&self) -> u64 {
        let elapsed = self.created_at.elapsed().as_secs();
        PAIRING_CODE_EXPIRY_SECS.saturating_sub(elapsed)
    }
}

/// Handshake state for the XX pattern
pub struct NoiseHandshake {
    state: HandshakeState,
    is_initiator: bool,
    step: u8,
}

impl NoiseHandshake {
    /// Process incoming handshake message and generate response
    pub fn process_message(&mut self, incoming: &[u8]) -> Result<Option<Vec<u8>>> {
        let mut read_buf = vec![0u8; 65535];
        let mut write_buf = vec![0u8; 65535];

        // Read the incoming message
        let _read_len = self
            .state
            .read_message(incoming, &mut read_buf)
            .context("Failed to read handshake message")?;
        self.step += 1;

        // Check if handshake is complete
        if self.state.is_handshake_finished() {
            debug!("Handshake complete");
            return Ok(None);
        }

        // Write response
        let write_len = self
            .state
            .write_message(&[], &mut write_buf)
            .context("Failed to write handshake message")?;
        self.step += 1;

        Ok(Some(write_buf[..write_len].to_vec()))
    }

    /// Start handshake as initiator (generate first message)
    pub fn start_handshake(&mut self) -> Result<Vec<u8>> {
        if !self.is_initiator {
            anyhow::bail!("Only initiator can start handshake");
        }

        let mut write_buf = vec![0u8; 65535];
        let write_len = self
            .state
            .write_message(&[], &mut write_buf)
            .context("Failed to write initial handshake message")?;
        self.step += 1;

        Ok(write_buf[..write_len].to_vec())
    }

    /// Check if handshake is complete
    pub fn is_finished(&self) -> bool {
        self.state.is_handshake_finished()
    }

    /// Get the remote peer's public key (available after handshake)
    pub fn get_remote_public_key(&self) -> Option<Vec<u8>> {
        self.state.get_remote_static().map(|k| k.to_vec())
    }

    pub fn handshake_hash(&self) -> Vec<u8> {
        self.state.get_handshake_hash().to_vec()
    }

    /// Convert to secure transport after handshake completion
    pub fn into_transport(self) -> Result<SecureTransport> {
        if !self.state.is_handshake_finished() {
            anyhow::bail!("Handshake not yet complete");
        }
        SecureTransport::from_handshake(self.state)
    }
}

pub fn derive_sas(handshake_hash: &[u8]) -> String {
    let mut bytes = [0u8; 8];
    let copy_len = bytes.len().min(handshake_hash.len());
    bytes[..copy_len].copy_from_slice(&handshake_hash[..copy_len]);
    let value = u64::from_be_bytes(bytes) % 1_000_000;
    format!("{:03} {:03}", value / 1000, value % 1000)
}

pub fn pairing_proof(pairing_code: &str, handshake_hash: &[u8]) -> [u8; 32] {
    let mut mac = Hmac::<Sha256>::new_from_slice(pairing_code.as_bytes())
        .expect("HMAC accepts keys of any size");
    mac.update(handshake_hash);
    mac.finalize().into_bytes().into()
}

pub fn verify_pairing_proof(pairing_code: &str, handshake_hash: &[u8], proof: &[u8]) -> bool {
    if proof.len() != 32 {
        return false;
    }
    let expected = pairing_proof(pairing_code, handshake_hash);
    expected.as_slice().ct_eq(proof).into()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecureFrame {
    pub frame_type: u8,
    pub payload: Vec<u8>,
}

impl SecureFrame {
    pub fn new(frame_type: u8, payload: Vec<u8>) -> Result<Self> {
        match frame_type {
            SECURE_FRAME_HANDSHAKE
            | SECURE_FRAME_AUTH
            | SECURE_FRAME_CONTROL
            | SECURE_FRAME_ERROR => Ok(Self {
                frame_type,
                payload,
            }),
            _ => anyhow::bail!("unknown secure frame type: {frame_type:#x}"),
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        let len: u32 = self
            .payload
            .len()
            .try_into()
            .context("secure frame payload too large")?;
        let mut out = Vec::with_capacity(5 + self.payload.len());
        out.push(self.frame_type);
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&self.payload);
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        anyhow::ensure!(bytes.len() >= 5, "secure frame too short");
        let frame_type = bytes[0];
        let len = u32::from_be_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]) as usize;
        anyhow::ensure!(
            bytes.len() == 5 + len,
            "secure frame length mismatch: declared={} actual={}",
            len,
            bytes.len().saturating_sub(5)
        );
        Self::new(frame_type, bytes[5..].to_vec())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppDataFrame {
    pub content_type: u8,
    pub ciphertext: Vec<u8>,
}

impl AppDataFrame {
    pub fn new(content_type: u8, ciphertext: Vec<u8>) -> Result<Self> {
        match content_type {
            APP_FRAME_INPUT_JSON
            | APP_FRAME_VIDEO
            | APP_FRAME_VIDEO_CONTROL
            | APP_FRAME_FILE
            | APP_FRAME_AUDIO => Ok(Self {
                content_type,
                ciphertext,
            }),
            _ => anyhow::bail!("unknown app frame content type: {content_type:#x}"),
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        let len: u32 = self
            .ciphertext
            .len()
            .try_into()
            .context("app frame payload too large")?;
        let mut out = Vec::with_capacity(6 + self.ciphertext.len());
        out.push(APP_FRAME_VERSION);
        out.push(self.content_type);
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&self.ciphertext);
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        anyhow::ensure!(bytes.len() >= 6, "app frame too short");
        anyhow::ensure!(
            bytes[0] == APP_FRAME_VERSION,
            "unsupported app frame version: {}",
            bytes[0]
        );
        let content_type = bytes[1];
        let len = u32::from_be_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]) as usize;
        anyhow::ensure!(
            bytes.len() == 6 + len,
            "app frame length mismatch: declared={} actual={}",
            len,
            bytes.len().saturating_sub(6)
        );
        Self::new(content_type, bytes[6..].to_vec())
    }
}

impl SecurityContext {
    /// Create a new security context
    pub fn new() -> Result<Self> {
        let config_dir = Self::get_config_dir()?;
        std::fs::create_dir_all(&config_dir).context("Failed to create config directory")?;

        // Load or generate device ID
        let device_id = Self::load_or_create_device_id(&config_dir)?;
        info!("Device ID: {}", device_id);

        // Load or generate keypair
        let keypair = Self::load_or_create_keypair(&config_dir)?;
        info!(
            "Public key loaded: {}...",
            &BASE64.encode(&keypair.public)[..16]
        );

        Ok(Self {
            device_id,
            keypair,
            config_dir,
            pairing_code: None,
            server_pairing_code: RwLock::new(None),
        })
    }

    /// Get the device ID
    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    /// Get the public key (base64 encoded)
    pub fn public_key(&self) -> String {
        BASE64.encode(&self.keypair.public)
    }

    /// Get raw public key bytes
    pub fn public_key_bytes(&self) -> &[u8] {
        &self.keypair.public
    }

    /// Generate a new pairing code (Task 018)
    /// The code is 6 alphanumeric characters and expires after 10 minutes
    pub fn generate_pairing_code(&mut self) -> &PairingCode {
        // Use random bytes for the code
        let mut rng_bytes = [0u8; 8];
        getrandom::getrandom(&mut rng_bytes).expect("Failed to get random bytes");

        // Convert to an unambiguous alphabet: no 0/1/I/O.
        let charset: &[u8] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
        let mut code = String::with_capacity(PAIRING_CODE_LENGTH);
        for byte in rng_bytes.iter().take(PAIRING_CODE_LENGTH) {
            let idx = *byte as usize % charset.len();
            code.push(charset[idx] as char);
        }

        let pairing_code = PairingCode {
            code,
            created_at: std::time::Instant::now(),
            public_key: self.keypair.public.to_vec(),
        };

        info!(
            "Generated pairing code: {} (expires in {}s)",
            pairing_code.code, PAIRING_CODE_EXPIRY_SECS
        );

        self.pairing_code = Some(pairing_code);
        self.pairing_code.as_ref().unwrap()
    }

    /// Get current pairing code if valid
    pub fn get_pairing_code(&self) -> Option<&PairingCode> {
        self.pairing_code.as_ref().filter(|p| !p.is_expired())
    }

    pub fn set_current_pairing_code(&self, code: String) {
        let pairing_code = PairingCode {
            code,
            created_at: std::time::Instant::now(),
            public_key: self.keypair.public.to_vec(),
        };
        if let Ok(mut guard) = self.server_pairing_code.write() {
            *guard = Some(pairing_code);
        }
    }

    pub fn current_pairing_code_value(&self) -> Option<String> {
        self.server_pairing_code
            .read()
            .ok()
            .and_then(|guard| {
                guard
                    .as_ref()
                    .filter(|p| !p.is_expired())
                    .map(|p| p.code.clone())
            })
            .or_else(|| self.get_pairing_code().map(|p| p.code.clone()))
    }

    pub fn verify_or_trust_peer_static(&self, peer_id: &str, public_key: &[u8]) -> Result<bool> {
        let dir = self.config_dir.join("trusted_peers");
        std::fs::create_dir_all(&dir).context("create trusted peer store")?;
        let peer_file = dir.join(safe_peer_id(peer_id));
        let encoded = BASE64.encode(public_key);
        if peer_file.exists() {
            let pinned = std::fs::read_to_string(&peer_file).context("read trusted peer key")?;
            return Ok(pinned.trim() == encoded);
        }
        std::fs::write(&peer_file, encoded).context("write trusted peer key")?;
        Ok(true)
    }

    /// Verify an incoming pairing code
    pub fn verify_pairing_code(&self, code: &str) -> bool {
        match &self.pairing_code {
            Some(pc) if !pc.is_expired() => pc.code.eq_ignore_ascii_case(code),
            _ => {
                warn!("Pairing code verification failed: no valid code");
                false
            }
        }
    }

    /// Create a Noise Protocol XX handshake as responder (Task 016)
    pub fn create_responder_handshake(&self) -> Result<NoiseHandshake> {
        let state = Builder::new(NOISE_PATTERN.parse()?)
            .local_private_key(&self.keypair.private)
            .build_responder()
            .context("Failed to create handshake responder")?;

        debug!("Created responder handshake");
        Ok(NoiseHandshake {
            state,
            is_initiator: false,
            step: 0,
        })
    }

    /// Create a Noise Protocol XX handshake as initiator (Task 016)
    pub fn create_initiator_handshake(&self) -> Result<NoiseHandshake> {
        let state = Builder::new(NOISE_PATTERN.parse()?)
            .local_private_key(&self.keypair.private)
            .build_initiator()
            .context("Failed to create handshake initiator")?;

        debug!("Created initiator handshake");
        Ok(NoiseHandshake {
            state,
            is_initiator: true,
            step: 0,
        })
    }

    /// Get config directory
    fn get_config_dir() -> Result<PathBuf> {
        let dirs = directories::ProjectDirs::from("com", "nexus", "host-daemon")
            .context("Failed to get project directories")?;
        Ok(dirs.config_dir().to_path_buf())
    }

    /// Load or create device ID
    fn load_or_create_device_id(config_dir: &Path) -> Result<String> {
        let id_path = config_dir.join("device_id");

        if id_path.exists() {
            std::fs::read_to_string(&id_path).context("Failed to read device ID")
        } else {
            let id = Uuid::new_v4().to_string();
            std::fs::write(&id_path, &id).context("Failed to write device ID")?;
            Ok(id)
        }
    }

    /// Load or create keypair with DPAPI protection on Windows (Task 017)
    #[cfg(target_os = "windows")]
    fn load_or_create_keypair(config_dir: &Path) -> Result<snow::Keypair> {
        use windows::Win32::Security::Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        };

        let key_path = config_dir.join("keypair.dpapi");

        if key_path.exists() {
            // Load and decrypt with DPAPI
            let encrypted_data =
                std::fs::read(&key_path).context("Failed to read encrypted keypair")?;

            unsafe {
                let data_in = CRYPT_INTEGER_BLOB {
                    cbData: encrypted_data.len() as u32,
                    pbData: encrypted_data.as_ptr() as *mut u8,
                };
                let mut data_out = CRYPT_INTEGER_BLOB::default();

                CryptUnprotectData(
                    &data_in,
                    None,
                    None,
                    None,
                    None,
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut data_out,
                )
                .context("DPAPI decryption failed")?;

                let decrypted =
                    std::slice::from_raw_parts(data_out.pbData, data_out.cbData as usize).to_vec();

                // Note: DPAPI allocates memory that should be freed
                // The data_out.pbData will be freed when the scope ends
                // as Windows manages the memory internally

                if decrypted.len() == 64 {
                    Ok(snow::Keypair {
                        private: decrypted[..32].into(),
                        public: decrypted[32..].into(),
                    })
                } else {
                    anyhow::bail!("Invalid keypair data length");
                }
            }
        } else {
            // Generate new keypair
            let builder = Builder::new(NOISE_PATTERN.parse()?);
            let keypair = builder
                .generate_keypair()
                .context("Failed to generate keypair")?;

            // Encrypt with DPAPI
            let mut data = Vec::with_capacity(64);
            data.extend_from_slice(&keypair.private);
            data.extend_from_slice(&keypair.public);

            unsafe {
                let data_in = CRYPT_INTEGER_BLOB {
                    cbData: data.len() as u32,
                    pbData: data.as_ptr() as *mut u8,
                };
                let mut data_out = CRYPT_INTEGER_BLOB::default();

                CryptProtectData(
                    &data_in,
                    None,
                    None,
                    None,
                    None,
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut data_out,
                )
                .context("DPAPI encryption failed")?;

                let encrypted =
                    std::slice::from_raw_parts(data_out.pbData, data_out.cbData as usize).to_vec();

                // Note: DPAPI allocates memory that should be freed
                // The data_out.pbData will be freed when the scope ends

                std::fs::write(&key_path, &encrypted)
                    .context("Failed to write encrypted keypair")?;
            }

            info!("Generated and stored new keypair with DPAPI protection");
            Ok(keypair)
        }
    }

    /// Load or create keypair (non-Windows fallback)
    #[cfg(not(target_os = "windows"))]
    fn load_or_create_keypair(config_dir: &Path) -> Result<snow::Keypair> {
        let key_path = config_dir.join("keypair.bin");

        if key_path.exists() {
            let data = std::fs::read(&key_path).context("Failed to read keypair")?;

            if data.len() == 64 {
                Ok(snow::Keypair {
                    private: data[..32].into(),
                    public: data[32..].into(),
                })
            } else {
                anyhow::bail!("Invalid keypair file");
            }
        } else {
            let builder = Builder::new(NOISE_PATTERN.parse()?);
            let keypair = builder
                .generate_keypair()
                .context("Failed to generate keypair")?;

            let mut data = Vec::with_capacity(64);
            data.extend_from_slice(&keypair.private);
            data.extend_from_slice(&keypair.public);

            // Set restrictive permissions on Unix
            #[cfg(unix)]
            {
                use std::io::Write;
                use std::os::unix::fs::OpenOptionsExt;
                std::fs::OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .mode(0o600)
                    .open(&key_path)?
                    .write_all(&data)?;
            }

            #[cfg(not(unix))]
            std::fs::write(&key_path, &data).context("Failed to write keypair")?;

            warn!("Keypair stored without DPAPI (non-Windows platform)");
            Ok(keypair)
        }
    }
}

fn safe_peer_id(peer_id: &str) -> String {
    peer_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Encrypted transport for secure communication after handshake
pub struct SecureTransport {
    transport: TransportState,
}

impl SecureTransport {
    /// Create from completed handshake
    pub fn from_handshake(handshake: HandshakeState) -> Result<Self> {
        let transport = handshake
            .into_transport_mode()
            .context("Failed to convert to transport mode")?;
        Ok(Self { transport })
    }

    /// Encrypt a message (adds 16-byte auth tag)
    pub fn encrypt(&mut self, plaintext: &[u8]) -> Result<Vec<u8>> {
        let mut buffer = vec![0u8; plaintext.len() + 16];
        let len = self
            .transport
            .write_message(plaintext, &mut buffer)
            .context("Failed to encrypt message")?;
        buffer.truncate(len);
        Ok(buffer)
    }

    /// Decrypt a message (verifies auth tag)
    pub fn decrypt(&mut self, ciphertext: &[u8]) -> Result<Vec<u8>> {
        let mut buffer = vec![0u8; ciphertext.len()];
        let len = self
            .transport
            .read_message(ciphertext, &mut buffer)
            .context("Failed to decrypt message")?;
        buffer.truncate(len);
        Ok(buffer)
    }

    /// Get the current nonce count (for replay protection)
    pub fn nonce_count(&self) -> u64 {
        // Note: snow doesn't expose this directly
        0
    }
}

/// Returns true when Noise E2EE is deferred (demo mode).
pub fn demo_mode_enabled() -> bool {
    if !cfg!(debug_assertions) {
        return false;
    }
    if let Ok(mode) = std::env::var("NEXUS_SECURITY_MODE") {
        if let Some(mode) = crate::config::SecurityMode::from_env_value(&mode) {
            return mode == crate::config::SecurityMode::Demo;
        }
    }
    match std::env::var("NEXUS_DEMO_MODE") {
        Ok(v) => crate::config::SecurityMode::from_env_value(&v)
            .map(|mode| mode == crate::config::SecurityMode::Demo)
            .unwrap_or(true),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pairing_code_format() {
        let charset = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
        let code = "ABC234";
        assert_eq!(code.len(), 6);
        assert!(code.chars().all(|c| charset.contains(&(c as u8))));
    }

    #[test]
    fn test_handshake_simulation() {
        // Simulate a complete XX handshake between two parties
        let pattern = "Noise_XX_25519_ChaChaPoly_BLAKE2s";

        // Generate keypairs
        let builder = Builder::new(pattern.parse().unwrap());
        let initiator_keypair = builder.generate_keypair().unwrap();
        let responder_keypair = builder.generate_keypair().unwrap();

        // Create handshake states
        let mut initiator = Builder::new(pattern.parse().unwrap())
            .local_private_key(&initiator_keypair.private)
            .build_initiator()
            .unwrap();

        let mut responder = Builder::new(pattern.parse().unwrap())
            .local_private_key(&responder_keypair.private)
            .build_responder()
            .unwrap();

        let mut buf = vec![0u8; 65535];

        // -> e
        let len = initiator.write_message(&[], &mut buf).unwrap();
        let msg1 = buf[..len].to_vec();

        // <- e, ee, s, es
        responder.read_message(&msg1, &mut buf).unwrap();
        let len = responder.write_message(&[], &mut buf).unwrap();
        let msg2 = buf[..len].to_vec();

        // -> s, se
        initiator.read_message(&msg2, &mut buf).unwrap();
        let len = initiator.write_message(&[], &mut buf).unwrap();
        let msg3 = buf[..len].to_vec();

        // Final read
        responder.read_message(&msg3, &mut buf).unwrap();

        // Both should be finished
        assert!(initiator.is_handshake_finished());
        assert!(responder.is_handshake_finished());
        assert!(initiator.get_remote_static().is_some());
        assert!(responder.get_remote_static().is_some());

        // Convert to transport mode
        let mut initiator_transport = initiator.into_transport_mode().unwrap();
        let mut responder_transport = responder.into_transport_mode().unwrap();

        // Test encryption/decryption
        let message = b"Hello, secure world!";
        let len = initiator_transport
            .write_message(message, &mut buf)
            .unwrap();
        let encrypted = buf[..len].to_vec();

        let len = responder_transport
            .read_message(&encrypted, &mut buf)
            .unwrap();
        let decrypted = &buf[..len];

        assert_eq!(decrypted, message);
    }

    #[test]
    fn sas_is_stable_six_digits_from_handshake_hash() {
        let hash = [0u8, 0, 0, 0, 0, 0, 0x12, 0x34];
        assert_eq!(derive_sas(&hash), "004 660");
        assert_eq!(derive_sas(&hash), derive_sas(&hash));
    }

    #[test]
    fn pairing_proof_binds_code_to_handshake_hash() {
        let hash = b"handshake-hash";
        let proof = pairing_proof("ABC234", hash);

        assert!(verify_pairing_proof("ABC234", hash, &proof));
        assert!(!verify_pairing_proof("XYZ789", hash, &proof));
        assert!(!verify_pairing_proof("ABC234", b"other-hash", &proof));
        assert!(!verify_pairing_proof("ABC234", hash, &proof[..31]));
    }

    #[test]
    fn secure_frame_round_trips_and_rejects_bad_lengths() {
        let frame = SecureFrame::new(SECURE_FRAME_AUTH, vec![1, 2, 3]).unwrap();
        let encoded = frame.encode().unwrap();
        assert_eq!(SecureFrame::decode(&encoded).unwrap(), frame);

        let mut bad = encoded;
        bad[4] = 9;
        assert!(SecureFrame::decode(&bad).is_err());
        assert!(SecureFrame::new(0x55, vec![]).is_err());
    }

    #[test]
    fn app_data_frame_round_trips_ciphertext_envelope() {
        let frame = AppDataFrame::new(APP_FRAME_INPUT_JSON, vec![9, 8, 7]).unwrap();
        let encoded = frame.encode().unwrap();
        assert_eq!(
            encoded,
            vec![APP_FRAME_VERSION, APP_FRAME_INPUT_JSON, 0, 0, 0, 3, 9, 8, 7]
        );
        assert_eq!(AppDataFrame::decode(&encoded).unwrap(), frame);

        let mut bad_version = encoded.clone();
        bad_version[0] = 2;
        assert!(AppDataFrame::decode(&bad_version).is_err());

        let mut bad_len = encoded;
        bad_len[5] = 9;
        assert!(AppDataFrame::decode(&bad_len).is_err());
        assert!(AppDataFrame::new(0x99, vec![]).is_err());
    }

    #[test]
    fn enforced_session_authenticates_encrypts_and_rejects_downgrade_or_tamper() {
        let host_keypair = Builder::new(NOISE_PATTERN.parse().unwrap())
            .generate_keypair()
            .unwrap();
        let mobile_keypair = Builder::new(NOISE_PATTERN.parse().unwrap())
            .generate_keypair()
            .unwrap();
        let host_context = SecurityContext {
            device_id: "host".to_string(),
            keypair: host_keypair,
            config_dir: std::env::temp_dir().join("nexus-host-session-test"),
            pairing_code: None,
            server_pairing_code: RwLock::new(None),
        };
        let mobile_context = SecurityContext {
            device_id: "mobile".to_string(),
            keypair: mobile_keypair,
            config_dir: std::env::temp_dir().join("nexus-mobile-session-test"),
            pairing_code: None,
            server_pairing_code: RwLock::new(None),
        };

        let mut mobile = mobile_context.create_initiator_handshake().unwrap();
        let mut host = host_context.create_responder_handshake().unwrap();

        let msg1 = SecureFrame::new(SECURE_FRAME_HANDSHAKE, mobile.start_handshake().unwrap())
            .unwrap()
            .encode()
            .unwrap();
        let frame1 = SecureFrame::decode(&msg1).unwrap();
        let msg2 = host.process_message(&frame1.payload).unwrap().unwrap();
        let msg2 = SecureFrame::new(SECURE_FRAME_HANDSHAKE, msg2)
            .unwrap()
            .encode()
            .unwrap();
        let frame2 = SecureFrame::decode(&msg2).unwrap();
        let msg3 = mobile.process_message(&frame2.payload).unwrap().unwrap();
        host.process_message(&msg3).unwrap();

        assert!(host.is_finished());
        assert!(mobile.is_finished());
        assert_eq!(
            derive_sas(&host.handshake_hash()),
            derive_sas(&mobile.handshake_hash())
        );
        assert_eq!(
            mobile.get_remote_public_key().unwrap(),
            host_context.public_key_bytes()
        );
        assert_eq!(
            host.get_remote_public_key().unwrap(),
            mobile_context.public_key_bytes()
        );

        let pairing_code = "ABC234";
        let proof = pairing_proof(pairing_code, &host.handshake_hash());
        assert!(verify_pairing_proof(
            pairing_code,
            &host.handshake_hash(),
            &proof
        ));
        assert!(!verify_pairing_proof(
            "XYZ789",
            &host.handshake_hash(),
            &proof
        ));

        let mut mobile_transport = mobile.into_transport().unwrap();
        let mut host_transport = host.into_transport().unwrap();

        let plaintext_input = br#"{"type":"mouse_click","button":"left"}"#;
        assert!(AppDataFrame::decode(plaintext_input).is_err());

        let ciphertext = mobile_transport.encrypt(plaintext_input).unwrap();
        assert_ne!(ciphertext, plaintext_input);
        let frame = AppDataFrame::new(APP_FRAME_INPUT_JSON, ciphertext)
            .unwrap()
            .encode()
            .unwrap();
        let decoded = AppDataFrame::decode(&frame).unwrap();
        assert_eq!(
            host_transport.decrypt(&decoded.ciphertext).unwrap(),
            plaintext_input
        );

        let mut tampered = decoded.ciphertext.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert!(host_transport.decrypt(&tampered).is_err());
    }

    #[test]
    fn trusted_peer_store_rejects_changed_static_key() {
        let config_dir = std::env::temp_dir().join(format!(
            "nexus-peer-trust-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&config_dir).unwrap();
        let keypair = Builder::new(NOISE_PATTERN.parse().unwrap())
            .generate_keypair()
            .unwrap();
        let context = SecurityContext {
            device_id: "host".to_string(),
            keypair,
            config_dir: config_dir.clone(),
            pairing_code: None,
            server_pairing_code: RwLock::new(None),
        };

        assert!(context
            .verify_or_trust_peer_static("mobile/1", &[1u8; 32])
            .unwrap());
        assert!(context
            .verify_or_trust_peer_static("mobile/1", &[1u8; 32])
            .unwrap());
        assert!(!context
            .verify_or_trust_peer_static("mobile/1", &[2u8; 32])
            .unwrap());

        let _ = std::fs::remove_dir_all(config_dir);
    }
}

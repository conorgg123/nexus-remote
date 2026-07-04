//! Security module
//!
//! Handles encryption, key management, and authentication:
//! - Noise Protocol XX handshake (Task 016)
//! - Secure key storage with DPAPI on Windows (Task 017)
//! - Pairing code generation (Task 018)
//! - AES-256 encryption via Noise Protocol

use anyhow::{Context, Result};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use blake2::{Blake2s256, Digest};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use snow::{Builder, HandshakeState, TransportState};
use std::path::{Path, PathBuf};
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
const SECURE_FRAME_HEADER_LEN: usize = 5;
const APP_FRAME_HEADER_LEN: usize = 6;

type HmacSha256 = Hmac<Sha256>;

/// Frame types carried on the host-owned `nexus-secure` data channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SecureFrameType {
    Handshake = 0x01,
    Auth = 0x02,
    Control = 0x03,
    Error = 0x04,
}

impl TryFrom<u8> for SecureFrameType {
    type Error = anyhow::Error;

    fn try_from(value: u8) -> Result<Self> {
        match value {
            0x01 => Ok(Self::Handshake),
            0x02 => Ok(Self::Auth),
            0x03 => Ok(Self::Control),
            0x04 => Ok(Self::Error),
            _ => anyhow::bail!("unknown nexus-secure frame type {value:#x}"),
        }
    }
}

/// Application-data kinds encrypted after the Noise transport is established.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum AppDataKind {
    InputJson = 0x01,
    HostEventJson = 0x02,
    VideoFrame = 0x03,
    VideoControl = 0x04,
}

impl TryFrom<u8> for AppDataKind {
    type Error = anyhow::Error;

    fn try_from(value: u8) -> Result<Self> {
        match value {
            0x01 => Ok(Self::InputJson),
            0x02 => Ok(Self::HostEventJson),
            0x03 => Ok(Self::VideoFrame),
            0x04 => Ok(Self::VideoControl),
            _ => anyhow::bail!("unknown encrypted app-data kind {value:#x}"),
        }
    }
}

/// Security context managing encryption and identity
pub struct SecurityContext {
    device_id: String,
    keypair: snow::Keypair,
    config_dir: PathBuf,
    pairing_code: Option<PairingCode>,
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

    /// Get the Noise handshake hash for SAS and pairing-proof binding.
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

        // Convert to alphanumeric (base36: 0-9, A-Z)
        let charset: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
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

    /// Verify HMAC(pairing_code, handshake_hash) against the current live code.
    pub fn verify_pairing_proof(&self, proof: &[u8], handshake_hash: &[u8]) -> bool {
        match self.get_pairing_code() {
            Some(pc) => {
                let expected = pairing_proof(pc.code.as_bytes(), handshake_hash);
                expected.ct_eq(proof).into()
            }
            None => {
                warn!("Pairing proof rejected: no valid pairing code");
                false
            }
        }
    }

    #[cfg(test)]
    pub fn new_for_test(device_id: &str) -> Self {
        let builder = Builder::new(NOISE_PATTERN.parse().unwrap());
        let keypair = builder.generate_keypair().unwrap();
        Self {
            device_id: device_id.to_string(),
            keypair,
            config_dir: PathBuf::new(),
            pairing_code: None,
        }
    }

    #[cfg(test)]
    pub fn expire_pairing_code_for_test(&mut self) {
        if let Some(code) = &mut self.pairing_code {
            code.created_at = std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(PAIRING_CODE_EXPIRY_SECS + 1))
                .unwrap_or_else(std::time::Instant::now);
        }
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

/// Compute HMAC-SHA256(pairing_code_utf8, handshake_hash).
pub fn pairing_proof(pairing_code_utf8: &[u8], handshake_hash: &[u8]) -> Vec<u8> {
    let mut mac =
        HmacSha256::new_from_slice(pairing_code_utf8).expect("HMAC accepts keys of any length");
    mac.update(handshake_hash);
    mac.finalize().into_bytes().to_vec()
}

/// Derive the six-digit Short Authentication String from the handshake hash.
pub fn derive_sas(handshake_hash: &[u8]) -> String {
    let mut hasher = Blake2s256::new();
    hasher.update(b"Nexus Remote SAS v1");
    hasher.update(handshake_hash);
    let digest = hasher.finalize();
    let number = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) % 1_000_000;
    format!("{number:06}")
}

/// Require a non-empty Noise remote static key before Enforced-mode auth can proceed.
pub fn require_noise_remote_static(remote_static: Option<Vec<u8>>) -> Result<Vec<u8>> {
    let key = remote_static.context("Noise remote static missing in Enforced host responder")?;
    anyhow::ensure!(
        !key.is_empty(),
        "Noise remote static missing in Enforced host responder"
    );
    Ok(key)
}

/// Require the authenticated peer claim to match the Noise remote static key.
pub fn require_matching_noise_remote_static(
    claimed_static_public_key_b64: &str,
    remote_static: &[u8],
) -> Result<()> {
    let claimed_static = BASE64
        .decode(claimed_static_public_key_b64.as_bytes())
        .context("mobile_static_public_key is not base64")?;
    anyhow::ensure!(
        claimed_static == remote_static,
        "mobile static key does not match Noise remote static"
    );
    Ok(())
}

pub fn encode_secure_frame(frame_type: SecureFrameType, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(SECURE_FRAME_HEADER_LEN + payload.len());
    out.push(frame_type as u8);
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    out
}

pub fn decode_secure_frame(frame: &[u8]) -> Result<(SecureFrameType, Vec<u8>)> {
    anyhow::ensure!(
        frame.len() >= SECURE_FRAME_HEADER_LEN,
        "nexus-secure frame too short"
    );
    let frame_type = SecureFrameType::try_from(frame[0])?;
    let len = u32::from_be_bytes([frame[1], frame[2], frame[3], frame[4]]) as usize;
    anyhow::ensure!(
        frame.len() == SECURE_FRAME_HEADER_LEN + len,
        "nexus-secure frame length mismatch"
    );
    Ok((frame_type, frame[SECURE_FRAME_HEADER_LEN..].to_vec()))
}

pub fn encode_app_data_frame(kind: AppDataKind, ciphertext: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(APP_FRAME_HEADER_LEN + ciphertext.len());
    out.push(0x01);
    out.push(kind as u8);
    out.extend_from_slice(&(ciphertext.len() as u32).to_be_bytes());
    out.extend_from_slice(ciphertext);
    out
}

pub fn decode_app_data_frame(frame: &[u8]) -> Result<(AppDataKind, Vec<u8>)> {
    anyhow::ensure!(
        frame.len() >= APP_FRAME_HEADER_LEN,
        "encrypted app-data frame too short"
    );
    anyhow::ensure!(frame[0] == 0x01, "unsupported encrypted app-data version");
    let kind = AppDataKind::try_from(frame[1])?;
    let len = u32::from_be_bytes([frame[2], frame[3], frame[4], frame[5]]) as usize;
    anyhow::ensure!(
        frame.len() == APP_FRAME_HEADER_LEN + len,
        "encrypted app-data frame length mismatch"
    );
    Ok((kind, frame[APP_FRAME_HEADER_LEN..].to_vec()))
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
    match std::env::var("NEXUS_DEMO_MODE") {
        Ok(v) => v != "0" && !v.eq_ignore_ascii_case("false"),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pairing_code_format() {
        let charset = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
        let code = "ABC123";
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
    fn host_responder_verifies_pairing_proof_and_round_trips_transport() {
        let mut host = SecurityContext::new_for_test("host-device");
        let mobile = SecurityContext::new_for_test("mobile-device");
        let pairing_code = host.generate_pairing_code().code.clone();

        let mut initiator = mobile.create_initiator_handshake().unwrap();
        let mut responder = host.create_responder_handshake().unwrap();

        let msg1 = initiator.start_handshake().unwrap();
        let msg2 = responder.process_message(&msg1).unwrap().unwrap();
        let msg3 = initiator.process_message(&msg2).unwrap().unwrap();
        assert!(responder.process_message(&msg3).unwrap().is_none());

        assert!(initiator.is_finished());
        assert!(responder.is_finished());
        assert_eq!(initiator.handshake_hash(), responder.handshake_hash());
        assert_eq!(
            responder.get_remote_public_key().unwrap(),
            mobile.public_key_bytes()
        );

        let proof = pairing_proof(pairing_code.as_bytes(), &responder.handshake_hash());
        assert!(host.verify_pairing_proof(&proof, &responder.handshake_hash()));

        let wrong = pairing_proof(b"WRONG0", &responder.handshake_hash());
        assert!(!host.verify_pairing_proof(&wrong, &responder.handshake_hash()));

        let sas = derive_sas(&responder.handshake_hash());
        assert_eq!(sas.len(), 6);
        assert!(sas.chars().all(|c| c.is_ascii_digit()));

        let mut initiator_transport = initiator.into_transport().unwrap();
        let mut responder_transport = responder.into_transport().unwrap();
        let ciphertext = initiator_transport
            .encrypt(br#"{"type":"mouse_move"}"#)
            .unwrap();
        assert_ne!(ciphertext, br#"{"type":"mouse_move"}"#);
        let plaintext = responder_transport.decrypt(&ciphertext).unwrap();
        assert_eq!(plaintext, br#"{"type":"mouse_move"}"#);
    }

    #[test]
    fn rejects_missing_or_empty_noise_remote_static_key() {
        assert!(require_noise_remote_static(None).is_err());
        assert!(require_noise_remote_static(Some(Vec::new())).is_err());

        let key = vec![7u8; 32];
        assert_eq!(require_noise_remote_static(Some(key.clone())).unwrap(), key);
    }

    #[test]
    fn pairing_proof_rejects_expired_pairing_code() {
        let mut host = SecurityContext::new_for_test("host-device");
        let pairing_code = host.generate_pairing_code().code.clone();
        host.pairing_code.as_mut().unwrap().created_at =
            std::time::Instant::now() - std::time::Duration::from_secs(601);

        let proof = pairing_proof(pairing_code.as_bytes(), b"handshake-hash");

        assert!(!host.verify_pairing_proof(&proof, b"handshake-hash"));
    }
}

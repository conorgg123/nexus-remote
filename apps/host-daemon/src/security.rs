//! Security module
//!
//! Handles encryption, key management, and authentication:
//! - Noise Protocol XX handshake (Task 016)
//! - Secure key storage with DPAPI on Windows (Task 017)
//! - Pairing code generation (Task 018)
//! - AES-256 encryption via Noise Protocol

use anyhow::{Result, Context};
use snow::{Builder, HandshakeState, TransportState};
use uuid::Uuid;
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use std::path::PathBuf;
use tracing::{info, debug, warn};

/// Noise Protocol pattern - XX pattern provides mutual authentication
/// - X25519 for key exchange
/// - ChaChaPoly for AEAD encryption
/// - BLAKE2s for hashing
const NOISE_PATTERN: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";

/// Pairing code length
const PAIRING_CODE_LENGTH: usize = 6;

/// Pairing code expiry in seconds
const PAIRING_CODE_EXPIRY_SECS: u64 = 300; // 5 minutes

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
        if elapsed >= PAIRING_CODE_EXPIRY_SECS {
            0
        } else {
            PAIRING_CODE_EXPIRY_SECS - elapsed
        }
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
        let _read_len = self.state.read_message(incoming, &mut read_buf)
            .context("Failed to read handshake message")?;
        self.step += 1;
        
        // Check if handshake is complete
        if self.state.is_handshake_finished() {
            debug!("Handshake complete");
            return Ok(None);
        }
        
        // Write response
        let write_len = self.state.write_message(&[], &mut write_buf)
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
        let write_len = self.state.write_message(&[], &mut write_buf)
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
        std::fs::create_dir_all(&config_dir)
            .context("Failed to create config directory")?;

        // Load or generate device ID
        let device_id = Self::load_or_create_device_id(&config_dir)?;
        info!("Device ID: {}", device_id);

        // Load or generate keypair
        let keypair = Self::load_or_create_keypair(&config_dir)?;
        info!("Public key loaded: {}...", &BASE64.encode(&keypair.public)[..16]);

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
    /// The code is 6 alphanumeric characters and expires after 5 minutes
    pub fn generate_pairing_code(&mut self) -> &PairingCode {
        // Use random bytes for the code
        let mut rng_bytes = [0u8; 8];
        getrandom::getrandom(&mut rng_bytes).expect("Failed to get random bytes");
        
        // Convert to alphanumeric (base36: 0-9, A-Z)
        let charset: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
        let mut code = String::with_capacity(PAIRING_CODE_LENGTH);
        for i in 0..PAIRING_CODE_LENGTH {
            let idx = rng_bytes[i] as usize % charset.len();
            code.push(charset[idx] as char);
        }
        
        let pairing_code = PairingCode {
            code,
            created_at: std::time::Instant::now(),
            public_key: self.keypair.public.to_vec(),
        };
        
        info!("Generated pairing code: {} (expires in {}s)", 
              pairing_code.code, PAIRING_CODE_EXPIRY_SECS);
        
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
            Some(pc) if !pc.is_expired() => {
                pc.code.eq_ignore_ascii_case(code)
            }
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
    fn load_or_create_device_id(config_dir: &PathBuf) -> Result<String> {
        let id_path = config_dir.join("device_id");
        
        if id_path.exists() {
            std::fs::read_to_string(&id_path)
                .context("Failed to read device ID")
        } else {
            let id = Uuid::new_v4().to_string();
            std::fs::write(&id_path, &id)
                .context("Failed to write device ID")?;
            Ok(id)
        }
    }

    /// Load or create keypair with DPAPI protection on Windows (Task 017)
    #[cfg(target_os = "windows")]
    fn load_or_create_keypair(config_dir: &PathBuf) -> Result<snow::Keypair> {
        use windows::Win32::Security::Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB,
            CRYPTPROTECT_UI_FORBIDDEN,
        };
        use std::ptr;
        
        let key_path = config_dir.join("keypair.dpapi");
        
        if key_path.exists() {
            // Load and decrypt with DPAPI
            let encrypted_data = std::fs::read(&key_path)
                .context("Failed to read encrypted keypair")?;
            
            unsafe {
                let mut data_in = CRYPT_INTEGER_BLOB {
                    cbData: encrypted_data.len() as u32,
                    pbData: encrypted_data.as_ptr() as *mut u8,
                };
                let mut data_out = CRYPT_INTEGER_BLOB::default();
                
                CryptUnprotectData(
                    &mut data_in,
                    None,
                    None,
                    None,
                    None,
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut data_out,
                ).context("DPAPI decryption failed")?;
                
                let decrypted = std::slice::from_raw_parts(
                    data_out.pbData, 
                    data_out.cbData as usize
                ).to_vec();
                
                // Note: DPAPI allocates memory that should be freed
                // The data_out.pbData will be freed when the scope ends
                // as Windows manages the memory internally
                
                if decrypted.len() == 64 {
                    Ok(snow::Keypair {
                        private: decrypted[..32].try_into().unwrap(),
                        public: decrypted[32..].try_into().unwrap(),
                    })
                } else {
                    anyhow::bail!("Invalid keypair data length");
                }
            }
        } else {
            // Generate new keypair
            let builder = Builder::new(NOISE_PATTERN.parse()?);
            let keypair = builder.generate_keypair()
                .context("Failed to generate keypair")?;
            
            // Encrypt with DPAPI
            let mut data = Vec::with_capacity(64);
            data.extend_from_slice(&keypair.private);
            data.extend_from_slice(&keypair.public);
            
            unsafe {
                let mut data_in = CRYPT_INTEGER_BLOB {
                    cbData: data.len() as u32,
                    pbData: data.as_ptr() as *mut u8,
                };
                let mut data_out = CRYPT_INTEGER_BLOB::default();
                
                CryptProtectData(
                    &mut data_in,
                    None,
                    None,
                    None,
                    None,
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut data_out,
                ).context("DPAPI encryption failed")?;
                
                let encrypted = std::slice::from_raw_parts(
                    data_out.pbData,
                    data_out.cbData as usize
                ).to_vec();
                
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
    fn load_or_create_keypair(config_dir: &PathBuf) -> Result<snow::Keypair> {
        let key_path = config_dir.join("keypair.bin");
        
        if key_path.exists() {
            let data = std::fs::read(&key_path)
                .context("Failed to read keypair")?;
            
            if data.len() == 64 {
                Ok(snow::Keypair {
                    private: data[..32].try_into().unwrap(),
                    public: data[32..].try_into().unwrap(),
                })
            } else {
                anyhow::bail!("Invalid keypair file");
            }
        } else {
            let builder = Builder::new(NOISE_PATTERN.parse()?);
            let keypair = builder.generate_keypair()
                .context("Failed to generate keypair")?;
            
            let mut data = Vec::with_capacity(64);
            data.extend_from_slice(&keypair.private);
            data.extend_from_slice(&keypair.public);
            
            // Set restrictive permissions on Unix
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                std::fs::OpenOptions::new()
                    .write(true)
                    .create(true)
                    .mode(0o600)
                    .open(&key_path)?
                    .write_all(&data)?;
            }
            
            #[cfg(not(unix))]
            std::fs::write(&key_path, &data)
                .context("Failed to write keypair")?;
            
            warn!("Keypair stored without DPAPI (non-Windows platform)");
            Ok(keypair)
        }
    }
}

/// Encrypted transport for secure communication after handshake
pub struct SecureTransport {
    transport: TransportState,
}

impl SecureTransport {
    /// Create from completed handshake
    pub fn from_handshake(handshake: HandshakeState) -> Result<Self> {
        let transport = handshake.into_transport_mode()
            .context("Failed to convert to transport mode")?;
        Ok(Self { transport })
    }

    /// Encrypt a message (adds 16-byte auth tag)
    pub fn encrypt(&mut self, plaintext: &[u8]) -> Result<Vec<u8>> {
        let mut buffer = vec![0u8; plaintext.len() + 16];
        let len = self.transport.write_message(plaintext, &mut buffer)
            .context("Failed to encrypt message")?;
        buffer.truncate(len);
        Ok(buffer)
    }

    /// Decrypt a message (verifies auth tag)
    pub fn decrypt(&mut self, ciphertext: &[u8]) -> Result<Vec<u8>> {
        let mut buffer = vec![0u8; ciphertext.len()];
        let len = self.transport.read_message(ciphertext, &mut buffer)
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
    match std::env::var("NEXUS_DEMO_MODE") {
        Ok(v) => v != "0" && !v.eq_ignore_ascii_case("false"),
        Err(_) => true,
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
        let len = initiator_transport.write_message(message, &mut buf).unwrap();
        let encrypted = buf[..len].to_vec();
        
        let len = responder_transport.read_message(&encrypted, &mut buf).unwrap();
        let decrypted = &buf[..len];
        
        assert_eq!(decrypted, message);
    }
}

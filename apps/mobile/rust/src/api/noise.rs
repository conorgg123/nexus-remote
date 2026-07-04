use std::collections::HashMap;
use std::sync::Mutex;

use anyhow::{anyhow, bail, Context, Result};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use blake2::{Blake2s256, Digest};
use hmac::{Hmac, Mac};
use once_cell::sync::Lazy;
use serde::Serialize;
use sha2::Sha256;
use snow::{Builder, HandshakeState, TransportState};

const NOISE_PATTERN: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
const SAS_CONTEXT: &[u8] = b"Nexus Remote SAS v1";

type HmacSha256 = Hmac<Sha256>;

static SESSIONS: Lazy<Mutex<HashMap<i64, MobileNoiseSession>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));
static NEXT_HANDLE: Lazy<Mutex<i64>> = Lazy::new(|| Mutex::new(1));

pub struct MobileNoiseStart {
    pub handle: i64,
    pub first_message: Vec<u8>,
    pub mobile_static_public_key: Vec<u8>,
}

pub struct MobileNoiseReady {
    pub third_message: Vec<u8>,
    pub handshake_hash: Vec<u8>,
    pub host_static_public_key: Vec<u8>,
    pub mobile_static_public_key: Vec<u8>,
    pub sas: String,
}

struct MobileNoiseSession {
    state: Option<HandshakeState>,
    transport: Option<TransportState>,
    static_public_key: Vec<u8>,
    handshake_hash: Option<Vec<u8>>,
    host_static_public_key: Option<Vec<u8>>,
}

#[derive(Serialize)]
struct AuthPayload {
    version: u8,
    device_id: String,
    pairing_proof: String,
    mobile_static_public_key: String,
}

#[flutter_rust_bridge::frb(init)]
pub fn init_app() {
    flutter_rust_bridge::setup_default_user_utils();
}

#[flutter_rust_bridge::frb(sync)]
pub fn mobile_noise_start() -> Result<MobileNoiseStart, String> {
    mobile_noise_start_inner().map_err(format_error)
}

#[flutter_rust_bridge::frb(sync)]
pub fn mobile_noise_process_responder(
    handle: i64,
    responder_message: Vec<u8>,
) -> Result<MobileNoiseReady, String> {
    mobile_noise_process_responder_inner(handle, &responder_message).map_err(format_error)
}

#[flutter_rust_bridge::frb(sync)]
pub fn mobile_noise_encrypt_auth(
    handle: i64,
    device_id: String,
    pairing_code: String,
) -> Result<Vec<u8>, String> {
    mobile_noise_encrypt_auth_inner(handle, &device_id, &pairing_code).map_err(format_error)
}

#[flutter_rust_bridge::frb(sync)]
pub fn mobile_noise_encrypt(handle: i64, plaintext: Vec<u8>) -> Result<Vec<u8>, String> {
    with_transport(handle, |transport| {
        let mut out = vec![0u8; plaintext.len() + 16];
        let len = transport
            .write_message(&plaintext, &mut out)
            .context("Noise transport encrypt failed")?;
        out.truncate(len);
        Ok(out)
    })
    .map_err(format_error)
}

#[flutter_rust_bridge::frb(sync)]
pub fn mobile_noise_decrypt(handle: i64, ciphertext: Vec<u8>) -> Result<Vec<u8>, String> {
    with_transport(handle, |transport| {
        let mut out = vec![0u8; ciphertext.len()];
        let len = transport
            .read_message(&ciphertext, &mut out)
            .context("Noise transport decrypt failed")?;
        out.truncate(len);
        Ok(out)
    })
    .map_err(format_error)
}

#[flutter_rust_bridge::frb(sync)]
pub fn mobile_noise_free(handle: i64) {
    if let Ok(mut sessions) = SESSIONS.lock() {
        sessions.remove(&handle);
    }
}

#[flutter_rust_bridge::frb(sync)]
pub fn pairing_proof_for_test(pairing_code: String, handshake_hash: Vec<u8>) -> Vec<u8> {
    pairing_proof(pairing_code.as_bytes(), &handshake_hash)
}

#[flutter_rust_bridge::frb(sync)]
pub fn derive_sas_for_test(handshake_hash: Vec<u8>) -> String {
    derive_sas(&handshake_hash)
}

fn mobile_noise_start_inner() -> Result<MobileNoiseStart> {
    let builder = Builder::new(NOISE_PATTERN.parse()?);
    let keypair = builder.generate_keypair()?;
    let mut state = Builder::new(NOISE_PATTERN.parse()?)
        .local_private_key(&keypair.private)
        .build_initiator()
        .context("Failed to create mobile Noise initiator")?;
    let mut out = vec![0u8; 65535];
    let len = state
        .write_message(&[], &mut out)
        .context("Failed to write initial Noise handshake message")?;
    out.truncate(len);

    let handle = next_handle()?;
    let static_public_key = keypair.public;
    SESSIONS.lock().map_err(|_| anyhow!("session lock poisoned"))?.insert(
        handle,
        MobileNoiseSession {
            state: Some(state),
            transport: None,
            static_public_key: static_public_key.clone(),
            handshake_hash: None,
            host_static_public_key: None,
        },
    );

    Ok(MobileNoiseStart {
        handle,
        first_message: out,
        mobile_static_public_key: static_public_key,
    })
}

fn mobile_noise_process_responder_inner(
    handle: i64,
    responder_message: &[u8],
) -> Result<MobileNoiseReady> {
    let mut sessions = SESSIONS.lock().map_err(|_| anyhow!("session lock poisoned"))?;
    let session = sessions
        .get_mut(&handle)
        .ok_or_else(|| anyhow!("unknown Noise session handle"))?;
    let state = session
        .state
        .as_mut()
        .ok_or_else(|| anyhow!("Noise handshake already completed"))?;

    let mut read_buf = vec![0u8; 65535];
    state
        .read_message(responder_message, &mut read_buf)
        .context("Failed to read responder Noise handshake message")?;

    let mut third_message = vec![0u8; 65535];
    let len = state
        .write_message(&[], &mut third_message)
        .context("Failed to write final Noise handshake message")?;
    third_message.truncate(len);

    if !state.is_handshake_finished() {
        bail!("Noise handshake did not finish after initiator final message");
    }

    let handshake_hash = state.get_handshake_hash().to_vec();
    let host_static_public_key = state
        .get_remote_static()
        .ok_or_else(|| anyhow!("Host Noise static key missing"))?
        .to_vec();
    let sas = derive_sas(&handshake_hash);
    let state = session.state.take().unwrap();
    session.transport = Some(
        state
            .into_transport_mode()
            .context("Failed to enter Noise transport mode")?,
    );
    session.handshake_hash = Some(handshake_hash.clone());
    session.host_static_public_key = Some(host_static_public_key.clone());

    Ok(MobileNoiseReady {
        third_message,
        handshake_hash,
        host_static_public_key,
        mobile_static_public_key: session.static_public_key.clone(),
        sas,
    })
}

fn mobile_noise_encrypt_auth_inner(
    handle: i64,
    device_id: &str,
    pairing_code: &str,
) -> Result<Vec<u8>> {
    let (handshake_hash, static_public_key) = {
        let sessions = SESSIONS.lock().map_err(|_| anyhow!("session lock poisoned"))?;
        let session = sessions
            .get(&handle)
            .ok_or_else(|| anyhow!("unknown Noise session handle"))?;
        (
            session
                .handshake_hash
                .clone()
                .ok_or_else(|| anyhow!("Noise handshake hash missing"))?,
            session.static_public_key.clone(),
        )
    };
    let auth = AuthPayload {
        version: 1,
        device_id: device_id.to_owned(),
        pairing_proof: BASE64.encode(pairing_proof(pairing_code.as_bytes(), &handshake_hash)),
        mobile_static_public_key: BASE64.encode(static_public_key),
    };
    let json = serde_json::to_vec(&auth).context("Failed to serialize Noise auth payload")?;
    with_transport(handle, |transport| {
        let mut out = vec![0u8; json.len() + 16];
        let len = transport
            .write_message(&json, &mut out)
            .context("Noise auth encrypt failed")?;
        out.truncate(len);
        Ok(out)
    })
}

fn with_transport<T>(
    handle: i64,
    f: impl FnOnce(&mut TransportState) -> Result<T>,
) -> Result<T> {
    let mut sessions = SESSIONS.lock().map_err(|_| anyhow!("session lock poisoned"))?;
    let session = sessions
        .get_mut(&handle)
        .ok_or_else(|| anyhow!("unknown Noise session handle"))?;
    let transport = session
        .transport
        .as_mut()
        .ok_or_else(|| anyhow!("Noise transport not established"))?;
    f(transport)
}

fn next_handle() -> Result<i64> {
    let mut next = NEXT_HANDLE
        .lock()
        .map_err(|_| anyhow!("session handle lock poisoned"))?;
    let handle = *next;
    *next = next
        .checked_add(1)
        .ok_or_else(|| anyhow!("Noise session handle exhausted"))?;
    Ok(handle)
}

fn pairing_proof(pairing_code_utf8: &[u8], handshake_hash: &[u8]) -> Vec<u8> {
    let mut mac =
        HmacSha256::new_from_slice(pairing_code_utf8).expect("HMAC accepts keys of any length");
    mac.update(handshake_hash);
    mac.finalize().into_bytes().to_vec()
}

fn derive_sas(handshake_hash: &[u8]) -> String {
    let mut hasher = Blake2s256::new();
    hasher.update(SAS_CONTEXT);
    hasher.update(handshake_hash);
    let digest = hasher.finalize();
    let number = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) % 1_000_000;
    format!("{number:06}")
}

fn format_error(error: anyhow::Error) -> String {
    format!("{error:#}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sas_uses_documented_b2s_context() {
        assert_eq!(
            derive_sas(&[0u8; 32]),
            "605254",
            "fixture guards P1.1 SAS algorithm"
        );
    }

    #[test]
    fn mobile_initiator_interops_with_snow_responder() {
        let start = mobile_noise_start_inner().unwrap();
        let responder_keypair = Builder::new(NOISE_PATTERN.parse().unwrap())
            .generate_keypair()
            .unwrap();
        let mut responder = Builder::new(NOISE_PATTERN.parse().unwrap())
            .local_private_key(&responder_keypair.private)
            .build_responder()
            .unwrap();

        let mut responder_read = vec![0u8; 65535];
        responder
            .read_message(&start.first_message, &mut responder_read)
            .unwrap();
        let mut response = vec![0u8; 65535];
        let len = responder.write_message(&[], &mut response).unwrap();
        response.truncate(len);

        let ready = mobile_noise_process_responder_inner(start.handle, &response).unwrap();
        let mut final_read = vec![0u8; 65535];
        responder
            .read_message(&ready.third_message, &mut final_read)
            .unwrap();

        assert!(responder.is_handshake_finished());
        assert_eq!(ready.host_static_public_key, responder_keypair.public);
        assert_eq!(ready.handshake_hash, responder.get_handshake_hash());
        assert_eq!(ready.sas, derive_sas(responder.get_handshake_hash()));

        let mut responder_transport = responder.into_transport_mode().unwrap();
        let auth = mobile_noise_encrypt_auth_inner(start.handle, "mobile-test", "ABC123").unwrap();
        let mut plaintext = vec![0u8; auth.len()];
        let len = responder_transport
            .read_message(&auth, &mut plaintext)
            .unwrap();
        plaintext.truncate(len);
        let auth_json: serde_json::Value = serde_json::from_slice(&plaintext).unwrap();
        assert_eq!(auth_json["version"], 1);
        assert_eq!(auth_json["device_id"], "mobile-test");
        assert_eq!(
            auth_json["mobile_static_public_key"],
            BASE64.encode(ready.mobile_static_public_key)
        );
    }
}

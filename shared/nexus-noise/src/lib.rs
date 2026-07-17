use anyhow::{Context, Result};
use snow::{Builder, HandshakeState, TransportState};
use std::panic::{catch_unwind, AssertUnwindSafe};
use zeroize::Zeroize;

const NOISE_PATTERN: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";

pub struct NexusNoise {
    state: NoiseState,
}

enum NoiseState {
    Handshake(HandshakeState),
    Transport(TransportState),
    Empty,
}

impl NexusNoise {
    pub fn initiator(private_key: &[u8]) -> Result<Self> {
        let state = Builder::new(NOISE_PATTERN.parse()?)
            .local_private_key(private_key)
            .build_initiator()
            .context("create Noise XX initiator")?;
        Ok(Self {
            state: NoiseState::Handshake(state),
        })
    }

    pub fn responder(private_key: &[u8]) -> Result<Self> {
        let state = Builder::new(NOISE_PATTERN.parse()?)
            .local_private_key(private_key)
            .build_responder()
            .context("create Noise XX responder")?;
        Ok(Self {
            state: NoiseState::Handshake(state),
        })
    }

    pub fn write_handshake(&mut self) -> Result<Vec<u8>> {
        let NoiseState::Handshake(state) = &mut self.state else {
            anyhow::bail!("Noise already in transport mode");
        };
        let mut out = vec![0u8; 65535];
        let len = state
            .write_message(&[], &mut out)
            .context("write Noise handshake message")?;
        out.truncate(len);
        self.finish_if_ready()?;
        Ok(out)
    }

    pub fn read_handshake(&mut self, message: &[u8]) -> Result<()> {
        let NoiseState::Handshake(state) = &mut self.state else {
            anyhow::bail!("Noise already in transport mode");
        };
        let mut out = vec![0u8; 65535];
        state
            .read_message(message, &mut out)
            .context("read Noise handshake message")?;
        self.finish_if_ready()
    }

    pub fn handshake_hash(&self) -> Result<Vec<u8>> {
        match &self.state {
            NoiseState::Handshake(state) => Ok(state.get_handshake_hash().to_vec()),
            NoiseState::Transport(_) => anyhow::bail!("handshake hash not available after split"),
            NoiseState::Empty => anyhow::bail!("Noise state temporarily empty"),
        }
    }

    pub fn remote_static(&self) -> Result<Option<Vec<u8>>> {
        match &self.state {
            NoiseState::Handshake(state) => Ok(state.get_remote_static().map(|key| key.to_vec())),
            NoiseState::Transport(_) => anyhow::bail!("remote static not available after split"),
            NoiseState::Empty => anyhow::bail!("Noise state temporarily empty"),
        }
    }

    pub fn is_transport(&self) -> bool {
        matches!(self.state, NoiseState::Transport(_))
    }

    pub fn encrypt(&mut self, plaintext: &[u8]) -> Result<Vec<u8>> {
        let NoiseState::Transport(state) = &mut self.state else {
            anyhow::bail!("Noise transport not ready");
        };
        let mut out = vec![0u8; plaintext.len() + 16];
        let len = state
            .write_message(plaintext, &mut out)
            .context("Noise transport encrypt")?;
        out.truncate(len);
        Ok(out)
    }

    pub fn decrypt(&mut self, ciphertext: &[u8]) -> Result<Vec<u8>> {
        let NoiseState::Transport(state) = &mut self.state else {
            anyhow::bail!("Noise transport not ready");
        };
        let mut out = vec![0u8; ciphertext.len()];
        let len = state
            .read_message(ciphertext, &mut out)
            .context("Noise transport decrypt")?;
        out.truncate(len);
        Ok(out)
    }

    fn finish_if_ready(&mut self) -> Result<()> {
        let ready =
            matches!(&self.state, NoiseState::Handshake(state) if state.is_handshake_finished());
        if !ready {
            return Ok(());
        }
        let state = std::mem::replace(&mut self.state, NoiseState::Empty);
        let NoiseState::Handshake(state) = state else {
            unreachable!();
        };
        self.state = NoiseState::Transport(
            state
                .into_transport_mode()
                .context("convert Noise handshake to transport")?,
        );
        Ok(())
    }
}

#[repr(C)]
pub struct NexusNoiseBuffer {
    pub ptr: *mut u8,
    pub len: usize,
}

impl NexusNoiseBuffer {
    #[allow(dead_code)]
    fn from_vec(mut bytes: Vec<u8>) -> Self {
        let out = Self {
            ptr: bytes.as_mut_ptr(),
            len: bytes.len(),
        };
        std::mem::forget(bytes);
        out
    }
}

fn bytes_from_raw<'a>(ptr: *const u8, len: usize) -> Result<&'a [u8]> {
    if ptr.is_null() {
        anyhow::ensure!(len == 0, "null pointer with non-zero length");
        return Ok(&[]);
    }
    Ok(unsafe { std::slice::from_raw_parts(ptr, len) })
}

fn into_handle(result: Result<NexusNoise>) -> *mut NexusNoise {
    match catch_unwind(AssertUnwindSafe(|| result)) {
        Ok(Ok(noise)) => Box::into_raw(Box::new(noise)),
        _ => std::ptr::null_mut(),
    }
}

fn with_noise_mut<F>(handle: *mut NexusNoise, op: F) -> NexusNoiseBuffer
where
    F: FnOnce(&mut NexusNoise) -> Result<Vec<u8>>,
{
    match catch_unwind(AssertUnwindSafe(|| {
        anyhow::ensure!(!handle.is_null(), "null Noise handle");
        op(unsafe { &mut *handle })
    })) {
        Ok(Ok(bytes)) => NexusNoiseBuffer::from_vec(bytes),
        _ => NexusNoiseBuffer {
            ptr: std::ptr::null_mut(),
            len: 0,
        },
    }
}

#[no_mangle]
pub extern "C" fn nexus_noise_buffer_free(buffer: NexusNoiseBuffer) {
    if buffer.ptr.is_null() || buffer.len == 0 {
        return;
    }
    unsafe {
        let mut bytes = Vec::from_raw_parts(buffer.ptr, buffer.len, buffer.len);
        bytes.zeroize();
    }
}

#[no_mangle]
pub extern "C" fn nexus_noise_initiator_new(
    private_key_ptr: *const u8,
    private_key_len: usize,
) -> *mut NexusNoise {
    let private_key = match bytes_from_raw(private_key_ptr, private_key_len) {
        Ok(bytes) => bytes,
        Err(_) => return std::ptr::null_mut(),
    };
    into_handle(NexusNoise::initiator(private_key))
}

#[no_mangle]
pub extern "C" fn nexus_noise_responder_new(
    private_key_ptr: *const u8,
    private_key_len: usize,
) -> *mut NexusNoise {
    let private_key = match bytes_from_raw(private_key_ptr, private_key_len) {
        Ok(bytes) => bytes,
        Err(_) => return std::ptr::null_mut(),
    };
    into_handle(NexusNoise::responder(private_key))
}

#[no_mangle]
pub extern "C" fn nexus_noise_free(handle: *mut NexusNoise) {
    if handle.is_null() {
        return;
    }
    unsafe {
        drop(Box::from_raw(handle));
    }
}

#[no_mangle]
pub extern "C" fn nexus_noise_write_handshake(handle: *mut NexusNoise) -> NexusNoiseBuffer {
    with_noise_mut(handle, NexusNoise::write_handshake)
}

#[no_mangle]
pub extern "C" fn nexus_noise_read_handshake(
    handle: *mut NexusNoise,
    message_ptr: *const u8,
    message_len: usize,
) -> bool {
    match catch_unwind(AssertUnwindSafe(|| {
        anyhow::ensure!(!handle.is_null(), "null Noise handle");
        let message = bytes_from_raw(message_ptr, message_len)?;
        unsafe { &mut *handle }.read_handshake(message)
    })) {
        Ok(Ok(())) => true,
        _ => false,
    }
}

#[no_mangle]
pub extern "C" fn nexus_noise_handshake_hash(handle: *mut NexusNoise) -> NexusNoiseBuffer {
    with_noise_mut(handle, |noise| noise.handshake_hash())
}

#[no_mangle]
pub extern "C" fn nexus_noise_remote_static(handle: *mut NexusNoise) -> NexusNoiseBuffer {
    with_noise_mut(handle, |noise| {
        noise
            .remote_static()?
            .context("remote static not available")
    })
}

#[no_mangle]
pub extern "C" fn nexus_noise_is_transport(handle: *const NexusNoise) -> bool {
    match catch_unwind(AssertUnwindSafe(|| {
        if handle.is_null() {
            return false;
        }
        unsafe { &*handle }.is_transport()
    })) {
        Ok(value) => value,
        Err(_) => false,
    }
}

#[no_mangle]
pub extern "C" fn nexus_noise_encrypt(
    handle: *mut NexusNoise,
    plaintext_ptr: *const u8,
    plaintext_len: usize,
) -> NexusNoiseBuffer {
    with_noise_mut(handle, |noise| {
        let plaintext = bytes_from_raw(plaintext_ptr, plaintext_len)?;
        noise.encrypt(plaintext)
    })
}

#[no_mangle]
pub extern "C" fn nexus_noise_decrypt(
    handle: *mut NexusNoise,
    ciphertext_ptr: *const u8,
    ciphertext_len: usize,
) -> NexusNoiseBuffer {
    with_noise_mut(handle, |noise| {
        let ciphertext = bytes_from_raw(ciphertext_ptr, ciphertext_len)?;
        noise.decrypt(ciphertext)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keypair() -> snow::Keypair {
        Builder::new(NOISE_PATTERN.parse().unwrap())
            .generate_keypair()
            .unwrap()
    }

    fn buffer_to_vec(buffer: NexusNoiseBuffer) -> Vec<u8> {
        assert!(!buffer.ptr.is_null());
        let out = unsafe { std::slice::from_raw_parts(buffer.ptr, buffer.len).to_vec() };
        nexus_noise_buffer_free(buffer);
        out
    }

    #[test]
    fn xx_initiator_responder_round_trip_and_encrypt() {
        let i_key = keypair();
        let r_key = keypair();
        let mut initiator = NexusNoise::initiator(&i_key.private).unwrap();
        let mut responder = NexusNoise::responder(&r_key.private).unwrap();

        let msg1 = initiator.write_handshake().unwrap();
        responder.read_handshake(&msg1).unwrap();
        let msg2 = responder.write_handshake().unwrap();
        initiator.read_handshake(&msg2).unwrap();

        let i_hash = initiator.handshake_hash().unwrap();
        let r_hash_before = responder.handshake_hash().unwrap();
        assert_eq!(i_hash.len(), 32);
        assert_eq!(r_hash_before.len(), 32);

        let msg3 = initiator.write_handshake().unwrap();
        responder.read_handshake(&msg3).unwrap();

        assert!(initiator.is_transport());
        assert!(responder.is_transport());

        let ciphertext = initiator.encrypt(b"hello").unwrap();
        assert_ne!(ciphertext, b"hello");
        let plaintext = responder.decrypt(&ciphertext).unwrap();
        assert_eq!(plaintext, b"hello");
    }

    #[test]
    fn c_abi_round_trips_handshake_and_transport() {
        let i_key = keypair();
        let r_key = keypair();
        let initiator = nexus_noise_initiator_new(i_key.private.as_ptr(), i_key.private.len());
        let responder = nexus_noise_responder_new(r_key.private.as_ptr(), r_key.private.len());
        assert!(!initiator.is_null());
        assert!(!responder.is_null());

        let msg1 = buffer_to_vec(nexus_noise_write_handshake(initiator));
        assert!(nexus_noise_read_handshake(
            responder,
            msg1.as_ptr(),
            msg1.len()
        ));
        let msg2 = buffer_to_vec(nexus_noise_write_handshake(responder));
        assert!(nexus_noise_read_handshake(
            initiator,
            msg2.as_ptr(),
            msg2.len()
        ));

        let hash = buffer_to_vec(nexus_noise_handshake_hash(initiator));
        assert_eq!(hash.len(), 32);
        let remote_static = buffer_to_vec(nexus_noise_remote_static(initiator));
        assert_eq!(remote_static, r_key.public);

        let msg3 = buffer_to_vec(nexus_noise_write_handshake(initiator));
        assert!(nexus_noise_read_handshake(
            responder,
            msg3.as_ptr(),
            msg3.len()
        ));
        assert!(nexus_noise_is_transport(initiator));
        assert!(nexus_noise_is_transport(responder));

        let ciphertext = buffer_to_vec(nexus_noise_encrypt(initiator, b"hello".as_ptr(), 5));
        let plaintext = buffer_to_vec(nexus_noise_decrypt(
            responder,
            ciphertext.as_ptr(),
            ciphertext.len(),
        ));
        assert_eq!(plaintext, b"hello");

        nexus_noise_free(initiator);
        nexus_noise_free(responder);
    }

    #[test]
    fn transport_rejects_tampered_ciphertext() {
        let i_key = keypair();
        let r_key = keypair();
        let mut initiator = NexusNoise::initiator(&i_key.private).unwrap();
        let mut responder = NexusNoise::responder(&r_key.private).unwrap();

        let msg1 = initiator.write_handshake().unwrap();
        responder.read_handshake(&msg1).unwrap();
        let msg2 = responder.write_handshake().unwrap();
        initiator.read_handshake(&msg2).unwrap();
        let msg3 = initiator.write_handshake().unwrap();
        responder.read_handshake(&msg3).unwrap();

        let mut ciphertext = initiator.encrypt(b"session_config").unwrap();
        let last = ciphertext.last_mut().unwrap();
        *last ^= 0x01;

        assert!(responder.decrypt(&ciphertext).is_err());
    }
}

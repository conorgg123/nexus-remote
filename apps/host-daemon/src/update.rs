use anyhow::{Context, Result};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateManifest {
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub signature: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateStatus {
    pub enabled: bool,
    pub current_version: String,
    pub feed_url: Option<String>,
    pub last_error: Option<String>,
}

impl UpdateStatus {
    pub fn disabled(current_version: impl Into<String>) -> Self {
        Self {
            enabled: false,
            current_version: current_version.into(),
            feed_url: None,
            last_error: None,
        }
    }
}

pub fn verify_update_manifest(
    manifest: &UpdateManifest,
    artifact: &[u8],
    public_key_b64: &str,
) -> Result<()> {
    let actual = sha256_hex(artifact);
    anyhow::ensure!(
        actual.eq_ignore_ascii_case(&manifest.sha256),
        "update artifact SHA-256 mismatch"
    );

    let key_bytes = BASE64
        .decode(public_key_b64)
        .context("decode update signing public key")?;
    let key_array: [u8; 32] = key_bytes
        .as_slice()
        .try_into()
        .context("update signing public key must be 32 bytes")?;
    let verifying_key =
        VerifyingKey::from_bytes(&key_array).context("invalid update signing public key")?;

    let sig_bytes = BASE64
        .decode(&manifest.signature)
        .context("decode update manifest signature")?;
    let signature = Signature::from_slice(&sig_bytes).context("invalid update signature")?;
    verifying_key
        .verify(manifest_signature_payload(manifest).as_bytes(), &signature)
        .context("update signature verification failed")?;
    Ok(())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub fn manifest_signature_payload(manifest: &UpdateManifest) -> String {
    format!(
        "{}\n{}\n{}",
        manifest.version, manifest.url, manifest.sha256
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use rand::rngs::OsRng;

    #[test]
    fn verifies_happy_path_and_rejects_tamper() {
        let signing_key = SigningKey::generate(&mut OsRng);
        let artifact = b"nexus-host-release";
        let mut manifest = UpdateManifest {
            version: "0.1.1".to_string(),
            url: "https://updates.example/nexus-host.tar.gz".to_string(),
            sha256: sha256_hex(artifact),
            signature: String::new(),
        };
        let sig = signing_key.sign(manifest_signature_payload(&manifest).as_bytes());
        manifest.signature = BASE64.encode(sig.to_bytes());
        let public_key = BASE64.encode(signing_key.verifying_key().as_bytes());

        verify_update_manifest(&manifest, artifact, &public_key).unwrap();
        assert!(verify_update_manifest(&manifest, b"tampered", &public_key).is_err());

        manifest.url = "https://updates.example/evil.tar.gz".to_string();
        assert!(verify_update_manifest(&manifest, artifact, &public_key).is_err());
    }
}

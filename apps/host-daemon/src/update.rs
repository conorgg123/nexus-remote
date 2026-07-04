use anyhow::{Context, Result};
use base64::Engine;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateManifest {
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedUpdate {
    pub version: String,
    pub url: String,
    pub sha256: String,
}

pub fn verify_update_candidate(
    manifest: &UpdateManifest,
    artifact_bytes: &[u8],
    signing_key: &[u8],
) -> Result<VerifiedUpdate> {
    let actual_sha = sha256_hex(artifact_bytes);
    anyhow::ensure!(
        constant_time_eq(actual_sha.as_bytes(), manifest.sha256.as_bytes()),
        "update SHA-256 mismatch"
    );
    let expected_sig = sign_update_digest(&manifest.sha256, signing_key)?;
    anyhow::ensure!(
        constant_time_eq(expected_sig.as_bytes(), manifest.signature.as_bytes()),
        "update signature mismatch"
    );
    Ok(VerifiedUpdate {
        version: manifest.version.clone(),
        url: manifest.url.clone(),
        sha256: manifest.sha256.clone(),
    })
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn sign_update_digest(sha256_hex: &str, signing_key: &[u8]) -> Result<String> {
    let mut mac = HmacSha256::new_from_slice(signing_key).context("create update signer")?;
    mac.update(sha256_hex.as_bytes());
    Ok(base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes()))
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    use subtle::ConstantTimeEq;
    left.ct_eq(right).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verified_update_accepts_matching_hash_and_signature() {
        let artifact = b"nexus-host-daemon";
        let key = b"test-update-key";
        let sha256 = sha256_hex(artifact);
        let manifest = UpdateManifest {
            version: "1.2.3".to_string(),
            url: "https://updates.example/nexus-host".to_string(),
            signature: sign_update_digest(&sha256, key).unwrap(),
            sha256,
        };

        let verified = verify_update_candidate(&manifest, artifact, key).unwrap();
        assert_eq!(verified.version, "1.2.3");
    }

    #[test]
    fn tampered_update_bytes_are_rejected() {
        let artifact = b"nexus-host-daemon";
        let key = b"test-update-key";
        let sha256 = sha256_hex(artifact);
        let manifest = UpdateManifest {
            version: "1.2.3".to_string(),
            url: "https://updates.example/nexus-host".to_string(),
            signature: sign_update_digest(&sha256, key).unwrap(),
            sha256,
        };

        assert!(verify_update_candidate(&manifest, b"tampered", key).is_err());
    }

    #[test]
    fn bad_signature_is_rejected() {
        let artifact = b"nexus-host-daemon";
        let key = b"test-update-key";
        let manifest = UpdateManifest {
            version: "1.2.3".to_string(),
            url: "https://updates.example/nexus-host".to_string(),
            sha256: sha256_hex(artifact),
            signature: "bad-signature".to_string(),
        };

        assert!(verify_update_candidate(&manifest, artifact, key).is_err());
    }
}

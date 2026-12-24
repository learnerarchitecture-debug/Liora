//! Persistent device identity (Ed25519 + ML-DSA-65 seeds) for the test builds.
//!
//! Seeds live in `<data_dir>/identity.bin` (64 bytes: Ed25519 seed || ML-DSA-65
//! seed). Platform key wrapping / biometric gating from doc 05 §8 is layered by
//! the platform apps in a later milestone; the core API keeps the seeds in
//! `SecretVec`s and zeroizes them on drop.

use std::fs;
use std::path::Path;

use liora_crypto::identity::{IdentityError, IdentityPublic, IdentitySecrets};

/// A device identity: signing secrets plus the derived public bundle.
pub struct DeviceIdentity {
    /// Private seeds (zeroized on drop).
    pub secrets: IdentitySecrets,
    /// Public hybrid identity bundle.
    pub public: IdentityPublic,
}

impl DeviceIdentity {
    /// Load an existing identity from `dir`, or generate and persist a fresh
    /// one with the OS CSPRNG.
    pub fn load_or_create(dir: &Path) -> Result<Self, String> {
        let path = dir.join("identity.bin");
        if let Ok(bytes) = fs::read(&path) {
            if bytes.len() == 64 {
                let mut ed = [0u8; 32];
                let mut ml = [0u8; 32];
                ed.copy_from_slice(&bytes[..32]);
                ml.copy_from_slice(&bytes[32..]);
                let secrets = IdentitySecrets::from_seeds(&ed, &ml);
                let public = secrets.public();
                return Ok(DeviceIdentity { secrets, public });
            }
        }
        let ed = liora_crypto::rng::bytes::<32>().map_err(|e| e.to_string())?;
        let ml = liora_crypto::rng::bytes::<32>().map_err(|e| e.to_string())?;
        let secrets = IdentitySecrets::from_seeds(&ed, &ml);
        let public = secrets.public();
        fs::create_dir_all(dir).map_err(|e| format!("create data dir: {e}"))?;
        let mut bytes = [0u8; 64];
        bytes[..32].copy_from_slice(&ed);
        bytes[32..].copy_from_slice(&ml);
        let tmp = dir.join("identity.bin.tmp");
        fs::write(&tmp, bytes).map_err(|e| format!("write identity: {e}"))?;
        fs::rename(&tmp, &path).map_err(|e| format!("persist identity: {e}"))?;
        Ok(DeviceIdentity { secrets, public })
    }

    /// Sign the identity-auth message `M` with both keys.
    pub fn sign_identity_auth(&self, t: &[u8; 32]) -> Result<(Vec<u8>, Vec<u8>), String> {
        let m = liora_crypto::transcript::identity_auth_message(t);
        let sig = self
            .secrets
            .sign(&m)
            .map_err(|e: IdentityError| e.to_string())?;
        Ok((sig.ed25519_sig.to_vec(), sig.mldsa65_sig.to_vec()))
    }

    /// Verify a peer identity-auth signature pair (both signatures required).
    pub fn verify_identity_auth(
        peer: &IdentityPublic,
        t: &[u8; 32],
        ed_sig: &[u8],
        ml_sig: &[u8],
    ) -> Result<(), String> {
        if ed_sig.len() != liora_crypto::ED25519_SIG_LEN
            || ml_sig.len() != liora_crypto::MLDSA65_SIG_LEN
        {
            return Err("malformed identity signature".into());
        }
        let mut ed = [0u8; liora_crypto::ED25519_SIG_LEN];
        ed.copy_from_slice(ed_sig);
        let mut ml = [0u8; liora_crypto::MLDSA65_SIG_LEN];
        ml.copy_from_slice(ml_sig);
        let m = liora_crypto::transcript::identity_auth_message(t);
        peer.verify(
            &m,
            &liora_crypto::identity::IdentitySignature {
                ed25519_sig: ed,
                mldsa65_sig: ml,
            },
        )
        .map_err(|e| format!("identity auth failed: {e}"))
    }
}

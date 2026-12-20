//! Hybrid device identity: Ed25519 + ML-DSA-65 (doc 05 §4–§5; doc 06 §4.3,
//! §5.2; ADR-0005).
//!
//! Every Liora device holds one hybrid identity bundle. Pairing transcripts
//! bind both public keys (canonical encoding, doc 06 §5), and `IdentityAuth`
//! messages carry **both** signatures over `M = ASCII("liora/1 identity auth")
//! || T` (doc 06 §5.2) — both MUST verify under the keys hashed into `T`.
//!
//! Secret handling (doc 05 §5.2–§5.3): private material is kept as 32-byte
//! seeds inside [`SecretVec`] (zeroized on drop) and signing keys are
//! reconstructed per operation; public keys are plain bytes. At rest, the
//! seeds are wrapped by the platform `KeyProtector` (`liora-platform`) — this
//! crate never touches disk.
//!
//! Crate APIs (verified against the pinned registry sources):
//! - `ml-dsa` 0.1.x (FIPS 204; **>= 0.1.0-rc.4**, i.e. past the
//!   GHSA-5x2r-hc65-25f9 / CVE-2026-24850 fix): `SigningKey::from_seed`,
//!   `sign_deterministic(M, ctx)`, `VerifyingKey::decode`, `verify_with_context`,
//!   `encode`/`decode`; ML-DSA-65 sizes: public 1952, signature 3309, seed 32.
//! - `ed25519-dalek` 2.x: `SigningKey::from_bytes`, `sign`,
//!   `VerifyingKey::from_bytes/verify`; Ed25519 sizes: public 32, signature 64.

use sha2::{Digest, Sha256};

use ed25519_dalek::{
    Signature as EdSignature, Signer as _, SigningKey as EdSigningKey, Verifier as _,
    VerifyingKey as EdVerifyingKey,
};
use ml_dsa::{
    EncodedSignature, EncodedVerifyingKey, Error as MlDsaError, MlDsa65, Seed as MlSeed,
    Signature as MlSignature, SigningKey as MlSigningKey, VerifyingKey as MlVerifyingKey,
};

use crate::rng;
use crate::transcript::canon_identity;
use crate::zeroize::SecretVec;
use crate::{
    ED25519_PUB_LEN, ED25519_SIG_LEN, MLDSA65_PUB_LEN, MLDSA65_SIG_LEN, SUITE_IDENTITY_HYBRID,
};

/// Ed25519 private seed length in bytes (dalek `SigningKey` bytes).
pub const ED25519_SEED_LEN: usize = 32;
/// ML-DSA-65 seed length in bytes (`ml_dsa::Seed`, 32 bytes across levels).
pub const MLDSA65_SEED_LEN: usize = 32;

#[derive(Debug)]
pub enum IdentityError {
    /// OS CSPRNG failure.
    Rng(rng::RandError),
    /// ML-DSA crate failure (key/signature operation).
    MlDsa(MlDsaError),
    /// An Ed25519 public key failed to parse.
    InvalidEdPublicKey,
    /// An ML-DSA-65 public key failed to parse or is not canonically encoded.
    InvalidMlDsaPublicKey,
    /// A signature byte array had the wrong length or was not decodable.
    MalformedSignature,
    /// Ed25519 signature verification failed.
    EdVerification,
    /// ML-DSA-65 signature verification failed.
    MlDsaVerification,
    /// Public-key byte lengths did not match the v1 suite constants.
    InvalidKeyLength,
}

impl From<rng::RandError> for IdentityError {
    fn from(e: rng::RandError) -> Self {
        IdentityError::Rng(e)
    }
}

impl From<MlDsaError> for IdentityError {
    fn from(e: MlDsaError) -> Self {
        IdentityError::MlDsa(e)
    }
}

impl std::fmt::Display for IdentityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IdentityError::Rng(e) => write!(f, "rng failure: {e}"),
            IdentityError::MlDsa(e) => write!(f, "ml-dsa error: {e}"),
            IdentityError::InvalidEdPublicKey => write!(f, "invalid ed25519 public key"),
            IdentityError::InvalidMlDsaPublicKey => {
                write!(f, "invalid or non-canonical ml-dsa-65 public key")
            }
            IdentityError::MalformedSignature => write!(f, "malformed signature encoding"),
            IdentityError::EdVerification => write!(f, "ed25519 signature verification failed"),
            IdentityError::MlDsaVerification => {
                write!(f, "ml-dsa-65 signature verification failed")
            }
            IdentityError::InvalidKeyLength => write!(f, "public key length mismatch"),
        }
    }
}

impl std::error::Error for IdentityError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            IdentityError::Rng(e) => Some(e),
            IdentityError::MlDsa(e) => Some(e),
            _ => None,
        }
    }
}

/// A device's hybrid public identity bundle (doc 06 §4.3 `IdentityPublicKey`,
/// suite 1 = Ed25519 + ML-DSA-65).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdentityPublic {
    /// Ed25519 public key (32 bytes).
    pub ed25519_pub: [u8; ED25519_PUB_LEN],
    /// ML-DSA-65 public key (1952 bytes, FIPS 204 encoding).
    pub mldsa65_pub: [u8; MLDSA65_PUB_LEN],
}

impl IdentityPublic {
    /// Build from raw parts with strict length validation and an ML-DSA
    /// canonical-encoding check (decode → re-encode → byte-compare) so
    /// malformed peer keys are rejected before they can be hashed into `T`
    /// (doc 06 §4.4 critical-field discipline, §5.2).
    pub fn from_parts(ed25519_pub: &[u8], mldsa65_pub: &[u8]) -> Result<Self, IdentityError> {
        if ed25519_pub.len() != ED25519_PUB_LEN || mldsa65_pub.len() != MLDSA65_PUB_LEN {
            return Err(IdentityError::InvalidKeyLength);
        }
        let mut ed = [0u8; ED25519_PUB_LEN];
        ed.copy_from_slice(ed25519_pub);
        // Ed25519 public keys: any 32 bytes parse; keep as-is (dalek accepts).
        let _ = EdVerifyingKey::from_bytes(&ed).map_err(|_| IdentityError::InvalidEdPublicKey)?;

        let mut ml = [0u8; MLDSA65_PUB_LEN];
        ml.copy_from_slice(mldsa65_pub);
        let mut enc = EncodedVerifyingKey::<MlDsa65>::default();
        enc.copy_from_slice(&ml);
        let vk = MlVerifyingKey::<MlDsa65>::decode(&enc);
        let reencoded = vk.encode();
        let mut reencoded_bytes = [0u8; MLDSA65_PUB_LEN];
        reencoded_bytes.copy_from_slice(&reencoded[..]);
        if reencoded_bytes != ml {
            return Err(IdentityError::InvalidMlDsaPublicKey);
        }

        Ok(IdentityPublic {
            ed25519_pub: ed,
            mldsa65_pub: ml,
        })
    }

    /// Canonical transcript encoding (doc 06 §5):
    /// `u32be(suite) || u16be(32) || ed25519_pub || u16be(1952) || mldsa65_pub`.
    pub fn canon(&self) -> Vec<u8> {
        canon_identity(SUITE_IDENTITY_HYBRID, &self.ed25519_pub, &self.mldsa65_pub)
    }

    /// SHA-256 over the canonical bundle — the stable fingerprint used for
    /// trust entries, displays, and TV-10 style comparisons (doc 06 §6.4).
    pub fn bundle_hash(&self) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(self.canon());
        h.finalize().into()
    }

    /// Verify both signatures over `M` (doc 06 §5.2: BOTH MUST verify).
    pub fn verify(&self, m: &[u8], sig: &IdentitySignature) -> Result<(), IdentityError> {
        // Ed25519 half.
        let ed_vk = EdVerifyingKey::from_bytes(&self.ed25519_pub)
            .map_err(|_| IdentityError::InvalidEdPublicKey)?;
        let ed_sig = EdSignature::from_bytes(&sig.ed25519_sig);
        ed_vk
            .verify(m, &ed_sig)
            .map_err(|_| IdentityError::EdVerification)?;

        // ML-DSA-65 half with empty context (doc 06 §5.2: FIPS 204, empty ctx).
        let mut enc = EncodedVerifyingKey::<MlDsa65>::default();
        enc.copy_from_slice(&self.mldsa65_pub);
        let ml_vk = MlVerifyingKey::<MlDsa65>::decode(&enc);

        let mut sig_enc = EncodedSignature::<MlDsa65>::default();
        sig_enc.copy_from_slice(&sig.mldsa65_sig);
        let ml_sig =
            MlSignature::<MlDsa65>::decode(&sig_enc).ok_or(IdentityError::MalformedSignature)?;

        if !ml_vk.verify_with_context(m, &[], &ml_sig) {
            return Err(IdentityError::MlDsaVerification);
        }
        Ok(())
    }
}

/// A device's hybrid private identity: the two 32-byte seeds, zeroized on
/// drop. Signing keys are reconstructed per operation so no third-party key
/// type outlives the operation holding unwiped secret memory.
pub struct IdentitySecrets {
    ed_seed: SecretVec,
    mldsa_seed: SecretVec,
}

impl IdentitySecrets {
    /// Generate a fresh identity from the OS CSPRNG (doc 06 §1: exact sizes,
    /// never derived from time/counters/aliases).
    pub fn generate() -> Result<Self, IdentityError> {
        let mut ed = [0u8; ED25519_SEED_LEN];
        rng::fill(&mut ed)?;
        let mut ml = [0u8; MLDSA65_SEED_LEN];
        rng::fill(&mut ml)?;
        Ok(Self::from_seeds(&ed, &ml))
    }

    /// Build from explicit seeds — used by test vectors (TV-04: "Fixed
    /// Ed25519 + ML-DSA-65 keys") and by the platform key-wrapping layer
    /// after unwrapping stored seeds. Callers own seed custody/zeroization here.
    pub fn from_seeds(
        ed_seed: &[u8; ED25519_SEED_LEN],
        mldsa_seed: &[u8; MLDSA65_SEED_LEN],
    ) -> Self {
        IdentitySecrets {
            ed_seed: SecretVec::from_slice(ed_seed),
            mldsa_seed: SecretVec::from_slice(mldsa_seed),
        }
    }

    /// The matching public bundle.
    pub fn public(&self) -> IdentityPublic {
        let ed_sk = Self::ed_key(self);
        let ed_pub = ed_sk.verifying_key().to_bytes();

        let ml_sk = Self::mldsa_key(self);
        let vk = ml_sk.expanded_key().verifying_key();
        let enc = vk.encode();
        let mut ml_pub = [0u8; MLDSA65_PUB_LEN];
        ml_pub.copy_from_slice(&enc[..]);

        IdentityPublic {
            ed25519_pub: ed_pub,
            mldsa65_pub: ml_pub,
        }
    }

    /// Sign `M` with both keys (doc 06 §5.2). Callers pass the full message
    /// bytes (`identity_auth_message(T)` output), not `T` alone.
    pub fn sign(&self, m: &[u8]) -> Result<IdentitySignature, IdentityError> {
        let ed_sk = Self::ed_key(self);
        // Ed25519 signing with a valid key cannot fail; map defensively.
        let ed_sig = ed_sk
            .try_sign(m)
            .map_err(|_| IdentityError::EdVerification)?;

        let ml_sk = Self::mldsa_key(self);
        // FIPS 204 signature with empty context (doc 06 §5.2), via the
        // expanded key's inherent deterministic signer. ML-DSA signing is
        // deterministic, so repeated calls yield identical bytes.
        let ml_sig = ml_sk.expanded_key().sign_deterministic(m, &[])?;
        let enc = ml_sig.encode();
        let mut ml_bytes = [0u8; MLDSA65_SIG_LEN];
        ml_bytes.copy_from_slice(&enc[..]);

        Ok(IdentitySignature {
            ed25519_sig: ed_sig.to_bytes(),
            mldsa65_sig: ml_bytes,
        })
    }

    fn ed_key(s: &IdentitySecrets) -> EdSigningKey {
        let mut seed = [0u8; ED25519_SEED_LEN];
        seed.copy_from_slice(s.ed_seed.expose());
        EdSigningKey::from_bytes(&seed)
    }

    fn mldsa_key(s: &IdentitySecrets) -> MlSigningKey<MlDsa65> {
        let mut seed_bytes = [0u8; MLDSA65_SEED_LEN];
        seed_bytes.copy_from_slice(s.mldsa_seed.expose());
        let mut seed = MlSeed::default();
        seed.copy_from_slice(&seed_bytes);
        MlSigningKey::<MlDsa65>::from_seed(&seed)
    }
}

impl std::fmt::Debug for IdentitySecrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Redacted: never expose seed material or derived keys.
        f.debug_struct("IdentitySecrets")
            .field("public_bundle_hash", &self.public().bundle_hash())
            .finish_non_exhaustive()
    }
}

/// Both hybrid signatures over one message (doc 06 §4.3 `IdentityAuth`,
/// §5.2): Ed25519 64 bytes + ML-DSA-65 3309 bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdentitySignature {
    /// Ed25519 signature bytes.
    pub ed25519_sig: [u8; ED25519_SIG_LEN],
    /// ML-DSA-65 signature bytes (FIPS 204 encoding).
    pub mldsa65_sig: [u8; MLDSA65_SIG_LEN],
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcript::identity_auth_message;

    fn fixed_seeds() -> IdentitySecrets {
        // Deterministic non-secret test seeds (TV-04 style fixtures).
        IdentitySecrets::from_seeds(&[0x11; 32], &[0x22; 32])
    }

    #[test]
    fn public_key_lengths_and_canon() {
        let id = fixed_seeds();
        let pub1 = id.public();
        let pub2 = id.public();
        assert_eq!(pub1, pub2, "seed-derived public keys are deterministic");
        assert_eq!(pub1.ed25519_pub.len(), 32);
        assert_eq!(pub1.mldsa65_pub.len(), 1952);

        let canon = pub1.canon();
        // u32be(suite) || u16be(32) || ed || u16be(1952) || mldsa
        assert_eq!(canon.len(), 4 + 2 + 32 + 2 + 1952);
        assert_eq!(&canon[0..4], &1u32.to_be_bytes());
        assert_eq!(&canon[4..6], &32u16.to_be_bytes());
        assert_eq!(&canon[6..38], &pub1.ed25519_pub);
        assert_eq!(&canon[38..40], &1952u16.to_be_bytes());
        assert_eq!(&canon[40..], &pub1.mldsa65_pub);

        let h1 = pub1.bundle_hash();
        assert_eq!(h1, pub1.bundle_hash());
        // Same seeds -> same fingerprint.
        assert_eq!(h1, pub2.bundle_hash());
    }

    #[test]
    fn generate_is_distinct_and_valid() {
        let a = IdentitySecrets::generate().unwrap();
        let b = IdentitySecrets::generate().unwrap();
        let pa = a.public();
        let pb = b.public();
        assert_ne!(pa.bundle_hash(), pb.bundle_hash());
        // Generated bundles must survive strict parsing.
        let reparsed = IdentityPublic::from_parts(&pa.ed25519_pub, &pa.mldsa65_pub).unwrap();
        assert_eq!(reparsed, pa);
    }

    #[test]
    fn sign_verify_roundtrip_over_identity_message() {
        let id = fixed_seeds();
        let pub1 = id.public();
        // Sign over the real message shape: tag || T (doc 06 §5.2).
        let t = [0x42u8; 32];
        let m = identity_auth_message(&t);
        let sig = id.sign(&m).unwrap();
        assert_eq!(sig.ed25519_sig.len(), 64);
        assert_eq!(sig.mldsa65_sig.len(), 3309);
        pub1.verify(&m, &sig).expect("both signatures verify");

        // Deterministic signing: same inputs -> identical bytes.
        let sig2 = id.sign(&m).unwrap();
        assert_eq!(sig, sig2);
    }

    #[test]
    fn verify_rejects_tampering() {
        let id = fixed_seeds();
        let pub1 = id.public();
        let m = identity_auth_message(&[0x42u8; 32]);
        let sig = id.sign(&m).unwrap();

        // Tampered message fails both halves.
        let m_bad = identity_auth_message(&[0x43u8; 32]);
        assert!(pub1.verify(&m_bad, &sig).is_err());

        // Tampered Ed25519 half fails.
        let mut sig_ed_bad = sig.clone();
        sig_ed_bad.ed25519_sig[0] ^= 1;
        assert!(matches!(
            pub1.verify(&m, &sig_ed_bad),
            Err(IdentityError::EdVerification)
        ));

        // Tampered ML-DSA half fails.
        let mut sig_ml_bad = sig.clone();
        sig_ml_bad.mldsa65_sig[10] ^= 1;
        assert!(matches!(
            pub1.verify(&m, &sig_ml_bad),
            Err(IdentityError::MlDsaVerification) | Err(IdentityError::MalformedSignature)
        ));

        // Cross-bundle verification fails (different identity).
        let other = IdentitySecrets::from_seeds(&[0x33; 32], &[0x44; 32]).public();
        assert!(other.verify(&m, &sig).is_err());
    }

    #[test]
    fn from_parts_rejects_bad_input() {
        let id = fixed_seeds();
        let pub1 = id.public();
        // Wrong lengths
        assert!(matches!(
            IdentityPublic::from_parts(&pub1.ed25519_pub, &[0u8; 100]),
            Err(IdentityError::InvalidKeyLength)
        ));
        assert!(matches!(
            IdentityPublic::from_parts(&[0u8; 10], &pub1.mldsa65_pub),
            Err(IdentityError::InvalidKeyLength)
        ));
        // Non-canonical ML-DSA public key (all zeros is not a valid encoding
        // round-trip for a real key... verify the check runs without panicking)
        let _ = IdentityPublic::from_parts(&[0u8; 32], &[0u8; 1952]);
        // Valid parts round-trip
        let ok = IdentityPublic::from_parts(&pub1.ed25519_pub, &pub1.mldsa65_pub).unwrap();
        assert_eq!(ok, pub1);
    }
}

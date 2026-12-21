//! SPAKE2 (RFC 9382) pairing authentication wrapper for CODE mode (doc 06
//! §5.1, §6.2; doc 05 §6.3; ADR-0004).
//!
//! # Instantiation
//!
//! - Ciphersuite: **P-256 + SHA-256 + HKDF-SHA-256 + HMAC-SHA-256** (RFC 9382
//!   §6, `Spake2P256`) with the RFC's table-1 `M`/`N` points.
//! - Roles: the **connector is Party A** and the **host is Party B**
//!   (doc 06 §5.1: `K_c2s` from the connector, `K_s2c` from the host).
//! - Identities (doc 06 §5.1):
//!   `idA = "liora/1|" || offer_id || "|client"` and
//!   `idB = "liora/1|" || offer_id || "|server"`.
//! - Password: the 8-character pairing code as ASCII. w is derived as
//!   `w = OS2IP(SHA-512("liora/1 spake2 password" || code_ascii)) mod n`.
//!   SHA-512 is 256 bits longer than the P-256 group order (the RFC 9382 §3.2
//!   / NIST SP 800-56A statistical-bias removal guidance); `scalar_from_wide_bytes`
//!   performs the big-endian wide reduction. (RFC 9382 leaves the password
//!   mapping to the application; this is the pinned `liora/1` definition.)
//! - AAD: empty. `liora/1` does not use RFC 9382's `KcA`/`KcB`; confirmations
//!   are built from `K = Ke` and `T` by [`crate::transcript::pake_confirm_connector`]
//!   and [`crate::transcript::pake_confirm_host`]. Only `Ke` leaves this module.
//!
//! `K` is returned as a [`SecretVec`] (zeroized on drop; doc 05 §5.3). Public
//! PAKE messages are 65-byte uncompressed SEC1 points (RFC 9382 §6: all
//! groups other than Ed25519 use uncompressed encoding).

use core::convert::Infallible;
use sha2::{Digest, Sha512};
use zeroize::Zeroize;

use pakery_core::crypto::CpaceGroup;
use pakery_crypto::Spake2P256;
use pakery_spake2::{PartyA, PartyAState, PartyB, PartyBState, Spake2Ciphersuite, Spake2Error};
use rand_core::{TryCryptoRng, TryRng};

use crate::rng::RandError;
use crate::zeroize::SecretVec;
use crate::{OFFER_ID_LEN, SPAKE2_PASSWORD_TAG};

/// P-256 group as used by the SPAKE2 ciphersuite.
type P256 = <Spake2P256 as Spake2Ciphersuite>::Group;
/// P-256 scalar type (`p256::Scalar`), zeroized on drop by the backend.
type Scalar = <P256 as CpaceGroup>::Scalar;

/// Length of an uncompressed SEC1 P-256 point (RFC 9382 §6).
pub const PAKE_MESSAGE_LEN: usize = 65;
/// Length of the SPAKE2 shared secret `K = Ke` (half of the SHA-256 output,
/// RFC 9382 §4; the suite's `NH` is 32).
pub const PAKE_SHARED_KEY_LEN: usize = 16;
/// Pairing code length in ASCII characters (doc 06 §6.2).
pub const CODE_LEN: usize = 8;

/// Errors from the SPAKE2 wrapper.
#[derive(Debug)]
pub enum PakeError {
    /// The pairing code was not exactly 8 ASCII characters.
    InvalidCode,
    /// OS CSPRNG failure.
    Rng(RandError),
    /// The SPAKE2 backend rejected a message or an internal operation failed.
    Spake2(Spake2Error),
    /// The backend produced an unexpected shared-secret length.
    UnexpectedKeyLength,
}

impl From<RandError> for PakeError {
    fn from(e: RandError) -> Self {
        PakeError::Rng(e)
    }
}

impl From<Spake2Error> for PakeError {
    fn from(e: Spake2Error) -> Self {
        PakeError::Spake2(e)
    }
}

impl std::fmt::Display for PakeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PakeError::InvalidCode => write!(f, "pairing code must be 8 ASCII characters"),
            PakeError::Rng(e) => write!(f, "rng failure: {e}"),
            PakeError::Spake2(e) => write!(f, "spake2 failure: {e:?}"),
            PakeError::UnexpectedKeyLength => write!(f, "unexpected spake2 key length"),
        }
    }
}

impl std::error::Error for PakeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PakeError::Rng(e) => Some(e),
            _ => None,
        }
    }
}

/// Infallible-looking adapter over the OS CSPRNG required by the `pakery`
/// API (`rand_core` 0.10 `CryptoRng` has `Error = Infallible`). A failure is
/// latched, zeros are written (never used), and the caller converts it to
/// [`PakeError::Rng`] immediately after the backend call (fail closed).
struct OsCryptoRng {
    failed: bool,
}

impl OsCryptoRng {
    fn new() -> Self {
        OsCryptoRng { failed: false }
    }

    fn check(&self) -> Result<(), PakeError> {
        if self.failed {
            Err(PakeError::Rng(RandError(std::io::Error::other(
                "OS CSPRNG failure during SPAKE2",
            ))))
        } else {
            Ok(())
        }
    }
}

impl TryRng for OsCryptoRng {
    type Error = Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        let mut b = [0u8; 4];
        self.try_fill_bytes(&mut b)?;
        Ok(u32::from_le_bytes(b))
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        let mut b = [0u8; 8];
        self.try_fill_bytes(&mut b)?;
        Ok(u64::from_le_bytes(b))
    }

    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
        if crate::rng::fill(dst).is_err() {
            dst.fill(0);
            self.failed = true;
        }
        Ok(())
    }
}

impl TryCryptoRng for OsCryptoRng {}

/// Derive the SPAKE2 password scalar `w` from the 8-character code
/// (`w = OS2IP(SHA-512("liora/1 spake2 password" || code)) mod n`).
fn password_scalar(code: &str) -> Result<Scalar, PakeError> {
    if code.len() != CODE_LEN || !code.is_ascii() {
        return Err(PakeError::InvalidCode);
    }
    let mut h = Sha512::new();
    h.update(SPAKE2_PASSWORD_TAG);
    h.update(code.as_bytes());
    let mut wide: [u8; 64] = h.finalize().into();
    let scalar = P256::scalar_from_wide_bytes(&wide)
        .map_err(|_| PakeError::Spake2(Spake2Error::InternalError("password scalar")));
    wide.zeroize();
    scalar
}

/// Build the two RFC 9382 identity strings for an offer (doc 06 §5.1).
fn identities(offer_id: &[u8; OFFER_ID_LEN]) -> (Vec<u8>, Vec<u8>) {
    let mut a = Vec::with_capacity(9 + OFFER_ID_LEN + 7);
    a.extend_from_slice(b"liora/1|");
    a.extend_from_slice(offer_id);
    a.extend_from_slice(b"|client");
    let mut b = Vec::with_capacity(9 + OFFER_ID_LEN + 7);
    b.extend_from_slice(b"liora/1|");
    b.extend_from_slice(offer_id);
    b.extend_from_slice(b"|server");
    (a, b)
}

fn extract_key(output: pakery_spake2::Spake2Output) -> Result<SecretVec, PakeError> {
    let shared = output.into_session_key();
    let bytes = shared.as_bytes();
    if bytes.len() != PAKE_SHARED_KEY_LEN {
        return Err(PakeError::UnexpectedKeyLength);
    }
    Ok(SecretVec::from_slice(bytes))
}

/// CODE-mode connector state after sending `PairHello` but before the host's
/// `PairChallenge` reveals `offer_id` (doc 06 §6.2).
///
/// RFC 9382 `pA = x*G + w*M` does not depend on the identities; only `Finish`
/// hashes `idA`/`idB` into the key schedule. This deferred state keeps the
/// CSPRNG scalars until `PairChallenge` supplies the offer ID.
pub struct PakeInitiatorDeferred {
    w: Scalar,
    x: Scalar,
    message: Vec<u8>,
}

impl PakeInitiatorDeferred {
    /// `pake_msg_a` to put in `PairHello`.
    pub fn message(&self) -> &[u8] {
        &self.message
    }

    /// Bind the real offer ID from `PairChallenge` and consume `pake_msg_b`.
    pub fn finish(
        self,
        offer_id: &[u8; OFFER_ID_LEN],
        peer_message: &[u8],
    ) -> Result<SecretVec, PakeError> {
        let (id_a, id_b) = identities(offer_id);
        let (_msg, state) =
            PartyA::<Spake2P256>::start_with_scalar(&self.w, &self.x, &id_a, &id_b, &[])?;
        let output = state.finish(peer_message)?;
        extract_key(output)
    }
}

impl Drop for PakeInitiatorDeferred {
    fn drop(&mut self) {
        self.w.zeroize();
        self.x.zeroize();
    }
}

/// CODE-mode connector (SPAKE2 Party A): produces `pake_msg_a` and, after
/// receiving `pake_msg_b`, the shared secret `K`.
pub struct PakeInitiator {
    state: PartyAState<Spake2P256>,
    message: Vec<u8>,
}

impl PakeInitiator {
    /// Start SPAKE2 as the connector with the entered pairing code and the
    /// offer ID (real for QR-style hosted offers, server-provided or synthetic
    /// for CODE mode).
    pub fn start(code: &str, offer_id: &[u8; OFFER_ID_LEN]) -> Result<Self, PakeError> {
        let mut w = password_scalar(code)?;
        let (id_a, id_b) = identities(offer_id);
        let mut rng = OsCryptoRng::new();
        let started = PartyA::<Spake2P256>::start(&w, &id_a, &id_b, &[], &mut rng);
        w.zeroize();
        rng.check()?;
        let (message, state) = started?;
        if message.len() != PAKE_MESSAGE_LEN {
            return Err(PakeError::UnexpectedKeyLength);
        }
        Ok(PakeInitiator { state, message })
    }

    /// Start SPAKE2 as the connector before the offer ID is known (CODE flow:
    /// `pake_msg_a` travels in `PairHello`; `offer_id` arrives in
    /// `PairChallenge`). The message is identical to what [`Self::start`]
    /// would produce for the eventual offer ID; call
    /// [`PakeInitiatorDeferred::finish`] with that ID and `pake_msg_b`.
    pub fn start_deferred(code: &str) -> Result<PakeInitiatorDeferred, PakeError> {
        let w = password_scalar(code)?;
        let mut rng = OsCryptoRng::new();
        let x = P256::random_scalar(&mut rng);
        rng.check()?;
        let m = P256::from_bytes(<Spake2P256 as Spake2Ciphersuite>::M_BYTES)
            .map_err(|e| PakeError::Spake2(Spake2Error::from(e)))?;
        let pa = P256::basepoint_mul(&x).add(&m.scalar_mul(&w));
        let message = pa.to_bytes();
        if message.len() != PAKE_MESSAGE_LEN {
            return Err(PakeError::UnexpectedKeyLength);
        }
        Ok(PakeInitiatorDeferred { w, x, message })
    }

    /// `pake_msg_a` to send in `PairHello`.
    pub fn message(&self) -> &[u8] {
        &self.message
    }

    /// Consume `pake_msg_b` from `PairChallenge` and return `K`.
    pub fn finish(self, peer_message: &[u8]) -> Result<SecretVec, PakeError> {
        let output = self.state.finish(peer_message)?;
        extract_key(output)
    }
}

/// CODE-mode host (SPAKE2 Party B): produces `pake_msg_b` and, after
/// receiving `pake_msg_a`, the shared secret `K`.
pub struct PakeResponder {
    state: PartyBState<Spake2P256>,
    message: Vec<u8>,
}

impl PakeResponder {
    /// Start SPAKE2 as the host for an open offer (or a synthetic offer when
    /// no offer is open; doc 06 §5.1 host behavior).
    pub fn start(code: &str, offer_id: &[u8; OFFER_ID_LEN]) -> Result<Self, PakeError> {
        let mut w = password_scalar(code)?;
        let (id_a, id_b) = identities(offer_id);
        let mut rng = OsCryptoRng::new();
        let started = PartyB::<Spake2P256>::start(&w, &id_a, &id_b, &[], &mut rng);
        w.zeroize();
        rng.check()?;
        let (message, state) = started?;
        if message.len() != PAKE_MESSAGE_LEN {
            return Err(PakeError::UnexpectedKeyLength);
        }
        Ok(PakeResponder { state, message })
    }

    /// `pake_msg_b` to send in `PairChallenge`.
    pub fn message(&self) -> &[u8] {
        &self.message
    }

    /// Consume `pake_msg_a` from `PairHello` and return `K`.
    pub fn finish(self, peer_message: &[u8]) -> Result<SecretVec, PakeError> {
        let output = self.state.finish(peer_message)?;
        extract_key(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pakery_spake2::{PartyA as RawA, PartyB as RawB};

    fn offer(id: u8) -> [u8; OFFER_ID_LEN] {
        [id; OFFER_ID_LEN]
    }

    fn hex(s: &str) -> Vec<u8> {
        let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        (0..clean.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&clean[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn initiator_and_responder_agree() {
        let code = "7K3M9Q2X";
        let id = offer(0x11);
        let a = PakeInitiator::start(code, &id).unwrap();
        let b = PakeResponder::start(code, &id).unwrap();
        assert_eq!(a.message().len(), PAKE_MESSAGE_LEN);
        assert_eq!(b.message().len(), PAKE_MESSAGE_LEN);
        // Uncompressed SEC1 point prefix (RFC 9382 §6).
        assert_eq!(a.message()[0], 0x04);
        assert_eq!(b.message()[0], 0x04);

        let msg_a = a.message().to_vec();
        let msg_b = b.message().to_vec();
        let k_a = a.finish(&msg_b).unwrap();
        let k_b = b.finish(&msg_a).unwrap();
        assert_eq!(k_a.len(), PAKE_SHARED_KEY_LEN);
        assert_eq!(k_a.expose(), k_b.expose());
    }

    #[test]
    fn deferred_initiator_matches_direct_start() {
        let code = "7K3M9Q2X";
        let id = offer(0x44);
        let responder = PakeResponder::start(code, &id).unwrap();
        let msg_b = responder.message().to_vec();
        let deferred = PakeInitiator::start_deferred(code).unwrap();
        assert_eq!(deferred.message().len(), PAKE_MESSAGE_LEN);
        assert_eq!(deferred.message()[0], 0x04);
        let msg_a = deferred.message().to_vec();
        let k_a = deferred.finish(&id, &msg_b).unwrap();
        let k_b = responder.finish(&msg_a).unwrap();
        assert_eq!(k_a.expose(), k_b.expose());
        assert_eq!(k_a.len(), PAKE_SHARED_KEY_LEN);
    }

    #[test]
    fn deferred_initiator_binds_offer_id() {
        let code = "7K3M9Q2X";
        let right = offer(0x55);
        let wrong = offer(0x56);
        let responder = PakeResponder::start(code, &right).unwrap();
        let msg_b = responder.message().to_vec();
        let deferred = PakeInitiator::start_deferred(code).unwrap();
        let msg_a = deferred.message().to_vec();
        let k_a = deferred.finish(&wrong, &msg_b).unwrap();
        let k_b = responder.finish(&msg_a).unwrap();
        assert_ne!(k_a.expose(), k_b.expose());
    }

    #[test]
    fn fresh_runs_use_fresh_ephemerals() {
        let code = "7K3M9Q2X";
        let id = offer(0x11);
        let a1 = PakeInitiator::start(code, &id).unwrap();
        let a2 = PakeInitiator::start(code, &id).unwrap();
        assert_ne!(a1.message(), a2.message(), "x must be fresh per run");
        let b1 = PakeResponder::start(code, &id).unwrap();
        let b2 = PakeResponder::start(code, &id).unwrap();
        assert_ne!(b1.message(), b2.message(), "y must be fresh per run");
    }

    #[test]
    fn wrong_code_diverges() {
        let id = offer(0x22);
        let a = PakeInitiator::start("7K3M9Q2X", &id).unwrap();
        let b = PakeResponder::start("7K3M9Q2Y", &id).unwrap();
        let msg_a = a.message().to_vec();
        let msg_b = b.message().to_vec();
        // Both sides still compute a group element (valid points); only the
        // code confirmations / identity auth will fail.
        let k_a = a.finish(&msg_b).unwrap();
        let k_b = b.finish(&msg_a).unwrap();
        assert_ne!(k_a.expose(), k_b.expose());
    }

    #[test]
    fn offer_id_binds_the_key() {
        let code = "7K3M9Q2X";
        let a = PakeInitiator::start(code, &offer(0x01)).unwrap();
        let b = PakeResponder::start(code, &offer(0x02)).unwrap();
        let msg_a = a.message().to_vec();
        let msg_b = b.message().to_vec();
        // Identities are hashed into TT; a mismatch changes both sides' keys.
        let k_a = a.finish(&msg_b).unwrap();
        let k_b = b.finish(&msg_a).unwrap();
        assert_ne!(k_a.expose(), k_b.expose());
    }

    #[test]
    fn rejects_invalid_code_and_peer_point() {
        let id = offer(0x33);
        assert!(matches!(
            PakeInitiator::start("short", &id),
            Err(PakeError::InvalidCode)
        ));
        assert!(matches!(
            PakeResponder::start("7K3M9Q2Ÿ", &id), // non-ASCII despite 8 chars? (7 ASCII + 2-byte char = 9 bytes)
            Err(PakeError::InvalidCode)
        ));
        let a = PakeInitiator::start("7K3M9Q2X", &id).unwrap();
        assert!(a.finish(&[0u8; PAKE_MESSAGE_LEN]).is_err());
        let b = PakeResponder::start("7K3M9Q2X", &id).unwrap();
        assert!(b.finish(&[]).is_err());
    }

    /// RFC 9382 Appendix B, vector 1 (`A='server'`, `B='client'`). The RFC
    /// supplies w, x, y directly; scalars are built from 64-byte big-endian
    /// zero-padded values via `scalar_from_wide_bytes` (no reduction occurs
    /// because the values are below the group order).
    #[test]
    fn rfc9382_p256_vector_one() {
        let w32 = hex("2ee57912099d31560b3a44b1184b9b4866e904c49d12ac5042c97dca461b1a5f");
        let x32 = hex("43dd0fd7215bdcb482879fca3220c6a968e66d70b1356cac18bb26c84a78d729");
        let y32 = hex("dcb60106f276b02606d8ef0a328c02e4b629f84f89786af5befb0bc75b6e66be");
        let p_a = hex(
            "04a56fa807caaa53a4d28dbb9853b9815c61a411118a6fe516a8798434751470f9\
             010153ac33d0d5f2047ffdb1a3e42c9b4e6be662766e1eeb4116988ede5f912c",
        );
        let p_b = hex(
            "0406557e482bd03097ad0cbaa5df82115460d951e3451962f1eaf4367a420676d0\
             9857ccbc522686c83d1852abfa8ed6e4a1155cf8f1543ceca528afb591a1e0b7",
        );
        let ke =
            hex("0e0672dc86f8e45565d338b0540abe6915bdf72e2b35b5c9e5663168e960a91b")[..16].to_vec();
        let a_conf = hex("58ad4aa88e0b60d5061eb6b5dd93e80d9c4f00d127c65b3b35b1b5281fee38f0");
        let b_conf = hex("d3e2e547f1ae04f2dbdbf0fc4b79f8ecff2dff314b5d32fe9fcef2fb26dc459b");

        let wide = |v: &[u8]| -> Scalar {
            let mut buf = [0u8; 64];
            buf[32..].copy_from_slice(v);
            P256::scalar_from_wide_bytes(&buf).unwrap()
        };
        let (w, x, y) = (wide(&w32), wide(&x32), wide(&y32));

        let (pa_bytes, a_state) =
            RawA::<Spake2P256>::start_with_scalar(&w, &x, b"server", b"client", &[]).unwrap();
        let (pb_bytes, b_state) =
            RawB::<Spake2P256>::start_with_scalar(&w, &y, b"server", b"client", &[]).unwrap();
        assert_eq!(pa_bytes, p_a, "pA matches RFC 9382 vector");
        assert_eq!(pb_bytes, p_b, "pB matches RFC 9382 vector");

        let a_out = a_state.finish(&pb_bytes).unwrap();
        assert_eq!(a_out.session_key.as_bytes(), ke.as_slice(), "Ke (A)");
        assert_eq!(a_out.confirmation_mac, a_conf, "A confirmation MAC");
        a_out.verify_peer_confirmation(&b_conf).unwrap();

        let b_out = b_state.finish(&pa_bytes).unwrap();
        assert_eq!(b_out.session_key.as_bytes(), ke.as_slice(), "Ke (B)");
        assert_eq!(b_out.confirmation_mac, b_conf, "B confirmation MAC");
        b_out.verify_peer_confirmation(&a_conf).unwrap();
    }
}

//! Pairing transcript `T`, canonical identity encoding, confirmation values,
//! verification phrase, and session ID derivation (doc 06 §5, §5.1, §5.3).
//!
//! `T` is a hand-encoded byte string hashed with SHA-256 to avoid protobuf
//! serialization ambiguity (doc 06 §5). All integers are big-endian per the
//! doc 06 §1 byte-order convention. This module is pure: no I/O, no state;
//! `liora-core` sequences the messages around these functions.

use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::words::WORDS;
use crate::{
    EXPORTER_LEN, IDENTITY_AUTH_TAG, NONCE_LEN, OFFER_ID_LEN, PHRASE_BYTES_LEN, SESSION_ID_LEN,
    SPKI_HASH_LEN, TRANSCRIPT_TAG,
};

/// HMAC-SHA-256 alias (doc 05 §4.1).
pub type HmacSha256 = Hmac<Sha256>;

/// QR confirmation labels (doc 06 §5.1).
pub const QR_CLIENT_CONFIRM_LABEL: &[u8] = b"liora/1 qr client confirm";
/// QR host confirmation label.
pub const QR_HOST_CONFIRM_LABEL: &[u8] = b"liora/1 qr server confirm";

/// SPAKE2-derived confirmation labels (doc 06 §5.1).
pub const PAKE_C2S_INFO: &[u8] = b"liora/1 pake c2s";
/// Host-side PAKE derivation info.
pub const PAKE_S2C_INFO: &[u8] = b"liora/1 pake s2c";
/// Connector confirmation MAC label (CODE mode).
pub const PAKE_CONFIRM_C2S_LABEL: &[u8] = b"liora/1 pake confirm c2s";
/// Host confirmation MAC label (CODE mode).
pub const PAKE_CONFIRM_S2C_LABEL: &[u8] = b"liora/1 pake confirm s2c";

/// Session ID derivation info (doc 06 §5.3).
pub const SESSION_ID_INFO: &[u8] = b"liora/1 session id";
/// Verification phrase derivation info (doc 06 §5.3).
pub const VERIFY_PHRASE_INFO: &[u8] = b"liora/1 verify phrase";

/// Canonical identity encoding (doc 06 §5):
/// `u32be(suite) || u16be(len(ed25519_pub)) || ed25519_pub || u16be(len(mldsa65_pub)) || mldsa65_pub`.
///
/// v1 accepts only suite [`crate::SUITE_IDENTITY_HYBRID`] (1 = Ed25519+ML-DSA-65,
/// doc 06 §1.1); length validation of the actual keys belongs to the identity
/// layer, which knows the suite constants. Lengths are encoded as u16 per the
/// doc 06 §5 layout.
pub fn canon_identity(suite: u32, ed25519_pub: &[u8], mldsa65_pub: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + 2 + ed25519_pub.len() + 2 + mldsa65_pub.len());
    out.extend_from_slice(&suite.to_be_bytes());
    out.extend_from_slice(
        &u16::try_from(ed25519_pub.len())
            .expect("ed25519 pub length fits u16")
            .to_be_bytes(),
    );
    out.extend_from_slice(ed25519_pub);
    out.extend_from_slice(
        &u16::try_from(mldsa65_pub.len())
            .expect("mldsa pub length fits u16")
            .to_be_bytes(),
    );
    out.extend_from_slice(mldsa65_pub);
    out
}

/// All fields of the pairing transcript `T` (doc 06 §5).
///
/// Mode/role/mode semantics: `mode` 1=QR, 2=CODE, 3=TRUSTED; `offer_role`
/// 1=host_is_receiver, 2=host_is_sender. For TRUSTED, `offer_id` is 16 zero
/// bytes and both `pake_msg_a`/`pake_msg_b` are empty (doc 06 §5).
pub struct Transcript<'a> {
    /// Pairing mode byte (crate::MODE_*).
    pub mode: u8,
    /// Offer role byte (crate::ROLE_HOST_*).
    pub offer_role: u8,
    /// Offer ID; 16 zero bytes for TRUSTED (doc 06 §5).
    pub offer_id: &'a [u8; OFFER_ID_LEN],
    /// Connector nonce (32 bytes).
    pub client_nonce: &'a [u8; NONCE_LEN],
    /// Host nonce (32 bytes).
    pub server_nonce: &'a [u8; NONCE_LEN],
    /// TLS-observed server certificate SPKI hash (doc 06 §5, §3.2).
    pub server_cert_spki_sha256: &'a [u8; SPKI_HASH_LEN],
    /// TLS 1.3 exporter secret (32 bytes; doc 06 §3.2).
    pub exporter_32: &'a [u8; EXPORTER_LEN],
    /// Canonical bytes of the connector identity (canon_identity output).
    pub client_identity_canon: &'a [u8],
    /// Canonical bytes of the host identity.
    pub server_identity_canon: &'a [u8],
    /// Connector capability bitmask (u32be in T).
    pub client_capabilities: u32,
    /// Host capability bitmask (u32be in T).
    pub server_capabilities: u32,
    /// SPAKE2 message A (CODE mode); empty for QR/TRUSTED (doc 06 §5).
    pub pake_msg_a: &'a [u8],
    /// SPAKE2 message B (CODE mode); empty for QR/TRUSTED.
    pub pake_msg_b: &'a [u8],
}

impl Transcript<'_> {
    /// Compute `T` exactly per doc 06 §5.
    ///
    /// ```text
    /// T = SHA-256(
    ///   ASCII("liora/1 transcript") || u8(mode) || u8(offer_role)
    ///   || offer_id[16] || client_nonce[32] || server_nonce[32]
    ///   || server_cert_spki_sha256[32] || exporter_32[32]
    ///   || canon(client_identity) || canon(server_identity)
    ///   || u32be(client_capabilities) || u32be(server_capabilities)
    ///   || u16be(len(pake_msg_a)) || pake_msg_a
    ///   || u16be(len(pake_msg_b)) || pake_msg_b
    /// )
    /// ```
    pub fn compute_t(&self) -> [u8; 32] {
        let len_a = u16::try_from(self.pake_msg_a.len())
            .expect("pake_msg_a length fits u16 (P-256 compressed points are 33 bytes)");
        let len_b = u16::try_from(self.pake_msg_b.len())
            .expect("pake_msg_b length fits u16 (P-256 compressed points are 33 bytes)");
        let mut h = Sha256::new();
        h.update(TRANSCRIPT_TAG);
        h.update([self.mode]);
        h.update([self.offer_role]);
        h.update(self.offer_id);
        h.update(self.client_nonce);
        h.update(self.server_nonce);
        h.update(self.server_cert_spki_sha256);
        h.update(self.exporter_32);
        h.update(self.client_identity_canon);
        h.update(self.server_identity_canon);
        h.update(self.client_capabilities.to_be_bytes());
        h.update(self.server_capabilities.to_be_bytes());
        h.update(len_a.to_be_bytes());
        h.update(self.pake_msg_a);
        h.update(len_b.to_be_bytes());
        h.update(self.pake_msg_b);
        h.finalize().into()
    }
}

/// Identity-authentication message `M` (doc 06 §5.2):
/// `ASCII("liora/1 identity auth") || T`. Both hybrid signatures are over `M`.
pub fn identity_auth_message(t: &[u8; 32]) -> Vec<u8> {
    let mut m = Vec::with_capacity(IDENTITY_AUTH_TAG.len() + 32);
    m.extend_from_slice(IDENTITY_AUTH_TAG);
    m.extend_from_slice(t);
    m
}

fn hmac_sha256(key: &[u8], label: &[u8], t: &[u8; 32]) -> [u8; 32] {
    // Hmac::new_from_slice accepts any key length for SHA-256 (hashes first).
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC-SHA-256 accepts any key length");
    mac.update(label);
    mac.update(t);
    mac.finalize().into_bytes().into()
}

/// QR connector confirmation `C→S` (doc 06 §5.1):
/// `HMAC-SHA-256(qr_secret, "liora/1 qr client confirm" || T)`.
pub fn qr_client_confirm(qr_secret: &[u8; crate::QR_SECRET_LEN], t: &[u8; 32]) -> [u8; 32] {
    hmac_sha256(qr_secret, QR_CLIENT_CONFIRM_LABEL, t)
}

/// QR host confirmation `S→C` (doc 06 §5.1):
/// `HMAC-SHA-256(qr_secret, "liora/1 qr server confirm" || T)`.
pub fn qr_host_confirm(qr_secret: &[u8; crate::QR_SECRET_LEN], t: &[u8; 32]) -> [u8; 32] {
    hmac_sha256(qr_secret, QR_HOST_CONFIRM_LABEL, t)
}

/// CODE-mode connector derivation (doc 06 §5.1):
/// `K_c2s = HKDF-SHA-256(K, salt=T, info="liora/1 pake c2s", 32)` and
/// `mac = HMAC-SHA-256(K_c2s, "liora/1 pake confirm c2s" || T)`.
///
/// Returns `(K_c2s, mac)`. `K_c2s` must be zeroized by the caller after use
/// (doc 05 §5.3) — wrap it in a [`crate::zeroize::SecretVec`] if stored.
pub fn pake_confirm_connector(k: &[u8], t: &[u8; 32]) -> ([u8; 32], [u8; 32]) {
    let mut k_c2s = [0u8; 32];
    Hkdf::<Sha256>::new(Some(t.as_slice()), k)
        .expand(PAKE_C2S_INFO, &mut k_c2s)
        .expect("HKDF-SHA-256 expands to 32 bytes");
    let mac = hmac_sha256(&k_c2s, PAKE_CONFIRM_C2S_LABEL, t);
    (k_c2s, mac)
}

/// CODE-mode host derivation (doc 06 §5.1):
/// `K_s2c = HKDF-SHA-256(K, salt=T, info="liora/1 pake s2c", 32)` and
/// `mac = HMAC-SHA-256(K_s2c, "liora/1 pake confirm s2c" || T)`.
pub fn pake_confirm_host(k: &[u8], t: &[u8; 32]) -> ([u8; 32], [u8; 32]) {
    let mut k_s2c = [0u8; 32];
    Hkdf::<Sha256>::new(Some(t.as_slice()), k)
        .expand(PAKE_S2C_INFO, &mut k_s2c)
        .expect("HKDF-SHA-256 expands to 32 bytes");
    let mac = hmac_sha256(&k_s2c, PAKE_CONFIRM_S2C_LABEL, t);
    (k_s2c, mac)
}

fn hkdf_expand<const N: usize>(ikm: &[u8; 32], salt: &[u8; 32], info: &[u8]) -> [u8; N] {
    let mut okm = [0u8; N];
    Hkdf::<Sha256>::new(Some(salt.as_slice()), ikm)
        .expand(info, &mut okm)
        .expect("HKDF-SHA-256 output length within limit");
    okm
}

/// `session_id` (doc 06 §5.3):
/// `HKDF-SHA-256(exporter_32, salt=T, info="liora/1 session id", 16)`.
pub fn session_id(exporter_32: &[u8; EXPORTER_LEN], t: &[u8; 32]) -> [u8; SESSION_ID_LEN] {
    hkdf_expand(exporter_32, t, SESSION_ID_INFO)
}

/// 4 phrase bytes (doc 06 §5.3):
/// `HKDF-SHA-256(exporter_32, salt=T, info="liora/1 verify phrase", 4)`.
pub fn phrase_bytes(exporter_32: &[u8; EXPORTER_LEN], t: &[u8; 32]) -> [u8; PHRASE_BYTES_LEN] {
    hkdf_expand(exporter_32, t, VERIFY_PHRASE_INFO)
}

/// Verification phrase string from 4 phrase bytes (doc 06 §5.3):
///
/// ```text
/// word[(pb[0] << 2) | (pb[1] >> 6)]                          // 10 bits
/// + "-" + word[((pb[1] & 0x3F) << 4) | (pb[2] >> 4)]         // 10 bits
/// + "-" + two-digit decimal((((pb[2] & 0x0F) << 6) | ((pb[3] >> 2) & 0x3F)) % 100)
/// ```
pub fn verification_phrase(pb: &[u8; PHRASE_BYTES_LEN]) -> String {
    let w1 = (((pb[0] as u16) << 2) | (pb[1] as u16 >> 6)) as usize;
    let w2 = ((((pb[1] as u16) & 0x3F) << 4) | (pb[2] as u16 >> 4)) as usize;
    let num = ((((pb[2] as u16) & 0x0F) << 6) | ((pb[3] as u16 >> 2) & 0x3F)) % 100;
    debug_assert!(w1 < WORDS.len() && w2 < WORDS.len());
    format!("{}-{}-{:02}", WORDS[w1], WORDS[w2], num)
}

/// Constant-time equality for confirmations (doc 06 §5.1: "Confirmation
/// comparisons are constant-time"). Lengths are fixed by the protocol; the
/// comparison itself is branchless via `subtle`.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && bool::from(a.ct_eq(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic fixture inputs (not secrets; structural tests only).
    /// Owns every borrowed byte so `Transcript` references stay valid for the
    /// test's scope.
    struct Fixture {
        offer_id: [u8; OFFER_ID_LEN],
        client_nonce: [u8; NONCE_LEN],
        server_nonce: [u8; NONCE_LEN],
        spki: [u8; SPKI_HASH_LEN],
        exporter: [u8; EXPORTER_LEN],
        client_canon: Vec<u8>,
        server_canon: Vec<u8>,
        msg_a: Vec<u8>,
        msg_b: Vec<u8>,
    }

    impl Fixture {
        fn new() -> Self {
            Fixture {
                offer_id: [1u8; OFFER_ID_LEN],
                client_nonce: [2u8; NONCE_LEN],
                server_nonce: [3u8; NONCE_LEN],
                spki: [4u8; SPKI_HASH_LEN],
                exporter: [5u8; EXPORTER_LEN],
                client_canon: vec![6u8; 8],
                server_canon: vec![7u8; 8],
                msg_a: vec![8u8; 33],
                msg_b: vec![9u8; 33],
            }
        }

        fn transcript(&self, client_caps: u32) -> Transcript<'_> {
            Transcript {
                mode: crate::MODE_CODE,
                offer_role: crate::ROLE_HOST_RECEIVER,
                offer_id: &self.offer_id,
                client_nonce: &self.client_nonce,
                server_nonce: &self.server_nonce,
                server_cert_spki_sha256: &self.spki,
                exporter_32: &self.exporter,
                client_identity_canon: &self.client_canon,
                server_identity_canon: &self.server_canon,
                client_capabilities: client_caps,
                server_capabilities: 3,
                pake_msg_a: &self.msg_a,
                pake_msg_b: &self.msg_b,
            }
        }
    }

    #[test]
    fn canon_identity_layout() {
        // u32be(suite) || u16be(len) || pub || u16be(len) || pub
        let ed = [0xAA; 32];
        let pq = [0xBB; 4];
        let c = canon_identity(1, &ed, &pq);
        assert_eq!(c.len(), 4 + 2 + 32 + 2 + 4);
        assert_eq!(&c[0..4], &1u32.to_be_bytes());
        assert_eq!(&c[4..6], &32u16.to_be_bytes());
        assert_eq!(&c[6..38], &ed);
        assert_eq!(&c[38..40], &4u16.to_be_bytes());
        assert_eq!(&c[40..44], &pq);
    }

    #[test]
    fn transcript_deterministic_and_field_sensitive() {
        let f = Fixture::new();
        let v1 = f.transcript(3).compute_t();
        assert_eq!(f.transcript(3).compute_t(), v1, "same inputs -> same T");
        assert_ne!(
            f.transcript(7).compute_t(),
            v1,
            "capability change alters T"
        );
    }

    #[test]
    fn identity_auth_message_is_tag_plus_t() {
        let f = Fixture::new();
        let t = f.transcript(3).compute_t();
        let m = identity_auth_message(&t);
        // Derive from the constant so the assertion cannot drift (the tag is
        // 21 bytes: "liora/1 identity auth").
        let tag_len = IDENTITY_AUTH_TAG.len();
        assert_eq!(&m[..tag_len], IDENTITY_AUTH_TAG);
        assert_eq!(&m[tag_len..], &t[..]);
        assert_eq!(m.len(), tag_len + 32);
    }

    #[test]
    fn qr_confirms_deterministic_and_differ_by_role() {
        let f = Fixture::new();
        let t = f.transcript(3).compute_t();
        let secret = [0x11; 32];
        let c = qr_client_confirm(&secret, &t);
        let s = qr_host_confirm(&secret, &t);
        assert_eq!(c, qr_client_confirm(&secret, &t));
        assert_ne!(c, s, "client and host confirmations differ");
        assert!(ct_eq(&c, &qr_client_confirm(&secret, &t)));
        assert!(!ct_eq(&c, &s));
    }

    #[test]
    fn pake_confirms_connector_host_split() {
        let f = Fixture::new();
        let t = f.transcript(3).compute_t();
        let k = [0x22; 32];
        let (k_c2s, mac_c) = pake_confirm_connector(&k, &t);
        let (k_s2c, mac_s) = pake_confirm_host(&k, &t);
        assert_ne!(k_c2s, k_s2c, "c2s and s2c keys differ");
        assert_ne!(mac_c, mac_s);
        // Both derive from the same K and T with different info strings.
        let mut expect = [0u8; 32];
        Hkdf::<Sha256>::new(Some(t.as_slice()), &k)
            .expand(PAKE_S2C_INFO, &mut expect)
            .unwrap();
        assert_eq!(expect, k_s2c);
    }

    #[test]
    fn session_id_and_phrase() {
        let f = Fixture::new();
        let t = f.transcript(3).compute_t();
        let sid = session_id(&f.exporter, &t);
        assert_eq!(sid.len(), 16);
        assert_eq!(sid, session_id(&f.exporter, &t));
        let pb = phrase_bytes(&f.exporter, &t);
        // Deterministic for fixed inputs (TV-03 will pin the exact vector).
        assert_eq!(pb, phrase_bytes(&f.exporter, &t));
        // All-zero bytes -> word[0]-word[0]-00
        assert_eq!(
            verification_phrase(&[0, 0, 0, 0]),
            format!("{}-{}-00", WORDS[0], WORDS[0])
        );
        // All-ones bytes: w1 = (0xFF<<2)|(0xFF>>6) = 0x3FF = 1023;
        // w2 = ((0x3F)<<4)|(0xFF>>4) = 0x3FF = 1023; num = 0x3FF % 100 = 23
        assert_eq!(
            verification_phrase(&[0xFF, 0xFF, 0xFF, 0xFF]),
            format!("{}-{}-23", WORDS[1023], WORDS[1023])
        );
    }

    #[test]
    fn phrase_uses_exact_bit_layout() {
        // pb = [0b00000001, 0, 0, 0] -> w1 = (1<<2)|0 = 4; w2 = 0; num = 0
        assert_eq!(
            verification_phrase(&[1, 0, 0, 0]),
            format!("{}-{}-00", WORDS[4], WORDS[0])
        );
        // pb[1] high bits feed w1 low bits: pb = [0, 0b11000000, 0, 0]
        // w1 = (0<<2)|(0xC0>>6) = 3; w2 = ((0xC0&0x3F)<<4)|0 = 0
        assert_eq!(
            verification_phrase(&[0, 0xC0, 0, 0]),
            format!("{}-{}-00", WORDS[3], WORDS[0])
        );
        // num: pb[2] low nibble + pb[3] high 6 bits: pb = [0,0,0b00000001,0b01000000]
        // ((1)<<6)|((0x40>>2)&0x3F) = 64|16 = 80
        assert_eq!(
            verification_phrase(&[0, 0, 1, 0x40]),
            format!("{}-{}-80", WORDS[0], WORDS[0])
        );
    }
}

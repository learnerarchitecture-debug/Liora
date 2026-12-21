//! # liora-crypto
//!
//! Cryptographic composition for Liora: the TLS 1.3 profile with mandatory
//! hybrid `X25519MLKEM768`, hybrid Ed25519 + ML-DSA-65 device identity, QR
//! secret and SPAKE2 (RFC 9382) pairing authentication, transcript `T`
//! construction, exporter channel binding, verification-phrase derivation, and
//! zeroization of secret material.
//!
//! Normative sources: docs 05 §4–§6 (cryptographic design, pairing security),
//! 06 §1–§6 (conventions, TLS profile, transcript), and ADR-0004/ADR-0005 in
//! doc 13. **No custom cryptography** (doc 06 §1): every primitive comes from a
//! vetted crate pinned by `Cargo.lock` and recorded in the SBOM (doc 12 §2).
//!
//! Phase 1 modules present here: `code` (Crockford Base32 pairing codes),
//! `qr` (pairing URI), `transcript` (`T`, confirmations, session ID, phrase),
//! `words` (1024-word list), `rng` (OS CSPRNG), `zeroize` (secret wiping).
//! The identity sign/verify module, the SPAKE2 state-machine wrapper, and the
//! rustls/aws-lc-rs TLS profile land in the next increments once their crate
//! APIs are verified against the local registry (doc 06 §3, §5.2, §6).

#![forbid(unsafe_code)]

pub mod code;
pub mod identity;
pub mod pake;
pub mod qr;
pub mod rng;
pub mod tls;
pub mod transcript;
pub mod words;
pub mod zeroize;

// ---------------------------------------------------------------------------
// Protocol constants (doc 06 §1–§6). Wire-affecting values live here exactly
// once; liora-proto owns frame constants, this crate owns crypto-domain ones.
// ---------------------------------------------------------------------------

/// Pairing mode byte values (doc 06 §4.3, §6): `PairHello.mode` / `PairChallenge.mode`.
pub const MODE_QR: u8 = 1;
/// CODE mode (8-character SPAKE2 code).
pub const MODE_CODE: u8 = 2;
/// TRUSTED mode (mutual pinned-identity reconnect; doc 06 §6.4).
pub const MODE_TRUSTED: u8 = 3;

/// Offer role values in `T` (doc 06 §2.1, §5): 1 = host_is_receiver, 2 = host_is_sender.
pub const ROLE_HOST_RECEIVER: u8 = 1;
/// Sender-hosted offer role value.
pub const ROLE_HOST_SENDER: u8 = 2;

/// KEX suite ID (doc 06 §1.1): `1 = X25519MLKEM768` — the only accepted group.
pub const SUITE_KEX_X25519MLKEM768: u32 = 1;
/// Identity suite ID (doc 06 §1.1, §4.3): `1 = Ed25519 + ML-DSA-65`.
pub const SUITE_IDENTITY_HYBRID: u32 = 1;

/// ALPN protocol IDs (doc 06 §3.1): control/resume vs data channels.
pub const ALPN_CTRL: &[u8] = b"liora-ctrl/1";
/// Data-channel ALPN.
pub const ALPN_DATA: &[u8] = b"liora-data/1";

/// Fixed TLS ServerName (doc 06 §3.1): no SNI routing, no real domain.
pub const TLS_SERVER_NAME: &str = "liora.invalid";

/// TLS exporter labels and contexts (doc 06 §3.2).
pub const EXPORTER_LABEL_BIND: &[u8] = b"EXPORTER-liora-bind-v1";
/// Data-channel exporter label.
pub const EXPORTER_LABEL_DATA: &[u8] = b"EXPORTER-liora-data-v1";
/// Pairing-binding exporter context prefix: `"liora/1" || offer_id[16]` (TRUSTED
/// uses `"liora/1" || 16 zero bytes`, doc 06 §5).
pub const EXPORTER_CONTEXT_BIND_PREFIX: &[u8] = b"liora/1";
/// Resume-binding exporter context prefix: `"liora/1-resume" || session_id`.
pub const EXPORTER_CONTEXT_RESUME_PREFIX: &[u8] = b"liora/1-resume";

/// Transcript domain-separation tag (doc 06 §5).
pub const TRANSCRIPT_TAG: &[u8] = b"liora/1 transcript";
/// Identity-authentication message tag (doc 06 §5.2): `M = tag || T`.
pub const IDENTITY_AUTH_TAG: &[u8] = b"liora/1 identity auth";
/// SPAKE2 password-hash domain tag (pinned `liora/1` definition; RFC 9382
/// §3.2 leaves the password mapping to the application):
/// `w = OS2IP(SHA-512(tag || code_ascii)) mod n`.
pub const SPAKE2_PASSWORD_TAG: &[u8] = b"liora/1 spake2 password";

// Fixed lengths (doc 06 §1.2, §4.3, §5).
/// Offer ID length in bytes.
pub const OFFER_ID_LEN: usize = 16;
/// QR one-time secret length in bytes (256-bit).
pub const QR_SECRET_LEN: usize = 32;
/// Client/server nonce length in bytes.
pub const NONCE_LEN: usize = 32;
/// TLS exporter secret length in bytes.
pub const EXPORTER_LEN: usize = 32;
/// SPKI SHA-256 hash length in bytes.
pub const SPKI_HASH_LEN: usize = 32;
/// Session ID length in bytes (doc 06 §5.3).
pub const SESSION_ID_LEN: usize = 16;
/// Verification-phrase preimage length in bytes (doc 06 §5.3).
pub const PHRASE_BYTES_LEN: usize = 4;
/// Ed25519 public key length in bytes.
pub const ED25519_PUB_LEN: usize = 32;
/// Ed25519 signature length in bytes (doc 06 §5.2).
pub const ED25519_SIG_LEN: usize = 64;
/// ML-DSA-65 public key length in bytes (doc 06 §4.3).
pub const MLDSA65_PUB_LEN: usize = 1952;
/// ML-DSA-65 signature length in bytes (FIPS 204; doc 06 §5.2).
pub const MLDSA65_SIG_LEN: usize = 3309;

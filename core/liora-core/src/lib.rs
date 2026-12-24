//! # liora-core
//!
//! Session engine for Liora: identity, pairing offers, QR/CODE handshakes,
//! manifest review, authenticated encrypted transfer, storage publish, LAN
//! discovery, Radar scans, and the snapshot view model shared with the FFI
//! and desktop UI layers.

#![forbid(unsafe_code)]

pub mod engine;
pub mod handshake;
pub mod identity;
pub mod model;
pub mod tlsconn;
pub mod trust;
mod workers;

pub use engine::{Engine, EngineConfig};
pub use model::Snapshot;

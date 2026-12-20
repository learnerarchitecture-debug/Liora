//! # liora-radar
//!
//! Bounded subnet sweep, host classification, offline OUI database, and the LAN Radar safety/scope guard.
//!
//! Normative sources: docs 09 §3 (LAN Radar), including the §3.3 scope guard and §3.4 allowed observation methods.
//! Phase 0 scaffold: module structure only — no logic yet. Implementation follows
//! the referenced sections and the Definition of Done in doc 11 §1.2.

#![forbid(unsafe_code)]

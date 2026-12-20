//! # liora-discovery
//!
//! mDNS (`_liora._tcp.local.`) and UDP 43872 fallback advertising, rotating discovery IDs, and visibility state.
//!
//! Normative sources: docs 09 §2 (Liora discovery) and 06 §2 (offer model lifecycle hooks).
//! Phase 0 scaffold: module structure only — no logic yet. Implementation follows
//! the referenced sections and the Definition of Done in doc 11 §1.2.

#![forbid(unsafe_code)]

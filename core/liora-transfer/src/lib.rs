//! # liora-transfer
//!
//! Manifest handling, part planner, sender/receiver engines, BLAKE3 integrity, credit flow control, and resume.
//!
//! Normative sources: docs 06 §8 (transfer control), §10 (reconnect/resume) and 07 (transfer engine and performance).
//! Phase 0 scaffold: module structure only — no logic yet. Implementation follows
//! the referenced sections and the Definition of Done in doc 11 §1.2.

#![forbid(unsafe_code)]

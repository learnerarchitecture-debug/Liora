//! # liora-storage
//!
//! Content classification, filename/path sanitization, destination planning, and commit-adapter traits.
//!
//! Normative sources: docs 08 (storage, classification, and sorting), including §4.3 dangerous-type policy and §7 atomic publish.
//! Phase 0 scaffold: module structure only — no logic yet. Implementation follows
//! the referenced sections and the Definition of Done in doc 11 §1.2.

#![forbid(unsafe_code)]

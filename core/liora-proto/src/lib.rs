//! # liora-proto
//!
//! Framing, control messages, versioning, error codes, and validation for the
//! `liora/1` wire protocol.
//!
//! Normative sources: docs 06 §4 (framing), §4.3 (protobuf envelope — transcribed
//! verbatim in `proto/liora.proto`), §4.4 (envelope rules), §11 (error/close codes),
//! and §12 (fuzz targets 2/4). Phase 1 provides the wire schema, frame codecs, and
//! envelope validation; state machines and error mapping live in `liora-core`.

#![forbid(unsafe_code)]

/// Wire messages of protobuf package `liora.v1` (doc 06 §4.3).
///
/// Field numbers are normative for wire compatibility; unknown fields are skipped
/// on decode (forward compatibility, doc 06 §1.1). prost generates the messages
/// flat in this module (oneof variants live in `msg::envelope::Body`).
pub mod msg {
    include!(concat!(env!("OUT_DIR"), "/liora.v1.rs"));
}

pub mod error;
pub mod framing;
pub mod manifest;

pub use error::ProtoError;
pub use framing::{DataFrame, DataHeader};
pub use manifest::{ManifestAssembler, ValidatedManifest};

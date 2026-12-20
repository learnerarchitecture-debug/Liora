//! Error types for framing and envelope parsing.
//!
//! Messages are generic and contain no peer data, paths, or secrets: they are
//! internal signals mapped to doc 06 §11 close/error codes by `liora-core`, never
//! displayed verbatim to users (doc 06 §11.2 note).

use std::fmt;

#[derive(Debug)]
pub enum ProtoError {
    /// Underlying I/O failure (read/write).
    Io(std::io::Error),
    /// Protobuf decode failure (malformed wire bytes).
    Decode(prost::DecodeError),
    /// Protobuf encode failure (prost `EncodeError`; not expected for proto3).
    Encode(prost::EncodeError),
    /// Control frame carried an empty protobuf body (frame_len must be > 1).
    EmptyControlBody,
    /// Control `frame_len` violated `1 < frame_len <= 65_536` (doc 06 §4.1).
    InvalidControlFrameLen(u32),
    /// Data-channel `frame_len` violated the type-specific bound (doc 06 §4.2).
    InvalidDataFrameLen(u32),
    /// Frame type byte was not valid for this connection (doc 06 §4.1/§4.2).
    UnexpectedFrameType(u8),
    /// `Envelope.protocol_version` was not 1; caller replies `GoAway{VERSION_UNSUPPORTED}` (doc 06 §4.4).
    VersionUnsupported(u32),
    /// DATA header `flags` was non-zero; v1 requires 0 (doc 06 §4.2).
    DataFlagsNonZero(u32),
    /// DATA header `header_len` was not 56 (doc 06 §4.2).
    BadHeaderLen(u16),
    /// DATA header `reserved` was not 0 (doc 06 §4.2).
    ReservedNonZero(u16),
    /// DATA header `payload_len` did not equal `frame_len - 1 - 56` (doc 06 §4.2).
    PayloadLenMismatch {
        /// Value declared in the 56-byte header.
        in_header: u32,
        /// Value implied by the frame length prefix.
        in_frame_len: u32,
    },
    /// Manifest structural limit violated (doc 06 §4.4/§5.1, doc 08 §5.1).
    ManifestLimit(String),
}

impl From<std::io::Error> for ProtoError {
    fn from(e: std::io::Error) -> Self {
        ProtoError::Io(e)
    }
}

impl From<prost::DecodeError> for ProtoError {
    fn from(e: prost::DecodeError) -> Self {
        ProtoError::Decode(e)
    }
}

impl From<prost::EncodeError> for ProtoError {
    fn from(e: prost::EncodeError) -> Self {
        ProtoError::Encode(e)
    }
}

impl fmt::Display for ProtoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProtoError::Io(e) => write!(f, "io error: {e}"),
            ProtoError::Decode(e) => write!(f, "protobuf decode error: {e}"),
            ProtoError::Encode(e) => write!(f, "protobuf encode error: {e}"),
            ProtoError::EmptyControlBody => write!(f, "empty control frame body"),
            ProtoError::InvalidControlFrameLen(n) => write!(f, "invalid control frame_len: {n}"),
            ProtoError::InvalidDataFrameLen(n) => write!(f, "invalid data frame_len: {n}"),
            ProtoError::UnexpectedFrameType(t) => write!(f, "unexpected frame type: {t:#04x}"),
            ProtoError::VersionUnsupported(v) => write!(f, "unsupported protocol version: {v}"),
            ProtoError::DataFlagsNonZero(v) => write!(f, "data frame flags must be 0, got {v}"),
            ProtoError::BadHeaderLen(n) => write!(f, "data header_len must be 56, got {n}"),
            ProtoError::ReservedNonZero(n) => write!(f, "data reserved must be 0, got {n}"),
            ProtoError::PayloadLenMismatch {
                in_header,
                in_frame_len,
            } => {
                write!(
                    f,
                    "payload_len mismatch: header {in_header} vs frame_len {in_frame_len}"
                )
            }
            ProtoError::ManifestLimit(s) => write!(f, "manifest limit violated: {s}"),
        }
    }
}

impl std::error::Error for ProtoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ProtoError::Io(e) => Some(e),
            ProtoError::Decode(e) => Some(e),
            ProtoError::Encode(e) => Some(e),
            _ => None,
        }
    }
}

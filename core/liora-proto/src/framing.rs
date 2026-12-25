//! Frame encoding and decoding per doc 06 §4 (4.1 control frames, 4.2 data-channel
//! frames) and §4.4 envelope rules.
//!
//! Design rules (doc 06 §4, §12 fuzz targets 2/4/9):
//! - Length prefixes are validated BEFORE any buffer is allocated from a declared
//!   size; oversized or malformed lengths are errors, never allocations.
//! - Pure functions over `std::io::Read`/slices: no async runtime, no I/O policy.
//!   `liora-core` wraps these in Tokio adapters.
//! - Data-channel frames never carry control envelopes and vice versa (doc 06 §4.2).

use std::io::Read;

use prost::Message;

use crate::error::ProtoError;
use crate::msg;

/// Protocol major version carried in every envelope (doc 06 §1.1, §4.4).
pub const PROTOCOL_VERSION: u32 = 1;

/// Maximum control `frame_len` (type byte + protobuf bytes): 65_536 (doc 06 §1.2, §4.1).
pub const MAX_CONTROL_FRAME: u32 = 65_536;

/// Type byte on control connections (doc 06 §4.1).
pub const CTRL_FRAME_TYPE: u8 = 0x10;

/// Data-channel frame types (doc 06 §4.2).
pub const DATA_FRAME_TYPE: u8 = 0x01;
/// `DATA_AUTH` frame type.
pub const DATA_AUTH_FRAME_TYPE: u8 = 0x02;
/// `DATA_AUTH_OK` frame type.
pub const DATA_AUTH_OK_FRAME_TYPE: u8 = 0x03;
/// `DATA_ERROR` frame type.
pub const DATA_ERROR_FRAME_TYPE: u8 = 0x7F;

/// `PART_SIZE`: payload bytes of every part except the last (doc 06 §1.2).
pub const PART_SIZE: u32 = 4_194_304;

/// DATA fixed header size in bytes (doc 06 §4.2).
pub const DATA_HEADER_LEN: u16 = 56;

/// Maximum DATA `frame_len`: 1 type byte + 56 header + PART_SIZE payload (doc 06 §1.2).
pub const MAX_DATA_FRAME: u32 = 1 + 56 + PART_SIZE; // 4_194_361

/// Maximum body size for `DATA_AUTH` / `DATA_AUTH_OK` / `DATA_ERROR` frames (doc 06 §4.2).
pub const MAX_AUTH_FRAME_BODY: u32 = 1_024;

/// Encode one control frame: `frame_len(u32be) | 0x10 | envelope bytes` (doc 06 §4.1).
///
/// `envelope` is the encoded `msg::Envelope` protobuf. The frame is rejected if the
/// encoded body is empty or would push `frame_len` past [`MAX_CONTROL_FRAME`].
pub fn encode_control_frame(envelope: &[u8]) -> Result<Vec<u8>, ProtoError> {
    if envelope.is_empty() {
        return Err(ProtoError::EmptyControlBody);
    }
    if envelope.len() + 1 > MAX_CONTROL_FRAME as usize {
        return Err(ProtoError::InvalidControlFrameLen(
            envelope.len() as u32 + 1,
        ));
    }
    let frame_len = 1 + envelope.len() as u32;
    let mut out = Vec::with_capacity(4 + frame_len as usize);
    out.extend_from_slice(&frame_len.to_be_bytes());
    out.push(CTRL_FRAME_TYPE);
    out.extend_from_slice(envelope);
    Ok(out)
}

/// Read one control frame and return the raw `Envelope` protobuf bytes.
///
/// Enforces doc 06 §4.1: `1 < frame_len <= 65_536`, type byte `0x10`. The declared
/// length is validated before the body buffer is allocated.
pub fn read_control_envelope(r: &mut impl Read) -> Result<Vec<u8>, ProtoError> {
    let mut len_buf = [0u8; 4];
    r.read_exact(&mut len_buf)?;
    let frame_len = u32::from_be_bytes(len_buf);
    if frame_len <= 1 || frame_len > MAX_CONTROL_FRAME {
        return Err(ProtoError::InvalidControlFrameLen(frame_len));
    }
    let mut type_buf = [0u8; 1];
    r.read_exact(&mut type_buf)?;
    if type_buf[0] != CTRL_FRAME_TYPE {
        return Err(ProtoError::UnexpectedFrameType(type_buf[0]));
    }
    let mut body = vec![0u8; (frame_len - 1) as usize];
    r.read_exact(&mut body)?;
    Ok(body)
}

/// Decode and validate an `Envelope` from frame body bytes (doc 06 §4.3/§4.4).
///
/// `protocol_version` MUST be [`PROTOCOL_VERSION`]; a readable envelope with any other
/// version yields [`ProtoError::VersionUnsupported`] so the caller can reply
/// `GoAway{VERSION_UNSUPPORTED}` (doc 06 §4.4, §11.1). Unknown protobuf fields are
/// skipped by prost (forward compatibility, doc 06 §1.1).
pub fn parse_envelope(bytes: &[u8]) -> Result<msg::Envelope, ProtoError> {
    let envelope = msg::Envelope::decode(bytes)?;
    if envelope.protocol_version != PROTOCOL_VERSION {
        return Err(ProtoError::VersionUnsupported(envelope.protocol_version));
    }
    Ok(envelope)
}

/// Encode an `Envelope` to control-frame bytes (length prefix + type + body).
pub fn encode_envelope(envelope: &msg::Envelope) -> Result<Vec<u8>, ProtoError> {
    let mut body = Vec::new();
    envelope.encode(&mut body)?;
    encode_control_frame(&body)
}

/// Parsed and validated 56-byte DATA fixed header (doc 06 §4.2).
///
/// State-dependent semantic checks (file_index refers to a manifest file,
/// part_index < part_count, `part_index * PART_SIZE` overflow) belong to
/// `liora-transfer`, which knows the manifest (doc 06 §4.2, §12 target 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataHeader {
    /// Manifest file index (u32be at offset 0).
    pub file_index: u32,
    /// Part index within the file (u64be at offset 8).
    pub part_index: u64,
    /// Payload byte count; always equals `frame_len - 1 - 56` (u32be at offset 16).
    pub payload_len: u32,
    /// BLAKE3-256 of the plaintext payload bytes (offset 24).
    pub part_hash: [u8; 32],
}

impl DataHeader {
    /// Parse and validate the fixed header. `frame_len` is the full frame length
    /// prefix value (type byte + 56 + payload). Cross-checks performed here:
    /// `flags == 0`, `header_len == 56`, `reserved == 0`, and
    /// `payload_len == frame_len - 1 - 56` (doc 06 §4.2).
    pub fn parse(header: &[u8], frame_len: u32) -> Result<Self, ProtoError> {
        if header.len() < DATA_HEADER_LEN as usize {
            return Err(ProtoError::BadHeaderLen(header.len() as u16));
        }
        let file_index = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
        let flags = u32::from_be_bytes([header[4], header[5], header[6], header[7]]);
        if flags != 0 {
            return Err(ProtoError::DataFlagsNonZero(flags));
        }
        let part_index = u64::from_be_bytes([
            header[8], header[9], header[10], header[11], header[12], header[13], header[14],
            header[15],
        ]);
        let payload_len = u32::from_be_bytes([header[16], header[17], header[18], header[19]]);
        let header_len = u16::from_be_bytes([header[20], header[21]]);
        if header_len != DATA_HEADER_LEN {
            return Err(ProtoError::BadHeaderLen(header_len));
        }
        let reserved = u16::from_be_bytes([header[22], header[23]]);
        if reserved != 0 {
            return Err(ProtoError::ReservedNonZero(reserved));
        }
        let mut part_hash = [0u8; 32];
        part_hash.copy_from_slice(&header[24..56]);
        let expected_payload = frame_len
            .checked_sub(1 + DATA_HEADER_LEN as u32)
            .ok_or(ProtoError::InvalidDataFrameLen(frame_len))?;
        if payload_len != expected_payload {
            return Err(ProtoError::PayloadLenMismatch {
                in_header: payload_len,
                in_frame_len: expected_payload,
            });
        }
        Ok(DataHeader {
            file_index,
            part_index,
            payload_len,
            part_hash,
        })
    }

    /// Serialize a sender-side DATA header. `flags`, `header_len`, and `reserved`
    /// are written per doc 06 §4.2 (0, 56, 0). `payload_len` must match the value
    /// the frame length prefix will declare.
    pub fn encode(&self, payload_len: u32) -> [u8; 56] {
        let mut h = [0u8; 56];
        h[0..4].copy_from_slice(&self.file_index.to_be_bytes());
        // h[4..8] flags = 0 (v1 requirement)
        h[8..16].copy_from_slice(&self.part_index.to_be_bytes());
        h[16..20].copy_from_slice(&payload_len.to_be_bytes());
        h[20..22].copy_from_slice(&DATA_HEADER_LEN.to_be_bytes());
        // h[22..24] reserved = 0
        h[24..56].copy_from_slice(&self.part_hash);
        h
    }
}

/// One decoded data-channel frame (doc 06 §4.2).
#[derive(Debug)]
pub enum DataFrame {
    /// `DATA` (0x01): validated fixed header; the caller then reads exactly
    /// [`DataHeader::payload_len`] payload bytes (never buffered by this crate).
    Data {
        /// Validated 56-byte header.
        header: DataHeader,
    },
    /// `DATA_AUTH` (0x02) / `DATA_AUTH_OK` (0x03) / `DATA_ERROR` (0x7F):
    /// protobuf body (≤ 1_024 bytes) for the caller to decode with prost.
    Auth {
        /// Which auth/error frame type this is.
        frame_type: u8,
        /// Raw protobuf body, bounds-checked to [`MAX_AUTH_FRAME_BODY`].
        body: Vec<u8>,
    },
}

/// Read one data-channel frame header (and protobuf body for auth/error frames).
///
/// Enforces doc 06 §4.2 bounds before allocation: DATA requires
/// `57 <= frame_len <= 4_194_361`; auth/error frames require `frame_len <= 1_025`.
/// Unknown type bytes and out-of-range lengths are protocol errors.
pub fn read_data_frame(r: &mut impl Read) -> Result<DataFrame, ProtoError> {
    let mut len_buf = [0u8; 4];
    r.read_exact(&mut len_buf)?;
    let frame_len = u32::from_be_bytes(len_buf);
    let mut type_buf = [0u8; 1];
    r.read_exact(&mut type_buf)?;
    let frame_type = type_buf[0];
    if frame_len <= 1 {
        return Err(ProtoError::InvalidDataFrameLen(frame_len));
    }
    match frame_type {
        DATA_FRAME_TYPE => {
            if frame_len < 1 + DATA_HEADER_LEN as u32 + 1 || frame_len > MAX_DATA_FRAME {
                return Err(ProtoError::InvalidDataFrameLen(frame_len));
            }
            let mut header = [0u8; 56];
            r.read_exact(&mut header)?;
            let parsed = DataHeader::parse(&header, frame_len)?;
            Ok(DataFrame::Data { header: parsed })
        }
        DATA_AUTH_FRAME_TYPE | DATA_AUTH_OK_FRAME_TYPE | DATA_ERROR_FRAME_TYPE => {
            if frame_len - 1 > MAX_AUTH_FRAME_BODY {
                return Err(ProtoError::InvalidDataFrameLen(frame_len));
            }
            let mut body = vec![0u8; (frame_len - 1) as usize];
            r.read_exact(&mut body)?;
            Ok(DataFrame::Auth { frame_type, body })
        }
        other => Err(ProtoError::UnexpectedFrameType(other)),
    }
}

/// Frame length plus type byte plus fixed 56-byte DATA header: the bytes that
/// precede the payload on the wire.
pub const DATA_PREFIX_LEN: usize = 4 + 1 + DATA_HEADER_LEN as usize;

/// Build the 61-byte wire prefix of a DATA frame (length, type, header)
/// without copying the payload. Callers write this prefix and then the payload
/// slice, so the 4 MiB part is never duplicated in userspace.
pub fn data_frame_prefix(
    header: &DataHeader,
    payload: &[u8],
) -> Result<[u8; DATA_PREFIX_LEN], ProtoError> {
    let payload_len = payload.len() as u32;
    if payload.len() > PART_SIZE as usize {
        return Err(ProtoError::InvalidDataFrameLen(
            1 + DATA_HEADER_LEN as u32 + payload.len() as u32,
        ));
    }
    let hdr = header.encode(payload_len);
    let frame_len = 1 + DATA_HEADER_LEN as u32 + payload_len;
    let mut out = [0u8; DATA_PREFIX_LEN];
    out[0..4].copy_from_slice(&frame_len.to_be_bytes());
    out[4] = DATA_FRAME_TYPE;
    out[5..DATA_PREFIX_LEN].copy_from_slice(&hdr);
    Ok(out)
}

/// Encode a DATA frame into one contiguous buffer (prefix + 56-byte header +
/// payload). Convenience for tests and non-hot paths; transfer workers stream
/// the prefix and payload separately.
pub fn encode_data_frame(header: &DataHeader, payload: &[u8]) -> Result<Vec<u8>, ProtoError> {
    let prefix = data_frame_prefix(header, payload)?;
    let mut out = Vec::with_capacity(DATA_PREFIX_LEN + payload.len());
    out.extend_from_slice(&prefix);
    out.extend_from_slice(payload);
    Ok(out)
}

/// Encode an auth/error data frame: length prefix + type + protobuf body.
pub fn encode_auth_frame(frame_type: u8, body: &[u8]) -> Result<Vec<u8>, ProtoError> {
    if !matches!(
        frame_type,
        DATA_AUTH_FRAME_TYPE | DATA_AUTH_OK_FRAME_TYPE | DATA_ERROR_FRAME_TYPE
    ) {
        return Err(ProtoError::UnexpectedFrameType(frame_type));
    }
    if body.len() as u32 > MAX_AUTH_FRAME_BODY {
        return Err(ProtoError::InvalidDataFrameLen(1 + body.len() as u32));
    }
    let frame_len = 1 + body.len() as u32;
    let mut out = Vec::with_capacity(4 + frame_len as usize);
    out.extend_from_slice(&frame_len.to_be_bytes());
    out.push(frame_type);
    out.extend_from_slice(body);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use prost::Message;

    /// TV-09 family: DATA header parse results for valid, boundary, and malformed
    /// headers (doc 06 §12 target 4). Deterministic, non-secret inputs.
    fn sample_header(part_index: u64, payload_len: u32) -> DataHeader {
        DataHeader {
            file_index: 7,
            part_index,
            payload_len,
            part_hash: [0xAB; 32],
        }
    }

    #[test]
    fn data_header_roundtrip() {
        let h = sample_header(3, PART_SIZE);
        let bytes = h.encode(PART_SIZE);
        let frame_len = 1 + 56 + PART_SIZE;
        let parsed = DataHeader::parse(&bytes, frame_len).expect("valid header parses");
        assert_eq!(parsed, h);
    }

    #[test]
    fn data_header_rejects_nonzero_flags() {
        let mut bytes = sample_header(0, 10).encode(10);
        bytes[7] = 1; // flags = 1 (big-endian: offset 7 is the least-significant byte)
        assert!(matches!(
            DataHeader::parse(&bytes, 1 + 56 + 10),
            Err(ProtoError::DataFlagsNonZero(1))
        ));
    }

    #[test]
    fn data_header_rejects_bad_header_len_and_reserved() {
        let mut bytes = sample_header(0, 10).encode(10);
        bytes[20] = 0;
        bytes[21] = 0; // header_len = 0
        assert!(matches!(
            DataHeader::parse(&bytes, 1 + 56 + 10),
            Err(ProtoError::BadHeaderLen(0))
        ));
        let mut bytes2 = sample_header(0, 10).encode(10);
        bytes2[22] = 0;
        bytes2[23] = 1; // reserved != 0
        assert!(matches!(
            DataHeader::parse(&bytes2, 1 + 56 + 10),
            Err(ProtoError::ReservedNonZero(1))
        ));
    }

    #[test]
    fn data_header_rejects_payload_len_mismatch() {
        let bytes = sample_header(0, 10).encode(10);
        // frame_len implies payload_len 999
        assert!(matches!(
            DataHeader::parse(&bytes, 1 + 56 + 999),
            Err(ProtoError::PayloadLenMismatch { .. })
        ));
    }

    #[test]
    fn control_frame_len_bounds() {
        // frame_len must satisfy 1 < frame_len <= 65_536 BEFORE allocation.
        let mut r: &[u8] = &1u32.to_be_bytes(); // frame_len = 1 -> invalid
        assert!(matches!(
            read_control_envelope(&mut r),
            Err(ProtoError::InvalidControlFrameLen(1))
        ));
        let big = 65_537u32;
        let mut r2: &[u8] = &big.to_be_bytes();
        assert!(matches!(
            read_control_envelope(&mut r2),
            Err(ProtoError::InvalidControlFrameLen(65_537))
        ));
    }

    #[test]
    fn control_frame_wrong_type() {
        let frame = [0, 0, 0, 2, 0x11]; // frame_len=2, type != 0x10
        let mut r: &[u8] = &frame;
        assert!(matches!(
            read_control_envelope(&mut r),
            Err(ProtoError::UnexpectedFrameType(0x11))
        ));
    }

    #[test]
    fn envelope_version_gate() {
        let mut env = msg::Envelope {
            protocol_version: 2,
            ..Default::default()
        };
        let mut body = Vec::new();
        env.encode(&mut body).expect("encode");
        assert!(matches!(
            parse_envelope(&body),
            Err(ProtoError::VersionUnsupported(2))
        ));
        env.protocol_version = PROTOCOL_VERSION;
        let mut body2 = Vec::new();
        env.encode(&mut body2).expect("encode");
        assert!(parse_envelope(&body2).is_ok());
    }

    #[test]
    fn data_frame_bounds_before_allocation() {
        // frame_len beyond MAX_DATA_FRAME must error before any big allocation.
        let huge = MAX_DATA_FRAME + 1;
        let mut frame: Vec<u8> = Vec::new();
        frame.extend_from_slice(&huge.to_be_bytes());
        frame.push(DATA_FRAME_TYPE);
        let mut r: &[u8] = &frame;
        assert!(matches!(
            read_data_frame(&mut r),
            Err(ProtoError::InvalidDataFrameLen(n)) if n == huge
        ));
        // unknown type byte
        let mut frame2: Vec<u8> = Vec::new();
        frame2.extend_from_slice(&57u32.to_be_bytes());
        frame2.push(0x42);
        let mut r2: &[u8] = &frame2;
        assert!(matches!(
            read_data_frame(&mut r2),
            Err(ProtoError::UnexpectedFrameType(0x42))
        ));
    }

    #[test]
    fn auth_frame_body_bound() {
        let too_big = 1 + MAX_AUTH_FRAME_BODY + 1;
        let mut frame: Vec<u8> = Vec::new();
        frame.extend_from_slice(&too_big.to_be_bytes());
        frame.push(DATA_AUTH_FRAME_TYPE);
        let mut r: &[u8] = &frame;
        assert!(matches!(
            read_data_frame(&mut r),
            Err(ProtoError::InvalidDataFrameLen(n)) if n == too_big
        ));
    }

    #[test]
    fn data_frame_prefix_matches_encoded_frame() {
        let header = DataHeader {
            file_index: 3,
            part_index: 7,
            payload_len: 11,
            part_hash: [0x5a; 32],
        };
        let payload = vec![1u8, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
        let prefix = data_frame_prefix(&header, &payload).expect("prefix");
        let frame = encode_data_frame(&header, &payload).expect("frame");
        assert_eq!(frame.len(), DATA_PREFIX_LEN + payload.len());
        assert_eq!(&frame[..DATA_PREFIX_LEN], &prefix);
        assert_eq!(&frame[DATA_PREFIX_LEN..], &payload[..]);
        // Oversized payloads are rejected before any allocation.
        let huge = vec![0u8; PART_SIZE as usize + 1];
        assert!(matches!(
            data_frame_prefix(&header, &huge),
            Err(ProtoError::InvalidDataFrameLen(_))
        ));
    }

    #[test]
    fn encode_control_frame_rejects_oversize() {
        let body = vec![0u8; MAX_CONTROL_FRAME as usize]; // frame_len would be 65_537
        assert!(matches!(
            encode_control_frame(&body),
            Err(ProtoError::InvalidControlFrameLen(_))
        ));
        assert!(matches!(
            encode_control_frame(&[]),
            Err(ProtoError::EmptyControlBody)
        ));
    }
}

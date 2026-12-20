//! QR pairing URI: parse, build, and syntactically validate `liora://pair/v1?...`
//! (doc 06 §2.3).
//!
//! This module does syntax and length validation only. The semantic subnet check
//! on `h` hosts (each MUST be inside a local subnet on the connector's enabled
//! LAN interfaces; loopback/public/link-local-metadata rejected) is enforced by
//! the network layer before any dial (doc 06 §3.3), and the `c` SPKI hash is
//! verified against the TLS-observed certificate after connect (doc 06 §2.3, §3.2).

use std::net::IpAddr;
use std::str::FromStr;

use base64ct::{Base64UrlUnpadded, Encoding};

/// URI scheme + host + version path prefix (doc 06 §2.3): `liora://pair/v1?`.
const URI_PREFIX: &str = "liora://pair/v1?";

/// Role of the offer host (doc 06 §2.3 `r` parameter, §2.1 role values).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostRole {
    /// `receiver` — the host waits for a sender to connect (role value 1).
    Receiver,
    /// `sender` — the host invites a receiver (role value 2).
    Sender,
}

impl HostRole {
    /// Protocol role value (doc 06 §2.1: 1 = host_is_receiver, 2 = host_is_sender).
    pub fn to_u8(self) -> u8 {
        match self {
            HostRole::Receiver => crate::ROLE_HOST_RECEIVER,
            HostRole::Sender => crate::ROLE_HOST_SENDER,
        }
    }

    /// Parse the `r` parameter value.
    pub fn from_param(s: &str) -> Option<HostRole> {
        match s {
            "receiver" => Some(HostRole::Receiver),
            "sender" => Some(HostRole::Sender),
            _ => None,
        }
    }

    /// The parameter string.
    pub fn as_param(self) -> &'static str {
        match self {
            HostRole::Receiver => "receiver",
            HostRole::Sender => "sender",
        }
    }
}

/// A parsed, syntactically valid pairing URI (doc 06 §2.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairUri {
    /// `o` — offer ID (16 bytes).
    pub offer_id: [u8; crate::OFFER_ID_LEN],
    /// `r` — role of the offer host.
    pub role: HostRole,
    /// `h` — one or more host IP literals (IPv4 or IPv6).
    pub hosts: Vec<IpAddr>,
    /// `p` — TCP port, 1–65535.
    pub port: u16,
    /// `c` — SHA-256 of the offer's ephemeral TLS certificate SPKI (32 bytes).
    pub cert_spki_sha256: [u8; crate::SPKI_HASH_LEN],
    /// `s` — QR one-time secret (32 bytes); zeroized after use by the caller.
    pub secret: [u8; crate::QR_SECRET_LEN],
    /// `x` — capability bitmask (lowercase hex in the URI); unknown bits ignored.
    pub capabilities: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum QrError {
    /// Empty input.
    Empty,
    /// Missing scheme/host/path prefix or wrong version (`v` path != 1).
    NotPairV1,
    /// A required parameter is missing (`o`, `r`, `h`, `p`, `c`, `s`).
    MissingParam(&'static str),
    /// A parameter appeared more than once (ambiguity).
    DuplicateParam(&'static str),
    /// A parameter value failed its format/length validation.
    BadParam(&'static str),
    /// The URI contained whitespace (doc 06 §2.3: UTF-8, no whitespace).
    Whitespace,
}

impl std::fmt::Display for QrError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            QrError::Empty => write!(f, "empty QR URI"),
            QrError::NotPairV1 => write!(f, "not a liora://pair/v1 URI"),
            QrError::MissingParam(k) => write!(f, "missing QR parameter {k}"),
            QrError::DuplicateParam(k) => write!(f, "duplicate QR parameter {k}"),
            QrError::BadParam(k) => write!(f, "invalid value for QR parameter {k}"),
            QrError::Whitespace => write!(f, "QR URI contains whitespace"),
        }
    }
}

impl std::error::Error for QrError {}

fn b64u_decode<const N: usize>(s: &str) -> Result<[u8; N], ()> {
    let v = Base64UrlUnpadded::decode_vec(s).map_err(|_| ())?;
    if v.len() != N {
        return Err(());
    }
    let mut out = [0u8; N];
    out.copy_from_slice(&v);
    Ok(out)
}

fn b64u_encode(bytes: &[u8]) -> String {
    Base64UrlUnpadded::encode_string(bytes)
}

/// Parse and validate a pairing URI (doc 06 §2.3).
pub fn parse(uri: &str) -> Result<PairUri, QrError> {
    if uri.is_empty() {
        return Err(QrError::Empty);
    }
    if uri.chars().any(|c| c.is_whitespace()) {
        return Err(QrError::Whitespace);
    }
    let query = uri.strip_prefix(URI_PREFIX).ok_or(QrError::NotPairV1)?;

    let mut offer_id: Option<[u8; crate::OFFER_ID_LEN]> = None;
    let mut role: Option<HostRole> = None;
    let mut hosts: Option<Vec<IpAddr>> = None;
    let mut port: Option<u16> = None;
    let mut cert_spki: Option<[u8; crate::SPKI_HASH_LEN]> = None;
    let mut secret: Option<[u8; crate::QR_SECRET_LEN]> = None;
    let mut capabilities: u32 = 0;

    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').ok_or(QrError::BadParam("format"))?;
        if k.len() != 1 {
            return Err(QrError::BadParam("key"));
        }
        let key = k.as_bytes()[0] as char;
        match key {
            'o' => {
                if offer_id.is_some() {
                    return Err(QrError::DuplicateParam("o"));
                }
                offer_id = Some(b64u_decode(v).map_err(|_| QrError::BadParam("o"))?);
            }
            'r' => {
                if role.is_some() {
                    return Err(QrError::DuplicateParam("r"));
                }
                role = Some(HostRole::from_param(v).ok_or(QrError::BadParam("r"))?);
            }
            'h' => {
                if hosts.is_some() {
                    return Err(QrError::DuplicateParam("h"));
                }
                let mut list = Vec::new();
                for h in v.split(',') {
                    if h.is_empty() {
                        return Err(QrError::BadParam("h"));
                    }
                    // Accept bare or bracketed IPv6 literals.
                    let ip = match IpAddr::from_str(h) {
                        Ok(ip) => ip,
                        Err(_) => {
                            if h.len() >= 2 && h.starts_with('[') && h.ends_with(']') {
                                IpAddr::from_str(&h[1..h.len() - 1])
                                    .map_err(|_| QrError::BadParam("h"))?
                            } else {
                                return Err(QrError::BadParam("h"));
                            }
                        }
                    };
                    list.push(ip);
                }
                if list.is_empty() {
                    return Err(QrError::BadParam("h"));
                }
                hosts = Some(list);
            }
            'p' => {
                if port.is_some() {
                    return Err(QrError::DuplicateParam("p"));
                }
                if v.is_empty() || !v.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(QrError::BadParam("p"));
                }
                port = Some(v.parse::<u16>().map_err(|_| QrError::BadParam("p"))?);
                if port == Some(0) {
                    return Err(QrError::BadParam("p"));
                }
            }
            'c' => {
                if cert_spki.is_some() {
                    return Err(QrError::DuplicateParam("c"));
                }
                cert_spki = Some(b64u_decode(v).map_err(|_| QrError::BadParam("c"))?);
            }
            's' => {
                if secret.is_some() {
                    return Err(QrError::DuplicateParam("s"));
                }
                secret = Some(b64u_decode(v).map_err(|_| QrError::BadParam("s"))?);
            }
            'x' => {
                // Lowercase hex u32; unknown bits are ignored (doc 06 §2.3).
                if !v
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                {
                    return Err(QrError::BadParam("x"));
                }
                capabilities = u32::from_str_radix(v, 16).map_err(|_| QrError::BadParam("x"))?;
            }
            _ => return Err(QrError::BadParam("unknown key")),
        }
    }

    Ok(PairUri {
        offer_id: offer_id.ok_or(QrError::MissingParam("o"))?,
        role: role.ok_or(QrError::MissingParam("r"))?,
        hosts: hosts.ok_or(QrError::MissingParam("h"))?,
        port: port.ok_or(QrError::MissingParam("p"))?,
        cert_spki_sha256: cert_spki.ok_or(QrError::MissingParam("c"))?,
        secret: secret.ok_or(QrError::MissingParam("s"))?,
        capabilities,
    })
}

/// Build the canonical URI string in doc 06 §2.3 parameter order:
/// `liora://pair/v1?o=…&r=…&h=…&p=…&c=…&s=…&x=…`.
pub fn build(uri: &PairUri) -> String {
    let hosts: Vec<String> = uri.hosts.iter().map(|h| h.to_string()).collect();
    format!(
        "{URI_PREFIX}o={}&r={}&h={}&p={}&c={}&s={}&x={:x}",
        b64u_encode(&uri.offer_id),
        uri.role.as_param(),
        hosts.join(","),
        uri.port,
        b64u_encode(&uri.cert_spki_sha256),
        b64u_encode(&uri.secret),
        uri.capabilities,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PairUri {
        PairUri {
            offer_id: [7u8; 16],
            role: HostRole::Receiver,
            hosts: vec![IpAddr::from([192, 168, 1, 23]), IpAddr::from([10, 0, 0, 8])],
            port: 43871,
            cert_spki_sha256: [9u8; 32],
            secret: [5u8; 32],
            capabilities: 3,
        }
    }

    #[test]
    fn roundtrip() {
        let s = sample();
        let uri = build(&s);
        assert!(uri.starts_with(URI_PREFIX));
        let p = parse(&uri).expect("build output parses");
        assert_eq!(p, s);
        // Canonical parameter order per doc 06 §2.3
        let q = uri.split_once('?').unwrap().1;
        let keys: Vec<&str> = q
            .split('&')
            .map(|kv| kv.split_once('=').unwrap().0)
            .collect();
        assert_eq!(keys, vec!["o", "r", "h", "p", "c", "s", "x"]);
    }

    #[test]
    fn parse_fixed_vector() {
        // o = 16 × 0x00 -> base64url "AAAAAAAAAAAAAAAAAAAAAA" (22 chars)
        // c/s = 32 × 0x01 -> "AQEBAQEB..." style; build explicitly instead:
        let uri = PairUri {
            offer_id: [0u8; 16],
            role: HostRole::Sender,
            hosts: vec![IpAddr::from([169, 254, 3, 4])],
            port: 1,
            cert_spki_sha256: [0u8; 32],
            secret: [0u8; 32],
            capabilities: 0,
        };
        let s = build(&uri);
        // 16 zero bytes -> 22 unpadded base64url 'A' characters (doc 06 §2.3, §1).
        assert!(s.contains(&format!("o={}", "A".repeat(22))));
        assert!(s.contains("r=sender"));
        assert!(s.contains("h=169.254.3.4"));
        assert!(s.contains("p=1"));
        assert!(s.contains("c="));
        assert!(s.contains("s="));
        assert!(s.contains("x=0"));
        assert_eq!(parse(&s).unwrap(), uri);
    }

    #[test]
    fn parse_ipv6_and_brackets() {
        let mut s = sample();
        s.hosts = vec![IpAddr::from_str("fe80::1").unwrap()];
        let uri = build(&s);
        assert_eq!(parse(&uri).unwrap(), s);
        // Bracketed IPv6 also accepted
        let bracketed = uri.replace("h=fe80::1", "h=[fe80::1]");
        assert_eq!(parse(&bracketed).unwrap(), s);
    }

    #[test]
    fn rejects() {
        assert_eq!(parse(""), Err(QrError::Empty));
        assert_eq!(
            parse("liora://pair/v2?o=x"),
            Err(QrError::NotPairV1),
            "wrong version rejected (doc 06 §2.3)"
        );
        assert_eq!(parse("https://example.com/?o=x"), Err(QrError::NotPairV1));
        let good = build(&sample());
        // missing secret
        let no_s: String = good
            .split('&')
            .filter(|kv| !kv.starts_with("s="))
            .collect::<Vec<_>>()
            .join("&");
        assert_eq!(parse(&no_s), Err(QrError::MissingParam("s")));
        // bad role
        assert!(parse(&good.replace("r=receiver", "r=other")).is_err());
        // port bounds
        assert!(parse(&good.replace("p=43871", "p=0")).is_err());
        assert!(parse(&good.replace("p=43871", "p=65536")).is_err());
        assert!(parse(&good.replace("p=43871", "p=abc")).is_err());
        // short offer_id (decodes to != 16 bytes)
        let real_o = format!("o={}", b64u_encode(&[7u8; 16]));
        assert!(parse(&good.replace(&real_o, "o=AAAA")).is_err());
        // uppercase hex caps rejected (lowercase required)
        assert!(parse(&good.replace("x=3", "x=3A")).is_err());
        // whitespace rejected
        assert!(parse(&format!("{good} ")).is_err());
        // duplicate parameter rejected
        assert!(parse(&format!("{good}&o=AAAAAAAAAAAAAAAAAAAAAA")).is_err());
        // non-IP host rejected
        assert!(parse(&good.replace("h=192.168.1.23,10.0.0.8", "h=example.com")).is_err());
    }
}

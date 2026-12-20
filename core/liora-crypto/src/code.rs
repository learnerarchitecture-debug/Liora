//! Manual pairing codes: Crockford Base32 codec, input normalization, generation,
//! and display formatting (doc 06 §2.4).
//!
//! The 8-character code is a low-entropy (40-bit) PAKE password — **not** an
//! identifier (doc 06 §2.4). Guessing resistance comes from the 30 s single-use
//! TTL, the 5-attempt lockout, and rate limits (doc 05 §6.1); SPAKE2 makes
//! offline dictionary attacks infeasible from recorded transcripts (doc 06 §5.1).

use crate::rng;

/// Crockford Base32 alphabet (doc 06 §2.4): excludes `I`, `L`, `O`, `U`.
pub const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Number of characters in a code (doc 06 §1.2 `CODE_LEN`).
pub const CODE_LEN: usize = 8;

/// Number of random bytes behind a code: 5 bytes = 40 bits -> 8 × 5-bit chars.
pub const CODE_SEED_BYTES: usize = 5;

#[derive(Debug, PartialEq, Eq)]
pub enum CodeError {
    /// Normalized input was not exactly 8 characters.
    InvalidLength,
    /// A character was not in the Crockford alphabet after normalization.
    InvalidCharacter,
    /// OS CSPRNG failure.
    Rng(rng::RandError),
}

impl From<rng::RandError> for CodeError {
    fn from(e: rng::RandError) -> Self {
        CodeError::Rng(e)
    }
}

impl std::fmt::Display for CodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CodeError::InvalidLength => write!(f, "code must be exactly 8 characters"),
            CodeError::InvalidCharacter => {
                write!(f, "code contains a character outside the alphabet")
            }
            CodeError::Rng(e) => write!(f, "rng failure: {e}"),
        }
    }
}

impl std::error::Error for CodeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            CodeError::Rng(e) => Some(e),
            _ => None,
        }
    }
}

/// Normalize user input per doc 06 §2.4:
/// uppercase; strip spaces and dashes; map `I`/`L` → `1`, `O` → `0`; the result
/// must be exactly 8 characters, every one in the alphabet — otherwise the
/// connector rejects locally before connecting. `U` is neither mapped nor in the
/// alphabet, so it is rejected. Non-ASCII is rejected.
pub fn normalize(input: &str) -> Result<[u8; CODE_LEN], CodeError> {
    let mut out = [0u8; CODE_LEN];
    let mut n = 0usize;
    for ch in input.chars() {
        let c: u8 = match ch {
            ' ' | '-' => continue,
            'i' | 'I' | 'l' | 'L' => b'1',
            'o' | 'O' => b'0',
            'a'..='z' => (ch as u8).to_ascii_uppercase(),
            'A'..='Z' | '0'..='9' => ch as u8,
            _ => return Err(CodeError::InvalidCharacter),
        };
        if n == CODE_LEN {
            return Err(CodeError::InvalidLength);
        }
        out[n] = c;
        n += 1;
    }
    if n != CODE_LEN {
        return Err(CodeError::InvalidLength);
    }
    for &c in &out {
        if !ALPHABET.contains(&c) {
            return Err(CodeError::InvalidCharacter);
        }
    }
    Ok(out)
}

/// Encode 5 bytes (40 bits) as 8 Crockford Base32 characters, most-significant
/// 5-bit group first (doc 06 §2.4).
pub fn encode(bytes: &[u8; CODE_SEED_BYTES]) -> [u8; CODE_LEN] {
    let mut v: u64 = 0;
    for &b in bytes {
        v = (v << 8) | u64::from(b);
    }
    let mut out = [b'0'; CODE_LEN];
    for (i, slot) in out.iter_mut().enumerate() {
        let shift = 35 - 5 * i as u32;
        *slot = ALPHABET[((v >> shift) & 0x1F) as usize];
    }
    out
}

/// Decode a normalized 8-character code back to its 5 seed bytes.
pub fn decode(code: &[u8; CODE_LEN]) -> Result<[u8; CODE_SEED_BYTES], CodeError> {
    let mut v: u64 = 0;
    for &c in code {
        let idx = ALPHABET
            .iter()
            .position(|&a| a == c)
            .ok_or(CodeError::InvalidCharacter)?;
        v = (v << 5) | idx as u64;
    }
    let mut out = [0u8; CODE_SEED_BYTES];
    for slot in out.iter_mut().rev() {
        *slot = (v & 0xFF) as u8;
        v >>= 8;
    }
    Ok(out)
}

/// Generate a fresh code: 5 OS-CSPRNG bytes → 8 characters (doc 06 §2.4, §1).
pub fn generate() -> Result<[u8; CODE_LEN], CodeError> {
    let mut seed = [0u8; CODE_SEED_BYTES];
    rng::fill(&mut seed)?;
    Ok(encode(&seed))
}

/// Display form: `XXXX-XXXX` (doc 06 §2.4).
pub fn display(code: &[u8; CODE_LEN]) -> String {
    format!(
        "{}-{}",
        std::str::from_utf8(&code[..4]).expect("alphabet is ASCII"),
        std::str::from_utf8(&code[4..]).expect("alphabet is ASCII")
    )
}

/// The protocol password is the 8 uppercase characters without the dash
/// (doc 06 §2.4; §5.1: "password = 8-character code ASCII"). Codes produced by
/// [`generate`]/[`normalize`] are already uppercase alphabet bytes.
pub fn password(code: &[u8; CODE_LEN]) -> [u8; CODE_LEN] {
    *code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_accepts_and_maps() {
        // Canonical, display form, lowercase, embedded spaces
        assert_eq!(normalize("K7M29QXD").unwrap(), *b"K7M29QXD");
        assert_eq!(normalize("K7M2-9QXD").unwrap(), *b"K7M29QXD");
        assert_eq!(normalize("k7m29qxd").unwrap(), *b"K7M29QXD");
        assert_eq!(normalize(" K7M2 9QXD ").unwrap(), *b"K7M29QXD");
        // I/L -> 1, O -> 0 (doc 06 §2.4)
        assert_eq!(normalize("i1l1o0q7").unwrap(), *b"111100Q7");
        assert_eq!(
            normalize("ilol ooxx".replace(' ', "").as_str()).unwrap(),
            *b"110100XX"
        );
    }

    #[test]
    fn normalize_rejects() {
        // Too short / too long after stripping
        assert_eq!(normalize("K7M29QX").unwrap_err(), CodeError::InvalidLength);
        assert_eq!(normalize("I1L1O0").unwrap_err(), CodeError::InvalidLength);
        assert_eq!(
            normalize("K7M29QXDU").unwrap_err(),
            CodeError::InvalidLength
        );
        // Invalid characters
        assert_eq!(
            normalize("K7M2#QXD").unwrap_err(),
            CodeError::InvalidCharacter
        );
        // 'U' is excluded from the alphabet and never mapped (doc 06 §2.4)
        assert_eq!(
            normalize("K7M29QXU").unwrap_err(),
            CodeError::InvalidCharacter
        );
        // Non-ASCII
        assert_eq!(
            normalize("K7M29QÉ").unwrap_err(),
            CodeError::InvalidCharacter
        );
    }

    #[test]
    fn encode_decode_roundtrip() {
        for seed in [
            [0u8; 5],
            [0xFF; 5],
            [1, 2, 3, 4, 5],
            [0xDE, 0xAD, 0xBE, 0xEF, 0x01],
        ] {
            let code = encode(&seed);
            assert!(code.iter().all(|c| ALPHABET.contains(c)));
            assert_eq!(decode(&code).unwrap(), seed);
        }
    }

    #[test]
    fn known_encoding() {
        // 5 zero bytes -> "00000000"; all-ones 40 bits -> 8 × 31 = 'Z'
        assert_eq!(std::str::from_utf8(&encode(&[0; 5])).unwrap(), "00000000");
        assert_eq!(
            std::str::from_utf8(&encode(&[0xFF; 5])).unwrap(),
            "ZZZZZZZZ"
        );
        // Top bit set: first 5-bit group = 16 -> 'G'
        assert_eq!(
            std::str::from_utf8(&encode(&[0x80, 0, 0, 0, 0])).unwrap(),
            "G0000000"
        );
    }

    #[test]
    fn decode_rejects_invalid_char() {
        let mut bad = *b"K7M29QXD";
        bad[0] = b'I'; // not in the alphabet (raw decode only; normalization maps I->1)
        assert_eq!(decode(&bad).unwrap_err(), CodeError::InvalidCharacter);
    }

    #[test]
    fn display_format() {
        assert_eq!(display(b"K7M29QXD"), "K7M2-9QXD");
    }

    #[test]
    fn generate_is_alphabet_and_distinct() {
        let a = generate().unwrap();
        let b = generate().unwrap();
        assert!(a.iter().all(|c| ALPHABET.contains(c)));
        assert_ne!(a, b); // 40-bit CSPRNG: a collision here would be a bug
    }
}

//! OS CSPRNG access.
//!
//! doc 06 §1: "Random values: generated with the OS CSPRNG (`getrandom`) at the
//! exact sizes given; never derived from time, counters, or aliases." All random
//! material in Liora (nonces, offer secrets, QR secrets, code seeds, identity
//! seeds, tickets, resume tokens, synthetic offer IDs) comes through this module.

/// Errors from OS randomness. There is no fallback: if the CSPRNG fails, the
/// operation fails closed (doc 05 §4 principles).
#[derive(Debug)]
pub struct RandError(pub std::io::Error);

// `std::io::Error` has no structural equality; compare kind + message, which is
// sufficient (and stable) for the local rejection/propagation semantics here.
impl PartialEq for RandError {
    fn eq(&self, other: &Self) -> bool {
        self.0.kind() == other.0.kind() && self.0.to_string() == other.0.to_string()
    }
}

impl Eq for RandError {}

impl std::fmt::Display for RandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "OS CSPRNG failure: {}", self.0)
    }
}

impl std::error::Error for RandError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

/// Fill `buf` with OS CSPRNG bytes (doc 06 §1).
pub fn fill(buf: &mut [u8]) -> Result<(), RandError> {
    // getrandom 0.3 returns its own error type (which does not implement
    // `std::error::Error + Send + Sync`); carry its message in an io::Error so
    // the rest of the crate has a single randomness-failure representation.
    getrandom::fill(buf).map_err(|e| RandError(std::io::Error::other(e.to_string())))
}

/// Convenience: fresh random array of `N` bytes.
pub fn bytes<const N: usize>() -> Result<[u8; N], RandError> {
    let mut out = [0u8; N];
    fill(&mut out)?;
    Ok(out)
}

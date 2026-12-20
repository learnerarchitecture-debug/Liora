//! Zeroization helpers for secret material (doc 05 §5.3; doc 06 §2.2: secrets are
//! zeroized at expiry/claim/revoke).
//!
//! The `zeroize` crate's derive-based [`SecretVec`] is the primary defense for
//! owned secrets (drop-guaranteed volatile overwrites). Raw buffers are zeroed
//! through the trait impls, which use volatile writes.

use zeroize::Zeroize;

/// Zeroize a byte slice in place (volatile writes via the `zeroize` crate).
pub fn zero_slice(b: &mut [u8]) {
    b.zeroize();
}

/// Zeroize a fixed-size secret array in place.
pub fn zero_array<const N: usize>(a: &mut [u8; N]) {
    a[..].zeroize();
}

/// Owned secret bytes that are zeroized on drop.
///
/// Use for offer secrets, QR secrets, PAKE keys/confirmations, ticket secrets,
/// resume tokens, and identity seeds. [`expose`](SecretVec::expose) borrows the
/// bytes for protocol composition; the memory is wiped when the value drops.
#[derive(Zeroize)]
#[zeroize(drop)]
pub struct SecretVec(Vec<u8>);

impl std::fmt::Debug for SecretVec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Redacted: secret bytes are never printed (doc 11 §1.2).
        f.debug_struct("SecretVec")
            .field("len", &self.0.len())
            .finish_non_exhaustive()
    }
}

impl SecretVec {
    /// Wrap owned bytes as a secret.
    pub fn new(v: Vec<u8>) -> Self {
        Self(v)
    }

    /// Copy `s` into a fresh zeroize-on-drop buffer.
    pub fn from_slice(s: &[u8]) -> Self {
        Self(s.to_vec())
    }

    /// Borrow the secret bytes (never clone into non-zeroized storage).
    pub fn expose(&self) -> &[u8] {
        &self.0
    }

    /// Length of the secret.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether the secret is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl AsRef<[u8]> for SecretVec {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_vec_exposes_and_wipes() {
        let s = SecretVec::from_slice(b"topsecret-bytes");
        assert_eq!(s.expose(), b"topsecret-bytes");
        assert_eq!(s.len(), 15); // "topsecret-bytes" is 15 bytes
        // Drop must not be observable through the value; the volatile wipe is
        // verified by the zeroize crate's own tests. Here we only assert the
        // API surface compiles and behaves.
        drop(s);
        let mut buf = [7u8; 32];
        zero_array(&mut buf);
        assert!(buf.iter().all(|&b| b == 0));
        let mut slice = [1u8, 2, 3];
        zero_slice(&mut slice);
        assert_eq!(slice, [0, 0, 0]);
    }
}

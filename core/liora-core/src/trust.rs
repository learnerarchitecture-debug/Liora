use std::path::Path;

use serde::{Deserialize, Serialize};

/// One locally trusted device (doc 05 §7.1, 06 §6.4).
///
/// Only public material is stored here — never session keys, tickets, grants,
/// or files. `id` is the hex SHA-256 of the canonical hybrid identity bundle
/// (`IdentityPublic::bundle_hash`), and `fingerprint` is a short display form.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrustEntry {
    pub id: String,
    pub alias: String,
    pub verification_phrase: String,
    pub ed25519_pub: String,
    pub mldsa65_pub: String,
    pub protocol_version: u32,
    pub paired_at_ms: u64,
    pub last_seen_ms: u64,
    pub fingerprint: String,
}

impl TrustEntry {
    /// Decode and validate the stored hybrid public identity.
    pub fn identity(&self) -> Result<liora_crypto::identity::IdentityPublic, String> {
        let ed =
            hex::decode(&self.ed25519_pub).map_err(|_| "bad trusted key encoding".to_string())?;
        let ml =
            hex::decode(&self.mldsa65_pub).map_err(|_| "bad trusted key encoding".to_string())?;
        liora_crypto::identity::IdentityPublic::from_parts(&ed, &ml)
            .map_err(|e| format!("invalid trusted key: {e}"))
    }

    /// Exact hybrid identity match (suite + both public keys).
    pub fn matches_identity(&self, identity: &liora_crypto::identity::IdentityPublic) -> bool {
        match self.identity() {
            Ok(stored) => stored.canon() == identity.canon(),
            Err(_) => false,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct StoreFile {
    version: u32,
    trusted_only: bool,
    entries: Vec<TrustEntry>,
    tag: String,
}

#[derive(Serialize)]
struct StorePayload<'a> {
    version: u32,
    trusted_only: bool,
    entries: &'a [TrustEntry],
}

/// A lightweight, immutable snapshot of the trust store used for handshake
/// lookups (avoids holding the store mutex across a network handshake).
#[derive(Clone, Debug, Default)]
pub struct TrustLookup {
    pub entries: Vec<TrustEntry>,
    /// When set, lookups fail closed (store integrity failure).
    pub warning: bool,
}

impl TrustLookup {
    /// Build a lookup snapshot from a live store.
    pub fn from_store(store: &TrustStore) -> Self {
        TrustLookup {
            entries: store.entries.clone(),
            warning: store.warning.is_some(),
        }
    }

    /// Exact hybrid identity match, fail-closed on integrity warning.
    pub fn find_identity(
        &self,
        identity: &liora_crypto::identity::IdentityPublic,
    ) -> Option<&TrustEntry> {
        if self.warning {
            return None;
        }
        self.entries.iter().find(|e| e.matches_identity(identity))
    }

    pub fn contains_identity(&self, identity: &liora_crypto::identity::IdentityPublic) -> bool {
        self.find_identity(identity).is_some()
    }
}

/// Locally persisted trust store with a keyed integrity tag.
pub struct TrustStore {
    pub entries: Vec<TrustEntry>,
    pub trusted_only: bool,
    /// Non-fatal integrity warning surfaced in Security Center. When set, the
    /// store was reset to empty and all trusted connects are blocked until the
    /// user re-pairs a device.
    pub warning: Option<String>,
    key: [u8; 32],
    key_writable: bool,
}

impl Drop for TrustStore {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.key.zeroize();
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn key_path(dir: &Path) -> std::path::PathBuf {
    dir.join("trust.key")
}

fn store_path(dir: &Path) -> std::path::PathBuf {
    dir.join("trust.json")
}

fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path)
}

fn tag_for(
    key: &[u8; 32],
    version: u32,
    trusted_only: bool,
    entries: &[TrustEntry],
) -> Result<[u8; 32], String> {
    let payload = StorePayload {
        version,
        trusted_only,
        entries,
    };
    let bytes = serde_json::to_vec(&payload).map_err(|e| format!("trust payload: {e}"))?;
    Ok(hmac_sha256(
        key,
        &[b"liora/1 trust store", bytes.as_slice()],
    ))
}

fn hmac_sha256(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts any key length");
    for p in parts {
        mac.update(p);
    }
    mac.finalize().into_bytes().into()
}

impl TrustStore {
    /// Load the trust store. Never fails: any corruption or tag mismatch
    /// yields an empty store with a `warning` (fail-closed).
    pub fn load(dir: &Path) -> Self {
        let kp = key_path(dir);
        let sp = store_path(dir);
        let key_bytes = std::fs::read(&kp).ok();
        let raw = std::fs::read_to_string(&sp).ok();

        let mut store = TrustStore {
            entries: Vec::new(),
            trusted_only: false,
            warning: None,
            key: [0u8; 32],
            key_writable: true,
        };

        match key_bytes {
            Some(k) if k.len() == 32 => {
                store.key.copy_from_slice(&k);
            }
            Some(_) => {
                store.warning = Some("Trusted-device list failed its integrity check and was reset. Re-pair devices you trust.".into());
                store.key_writable = false;
                return store;
            }
            None => {
                // No key yet: a fresh store or a tampered/deleted key.
                if raw.is_some() {
                    store.warning = Some("Trusted-device list failed its integrity check and was reset. Re-pair devices you trust.".into());
                    store.key_writable = false;
                    return store;
                }
                match liora_crypto::rng::bytes::<32>() {
                    Ok(k) => {
                        if atomic_write(&kp, &k).is_err() {
                            store.key_writable = false;
                        }
                        store.key = k;
                    }
                    Err(_) => {
                        store.key_writable = false;
                        store.warning = Some("Trusted-device storage is unavailable.".into());
                    }
                }
                return store;
            }
        }

        let Some(raw) = raw else {
            return store;
        };
        let parsed: Result<StoreFile, _> = serde_json::from_str(&raw);
        let Ok(file) = parsed else {
            store.reset_after_corruption();
            return store;
        };
        if file.version != 1 || file.entries.len() > 256 {
            store.reset_after_corruption();
            return store;
        }
        let expected = tag_for(&store.key, file.version, file.trusted_only, &file.entries);
        let tag_ok = match (expected, hex::decode(&file.tag)) {
            (Ok(exp), Ok(got)) => {
                use subtle::ConstantTimeEq;
                got.len() == 32 && bool::from(got.ct_eq(&exp))
            }
            _ => false,
        };
        if !tag_ok {
            store.reset_after_corruption();
            return store;
        }
        // Validate every stored public key; a malformed entry is treated as
        // tampering and fails closed.
        if file.entries.iter().any(|e| e.identity().is_err()) {
            store.reset_after_corruption();
            return store;
        }
        store.entries = file.entries;
        store.trusted_only = file.trusted_only;
        store
    }

    fn reset_after_corruption(&mut self) {
        self.entries.clear();
        self.trusted_only = false;
        self.warning = Some("Trusted-device list failed its integrity check and was reset. Re-pair devices you trust.".into());
    }

    /// Save to `dir` (`<dir>/trust.json`). Returns an error when the store is
    /// not writable (fail-closed key initialisation failed).
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        if !self.key_writable {
            return Err("Trusted-device storage is unavailable.".into());
        }
        let version = 1u32;
        let tag = tag_for(&self.key, version, self.trusted_only, &self.entries)?;
        let file = StoreFile {
            version,
            trusted_only: self.trusted_only,
            entries: self.entries.clone(),
            tag: hex::encode(tag),
        };
        let bytes = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
        atomic_write(&store_path(dir), &bytes).map_err(|e| format!("trust store write: {e}"))
    }

    pub fn find_identity(
        &self,
        identity: &liora_crypto::identity::IdentityPublic,
    ) -> Option<&TrustEntry> {
        if self.warning.is_some() {
            return None;
        }
        self.entries.iter().find(|e| e.matches_identity(identity))
    }

    pub fn find_id(&self, id: &str) -> Option<&TrustEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    pub fn contains_identity(&self, identity: &liora_crypto::identity::IdentityPublic) -> bool {
        self.find_identity(identity).is_some()
    }

    /// Build an entry from an authenticated peer identity (explicit opt-in).
    pub fn entry_from_identity(
        identity: &liora_crypto::identity::IdentityPublic,
        alias: &str,
        phrase: &str,
        protocol_version: u32,
    ) -> TrustEntry {
        let hash = identity.bundle_hash();
        let clean_alias: String = alias
            .chars()
            .filter(|c| !c.is_control())
            .take(48)
            .collect::<String>()
            .trim()
            .to_string();
        let fingerprint = hash[..8]
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" ");
        TrustEntry {
            id: hex::encode(hash),
            alias: if clean_alias.is_empty() {
                "Trusted device".into()
            } else {
                clean_alias
            },
            verification_phrase: phrase.to_string(),
            ed25519_pub: hex::encode(identity.ed25519_pub),
            mldsa65_pub: hex::encode(identity.mldsa65_pub),
            protocol_version,
            paired_at_ms: now_ms(),
            last_seen_ms: now_ms(),
            fingerprint,
        }
    }

    /// Add or refresh an entry. Existing entries keep their first-trusted date.
    pub fn add(&mut self, mut entry: TrustEntry) -> bool {
        // An explicit trust opt-in after re-pairing clears a tamper warning.
        if self.warning.take().is_some() {
            self.entries.clear();
        }
        if let Some(existing) = self.entries.iter_mut().find(|e| e.id == entry.id) {
            existing.alias = entry.alias;
            existing.verification_phrase = entry.verification_phrase;
            existing.last_seen_ms = entry.last_seen_ms;
            existing.protocol_version = entry.protocol_version;
            return false;
        }
        if self.entries.len() >= 256 {
            return false;
        }
        entry.last_seen_ms = now_ms();
        self.entries.push(entry);
        true
    }

    pub fn forget(&mut self, id: &str) -> Option<TrustEntry> {
        let pos = self.entries.iter().position(|e| e.id == id)?;
        Some(self.entries.remove(pos))
    }

    pub fn touch_seen(&mut self, id: &str) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
            e.last_seen_ms = now_ms();
        }
    }

    /// Record a failed integrity check observed at runtime.
    pub fn mark_warning(&mut self, warning: &str) {
        self.warning = Some(warning.to_string());
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!(
            "liora-trust-{tag}-{}-{}",
            std::process::id(),
            now_ms()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn identity(seed: u8) -> liora_crypto::identity::IdentityPublic {
        let ed = [seed; 32];
        let ml = [seed.wrapping_mul(3); 32];
        liora_crypto::identity::IdentitySecrets::from_seeds(&ed, &ml).public()
    }

    #[test]
    fn store_round_trips_and_verifies_tag() {
        let dir = temp_dir("roundtrip");
        let mut store = TrustStore::load(&dir);
        assert!(store.warning.is_none());
        let id = identity(7);
        let entry = TrustStore::entry_from_identity(&id, " Quiet Phone ", "amber fox ...", 1);
        assert!(store.add(entry));
        store.trusted_only = true;
        store.save(&dir).unwrap();

        let loaded = TrustStore::load(&dir);
        assert!(loaded.warning.is_none());
        assert_eq!(loaded.entries.len(), 1);
        assert!(loaded.trusted_only);
        assert!(loaded.find_identity(&id).is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn tampered_entries_fail_closed_with_warning() {
        let dir = temp_dir("tamper");
        let mut store = TrustStore::load(&dir);
        let id = identity(9);
        store.add(TrustStore::entry_from_identity(&id, "Phone", "phrase", 1));
        store.save(&dir).unwrap();

        // Tamper with the alias without updating the tag.
        let path = dir.join("trust.json");
        let raw = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, raw.replace("Phone", "Evil")).unwrap();

        let loaded = TrustStore::load(&dir);
        assert!(loaded.entries.is_empty());
        assert!(loaded.warning.is_some());
        assert!(!loaded.contains_identity(&id));
        // Fail-closed: no trusted connect matches until a device is re-paired.
        assert!(loaded.find_identity(&id).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn deleted_key_with_existing_store_fails_closed() {
        let dir = temp_dir("nokey");
        let mut store = TrustStore::load(&dir);
        let id = identity(3);
        store.add(TrustStore::entry_from_identity(&id, "Laptop", "phrase", 1));
        store.save(&dir).unwrap();
        std::fs::remove_file(dir.join("trust.key")).unwrap();
        let loaded = TrustStore::load(&dir);
        assert!(loaded.entries.is_empty());
        assert!(loaded.warning.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn forgetting_removes_entry() {
        let dir = temp_dir("forget");
        let mut store = TrustStore::load(&dir);
        let id = identity(5);
        let e = TrustStore::entry_from_identity(&id, "Laptop", "phrase", 1);
        let eid = e.id.clone();
        store.add(e);
        assert!(store.forget(&eid).is_some());
        assert!(store.entries.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}

//! Manifest structural validation and streaming assembly.
//!
//! Normative sources: doc 06 §7.2 (manifest exchange limits) and doc 08 §5.1
//! (structural validation — rejections are `INVALID_MANIFEST`, never "fixed" names).
//!
//! Rules enforced here are structural only. Lexical sanitization of components
//! (doc 08 §5.2), classification, destination planning, and the dangerous-content
//! gate live in `liora-storage`; stateful session handling lives in `liora-core`.
//!
//! Error strings contain field names and counts only — never path contents, so
//! they cannot leak user data into logs (doc 11 §1.2).

use crate::error::ProtoError;
use crate::framing::PART_SIZE;
use crate::msg;

/// Maximum manifest entries (files + directories) (doc 06 §1.2, §7.2).
pub const MAX_MANIFEST_ENTRIES: u32 = 10_000;

/// Maximum aggregate encoded manifest bytes (doc 06 §1.2 `MAX_MANIFEST_BYTES`, §7.2).
pub const MAX_MANIFEST_BYTES: u64 = 4_194_304;

/// Maximum encoded size of a single `ManifestChunk` envelope (doc 06 §7.2: 64 KiB).
pub const MAX_CHUNK_ENVELOPE: u32 = 64 * 1024;

/// Maximum `relative_path` byte length (doc 08 §5.1).
pub const MAX_PATH_BYTES: usize = 1_024;

/// Maximum path components (doc 08 §5.1).
pub const MAX_PATH_COMPONENTS: usize = 32;

/// Maximum single component length in UTF-8 bytes (doc 08 §5.1).
pub const MAX_COMPONENT_BYTES: usize = 255;

/// Maximum `declared_mime` byte length (doc 08 §5.1).
pub const MAX_DECLARED_MIME_BYTES: usize = 127;

/// Entry `kind` values (doc 06 §4.3 `ManifestEntry.kind`).
pub const KIND_FILE: u32 = 1;
/// Entry `kind` value: directory.
pub const KIND_DIR: u32 = 2;

/// Validate a `ManifestBegin` header (doc 06 §7.2).
///
/// Checks: `1 <= total_entries <= 10_000`; `total_files + total_dirs ==
/// total_entries` (overflow-checked); `part_size == PART_SIZE`.
pub fn validate_begin(begin: &msg::ManifestBegin) -> Result<(), ProtoError> {
    if begin.total_entries < 1 || begin.total_entries > MAX_MANIFEST_ENTRIES {
        return Err(ProtoError::ManifestLimit(format!(
            "total_entries {} outside 1..={}",
            begin.total_entries, MAX_MANIFEST_ENTRIES
        )));
    }
    let sum = u64::from(begin.total_files)
        .checked_add(u64::from(begin.total_dirs))
        .ok_or_else(|| ProtoError::ManifestLimit("file+dir count overflow".into()))?;
    if sum != u64::from(begin.total_entries) {
        return Err(ProtoError::ManifestLimit(format!(
            "total_files ({}) + total_dirs ({}) != total_entries ({})",
            begin.total_files, begin.total_dirs, begin.total_entries
        )));
    }
    if begin.part_size != PART_SIZE {
        return Err(ProtoError::ManifestLimit(format!(
            "part_size {} != {PART_SIZE}",
            begin.part_size
        )));
    }
    Ok(())
}

/// Validate a single `ManifestEntry` against its expected contiguous index and
/// the running file-size sum (doc 06 §7.2, doc 08 §5.1).
///
/// `size_sum` is the overflow-checked sum of file sizes of all preceding entries.
/// Returns the updated running sum. `declared_category` / `declared_mime` /
/// `declared_flags` are advisory: only the MIME length limit is structural;
/// `declared_flags` is never grounds for rejection (unknown bits are treated as
/// disclosed danger at preflight in `liora-storage`, doc 08 §4.1).
pub fn validate_entry(
    entry: &msg::ManifestEntry,
    expected_index: u32,
    size_sum: u64,
) -> Result<u64, ProtoError> {
    if entry.index != expected_index {
        return Err(ProtoError::ManifestLimit(format!(
            "entry index {} breaks contiguity (expected {})",
            entry.index, expected_index
        )));
    }
    validate_relative_path(&entry.relative_path)?;
    if entry.declared_mime.len() > MAX_DECLARED_MIME_BYTES {
        return Err(ProtoError::ManifestLimit(format!(
            "entry {}: declared_mime {} bytes > {MAX_DECLARED_MIME_BYTES}",
            entry.index,
            entry.declared_mime.len()
        )));
    }
    match entry.kind {
        KIND_FILE => {
            // ceil(size / PART_SIZE) without overflow; empty files have 0 parts.
            let expected_parts = if entry.size % u64::from(PART_SIZE) == 0 {
                entry.size / u64::from(PART_SIZE)
            } else {
                entry.size / u64::from(PART_SIZE) + 1
            };
            if entry.part_count != expected_parts {
                return Err(ProtoError::ManifestLimit(format!(
                    "entry {}: part_count {} != ceil(size/{PART_SIZE}) = {expected_parts}",
                    entry.index, entry.part_count
                )));
            }
            size_sum
                .checked_add(entry.size)
                .ok_or_else(|| ProtoError::ManifestLimit("file size sum overflow".into()))
        }
        KIND_DIR => {
            if entry.size != 0 || entry.part_count != 0 {
                return Err(ProtoError::ManifestLimit(format!(
                    "entry {}: directory must have size=0 and part_count=0",
                    entry.index
                )));
            }
            Ok(size_sum)
        }
        other => Err(ProtoError::ManifestLimit(format!(
            "entry {}: kind {other} not file(1)/directory(2)",
            entry.index
        ))),
    }
}

/// Structural validation of `relative_path` (doc 08 §5.1).
///
/// Rejects (never repairs): empty or >1,024-byte paths; NUL bytes; more than 32
/// components; empty components (which also covers leading/trailing separators,
/// doubled separators, UNC leading `\\`, and absolute `/` paths); components of
/// `.` or `..`; components >255 UTF-8 bytes; and any component starting with a
/// drive-prefix pattern (`[A-Za-z]:`, e.g. `C:x` — Windows would parse it as a
/// drive reference). `\` is treated as a separator for safety. Paths are UTF-8
/// by type (prost `string`); they are never percent-decoded.
pub fn validate_relative_path(path: &str) -> Result<(), ProtoError> {
    let bytes = path.as_bytes();
    if bytes.is_empty() {
        return Err(ProtoError::ManifestLimit("empty relative_path".into()));
    }
    if bytes.len() > MAX_PATH_BYTES {
        return Err(ProtoError::ManifestLimit(format!(
            "relative_path {} bytes > {MAX_PATH_BYTES}",
            bytes.len()
        )));
    }
    if bytes.contains(&0) {
        return Err(ProtoError::ManifestLimit(
            "relative_path contains NUL".into(),
        ));
    }
    let components: Vec<&str> = path.split(['/', '\\']).collect();
    if components.len() > MAX_PATH_COMPONENTS {
        return Err(ProtoError::ManifestLimit(format!(
            "relative_path has {} components > {MAX_PATH_COMPONENTS}",
            components.len()
        )));
    }
    for (i, c) in components.iter().enumerate() {
        let cb = c.as_bytes();
        if cb.is_empty() {
            // Covers leading/trailing separators, doubled separators, UNC `\\`,
            // and absolute `/...` paths (empty first component).
            return Err(ProtoError::ManifestLimit(format!(
                "relative_path component {i} is empty (separator/UNC/absolute path)"
            )));
        }
        if cb.len() > MAX_COMPONENT_BYTES {
            return Err(ProtoError::ManifestLimit(format!(
                "relative_path component {i} is {} bytes > {MAX_COMPONENT_BYTES}",
                cb.len()
            )));
        }
        if *c == "." || *c == ".." {
            return Err(ProtoError::ManifestLimit(format!(
                "relative_path component {i} is a dot component"
            )));
        }
        if cb.len() >= 2 && cb[1] == b':' && cb[0].is_ascii_alphabetic() {
            // Drive-prefix pattern `[A-Za-z]:` at the start of any component
            // (Windows would parse `C:x` as a drive reference). Structural
            // rejection per doc 08 §5.1, not a name to fix.
            return Err(ProtoError::ManifestLimit(format!(
                "relative_path component {i} starts with a drive prefix"
            )));
        }
    }
    Ok(())
}

/// A fully validated manifest (doc 06 §7.2, doc 08 §5.1).
#[derive(Clone, Debug)]
pub struct ValidatedManifest {
    begin: msg::ManifestBegin,
    entries: Vec<msg::ManifestEntry>,
    total_bytes: u64,
}

impl ValidatedManifest {
    /// The validated `ManifestBegin` header.
    pub fn begin(&self) -> &msg::ManifestBegin {
        &self.begin
    }
    /// All entries in index order (contiguous `0..total_entries-1`).
    pub fn entries(&self) -> &[msg::ManifestEntry] {
        &self.entries
    }
    /// Validated `total_bytes` (sum of file sizes, overflow-checked).
    pub fn total_bytes(&self) -> u64 {
        self.total_bytes
    }
    /// Iterate file entries only (`kind == 1`).
    pub fn files(&self) -> impl Iterator<Item = &msg::ManifestEntry> {
        self.entries.iter().filter(|e| e.kind == KIND_FILE)
    }
    /// Iterate directory entries only (`kind == 2`).
    pub fn dirs(&self) -> impl Iterator<Item = &msg::ManifestEntry> {
        self.entries.iter().filter(|e| e.kind == KIND_DIR)
    }
}

/// Streaming accumulator for `ManifestBegin` + `ManifestChunk` messages.
///
/// Enforces doc 06 §7.2: chunks contain ≥1 entry; each chunk envelope ≤64 KiB;
/// aggregate encoded bytes ≤4 MiB; indexes contiguous `0..N-1` with no duplicates;
/// decoded entry count equals `total_entries`; file-size sum equals `total_bytes`.
/// Any violation rejects the manifest with `INVALID_MANIFEST` (mapped by
/// `liora-core`); nothing is written to disk before the receiver Accept
/// (doc 06 §7.2 last bullet), so rejection here is side-effect free.
#[derive(Debug)]
pub struct ManifestAssembler {
    begin: msg::ManifestBegin,
    entries: Vec<msg::ManifestEntry>,
    encoded_total: u64,
    size_sum: u64,
}

impl ManifestAssembler {
    /// Create an assembler from a validated-or-not `ManifestBegin`; the header is
    /// validated immediately (doc 06 §7.2).
    pub fn new(begin: &msg::ManifestBegin) -> Result<Self, ProtoError> {
        validate_begin(begin)?;
        Ok(ManifestAssembler {
            begin: *begin,
            entries: Vec::new(),
            encoded_total: 0,
            size_sum: 0,
        })
    }

    /// Append one `ManifestChunk`.
    ///
    /// `encoded_envelope_len` is the encoded size of the control envelope that
    /// carried this chunk (from the framing layer), used for the 64 KiB per-chunk
    /// bound; the running aggregate is checked against 4 MiB.
    pub fn push_chunk(
        &mut self,
        chunk: &msg::ManifestChunk,
        encoded_envelope_len: u32,
    ) -> Result<(), ProtoError> {
        if chunk.entries.is_empty() {
            return Err(ProtoError::ManifestLimit(
                "ManifestChunk contained no entries".into(),
            ));
        }
        if encoded_envelope_len > MAX_CHUNK_ENVELOPE {
            return Err(ProtoError::ManifestLimit(format!(
                "chunk envelope {encoded_envelope_len} bytes > {MAX_CHUNK_ENVELOPE}"
            )));
        }
        self.encoded_total = self
            .encoded_total
            .checked_add(u64::from(encoded_envelope_len))
            .ok_or_else(|| ProtoError::ManifestLimit("encoded manifest total overflow".into()))?;
        if self.encoded_total > MAX_MANIFEST_BYTES {
            return Err(ProtoError::ManifestLimit(format!(
                "aggregate encoded manifest {} bytes > {MAX_MANIFEST_BYTES}",
                self.encoded_total
            )));
        }
        for entry in &chunk.entries {
            let expected = self.entries.len() as u32;
            self.size_sum = validate_entry(entry, expected, self.size_sum)?;
            self.entries.push(entry.clone());
        }
        Ok(())
    }

    /// Finalize: require the decoded entry count to equal `total_entries` and the
    /// file-size sum to equal `total_bytes` (doc 06 §7.2).
    pub fn finish(self) -> Result<ValidatedManifest, ProtoError> {
        if (self.entries.len() as u32) != self.begin.total_entries {
            return Err(ProtoError::ManifestLimit(format!(
                "decoded {} entries != total_entries {}",
                self.entries.len(),
                self.begin.total_entries
            )));
        }
        if self.size_sum != self.begin.total_bytes {
            return Err(ProtoError::ManifestLimit(format!(
                "sum of file sizes {0} != total_bytes {1}",
                self.size_sum, self.begin.total_bytes
            )));
        }
        Ok(ValidatedManifest {
            begin: self.begin,
            entries: self.entries,
            total_bytes: self.size_sum,
        })
    }

    /// Number of entries decoded so far.
    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    /// Whether `total_entries` have been decoded (more chunks must be rejected or
    /// ignored per session state; `liora-core` owns that policy).
    pub fn is_complete(&self) -> bool {
        (self.entries.len() as u32) == self.begin.total_entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framing::PART_SIZE;

    fn begin(entries: u32, files: u32, dirs: u32, total_bytes: u64) -> msg::ManifestBegin {
        msg::ManifestBegin {
            total_entries: entries,
            total_files: files,
            total_dirs: dirs,
            total_bytes,
            part_size: PART_SIZE,
            capabilities: 3,
        }
    }

    fn file_entry(index: u32, path: &str, size: u64) -> msg::ManifestEntry {
        let part_count = if size % u64::from(PART_SIZE) == 0 {
            size / u64::from(PART_SIZE)
        } else {
            size / u64::from(PART_SIZE) + 1
        };
        msg::ManifestEntry {
            index,
            kind: KIND_FILE,
            relative_path: path.to_string(),
            size,
            part_count,
            declared_category: 0,
            declared_mime: String::new(),
            declared_flags: 0,
        }
    }

    fn dir_entry(index: u32, path: &str) -> msg::ManifestEntry {
        msg::ManifestEntry {
            index,
            kind: KIND_DIR,
            relative_path: path.to_string(),
            size: 0,
            part_count: 0,
            declared_category: 0,
            declared_mime: String::new(),
            declared_flags: 0,
        }
    }

    fn chunk(entries: Vec<msg::ManifestEntry>) -> msg::ManifestChunk {
        msg::ManifestChunk { entries }
    }

    #[test]
    fn valid_minimal_manifest() {
        let b = begin(2, 1, 1, 100);
        let mut a = ManifestAssembler::new(&b).expect("valid begin");
        a.push_chunk(
            &chunk(vec![dir_entry(0, "Trip"), file_entry(1, "Trip/a.jpg", 100)]),
            100,
        )
        .expect("chunk ok");
        let m = a.finish().expect("finish");
        assert_eq!(m.entries().len(), 2);
        assert_eq!(m.total_bytes(), 100);
        assert_eq!(m.files().count(), 1);
        assert_eq!(m.dirs().count(), 1);
    }

    #[test]
    fn begin_rejects_bad_counts_and_part_size() {
        assert!(ManifestAssembler::new(&begin(0, 0, 0, 0)).is_err());
        assert!(ManifestAssembler::new(&begin(10_001, 10_001, 0, 0)).is_err());
        assert!(ManifestAssembler::new(&begin(2, 2, 1, 0)).is_err()); // files+dirs (3) != entries (2)
        let mut bad = begin(1, 1, 0, 0);
        bad.part_size = 1_000_000;
        assert!(ManifestAssembler::new(&bad).is_err());
    }

    #[test]
    fn index_gaps_and_duplicates_rejected() {
        let b = begin(3, 3, 0, 30);
        let mut a = ManifestAssembler::new(&b).unwrap();
        // gap: 0 then 2
        assert!(
            a.push_chunk(
                &chunk(vec![file_entry(0, "a", 10), file_entry(2, "c", 10)]),
                50
            )
            .is_err()
        );
        let mut a2 = ManifestAssembler::new(&b).unwrap();
        a2.push_chunk(&chunk(vec![file_entry(0, "a", 10)]), 50)
            .unwrap();
        // duplicate: 0 again
        assert!(
            a2.push_chunk(&chunk(vec![file_entry(0, "a2", 10)]), 50)
                .is_err()
        );
    }

    #[test]
    fn path_structural_rejections() {
        // Each of these must be rejected structurally (doc 08 §5.1).
        let too_long = "a".repeat(1_025); // > 1,024 bytes
        let long_component = format!("{}/{}", "a".repeat(256), "b"); // component > 255 bytes
        for bad in [
            "",                  // empty
            "/",                 // absolute / leading separator
            "\\\\server\\share", // UNC / leading backslash
            "a/",                // trailing separator
            "a//b",              // doubled separator (empty component)
            "./a",               // dot component
            "../a",              // dot-dot component
            "C:x",               // drive prefix component
            "x\\",               // trailing backslash separator
            too_long.as_str(),
            long_component.as_str(),
        ] {
            assert!(
                validate_relative_path(bad).is_err(),
                "expected rejection for {bad:?}"
            );
        }
        // 33 components rejected; 32 accepted
        let mut comps = Vec::new();
        for i in 0..33 {
            comps.push(format!("d{i}"));
        }
        assert!(validate_relative_path(&comps.join("/")).is_err());
        comps.pop();
        assert!(validate_relative_path(&comps.join("/")).is_ok());
        // NUL byte rejected
        assert!(validate_relative_path("a\0b").is_err());
        // valid paths accepted
        assert!(validate_relative_path("a.jpg").is_ok());
        assert!(validate_relative_path("Trip 2026/raw/clip.mp4").is_ok());
        assert!(validate_relative_path("a\\b").is_ok()); // backslash treated as separator
    }

    #[test]
    fn part_count_math() {
        // empty file: 0 parts
        let mut e = file_entry(0, "empty", 0);
        assert!(validate_entry(&e, 0, 0).is_ok());
        // exact multiple
        e = file_entry(0, "exact", u64::from(PART_SIZE));
        assert_eq!(e.part_count, 1);
        assert!(validate_entry(&e, 0, 0).is_ok());
        // one byte over
        e = file_entry(0, "over", u64::from(PART_SIZE) + 1);
        assert_eq!(e.part_count, 2);
        assert!(validate_entry(&e, 0, 0).is_ok());
        // wrong part_count rejected
        let mut bad = file_entry(0, "bad", u64::from(PART_SIZE) + 1);
        bad.part_count = 1;
        assert!(validate_entry(&bad, 0, 0).is_err());
        // huge size does not overflow the ceil computation
        e = file_entry(0, "huge", u64::MAX);
        assert_eq!(e.part_count, u64::MAX / u64::from(PART_SIZE) + 1);
        assert!(validate_entry(&e, 0, 0).is_ok());
    }

    #[test]
    fn directory_must_be_empty() {
        let mut d = dir_entry(0, "dir");
        assert!(validate_entry(&d, 0, 0).is_ok());
        d.size = 5;
        assert!(validate_entry(&d, 0, 0).is_err());
    }

    #[test]
    fn declared_fields_are_advisory() {
        // declared_mime > 127 bytes rejected; 127 accepted
        let mut e = file_entry(0, "a", 10);
        e.declared_mime = "x".repeat(128);
        assert!(validate_entry(&e, 0, 0).is_err());
        e.declared_mime = "x".repeat(127);
        assert!(validate_entry(&e, 0, 0).is_ok());
        // declared_flags any value accepted (unknown bits handled at preflight)
        e.declared_flags = u32::MAX;
        e.declared_category = u32::MAX;
        assert!(validate_entry(&e, 0, 0).is_ok());
    }

    #[test]
    fn size_sum_must_match_total_bytes() {
        let b = begin(2, 2, 0, 999); // lie about total
        let mut a = ManifestAssembler::new(&b).unwrap();
        a.push_chunk(
            &chunk(vec![file_entry(0, "a", 10), file_entry(1, "b", 20)]),
            50,
        )
        .unwrap();
        assert!(a.finish().is_err());
    }

    #[test]
    fn size_sum_overflow_rejected() {
        let b = begin(2, 2, 0, u64::MAX);
        let mut a = ManifestAssembler::new(&b).unwrap();
        // two huge files: sum must not wrap
        let e1 = file_entry(0, "a", u64::MAX / 2);
        let e2 = file_entry(1, "b", u64::MAX);
        let r = a.push_chunk(&chunk(vec![e1, e2]), 50);
        assert!(r.is_err());
    }

    #[test]
    fn chunk_envelope_bounds() {
        let b = begin(1, 1, 0, 10);
        let mut a = ManifestAssembler::new(&b).unwrap();
        // empty chunk rejected (doc 06 §7.2)
        assert!(a.push_chunk(&chunk(vec![]), 50).is_err());
        // oversized single-chunk envelope rejected (> 64 KiB)
        assert!(
            a.push_chunk(&chunk(vec![file_entry(0, "a", 10)]), MAX_CHUNK_ENVELOPE + 1)
                .is_err()
        );
    }

    #[test]
    fn aggregate_encoded_bound() {
        // 64 KiB per chunk; aggregate must stay <= 4 MiB (doc 06 §1.2, §7.2).
        let b = begin(100, 100, 0, 0);
        let mut a = ManifestAssembler::new(&b).unwrap();
        for i in 0..64 {
            // 64 * 65_536 == 4 MiB exactly: still allowed
            a.push_chunk(&chunk(vec![file_entry(i, "a", 10)]), MAX_CHUNK_ENVELOPE)
                .unwrap_or_else(|e| panic!("push {i} should succeed: {e}"));
        }
        // one more chunk crosses 4 MiB -> rejected
        assert!(
            a.push_chunk(&chunk(vec![file_entry(64, "a", 10)]), MAX_CHUNK_ENVELOPE)
                .is_err()
        );
    }

    #[test]
    fn incomplete_manifest_rejected() {
        let b = begin(3, 3, 0, 30);
        // finish without pushing anything
        assert!(matches!(
            ManifestAssembler::new(&b).unwrap().finish(),
            Err(ProtoError::ManifestLimit(_))
        ));
    }
}

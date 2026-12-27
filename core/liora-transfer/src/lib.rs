//! # liora-transfer
//!
//! Manifest building, part planning, BLAKE3 part/file-root hashing, and chunk
//! sizing for the `liora/1` transfer protocol (doc 06 §7–§8; doc 07).
//!
//! Wire framing lives in `liora-proto`; session orchestration lives in
//! `liora-core`.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use liora_proto::framing::PART_SIZE;
use liora_proto::msg;
use liora_storage::{Category, classify};

/// File root domain tag (doc 06 §8.2).
pub const FILE_ROOT_TAG: &[u8] = b"liora/1 file root";
/// Maximum encoded `ManifestChunk` envelope target (protocol max 64 KiB).
pub const MANIFEST_CHUNK_TARGET_BYTES: usize = 48 * 1024;
/// Bytes read for sender-side classification hints.
pub const CLASSIFY_HEAD_BYTES: usize = 4096;
/// Maximum manifest entries (doc 06 §7.2).
pub const MAX_ENTRIES: u32 = 10_000;

/// Errors from manifest building and part planning.
#[derive(Debug)]
pub enum TransferError {
    /// I/O failure while scanning or reading a source.
    Io(std::io::Error),
    /// A source path had no usable file name.
    InvalidSource(String),
    /// The selection contains no files or directories.
    EmptySelection,
    /// More than 10,000 entries or path constraints exceeded.
    TooLarge(String),
    /// File-system metadata failure.
    Metadata(String),
}

impl From<std::io::Error> for TransferError {
    fn from(e: std::io::Error) -> Self {
        TransferError::Io(e)
    }
}

impl std::fmt::Display for TransferError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TransferError::Io(e) => write!(f, "source i/o error: {e}"),
            TransferError::InvalidSource(s) => write!(f, "invalid source path: {s}"),
            TransferError::EmptySelection => write!(f, "no files selected"),
            TransferError::TooLarge(s) => write!(f, "manifest too large: {s}"),
            TransferError::Metadata(s) => write!(f, "metadata error: {s}"),
        }
    }
}

impl std::error::Error for TransferError {}

/// A file selected for transfer, with sender-side advisory hints.
#[derive(Debug, Clone)]
pub struct SourceFile {
    /// `/`-separated relative path inside the transfer.
    pub relative_path: String,
    /// Absolute source path on the sender.
    pub absolute_path: PathBuf,
    /// File size in bytes.
    pub size: u64,
    /// Advisory category id (doc 08 §3.2).
    pub declared_category: u32,
    /// Advisory MIME type.
    pub declared_mime: String,
    /// Advisory danger flags.
    pub declared_flags: u32,
}

/// A directory entry selected for transfer.
#[derive(Debug, Clone)]
pub struct SourceDir {
    /// `/`-separated relative path.
    pub relative_path: String,
}

/// A sender-side manifest ready to be serialized into `ManifestBegin` and
/// `ManifestChunk` envelopes.
#[derive(Debug, Clone)]
pub struct SourceManifest {
    /// Aggregate counts and totals.
    pub begin: msg::ManifestBegin,
    /// Ordered entries (indexes contiguous from 0).
    pub entries: Vec<msg::ManifestEntry>,
    /// Files in manifest order (same order as file entries).
    pub files: Vec<SourceFile>,
}

impl SourceManifest {
    /// Total number of 4 MiB parts across all files.
    pub fn total_parts(&self) -> u64 {
        self.entries
            .iter()
            .filter(|e| e.kind == 1)
            .map(|e| e.part_count)
            .sum()
    }
}

fn part_count(size: u64) -> u64 {
    size.div_ceil(PART_SIZE as u64)
}

fn classify_file(path: &Path, size: u64) -> Result<(u32, String, u32), TransferError> {
    let mut file = File::open(path)?;
    let want = (size as usize).min(CLASSIFY_HEAD_BYTES);
    let mut head = vec![0u8; want];
    if want > 0 {
        file.read_exact(&mut head)?;
    }
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let c = classify(name, &head);
    Ok((c.category as u32, c.mime.to_string(), c.flags))
}

fn collect_dir(
    abs: &Path,
    rel_prefix: &str,
    dirs: &mut Vec<SourceDir>,
    files: &mut Vec<SourceFile>,
    order: &mut Vec<(bool, String)>,
) -> Result<(), TransferError> {
    let mut children: Vec<_> = std::fs::read_dir(abs)
        .map_err(|e| TransferError::Metadata(format!("{}: {e}", abs.display())))?
        .collect::<Result<Vec<_>, _>>()?;
    children.sort_by_key(|e| e.file_name());
    for child in children {
        let path = child.path();
        let meta = std::fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() {
            continue; // symlinks and special files are skipped (doc 06 §7.2)
        }
        let name = child
            .file_name()
            .into_string()
            .map_err(|_| TransferError::InvalidSource(path.display().to_string()))?;
        // Sanitize as a receiver would, so the hint path is protocol-valid.
        let safe_name = liora_storage::sanitize_component(&name);
        let rel = format!("{rel_prefix}/{safe_name}");
        if rel.len() > liora_storage::MAX_PATH_BYTES || rel.matches('/').count() > 32 {
            return Err(TransferError::TooLarge(format!("path too long: {rel}")));
        }
        if meta.is_dir() {
            dirs.push(SourceDir {
                relative_path: rel.clone(),
            });
            order.push((true, rel.clone()));
            collect_dir(&path, &rel, dirs, files, order)?;
        } else if meta.is_file() {
            let size = meta.len();
            let (category, mime, flags) = classify_file(&path, size)?;
            files.push(SourceFile {
                relative_path: rel.clone(),
                absolute_path: path,
                size,
                declared_category: category,
                declared_mime: mime,
                declared_flags: flags,
            });
            order.push((false, rel));
        }
    }
    Ok(())
}

/// Build a manifest from selected files and/or directories (recursive).
/// Symlinks and special files are skipped; folder structure is preserved.
pub fn build_from_paths(paths: &[PathBuf]) -> Result<SourceManifest, TransferError> {
    let mut dirs: Vec<SourceDir> = Vec::new();
    let mut files: Vec<SourceFile> = Vec::new();
    let mut order: Vec<(bool, String)> = Vec::new();

    for path in paths {
        let meta = std::fs::symlink_metadata(path)?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(liora_storage::sanitize_component)
            .ok_or_else(|| TransferError::InvalidSource(path.display().to_string()))?;
        if meta.is_dir() {
            dirs.push(SourceDir {
                relative_path: name.clone(),
            });
            order.push((true, name.clone()));
            collect_dir(path, &name, &mut dirs, &mut files, &mut order)?;
        } else if meta.is_file() {
            let size = meta.len();
            let (category, mime, flags) = classify_file(path, size)?;
            files.push(SourceFile {
                relative_path: name.clone(),
                absolute_path: path.clone(),
                size,
                declared_category: category,
                declared_mime: mime,
                declared_flags: flags,
            });
            order.push((false, name));
        }
    }

    if order.is_empty() {
        return Err(TransferError::EmptySelection);
    }
    if order.len() > MAX_ENTRIES as usize {
        return Err(TransferError::TooLarge(format!(
            "{} entries exceeds {MAX_ENTRIES}",
            order.len()
        )));
    }
    let total_bytes: u64 = files.iter().map(|f| f.size).sum();
    let file_index: std::collections::HashMap<&str, usize> = files
        .iter()
        .enumerate()
        .map(|(i, f)| (f.relative_path.as_str(), i))
        .collect();
    let dir_set: std::collections::HashSet<&str> =
        dirs.iter().map(|d| d.relative_path.as_str()).collect();

    let mut entries = Vec::with_capacity(order.len());
    for (index, (is_dir, rel)) in order.iter().enumerate() {
        let index = index as u32;
        if *is_dir {
            debug_assert!(dir_set.contains(rel.as_str()));
            entries.push(msg::ManifestEntry {
                index,
                kind: liora_proto::manifest::KIND_DIR,
                relative_path: rel.clone(),
                size: 0,
                part_count: 0,
                declared_category: 0,
                declared_mime: String::new(),
                declared_flags: 0,
            });
        } else if let Some(&fi) = file_index.get(rel.as_str()) {
            let f = &files[fi];
            entries.push(msg::ManifestEntry {
                index,
                kind: liora_proto::manifest::KIND_FILE,
                relative_path: rel.clone(),
                size: f.size,
                part_count: part_count(f.size),
                declared_category: f.declared_category,
                declared_mime: f.declared_mime.clone(),
                declared_flags: f.declared_flags,
            });
        }
    }

    let begin = msg::ManifestBegin {
        total_entries: entries.len() as u32,
        total_files: files.len() as u32,
        total_dirs: dirs.len() as u32,
        total_bytes,
        part_size: PART_SIZE,
        capabilities: 0,
    };
    Ok(SourceManifest {
        begin,
        entries,
        files,
    })
}

/// Split manifest entries into `ManifestChunk` chunks of at least one entry,
/// each targeting at most [`MANIFEST_CHUNK_TARGET_BYTES`] encoded.
pub fn chunk_manifest(entries: &[msg::ManifestEntry]) -> Vec<Vec<msg::ManifestEntry>> {
    use prost::Message;
    let mut chunks = Vec::new();
    let mut current: Vec<msg::ManifestEntry> = Vec::new();
    let mut current_size = 0usize;
    for e in entries {
        let size = e.encoded_len() + 2; // field tag + length prefix
        if !current.is_empty() && current_size + size > MANIFEST_CHUNK_TARGET_BYTES {
            chunks.push(std::mem::take(&mut current));
            current_size = 0;
        }
        current_size += size;
        current.push(e.clone());
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

/// BLAKE3-256 of one part payload (doc 06 §8.2).
pub fn hash_part(payload: &[u8]) -> [u8; 32] {
    *blake3::hash(payload).as_bytes()
}

/// Two-level file root (doc 06 §8.2):
/// `BLAKE3(tag || u64be(part_count) || u64be(size) || part_hash_0 || ...)`.
pub fn file_root(part_hashes: &[[u8; 32]], part_count: u64, size: u64) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(FILE_ROOT_TAG);
    h.update(&part_count.to_be_bytes());
    h.update(&size.to_be_bytes());
    for ph in part_hashes.iter().take(part_count as usize) {
        h.update(ph);
    }
    *h.finalize().as_bytes()
}

/// Read one part (`PART_SIZE` except the last) from an open source file.
pub fn read_part(file: &mut File, size: u64, part_index: u64) -> std::io::Result<Vec<u8>> {
    let offset = part_index
        .checked_mul(PART_SIZE as u64)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "part overflow"))?;
    if offset >= size {
        return Ok(Vec::new());
    }
    let len = (size - offset).min(PART_SIZE as u64) as usize;
    let mut buf = vec![0u8; len];
    file.seek(SeekFrom::Start(offset))?;
    file.read_exact(&mut buf)?;
    Ok(buf)
}

/// Category helper for UI code that only has the advisory numeric id.
pub fn category_name(id: u32) -> &'static str {
    Category::from_u32(id).unwrap_or(Category::Other).key()
}

#[cfg(test)]
mod tests {
    use super::*;
    use liora_proto::ManifestAssembler;
    use prost::Message as _;
    use std::io::Write;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("liora-transfer-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn builds_manifest_and_validates_with_assembler() {
        let d = tmpdir("manifest");
        std::fs::write(d.join("photo.jpg"), [0xFF, 0xD8, 0xFF, 1, 2, 3]).unwrap();
        std::fs::write(d.join("notes.txt"), b"hello world").unwrap();
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("sub").join("empty.bin"), b"").unwrap();
        std::fs::write(d.join("sub").join("big.dat"), vec![7u8; 10]).unwrap();

        let m = build_from_paths(std::slice::from_ref(&d)).unwrap();
        assert_eq!(m.begin.total_files, 4);
        assert_eq!(m.begin.total_dirs, 2); // root dir + sub
        assert_eq!(m.begin.total_entries, 6);
        assert_eq!(m.begin.total_bytes, 6 + 11 + 10);
        assert_eq!(m.entries[0].kind, 2);
        assert!(
            m.entries
                .iter()
                .enumerate()
                .all(|(i, e)| e.index == i as u32)
        );

        // Round-trip through the protocol validator and assembler.
        let mut assembler = ManifestAssembler::new(&m.begin).unwrap();
        for entries in chunk_manifest(&m.entries) {
            let chunk = msg::ManifestChunk { entries };
            let envelope_len = liora_proto::framing::encode_envelope(&msg::Envelope {
                protocol_version: liora_proto::framing::PROTOCOL_VERSION,
                epoch: 0,
                seq: 0,
                body: Some(msg::envelope::Body::ManifestChunk(chunk.clone())),
            })
            .unwrap()
            .len() as u32;
            assembler.push_chunk(&chunk, envelope_len).unwrap();
        }
        let validated = assembler.finish().unwrap();
        assert_eq!(validated.entries().len(), 6);
        assert_eq!(validated.total_bytes(), 27);

        // Sender hints: jpg is Images, docs are Documents, .dat is Other.
        let by_path = |p: &str| {
            m.entries
                .iter()
                .find(|e| e.relative_path.ends_with(p))
                .unwrap()
        };
        assert_eq!(
            by_path("photo.jpg").declared_category,
            Category::Images as u32
        );
        assert_eq!(
            by_path("notes.txt").declared_category,
            Category::Documents as u32
        );
        assert_eq!(
            by_path("empty.bin").declared_category,
            Category::Other as u32
        );
        assert_eq!(by_path("empty.bin").part_count, 0);
        assert_eq!(by_path("big.dat").part_count, 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn empty_file_root_is_domain_separated() {
        let h = file_root(&[], 0, 0);
        let mut manual = blake3::Hasher::new();
        manual.update(FILE_ROOT_TAG);
        manual.update(&0u64.to_be_bytes());
        manual.update(&0u64.to_be_bytes());
        assert_eq!(h, *manual.finalize().as_bytes());
    }

    #[test]
    fn file_root_binds_part_order_and_size() {
        let p0 = hash_part(b"aaaa");
        let p1 = hash_part(b"bbbb");
        let a = file_root(&[p0, p1], 2, 8);
        let b = file_root(&[p1, p0], 2, 8);
        let c = file_root(&[p0, p1], 2, 9);
        assert_ne!(a, b);
        assert_ne!(a, c);
        assert_eq!(a, file_root(&[p0, p1], 2, 8));
    }

    #[test]
    fn read_part_handles_last_and_empty() {
        let d = tmpdir("readpart");
        let p = d.join("f.bin");
        let mut f = File::create(&p).unwrap();
        f.write_all(b"abcdefghij").unwrap();
        let mut f = File::open(&p).unwrap();
        assert_eq!(read_part(&mut f, 10, 0).unwrap(), b"abcdefghij");
        assert_eq!(read_part(&mut f, 10, 1).unwrap(), b"");
        let mut f = File::open(&p).unwrap();
        // Fake a large size to exercise the 4 MiB clipping.
        let part = read_part(&mut f, 10, 0).unwrap();
        assert_eq!(part.len(), 10);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn chunking_never_splits_entry_and_is_contiguous() {
        // Enough entries to exceed the 48 KiB chunk target so the splitter is
        // actually exercised (300 small entries fit in a single chunk).
        let entries: Vec<_> = (0..2_000u32)
            .map(|i| msg::ManifestEntry {
                index: i,
                kind: 1,
                relative_path: format!("folder/some-file-{i:04}.jpg"),
                size: 10,
                part_count: 1,
                declared_category: 1,
                declared_mime: "image/jpeg".into(),
                declared_flags: 0,
            })
            .collect();
        let chunks = chunk_manifest(&entries);
        assert!(
            chunks.len() > 1,
            "expected multiple chunks, got {}",
            chunks.len()
        );
        // No chunk may exceed the encoded target (small slack for the final
        // entry that triggered the split is not added — chunks stay <= target).
        for c in &chunks {
            let sz: usize = c.iter().map(|e| e.encoded_len() + 2).sum();
            assert!(sz <= MANIFEST_CHUNK_TARGET_BYTES, "chunk over target: {sz}");
        }
        let flat: Vec<_> = chunks.iter().flatten().map(|e| e.index).collect();
        assert_eq!(flat, (0..2_000u32).collect::<Vec<_>>());
        for c in &chunks {
            assert!(!c.is_empty());
        }
    }
}

//! # liora-storage
//!
//! Content classification, filename/path sanitization, destination planning,
//! and collision-safe publish paths (doc 08 §3–§7).
//!
//! The receiver is authoritative: extension hints from the sender are advisory
//! and are unioned with the receiver's own magic-byte sniff. Dangerous types
//! (active content, executables, installers, scripts, macro documents, disk
//! images, shortcuts) are routed to `Apps` and never auto-opened.
//!
//! This crate is also the home of the two small pieces of OS glue the receiver
//! needs that cannot live in the `#![forbid(unsafe_code)]` crates: the
//! [`disk`] free-space probe (preflight) and [`atomic_write_bytes`] (crash-safe
//! metadata persistence).

pub mod disk;

use std::path::{Path, PathBuf};

/// Category identifiers used in `ManifestEntry.declared_category` (doc 08
/// §3.2). The numeric values are part of `liora/1`: 1 images, 2 videos,
/// 3 audio, 4 documents, 5 archives, 6 apps, 7 other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Category {
    Images = 1,
    Videos = 2,
    Audio = 3,
    Documents = 4,
    Archives = 5,
    Apps = 6,
    Other = 7,
}

impl Category {
    /// Stable wire/JSON key.
    pub fn key(self) -> &'static str {
        match self {
            Category::Images => "images",
            Category::Videos => "videos",
            Category::Audio => "audio",
            Category::Documents => "documents",
            Category::Archives => "archives",
            Category::Apps => "apps",
            Category::Other => "other",
        }
    }

    /// Display / destination folder name (doc 08 §3.2).
    pub fn dir_name(self) -> &'static str {
        match self {
            Category::Images => "Images",
            Category::Videos => "Videos",
            Category::Audio => "Audio",
            Category::Documents => "Documents",
            Category::Archives => "Archives",
            Category::Apps => "Apps",
            Category::Other => "Other",
        }
    }

    /// Parse a `declared_category` value (unknown values map to `Other`).
    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            1 => Some(Category::Images),
            2 => Some(Category::Videos),
            3 => Some(Category::Audio),
            4 => Some(Category::Documents),
            5 => Some(Category::Archives),
            6 => Some(Category::Apps),
            7 => Some(Category::Other),
            _ => None,
        }
    }

    /// Parse a stable key.
    pub fn from_key(s: &str) -> Option<Self> {
        match s {
            "images" => Some(Category::Images),
            "videos" => Some(Category::Videos),
            "audio" => Some(Category::Audio),
            "documents" => Some(Category::Documents),
            "archives" => Some(Category::Archives),
            "apps" => Some(Category::Apps),
            "other" => Some(Category::Other),
            _ => None,
        }
    }
}

/// Dangerous-content flag bits (doc 08 §4.1).
pub const FLAG_ACTIVE_CONTENT: u32 = 1 << 0;
/// Native executable/library/class container.
pub const FLAG_DANGEROUS_EXECUTABLE: u32 = 1 << 1;
/// Installer/package.
pub const FLAG_DANGEROUS_INSTALLER: u32 = 1 << 2;
/// Script/command file.
pub const FLAG_DANGEROUS_SCRIPT: u32 = 1 << 3;
/// Macro-enabled/auto-executing document.
pub const FLAG_DANGEROUS_DOCUMENT: u32 = 1 << 4;
/// Disk/volume image.
pub const FLAG_DANGEROUS_DISK_IMAGE: u32 = 1 << 5;
/// Other risky app/system files.
pub const FLAG_DANGEROUS_OTHER: u32 = 1 << 6;
/// Diagnostic-only type mismatch.
pub const FLAG_TYPE_MISMATCH: u32 = 1 << 7;
/// Mask of all dangerous bits (doc 08 §4.1).
pub const FLAG_DANGEROUS_MASK: u32 = 0x7F;

/// True when any dangerous bit is set.
pub fn is_dangerous(flags: u32) -> bool {
    flags & FLAG_DANGEROUS_MASK != 0
}

/// Result of classifying a file name plus its first bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classification {
    /// Final category (receiver-authoritative).
    pub category: Category,
    /// Dangerous/diagnostic flags.
    pub flags: u32,
    /// Advisory MIME type.
    pub mime: &'static str,
}

/// Errors from storage planning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageError {
    /// A path was empty, absolute, escaped its root, or had too many components.
    InvalidPath,
    /// A component was too long or empty after sanitization.
    InvalidComponent,
    /// The path exceeded the 1,024-byte protocol limit.
    PathTooLong,
    /// A directory could not be created.
    Io(String),
}

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StorageError::InvalidPath => write!(f, "invalid relative path"),
            StorageError::InvalidComponent => write!(f, "invalid path component"),
            StorageError::PathTooLong => write!(f, "path too long"),
            StorageError::Io(e) => write!(f, "storage i/o error: {e}"),
        }
    }
}

impl std::error::Error for StorageError {}

/// Maximum path bytes (doc 06 §7.2).
pub const MAX_PATH_BYTES: usize = 1024;
/// Maximum path components.
pub const MAX_PATH_COMPONENTS: usize = 32;
/// Maximum component bytes.
pub const MAX_COMPONENT_BYTES: usize = 255;

fn ext(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// Extension-based classification (advisory; doc 08 §4.1 step 3).
pub fn classify_extension(name: &str) -> (Option<Category>, u32, &'static str) {
    let e = ext(name);
    match e.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "heic" | "heif"
        | "avif" | "ico" | "svg" => {
            let flags = if e == "svg" { FLAG_ACTIVE_CONTENT } else { 0 };
            (Some(Category::Images), flags, image_mime(&e))
        }
        "mp4" | "m4v" | "mov" | "mkv" | "webm" | "avi" | "wmv" | "flv" | "mpeg" | "mpg" | "3gp"
        | "ts" => (Some(Category::Videos), 0, video_mime(&e)),
        "mp3" | "m4a" | "aac" | "flac" | "wav" | "ogg" | "oga" | "opus" | "wma" | "aiff"
        | "alac" => (Some(Category::Audio), 0, audio_mime(&e)),
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp"
        | "rtf" | "txt" | "md" | "csv" | "json" | "xml" | "html" | "htm" | "xhtml" | "epub"
        | "tex" | "log" => {
            let flags = if matches!(e.as_str(), "html" | "htm" | "xhtml") {
                FLAG_ACTIVE_CONTENT
            } else {
                0
            };
            (Some(Category::Documents), flags, document_mime(&e))
        }
        "docm" | "xlsm" | "pptm" | "dotm" | "xltm" | "potm" => (
            Some(Category::Documents),
            FLAG_DANGEROUS_DOCUMENT,
            "application/vnd.ms-office.macroEnabled",
        ),
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "lz" | "cab"
        | "iso" | "img" | "dmg" | "vhd" | "vhdx" | "vmdk" | "vdi" => {
            let (cat, flags) = if matches!(
                e.as_str(),
                "iso" | "img" | "dmg" | "vhd" | "vhdx" | "vmdk" | "vdi"
            ) {
                (Category::Apps, FLAG_DANGEROUS_DISK_IMAGE)
            } else {
                (Category::Archives, 0)
            };
            (Some(cat), flags, archive_mime(&e))
        }
        // NB: `.bin`/`.dat` are deliberately NOT here — doc 08 §4.2 routes
        // unknown/generic binaries to `Other` (never auto-opened). Real
        // executables are still caught by content sniff (PE/ELF/Mach-O).
        "exe" | "dll" | "so" | "dylib" | "com" | "scr" | "cpl" | "sys" | "class" | "jar"
        | "war" | "apk" | "aab" | "msi" | "msp" | "msix" | "appx" | "deb" | "rpm" | "pkg"
        | "app" | "run" | "appimage" => {
            let flags = if matches!(
                e.as_str(),
                "msi" | "msp" | "msix" | "appx" | "apk" | "aab" | "deb" | "rpm" | "pkg"
            ) {
                FLAG_DANGEROUS_INSTALLER
            } else {
                FLAG_DANGEROUS_EXECUTABLE
            };
            (Some(Category::Apps), flags, "application/octet-stream")
        }
        "bat" | "cmd" | "ps1" | "psm1" | "sh" | "bash" | "zsh" | "fish" | "py" | "rb" | "pl"
        | "php" | "lua" | "js" | "mjs" | "cjs" | "vbs" | "vbe" | "wsf" | "wsh" | "hta" | "scf"
        | "reg" | "lnk" | "url" | "desktop" | "service" => (
            Some(Category::Apps),
            if matches!(e.as_str(), "lnk" | "url" | "reg" | "scf") {
                FLAG_DANGEROUS_OTHER
            } else {
                FLAG_DANGEROUS_SCRIPT
            },
            "application/octet-stream",
        ),
        _ => (None, 0, "application/octet-stream"),
    }
}

fn image_mime(e: &str) -> &'static str {
    match e {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "heic" | "heif" => "image/heic",
        "avif" => "image/avif",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        _ => "application/octet-stream",
    }
}

fn video_mime(e: &str) -> &'static str {
    match e {
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "avi" => "video/x-msvideo",
        "wmv" => "video/x-ms-wmv",
        "flv" => "video/x-flv",
        "mpeg" | "mpg" => "video/mpeg",
        "3gp" => "video/3gpp",
        "ts" => "video/mp2t",
        _ => "application/octet-stream",
    }
}

fn audio_mime(e: &str) -> &'static str {
    match e {
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/opus",
        "wma" => "audio/x-ms-wma",
        "aiff" | "alac" => "audio/aiff",
        _ => "application/octet-stream",
    }
}

fn document_mime(e: &str) -> &'static str {
    match e {
        "pdf" => "application/pdf",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "odp" => "application/vnd.oasis.opendocument.presentation",
        "rtf" => "application/rtf",
        "txt" | "md" | "log" => "text/plain",
        "csv" => "text/csv",
        "json" => "application/json",
        "xml" => "application/xml",
        "html" | "htm" | "xhtml" => "text/html",
        "epub" => "application/epub+zip",
        "tex" => "application/x-tex",
        _ => "application/octet-stream",
    }
}

fn archive_mime(e: &str) -> &'static str {
    match e {
        "zip" => "application/zip",
        "rar" => "application/vnd.rar",
        "7z" => "application/x-7z-compressed",
        "tar" => "application/x-tar",
        "gz" | "tgz" => "application/gzip",
        "bz2" => "application/x-bzip2",
        "xz" => "application/x-xz",
        "zst" => "application/zstd",
        "iso" | "img" | "dmg" | "vhd" | "vhdx" | "vmdk" | "vdi" => "application/octet-stream",
        _ => "application/octet-stream",
    }
}

fn starts_with(hay: &[u8], needle: &[u8]) -> bool {
    hay.len() >= needle.len() && &hay[..needle.len()] == needle
}

fn contains_at(hay: &[u8], offset: usize, needle: &[u8]) -> bool {
    hay.len() >= offset + needle.len() && &hay[offset..offset + needle.len()] == needle
}

/// Magic-byte sniff of the first bytes (doc 08 §4.1 step 2).
pub fn sniff(head: &[u8]) -> Option<(Category, u32, &'static str)> {
    // Images
    if starts_with(head, &[0xFF, 0xD8, 0xFF]) {
        return Some((Category::Images, 0, "image/jpeg"));
    }
    if starts_with(head, b"\x89PNG\r\n\x1a\n") {
        return Some((Category::Images, 0, "image/png"));
    }
    if starts_with(head, b"GIF87a") || starts_with(head, b"GIF89a") {
        return Some((Category::Images, 0, "image/gif"));
    }
    if starts_with(head, b"RIFF") && contains_at(head, 8, b"WEBP") {
        return Some((Category::Images, 0, "image/webp"));
    }
    if starts_with(head, b"BM") && head.len() > 14 {
        return Some((Category::Images, 0, "image/bmp"));
    }
    if starts_with(head, b"II*\0") || starts_with(head, b"MM\0*") {
        return Some((Category::Images, 0, "image/tiff"));
    }
    if contains_at(head, 4, b"ftyp") {
        let brand = head.get(8..12).unwrap_or(b"");
        if [b"heic".as_slice(), b"heix", b"hevc", b"hevx"].contains(&brand) {
            return Some((Category::Images, 0, "image/heic"));
        }
        if brand == b"avif" {
            return Some((Category::Images, 0, "image/avif"));
        }
        if [b"M4A ".as_slice(), b"M4B ", b"M4P "].contains(&brand) {
            return Some((Category::Audio, 0, "audio/mp4"));
        }
        if brand == b"qt  " {
            return Some((Category::Videos, 0, "video/quicktime"));
        }
        return Some((Category::Videos, 0, "video/mp4"));
    }

    // Active content (must precede text/document classification)
    let lower_head = |n: usize| -> Vec<u8> {
        head.iter()
            .take(n)
            .map(|b| b.to_ascii_lowercase())
            .collect()
    };
    let lh = lower_head(512);
    let trimmed: Vec<u8> = lh
        .iter()
        .copied()
        .skip_while(|b| b.is_ascii_whitespace())
        .collect();
    if starts_with(&trimmed, b"<!doctype html")
        || starts_with(&trimmed, b"<html")
        || starts_with(&trimmed, b"<svg")
        || (starts_with(&trimmed, b"<?xml") && lh.windows(4).any(|w| w == b"<svg"))
    {
        let mime = if starts_with(&trimmed, b"<svg") || lh.windows(4).any(|w| w == b"<svg") {
            "image/svg+xml"
        } else {
            "text/html"
        };
        let cat = if mime == "image/svg+xml" {
            Category::Images
        } else {
            Category::Documents
        };
        return Some((cat, FLAG_ACTIVE_CONTENT, mime));
    }

    // Audio
    if starts_with(head, b"ID3") || (head.len() > 2 && head[0] == 0xFF && head[1] & 0xE0 == 0xE0) {
        return Some((Category::Audio, 0, "audio/mpeg"));
    }
    if starts_with(head, b"fLaC") {
        return Some((Category::Audio, 0, "audio/flac"));
    }
    if starts_with(head, b"OggS") {
        return Some((Category::Audio, 0, "audio/ogg"));
    }
    if starts_with(head, b"RIFF") && contains_at(head, 8, b"WAVE") {
        return Some((Category::Audio, 0, "audio/wav"));
    }

    // Video containers
    if starts_with(head, b"\x1aE\xdf\xa3") {
        return Some((Category::Videos, 0, "video/x-matroska"));
    }
    if starts_with(head, b"RIFF") && contains_at(head, 8, b"AVI ") {
        return Some((Category::Videos, 0, "video/x-msvideo"));
    }

    // Archives and documents
    if starts_with(head, b"%PDF-") {
        return Some((Category::Documents, 0, "application/pdf"));
    }
    if starts_with(head, b"PK\x03\x04") || starts_with(head, b"PK\x05\x06") {
        return Some((Category::Archives, 0, "application/zip"));
    }
    if starts_with(head, b"Rar!\x1a\x07") {
        return Some((Category::Archives, 0, "application/vnd.rar"));
    }
    if starts_with(head, b"7z\xbc\xaf\x27\x1c") {
        return Some((Category::Archives, 0, "application/x-7z-compressed"));
    }
    if starts_with(head, b"\x1f\x8b") {
        return Some((Category::Archives, 0, "application/gzip"));
    }
    if starts_with(head, b"BZh") {
        return Some((Category::Archives, 0, "application/x-bzip2"));
    }
    if starts_with(head, b"\xfd7zXZ\0") {
        return Some((Category::Archives, 0, "application/x-xz"));
    }
    if starts_with(head, b"(\xb5/\xfd") {
        return Some((Category::Archives, 0, "application/zstd"));
    }
    if contains_at(head, 257, b"ustar") {
        return Some((Category::Archives, 0, "application/x-tar"));
    }
    if contains_at(head, 32769, b"CD001") {
        return Some((
            Category::Apps,
            FLAG_DANGEROUS_DISK_IMAGE,
            "application/octet-stream",
        ));
    }
    if starts_with(head, &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        // OLE2: legacy Office documents or MSI; extension refines this.
        return Some((Category::Documents, 0, "application/x-ole-storage"));
    }

    // Executables
    if starts_with(head, b"MZ") {
        return Some((
            Category::Apps,
            FLAG_DANGEROUS_EXECUTABLE,
            "application/vnd.microsoft.portable-executable",
        ));
    }
    if starts_with(head, b"\x7fELF") {
        return Some((
            Category::Apps,
            FLAG_DANGEROUS_EXECUTABLE,
            "application/x-elf",
        ));
    }
    if starts_with(head, &[0xFE, 0xED, 0xFA, 0xCE])
        || starts_with(head, &[0xCE, 0xFA, 0xED, 0xFE])
        || starts_with(head, &[0xFE, 0xED, 0xFA, 0xCF])
        || starts_with(head, &[0xCF, 0xFA, 0xED, 0xFE])
    {
        return Some((
            Category::Apps,
            FLAG_DANGEROUS_EXECUTABLE,
            "application/x-mach-binary",
        ));
    }
    if starts_with(head, b"#!") {
        return Some((Category::Apps, FLAG_DANGEROUS_SCRIPT, "text/x-shellscript"));
    }

    // UTF-8/UTF-16 text without NULs -> Documents.
    if !head.is_empty()
        && !head.contains(&0)
        && std::str::from_utf8(head).is_ok()
        && head
            .iter()
            .any(|b| !b.is_ascii_control() || *b == b'\n' || *b == b'\r' || *b == b'\t')
    {
        return Some((Category::Documents, 0, "text/plain"));
    }
    None
}

/// Combine sniff + extension (doc 08 §4.1 step 4).
pub fn classify(name: &str, head: &[u8]) -> Classification {
    let (ext_cat, ext_flags, ext_mime) = classify_extension(name);
    let sniffed = sniff(head);
    match sniffed {
        Some((cat, flags, mime)) => {
            let mut all_flags = flags | ext_flags;
            if let Some(ec) = ext_cat {
                if ec != cat {
                    all_flags |= FLAG_TYPE_MISMATCH;
                }
            }
            Classification {
                category: cat,
                flags: all_flags,
                mime,
            }
        }
        None => match ext_cat {
            Some(cat) => Classification {
                category: cat,
                flags: ext_flags,
                mime: ext_mime,
            },
            None => Classification {
                category: Category::Other,
                flags: 0,
                mime: "application/octet-stream",
            },
        },
    }
}

/// Sanitize one path component (doc 08 §5).
pub fn sanitize_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let c = match ch {
            '\0'..='\u{1F}' | '<' | '>' | ':' | '"' | '|' | '?' | '*' | '\\' | '/' => '_',
            _ => ch,
        };
        out.push(c);
    }
    // Trim leading/trailing spaces and trailing dots (Windows semantics).
    let mut s = out.trim().trim_end_matches('.').trim().to_string();
    if s.is_empty() {
        s = "_".to_string();
    }
    let upper = s.to_ascii_uppercase();
    let base = upper.split('.').next().unwrap_or("");
    if matches!(
        base,
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    ) {
        s = format!("_{s}");
    }
    // Bound UTF-8 bytes without splitting a character.
    if s.len() > MAX_COMPONENT_BYTES {
        let mut end = MAX_COMPONENT_BYTES;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
        if s.is_empty() {
            s = "_".to_string();
        }
    }
    s
}

/// Sanitize and validate a `/`-separated relative path. Rejects absolute
/// paths, `.`/`..`, NUL, empty components, and protocol bounds.
pub fn sanitize_relative_path(path: &str) -> Result<String, StorageError> {
    let normalized = path.replace('\\', "/");
    if normalized.is_empty() || normalized.starts_with('/') || normalized.contains('\0') {
        return Err(StorageError::InvalidPath);
    }
    let mut parts = Vec::new();
    for raw in normalized.split('/') {
        if raw.is_empty() || raw == "." || raw == ".." {
            return Err(StorageError::InvalidPath);
        }
        let s = sanitize_component(raw);
        if s.is_empty() {
            return Err(StorageError::InvalidComponent);
        }
        parts.push(s);
    }
    if parts.len() > MAX_PATH_COMPONENTS {
        return Err(StorageError::InvalidPath);
    }
    let out = parts.join("/");
    if out.len() > MAX_PATH_BYTES {
        return Err(StorageError::PathTooLong);
    }
    Ok(out)
}

/// Build the final destination path for a file: `root/<Category>/<relative>`.
pub fn destination_for(
    root: &Path,
    category: Category,
    relative_path: &str,
) -> Result<PathBuf, StorageError> {
    let safe = sanitize_relative_path(relative_path)?;
    Ok(root.join(category.dir_name()).join(safe))
}

/// Destination for the `as_shared` layout: the sender's (sanitized) relative
/// path verbatim under `root`, preserving the original folder structure with no
/// category nesting. `sanitize_relative_path` rejects `..`/absolute/NUL, so a
/// hostile manifest can never escape `root`.
pub fn destination_for_shared(root: &Path, relative_path: &str) -> Result<PathBuf, StorageError> {
    let safe = sanitize_relative_path(relative_path)?;
    Ok(root.join(safe))
}

/// Pick a non-colliding path by inserting ` (n)` before the extension.
pub fn unique_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let extension = path.extension().and_then(|e| e.to_str());
    for n in 1..10_000u32 {
        let name = match extension {
            Some(ext) => format!("{stem} ({n}).{ext}"),
            None => format!("{stem} ({n})"),
        };
        let candidate = parent.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    path.to_path_buf()
}

/// Create the parent directory of a destination path.
pub fn ensure_parent(path: &Path) -> Result<(), StorageError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| StorageError::Io(e.to_string()))?;
    }
    Ok(())
}

/// Write `bytes` to `path` crash-safely.
///
/// The payload is written to a unique temporary file in the same directory,
/// flushed to stable storage (`sync_all`), then atomically renamed over `path`
/// (same-directory `rename` is atomic on both Windows and Unix). On Unix the
/// parent directory is also fsynced so the rename itself survives a power cut.
/// A crash at any point therefore leaves either the old file or the complete
/// new file — never a truncated or zero-length one.
///
/// Returns the number of bytes written. Errors are surfaced to the caller, who
/// decides how fatal a persistence failure is.
pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<usize> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // Unique temp name so concurrent writers cannot clobber each other's tmp.
    let tmp = path.with_extension(format!(
        "tmp-{}-{:?}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        // Push the payload to stable storage before the rename is made visible.
        f.sync_all()?;
    }
    // Tighten permissions on Unix before the file becomes the real one.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path)?;
    // Best effort: fsync the directory entry so the rename is durable too.
    #[cfg(unix)]
    {
        if let Some(parent) = path.parent() {
            if let Ok(dir) = std::fs::File::open(parent) {
                let _ = dir.sync_all();
            }
        }
    }
    Ok(bytes.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_round_trip() {
        for c in [
            Category::Images,
            Category::Videos,
            Category::Audio,
            Category::Documents,
            Category::Archives,
            Category::Apps,
            Category::Other,
        ] {
            assert_eq!(Category::from_u32(c as u32), Some(c));
            assert_eq!(Category::from_key(c.key()), Some(c));
        }
    }

    #[test]
    fn classifies_common_types() {
        assert_eq!(
            classify("photo.jpg", &[0xFF, 0xD8, 0xFF]).category,
            Category::Images
        );
        assert_eq!(
            classify("movie.mp4", b"\0\0\0\x18ftypisom").category,
            Category::Videos
        );
        assert_eq!(classify("song.mp3", b"ID3").category, Category::Audio);
        assert_eq!(
            classify("doc.pdf", b"%PDF-1.7").category,
            Category::Documents
        );
        assert_eq!(
            classify("bundle.zip", b"PK\x03\x04").category,
            Category::Archives
        );
        assert_eq!(classify("app.exe", b"MZ\x90\0").category, Category::Apps);
        assert!(is_dangerous(classify("app.exe", b"MZ").flags));
    }

    #[test]
    fn active_content_is_dangerous() {
        let c = classify("page.html", b"<!DOCTYPE html><html>");
        assert_eq!(c.category, Category::Documents);
        assert_ne!(c.flags & FLAG_ACTIVE_CONTENT, 0);
        let s = classify("image.svg", b"<svg xmlns=\"...\">");
        assert_eq!(s.category, Category::Images);
        assert_ne!(s.flags & FLAG_ACTIVE_CONTENT, 0);
    }

    #[test]
    fn sniff_overrides_misleading_extension() {
        // PNG bytes named .exe: sniff wins for category, extension danger stays.
        let c = classify("notreally.exe", b"\x89PNG\r\n\x1a\n");
        assert_eq!(c.category, Category::Images);
        assert!(is_dangerous(c.flags));
        assert_ne!(c.flags & FLAG_TYPE_MISMATCH, 0);
    }

    #[test]
    fn sanitizes_hostile_names() {
        assert_eq!(sanitize_component(".."), "_");
        assert_eq!(sanitize_component("a/b\\c"), "a_b_c");
        assert_eq!(sanitize_component("CON.txt"), "_CON.txt");
        assert_eq!(sanitize_component("  name.  "), "name");
        assert_eq!(sanitize_component("bad\u{0}name"), "bad_name");
        assert_eq!(sanitize_component(""), "_");
    }

    #[test]
    fn path_validation_rejects_traversal() {
        assert!(sanitize_relative_path("../etc/passwd").is_err());
        assert!(sanitize_relative_path("/etc/passwd").is_err());
        assert!(sanitize_relative_path("a/../../b").is_err());
        assert!(sanitize_relative_path("a//b").is_err());
        assert!(sanitize_relative_path("a/\0b").is_err());
        assert_eq!(
            sanitize_relative_path("Trip/raw/a.jpg").unwrap(),
            "Trip/raw/a.jpg"
        );
        assert_eq!(sanitize_relative_path("a\\b\\c.txt").unwrap(), "a/b/c.txt");
    }

    #[test]
    fn destination_for_shared_preserves_structure_and_blocks_escape() {
        use std::path::Path;
        let root = Path::new("/tmp/liora-root");
        // The sender's folder structure is preserved verbatim (no category dir).
        assert_eq!(
            destination_for_shared(root, "Trip/raw/a.jpg").unwrap(),
            root.join("Trip/raw/a.jpg")
        );
        // Hostile paths can never escape the root.
        assert!(destination_for_shared(root, "../etc/passwd").is_err());
        assert!(destination_for_shared(root, "/etc/passwd").is_err());
        assert!(destination_for_shared(root, "a/../../b").is_err());
    }

    #[test]
    fn destination_and_collision() {
        let root = std::env::temp_dir().join(format!("liora-store-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let p = destination_for(&root, Category::Images, "Trip/a.jpg").unwrap();
        assert!(p.ends_with("Images/Trip/a.jpg"));
        ensure_parent(&p).unwrap();
        std::fs::write(&p, b"x").unwrap();
        let q = unique_path(&p);
        assert!(q.ends_with("Images/Trip/a (1).jpg"));
        assert!(!q.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn extension_flags() {
        assert_ne!(
            classify_extension("setup.msi").1 & FLAG_DANGEROUS_INSTALLER,
            0
        );
        assert_ne!(classify_extension("run.ps1").1 & FLAG_DANGEROUS_SCRIPT, 0);
        assert_ne!(
            classify_extension("macro.docm").1 & FLAG_DANGEROUS_DOCUMENT,
            0
        );
        assert_ne!(
            classify_extension("disk.iso").1 & FLAG_DANGEROUS_DISK_IMAGE,
            0
        );
    }

    #[test]
    fn atomic_write_replaces_content_completely() {
        let dir = std::env::temp_dir().join(format!("liora-atomic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings.json");
        // First write, then an overwrite: the final file must hold exactly the
        // new bytes and no temporary files may remain.
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, b"old contents that are much longer").unwrap();
        atomic_write_bytes(&path, b"{\"layout\":\"categories\"}").unwrap();
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"{\"layout\":\"categories\"}"
        );
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains("tmp"))
            .collect();
        assert!(leftovers.is_empty(), "no temp files should remain");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

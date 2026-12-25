//! Free-disk-space queries for the receiver's pre-transfer preflight check.
//!
//! Every other Liora crate keeps `#![forbid(unsafe_code)]`; this crate does
//! not, so the small FFI needed for `statvfs` / `GetDiskFreeSpaceExW` lives
//! here and is exposed to the rest of the workspace as a safe function.
//!
//! All queries are **best effort**: [`free_space`] returns `None` whenever the
//! amount cannot be determined (unsupported platform, missing path, or a
//! failing OS call). Callers must treat `None` as "skip the preflight", never
//! as "there is no space" — a transfer is never blocked solely because the
//! free space could not be read.

use std::path::Path;

/// Free bytes available to the current user on the filesystem that holds
/// `path`.
///
/// Resolves `path` to the nearest existing ancestor when `path` itself does not
/// yet exist (the download root is often created only when the first file is
/// published). Returns `None` when the space cannot be determined.
pub fn free_space(path: &Path) -> Option<u64> {
    let mut probe = path;
    loop {
        if probe.exists() {
            break;
        }
        probe = probe.parent()?;
    }
    #[cfg(unix)]
    {
        unix_free_space(probe)
    }
    #[cfg(windows)]
    {
        windows_free_space(probe)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = probe;
        None
    }
}

/// `statvfs`-based free space (Linux, macOS, Android/Bionic).
#[cfg(unix)]
fn unix_free_space(path: &Path) -> Option<u64> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let c = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut buf: std::mem::MaybeUninit<libc::statvfs> = std::mem::MaybeUninit::uninit();
    // SAFETY: `c.as_ptr()` is a valid NUL-terminated C string that outlives the
    // call, and `buf.as_mut_ptr()` is a valid, aligned out-parameter for the
    // `statvfs` struct for the duration of the call.
    let rc = unsafe { libc::statvfs(c.as_ptr(), buf.as_mut_ptr()) };
    if rc != 0 {
        return None;
    }
    // SAFETY: `statvfs` returned 0, so `buf` has been fully initialized.
    let st = unsafe { buf.assume_init() };
    // `f_frsize` is the fundamental block size; some systems report 0 there and
    // only fill `f_bsize`. `f_bavail` is the non-superuser-reserved free block
    // count, in fundamental-size units.
    let frsize = std::cmp::max(st.f_frsize as u64, std::cmp::max(st.f_bsize as u64, 1));
    let avail = st.f_bavail as u64;
    let bytes = (avail as u128).saturating_mul(frsize as u128);
    Some(u64::try_from(bytes).unwrap_or(u64::MAX))
}

/// `GetDiskFreeSpaceExW`-based free space (Windows).
#[cfg(windows)]
fn windows_free_space(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free_avail: u64 = 0;
    let mut total: u64 = 0;
    let mut free_total: u64 = 0;
    // SAFETY: `wide` is a valid NUL-terminated UTF-16 buffer that outlives the
    // call, and the three `*mut u64` out-parameters are valid, aligned, and
    // distinct for the duration of the call.
    let ok =
        unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free_avail, &mut total, &mut free_total) };
    if ok == 0 {
        return None;
    }
    Some(free_avail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temp_dir_reports_positive_free_space() {
        // The temp dir always exists; on any supported host this must return a
        // positive byte count (or None on an exotic platform, which is fine).
        let dir = std::env::temp_dir();
        if let Some(bytes) = free_space(&dir) {
            assert!(bytes > 0, "free space must be positive");
        }
    }

    #[test]
    fn missing_path_resolves_to_existing_ancestor() {
        // A non-existent nested path under the temp dir still resolves to the
        // temp dir, so the probe must not fail just because the leaf is absent.
        let dir = std::env::temp_dir().join("liora-disk-test-does-not-exist-42");
        // Whatever the host returns (Some or None), it must not panic.
        let _ = free_space(&dir);
    }

    #[test]
    fn root_path_is_handled() {
        let _ = free_space(std::path::Path::new("/"));
        #[cfg(windows)]
        let _ = free_space(std::path::Path::new("C:\\"));
    }
}

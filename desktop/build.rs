//! Embeds the Windows icon + version resource into `liora-desktop.exe`.
//!
//! Without a Win32 resource the shell has no icon for the executable, so
//! Start Menu / desktop shortcuts created by the installer show a generic
//! blank icon. The resource is compiled with the Windows SDK `rc.exe` and
//! linked into the binary (no extra build dependency required).
//!
//! On non-Windows hosts this is a no-op, so Linux builds and CI stay simple.

use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc() -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("RC_EXE") {
        let candidate = PathBuf::from(explicit);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    // Standard Windows SDK layout: ...\Windows Kits\10\bin\<version>\x64\rc.exe
    let mut roots = Vec::new();
    for key in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(base) = std::env::var_os(key) {
            roots.push(
                PathBuf::from(base)
                    .join("Windows Kits")
                    .join("10")
                    .join("bin"),
            );
        }
    }
    let mut versions: Vec<PathBuf> = Vec::new();
    for root in roots {
        if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                let x64 = entry.path().join("x64").join("rc.exe");
                if x64.is_file() {
                    versions.push(x64);
                }
            }
        }
    }
    versions.sort();
    // Prefer the newest SDK version.
    versions.pop().or_else(|| {
        // Fall back to PATH.
        let probe = Command::new("rc.exe").arg("/?").output();
        probe.ok().map(|_| PathBuf::from("rc.exe"))
    })
}

fn main() {
    println!("cargo:rerun-if-changed=installer/liora.ico");
    println!("cargo:rerun-if-changed=installer/liora.rc");
    println!("cargo:rerun-if-env-changed=RC_EXE");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let rc_file = manifest_dir.join("installer").join("liora.rc");
    if !rc_file.is_file() {
        println!("cargo:warning=installer/liora.rc not found; exe will have no embedded icon");
        return;
    }
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("out dir"));
    let out_res = out_dir.join("liora_icon.res");
    let Some(rc) = find_rc() else {
        println!("cargo:warning=rc.exe not found (set RC_EXE); exe will have no embedded icon");
        return;
    };
    let status = Command::new(&rc)
        .args(["/nologo", "/fo"])
        .arg(&out_res)
        .arg(&rc_file)
        // Resolve `ICON "liora.ico"` relative to the installer folder.
        .current_dir(Path::new(&rc_file).parent().unwrap_or(Path::new(".")))
        .status();
    match status {
        Ok(s) if s.success() && out_res.is_file() => {
            println!("cargo:rustc-link-arg={}", out_res.display());
        }
        Ok(s) => {
            println!("cargo:warning=rc.exe exited with {s}; exe will have no embedded icon");
        }
        Err(e) => {
            println!("cargo:warning=couldn't run rc.exe ({e}); exe will have no embedded icon");
        }
    }
}

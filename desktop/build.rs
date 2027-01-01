//! Embeds the Windows icon + version resource into `liora-desktop.exe`.
//!
//! Without a Win32 resource the shell has no icon for the executable, so
//! Start Menu / desktop shortcuts created by the installer show a generic
//! blank icon. The resource is compiled with the Windows SDK `rc.exe` and
//! linked into the binary (no extra build dependency required).
//!
//! On non-Windows hosts this is a no-op, so Linux builds and CI stay simple.

use std::path::PathBuf;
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
    println!("cargo:rerun-if-env-changed=RC_EXE");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let ico = manifest_dir.join("installer").join("liora.ico");
    if !ico.is_file() {
        println!("cargo:warning=installer/liora.ico not found; exe will have no embedded icon");
        return;
    }
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("out dir"));
    let out_res = out_dir.join("liora_icon.res");
    let Some(rc) = find_rc() else {
        println!("cargo:warning=rc.exe not found (set RC_EXE); exe will have no embedded icon");
        return;
    };

    // The version resource is generated from the crate version so File Properties
    // never drifts from the release (it used to be hard-coded and went stale).
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    // Strip any build metadata (+build) for the display string.
    let version_str = version.split('+').next().unwrap_or(&version).to_string();
    let mut nums = [0u32; 4];
    for (slot, part) in version_str.split('.').take(4).enumerate() {
        nums[slot] = part.trim().chars().take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse()
            .unwrap_or(0);
    }
    let file_version = format!("{},{},{},{}", nums[0], nums[1], nums[2], nums[3]);

    let rc_text = format!(
        "1 ICON \"{icon}\"\r\n\
         \r\n\
         1 VERSIONINFO\r\n\
         FILEVERSION {file_version}\r\n\
         PRODUCTVERSION {file_version}\r\n\
         FILEOS 0x40004\r\n\
         FILETYPE 0x1\r\n\
         BEGIN\r\n\
         \x20 BLOCK \"StringFileInfo\"\r\n\
         \x20 BEGIN\r\n\
         \x20 \x20 BLOCK \"040904B0\"\r\n\
         \x20 \x20 BEGIN\r\n\
         \x20 \x20 \x20 VALUE \"CompanyName\", \"Ayush Gupta\"\r\n\
         \x20 \x20 \x20 VALUE \"FileDescription\", \"Liora - private LAN file transfer\"\r\n\
         \x20 \x20 \x20 VALUE \"FileVersion\", \"{version}\"\r\n\
         \x20 \x20 \x20 VALUE \"InternalName\", \"liora-desktop\"\r\n\
         \x20 \x20 \x20 VALUE \"LegalCopyright\", \"Copyright (c) 2026 Ayush Gupta\"\r\n\
         \x20 \x20 \x20 VALUE \"OriginalFilename\", \"liora-desktop.exe\"\r\n\
         \x20 \x20 \x20 VALUE \"ProductName\", \"Liora\"\r\n\
         \x20 \x20 \x20 VALUE \"ProductVersion\", \"{version}\"\r\n\
         \x20 \x20 END\r\n\
         \x20 END\r\n\
         \x20 BLOCK \"VarFileInfo\"\r\n\
         \x20 BEGIN\r\n\
         \x20 \x20 VALUE \"Translation\", 0x409, 1200\r\n\
         \x20 END\r\n\
         END\r\n",
        icon = ico.display(),
        file_version = file_version,
        version = version_str,
    );
    let rc_gen = out_dir.join("liora_resource.rc");
    if let Err(e) = std::fs::write(&rc_gen, rc_text) {
        println!("cargo:warning=couldn't write generated .rc ({e}); exe will have no embedded icon");
        return;
    }

    let status = Command::new(&rc)
        .args(["/nologo", "/fo"])
        .arg(&out_res)
        .arg(&rc_gen)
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

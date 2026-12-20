//! # liora-desktop
//!
//! Native Rust desktop application for Windows and Linux (egui/eframe on wgpu,
//! per ADR-0002 in liora/docs/13_RISKS_AND_DECISIONS.md). UI shells only: protocol,
//! crypto, storage, and transfer decisions live in `liora-core` (doc 04 §1).
//!
//! Phase 0 scaffold: placeholder entry point. Phase 4 builds the real UI per
//! liora/docs/03_UX_UI_SPECIFICATION.md §7 (desktop interaction details).

#![forbid(unsafe_code)]

fn main() {
    println!(
        "liora-desktop Phase 0 scaffold — see liora/docs/03_UX_UI_SPECIFICATION.md §7 for the desktop UI spec."
    );
}

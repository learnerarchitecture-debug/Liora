//! Liora for Windows — native desktop app (Rust + egui/eframe on wgpu).
//!
//! Private LAN file transfer: no account, no cloud, no tracking, no WebView.
//! The UI talks to `liora-core` only through its frozen JSON contract.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod engine;
mod model;
mod prefs;
mod screens;
mod theme;
mod ui;
mod update;

use eframe::egui;

/// App icon embedded from the brand export at compile time.
const APP_ICON_PNG: &[u8] = include_bytes!("../../brand/exports/png/liora-app-icon-512.png");

fn load_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(APP_ICON_PNG).unwrap_or_default()
}

fn main() -> eframe::Result {
    let data_dir = engine::default_data_dir();
    let download_root = engine::default_download_root();
    let alias = engine::default_alias();

    let viewport = egui::ViewportBuilder::default()
        .with_title("Liora")
        .with_app_id("com.ayushgupta.liora")
        .with_inner_size([1100.0, 760.0])
        .with_min_inner_size([900.0, 640.0])
        .with_resizable(true)
        .with_icon(load_icon());

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Wgpu,
        centered: true,
        persist_window: false,
        ..Default::default()
    };

    eframe::run_native(
        "Liora",
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::LioraApp::new(
                cc,
                data_dir,
                download_root,
                alias,
            )))
        }),
    )
}

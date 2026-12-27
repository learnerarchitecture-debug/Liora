//! Security Center: session protection facts, device checks, in-memory
//! activity, and the disconnect/reset danger zone (doc 03 §4.11).

use eframe::egui::{self, RichText, Ui};

use crate::app::LioraApp;
use crate::screens::active_session_strip;
use crate::theme::*;
use crate::ui::{self, Icon};

/// One static protection fact row with a check icon.
fn fact(ui: &mut Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
        ui::paint_icon(ui.painter(), Icon::Check, rect, ION);
        ui.label(RichText::new(label).font(strong(13.0)).color(TEXT));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(value).font(body(12.5)).color(TEXT_SECONDARY));
        });
    });
}

pub fn ui(app: &mut LioraApp, ui: &mut Ui) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            active_session_strip(app, ui);
            ui::page_header(
                ui,
                "Security",
                "How this session is protected, what lives only in memory, and how to disconnect everything.",
            );

            let sec = app.snap.security.clone();

            // ---- Session protection --------------------------------------
            ui::section_title(ui, "Session protection");
            ui.add_space(6.0);
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                fact(ui, "Transport", "TLS 1.3 · hybrid post-quantum");
                ui.add_space(4.0);
                fact(ui, "Identity", "Ed25519 + ML-DSA-65");
                ui.add_space(4.0);
                fact(ui, "Pairing", "Single-use · 30 s expiry");
                ui.add_space(4.0);
                fact(ui, "Cloud dependency", "None");
                ui.add_space(4.0);
                fact(ui, "Telemetry", "None · no background checks");
            });
            ui.add_space(14.0);

            // ---- This device ---------------------------------------------
            ui::section_title(ui, "This device");
            ui.add_space(6.0);
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui::kv_row(ui, "Identity fingerprint", &sec.identity_fingerprint);
                ui::kv_row(
                    ui,
                    "Protocol",
                    &format!("liora/{}", sec.protocol_version),
                );
                ui::kv_row(ui, "Transfer engine", "Beam");
                ui::kv_row(ui, "Trusted devices", &sec.trusted_count.to_string());
                ui::kv_row(
                    ui,
                    "Trusted-only mode",
                    if sec.trusted_only { "On" } else { "Off" },
                );
                ui::kv_row(
                    ui,
                    "Storage",
                    if sec.storage_layout == "single_folder" {
                        "Single folder"
                    } else {
                        "Category folders"
                    },
                );
                ui::kv_row(ui, "Save location", &sec.download_root);
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Session keys, tickets, resume tokens and the activity feed below live only in memory and are cleared when Liora closes.",
                    )
                    .font(body(12.0))
                    .color(TEXT_DIM),
                );
            });
            ui.add_space(14.0);

            // ---- Device checks -------------------------------------------
            ui::section_title(ui, "Device checks");
            ui.add_space(6.0);
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                let firewall = if cfg!(target_os = "windows") {
                    "Windows firewall rule (Private) — allow when prompted"
                } else {
                    "Linux firewall — open the control port if behind a firewall"
                };
                fact(ui, "Network", "Local LAN only · no inbound from internet");
                ui.add_space(4.0);
                fact(ui, "Firewall", firewall);
                ui.add_space(4.0);
                fact(
                    ui,
                    "Screen capture shield",
                    "On while pairing material is visible",
                );
                ui.add_space(4.0);
                fact(ui, "Clipboard", "Codes are never copied automatically");
            });
            ui.add_space(14.0);

            // ---- Activity (this session only) ----------------------------
            ui::section_title(ui, "Activity — this session only");
            ui.add_space(6.0);
            if sec.activity.is_empty() {
                ui::soft_card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("No security activity yet.")
                            .font(body(13.0))
                            .color(TEXT_SECONDARY),
                    );
                });
            } else {
                ui::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for event in sec.activity.iter().take(20) {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(event.kind.clone())
                                    .font(mono(11.5))
                                    .color(SKY),
                            );
                            ui.label(
                                RichText::new(&event.detail)
                                    .font(body(12.5))
                                    .color(TEXT_SECONDARY),
                            );
                        });
                    }
                });
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new("Cleared when you close Liora. No file names or codes are recorded.")
                    .font(body(11.5))
                    .color(TEXT_DIM),
            );
            ui.add_space(14.0);

            // ---- Danger zone ---------------------------------------------
            ui::section_title(ui, "Danger zone");
            ui.add_space(6.0);
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Disconnect & revoke all")
                                .font(strong(14.0))
                                .color(TEXT),
                        );
                        ui.label(
                            RichText::new(
                                "Closes the active transfer, revokes offers and tickets, and clears session keys.",
                            )
                            .font(body(12.0))
                            .color(TEXT_SECONDARY),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui::button(ui, "Disconnect all", ui::ButtonKind::Danger) {
                            app.disconnect_all();
                        }
                    });
                });
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Reset this device's identity")
                                .font(strong(14.0))
                                .color(TEXT),
                        );
                        ui.label(
                            RichText::new(
                                "Generates a new identity and clears the trusted list. Every device must re-pair.",
                            )
                            .font(body(12.0))
                            .color(TEXT_SECONDARY),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui::button(ui, "Reset identity", ui::ButtonKind::Danger) {
                            app.reset_identity();
                        }
                    });
                });
            });
            ui.add_space(10.0);
        });
}

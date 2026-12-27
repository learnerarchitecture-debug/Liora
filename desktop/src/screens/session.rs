//! Session flow screens: pairing offer, manifest review, live progress and
//! terminal result. All of them are driven purely by the engine snapshot.

use std::path::PathBuf;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Margin, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, vec2,
};
use serde_json::json;

use crate::app::{LioraApp, ToastKind};
use crate::engine;
use crate::model::{Manifest, Progress, TransferResult};
use crate::theme::*;
use crate::ui::{self, Icon};

// ===========================================================================
// Pairing offer (QR + code + countdown)
// ===========================================================================

pub fn offer_ui(app: &mut LioraApp, ui: &mut Ui) {
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let Some(offer) = app.snap.offer.clone() else {
                ui::page_header(ui, "Pairing", "Preparing your one-time offer…");
                ui::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(20.0).color(SKY));
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Creating a fresh code and QR link…")
                                .font(body(14.5))
                                .color(TEXT),
                        );
                    });
                    ui.add_space(12.0);
                    if ui::button(ui, "Cancel", ui::ButtonKind::Danger) {
                        app.cancel_offer();
                    }
                });
                return;
            };

            let remaining = app.offer_remaining_ms();
            let locked = offer.locked || app.snap.offer_locked;
            let expired = remaining == 0 && !locked;
            let role = if offer.role.is_empty() {
                app.snap.local_role.clone()
            } else {
                offer.role.clone()
            };
            let is_receiver = role == "receiver";
            let alias = if app.snap.local_alias.trim().is_empty() {
                app.engine.alias.clone()
            } else {
                app.snap.local_alias.clone()
            };

            let subtitle = if is_receiver {
                "You’re hosting a receiver offer. The sender joins with your code or QR."
            } else {
                "You’re hosting a sender offer. The receiver joins with your code or QR."
            };
            ui::page_header(ui, "Pairing", subtitle);

            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    // ---- QR column --------------------------------------
                    ui.vertical(|ui| {
                        let qr_rect = ui::qr_card(
                            ui,
                            app.qr_cache.as_ref().map(|(_, tex)| tex),
                            262.0,
                            "liora",
                        );
                        if locked || expired {
                            ui.painter().rect_filled(
                                qr_rect,
                                20.0,
                                Color32::from_rgba_unmultiplied(7, 10, 20, 218),
                            );
                            ui.painter().text(
                                qr_rect.center(),
                                Align2::CENTER_CENTER,
                                if locked { "Locked" } else { "Expired" },
                                heading(26.0),
                                if locked { ROSE } else { SOLAR },
                            );
                        }
                        ui.add_space(8.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new("Scan with Liora on the other device, or type the code.")
                                    .font(body(12.5))
                                    .color(TEXT_SECONDARY),
                            )
                            .wrap(),
                        );
                    });

                    ui.add_space(22.0);

                    // ---- Details column ---------------------------------
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui::badge(
                                ui,
                                if is_receiver { "Receiver host" } else { "Sender host" },
                                IRIS_HOVER,
                            );
                            if locked {
                                ui::badge(ui, "Locked", ROSE);
                            } else if expired {
                                ui::badge(ui, "Expired", SOLAR);
                            } else {
                                ui::icon_badge(ui, Icon::Radar, "Waiting", SKY);
                            }
                        });
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(if is_receiver {
                                "Waiting for a sender…"
                            } else {
                                "Waiting for a receiver…"
                            })
                            .font(heading(27.0))
                            .color(TEXT),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(format!("This device: {}", ui::clean_text(&alias)))
                                .font(body(13.5))
                                .color(TEXT_SECONDARY),
                        );
                        if let Some(peer) = &app.snap.peer_alias {
                            if !peer.trim().is_empty() {
                                ui.label(
                                    RichText::new(format!("Connected to: {}", ui::clean_text(peer)))
                                        .font(body(13.5))
                                        .color(TEXT_SECONDARY),
                                );
                            }
                        }
                        ui.add_space(14.0);

                        // Code block.
                        egui::Frame::NONE
                            .fill(CANVAS)
                            .stroke(Stroke::new(1.0, BORDER))
                            .corner_radius(CornerRadius::same(16))
                            .inner_margin(Margin::same(18))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new("ONE-TIME CODE")
                                        .font(strong(11.5))
                                        .color(TEXT_DIM),
                                );
                                ui.add_space(2.0);
                                let code_str = if locked || expired {
                                    "••••-••••".to_string()
                                } else {
                                    ui::clean_text(&offer.code)
                                };
                                ui.label(
                                    RichText::new(code_str)
                                        .font(mono(42.0))
                                        .color(if locked || expired { TEXT_DIM } else { TEXT }),
                                );
                                ui.add_space(2.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(if locked {
                                            "Offer locked after too many failed attempts. Create a new code to try again."
                                        } else if expired {
                                            "Code expired — codes last 30 seconds for your privacy."
                                        } else {
                                            "Or type this code on the other device."
                                        })
                                        .font(body(12.5))
                                        .color(if locked {
                                            ROSE
                                        } else if expired {
                                            SOLAR
                                        } else {
                                            TEXT_SECONDARY
                                        }),
                                    )
                                    .wrap(),
                                );
                            });

                        ui.add_space(12.0);

                        // Countdown.
                        ui.horizontal(|ui| {
                            ui::countdown_ring(ui, remaining, app.offer_total_ms, 58.0);
                            ui.add_space(8.0);
                            ui.vertical(|ui| {
                                if locked {
                                    ui.label(
                                        RichText::new("Offer locked")
                                            .font(strong(15.0))
                                            .color(ROSE),
                                    );
                                    ui.label(
                                        RichText::new("Cancel and create a new offer to continue.")
                                            .font(body(12.5))
                                            .color(TEXT_SECONDARY),
                                    );
                                } else if expired {
                                    ui.label(
                                        RichText::new("Code expired")
                                            .font(strong(15.0))
                                            .color(SOLAR),
                                    );
                                    ui.label(
                                        RichText::new("Codes last 30 seconds. Generate a new one to keep going.")
                                            .font(body(12.5))
                                            .color(TEXT_SECONDARY),
                                    );
                                } else {
                                    ui.label(
                                        RichText::new(format!(
                                            "Expires in {}",
                                            ui::format_mmss(remaining)
                                        ))
                                        .font(strong(15.0))
                                        .color(TEXT),
                                    );
                                    ui.label(
                                        RichText::new("Codes work once. A new one is generated each time.")
                                            .font(body(12.5))
                                            .color(TEXT_SECONDARY),
                                    );
                                }
                            });
                        });

                        if !offer.hosts.is_empty() {
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new(format!(
                                    "Reachable at port {} · {}",
                                    offer.port,
                                    offer.hosts.join(" · ")
                                ))
                                .font(mono(11.5))
                                .color(TEXT_DIM),
                            );
                        }
                    });
                });

                ui.add_space(14.0);
                ui::hline(ui);
                ui.add_space(12.0);

                ui.horizontal(|ui| {
                    if expired || locked {
                        if ui::button(ui, "New code", ui::ButtonKind::Primary) {
                            let role_for_new = role.clone();
                            let _ = app.cmd(json!({ "cmd": "cancel_offer" }));
                            app.create_offer(&role_for_new);
                        }
                        if ui::button(ui, "Cancel offer", ui::ButtonKind::Secondary) {
                            app.cancel_offer();
                        }
                    } else if ui::button(ui, "Cancel offer", ui::ButtonKind::Danger) {
                        app.cancel_offer();
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                        ui::paint_icon(ui.painter(), Icon::Shield, rect, ION);
                        ui.label(
                            RichText::new("Direct on your LAN · Encrypted · Works once")
                                .font(body(12.0))
                                .color(TEXT_SECONDARY),
                        );
                    });
                });
            });

            if let Some(phrase) = app.snap.phrase.clone() {
                if !phrase.trim().is_empty() {
                    ui.add_space(12.0);
                    phrase_card(ui, &phrase, app.snap.peer_fingerprint.as_deref());
                }
            }

            ui.add_space(12.0);
            ui::banner(
                ui,
                ui::BannerKind::Info,
                "Keep the other device nearby",
                "Both devices must be on the same Wi‑Fi or LAN. If the code expires, generate a new one — late attempts are rejected automatically.",
            );
            ui.add_space(8.0);
        });
}

// ===========================================================================
// Manifest review
// ===========================================================================

pub fn manifest_ui(app: &mut LioraApp, ui: &mut Ui) {
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let peer = app
                .snap
                .peer_alias
                .clone()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or_else(|| "the sender".to_string());
            ui::page_header(
                ui,
                "Review files",
                &format!(
                    "{} wants to send these files. Nothing is saved until you accept.",
                    ui::clean_text(&peer)
                ),
            );

            let Some(manifest) = app.snap.manifest.clone() else {
                ui::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(20.0).color(SKY));
                        ui.label(
                            RichText::new("Waiting for the file list…")
                                .font(body(14.5))
                                .color(TEXT),
                        );
                    });
                    ui.add_space(10.0);
                    if ui::button(ui, "Decline", ui::ButtonKind::Secondary) {
                        app.decline_manifest();
                    }
                });
                return;
            };

            if let Some(phrase) = app.snap.phrase.clone() {
                if !phrase.trim().is_empty() {
                    phrase_card(ui, &phrase, app.snap.peer_fingerprint.as_deref());
                    ui.add_space(12.0);
                }
            }

            // ---- Summary cards ------------------------------------------
            ui.columns(3, |cols| {
                summary_card(&mut cols[0], "Files", &manifest.total_files.to_string(), SKY);
                summary_card(&mut cols[1], "Folders", &manifest.total_dirs.to_string(), IRIS_HOVER);
                summary_card(
                    &mut cols[2],
                    "Total size",
                    &ui::format_bytes(manifest.total_bytes),
                    ION,
                );
            });

            if !manifest.categories.is_empty() {
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    for cat in &manifest.categories {
                        let color = ui::category_color(&cat.category);
                        let label = format!(
                            "{}  ·  {} file{}  ·  {}",
                            ui::title_case(if cat.category_dir.is_empty() {
                                &cat.category
                            } else {
                                &cat.category_dir
                            }),
                            cat.files,
                            if cat.files == 1 { "" } else { "s" },
                            ui::format_bytes(cat.bytes)
                        );
                        ui::chip(ui, &label, color);
                    }
                });
            }

            if manifest.dangerous {
                ui.add_space(12.0);
                let reasons = if manifest.danger_reasons.is_empty() {
                    "Unsafe file types were detected in this transfer.".to_string()
                } else {
                    format!(
                        "Flagged: {}. These files can run code or harm your device and may be blocked when they arrive.",
                        manifest
                            .danger_reasons
                            .iter()
                            .map(|r| ui::clean_text(r))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                };
                ui::banner(
                    ui,
                    ui::BannerKind::Danger,
                    "Potentially unsafe files",
                    &reasons,
                );
            }

            ui.add_space(12.0);

            // ---- Destination --------------------------------------------
            let dest = if manifest.destination_hint.trim().is_empty() {
                if app.snap.download_root.trim().is_empty() {
                    app.engine.download_root.display().to_string()
                } else {
                    app.snap.download_root.clone()
                }
            } else {
                manifest.destination_hint.clone()
            };
            ui::soft_card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                    ui::paint_icon(ui.painter(), Icon::Folder, rect, ION);
                    ui.label(
                        RichText::new("Saving to")
                            .font(strong(13.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(ui::clean_text(&dest)).font(mono(12.0)).color(TEXT),
                        )
                        .wrap()
                        .selectable(true),
                    );
                });
            });

            ui.add_space(12.0);

            // ---- Entries ------------------------------------------------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui::section_title(ui, "File list");
                    ui::badge(
                        ui,
                        &format!("{} item{}", manifest.entries.len(), if manifest.entries.len() == 1 { "" } else { "s" }),
                        TEXT_SECONDARY,
                    );
                });
                ui.add_space(4.0);

                if manifest.entries.is_empty() {
                    ui::empty_state(ui, "The list is empty", "The sender didn’t include any files.");
                } else {
                    egui::Frame::NONE
                        .fill(CANVAS)
                        .stroke(Stroke::new(1.0, BORDER_SOFT))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ScrollArea::vertical()
                                .id_salt("manifest-entries")
                                .max_height(300.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    egui::Grid::new("manifest-grid")
                                        .num_columns(4)
                                        .striped(true)
                                        .spacing([14.0, 6.0])
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new("")
                                                    .font(strong(11.5))
                                                    .color(TEXT_DIM),
                                            );
                                            ui.label(
                                                RichText::new("FILE")
                                                    .font(strong(11.5))
                                                    .color(TEXT_DIM),
                                            );
                                            ui.label(
                                                RichText::new("CATEGORY")
                                                    .font(strong(11.5))
                                                    .color(TEXT_DIM),
                                            );
                                            ui.label(
                                                RichText::new("SIZE")
                                                    .font(strong(11.5))
                                                    .color(TEXT_DIM),
                                            );
                                            ui.end_row();

                                            for entry in &manifest.entries {
                                                let path = ui::clean_text(&entry.relative_path);
                                                if entry.dangerous {
                                                    ui::small_marker(ui, SOLAR, true);
                                                } else {
                                                    let (rect, _) = ui.allocate_exact_size(
                                                        vec2(18.0, 18.0),
                                                        Sense::hover(),
                                                    );
                                                    let color = ui::category_color(&entry.category);
                                                    ui::paint_icon(
                                                        ui.painter(),
                                                        if entry.is_dir { Icon::Folder } else { Icon::File },
                                                        rect.shrink(2.0),
                                                        color,
                                                    );
                                                }
                                                ui.add_sized(
                                                    [300.0, 20.0],
                                                    egui::Label::new(
                                                        RichText::new(ui::short_text(&path, 60))
                                                            .font(body(13.0))
                                                            .color(TEXT),
                                                    )
                                                    .truncate(),
                                                )
                                                .on_hover_text(path);
                                                let (cat_label, cat_color) = if entry.is_dir {
                                                    ("Folder".to_string(), TEXT_SECONDARY)
                                                } else {
                                                    (
                                                        ui::title_case(&entry.category),
                                                        ui::category_color(&entry.category),
                                                    )
                                                };
                                                ui.label(
                                                    RichText::new(cat_label)
                                                        .font(body(12.5))
                                                        .color(cat_color),
                                                );
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        ui.label(
                                                            RichText::new(if entry.is_dir {
                                                                "—".to_string()
                                                            } else {
                                                                ui::format_bytes(entry.size)
                                                            })
                                                            .font(mono(12.5))
                                                            .color(TEXT_SECONDARY),
                                                        );
                                                    },
                                                );
                                                ui.end_row();
                                            }
                                        });
                                });
                        });
                    if manifest.entries.len() < manifest.total_files as usize {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "Showing the first {} of {} files. The full list is validated securely by the engine.",
                                manifest.entries.len(),
                                manifest.total_files
                            ))
                            .font(body(12.0))
                            .color(TEXT_DIM),
                        );
                    }
                }
            });

            // ---- Disk-space preflight -----------------------------------
            if manifest.insufficient_space {
                ui.add_space(12.0);
                let body = match manifest.free_bytes {
                    Some(free) => format!(
                        "This transfer needs {} but only {} is free where the files will be saved. Free up space or choose a different destination folder before accepting.",
                        ui::format_bytes(manifest.total_bytes),
                        ui::format_bytes(free)
                    ),
                    None => format!(
                        "This transfer needs {} — more than the destination can hold. Free up space or choose a different destination folder before accepting.",
                        ui::format_bytes(manifest.total_bytes)
                    ),
                };
                ui::banner(
                    ui,
                    ui::BannerKind::Danger,
                    "Not enough free space",
                    &body,
                );
            } else if let Some(free) = manifest.free_bytes {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!("{} free at the destination", ui::format_bytes(free)))
                        .font(body(12.0))
                        .color(TEXT_DIM),
                );
            }

            ui.add_space(14.0);

            // ---- Accept / decline ---------------------------------------
            if manifest.dangerous && app.confirm_accept {
                egui::Frame::NONE
                    .fill(ui::tint(ROSE, 26))
                    .stroke(Stroke::new(1.0, ui::tint(ROSE, 170)))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(18))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new("Accept these potentially unsafe files?")
                                .font(heading(19.0))
                                .color(ROSE),
                        );
                        ui.add_space(2.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "Only continue if you trust the sender and expected these files. Liora will still run its arrival-time safety gate and may block them.",
                                )
                                .font(body(13.5))
                                .color(TEXT),
                            )
                            .wrap(),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui::button(ui, "Yes, accept anyway", ui::ButtonKind::Danger) {
                                app.accept_manifest();
                            }
                            if ui::button(ui, "Go back", ui::ButtonKind::Secondary) {
                                app.confirm_accept = false;
                            }
                        });
                    });
            } else {
                ui.horizontal(|ui| {
                    if manifest.dangerous {
                        if ui::button(ui, "Accept anyway", ui::ButtonKind::Danger) {
                            app.confirm_accept = true;
                        }
                    } else if ui::button(ui, "Accept & receive", ui::ButtonKind::Primary) {
                        app.accept_manifest();
                    }
                    if ui::button(ui, "Decline", ui::ButtonKind::Secondary) {
                        app.decline_manifest();
                    }
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Nothing is written to your Downloads folder until you accept.")
                            .font(body(12.5))
                            .color(TEXT_DIM),
                    );
                });
            }
            ui.add_space(8.0);
        });
}

fn summary_card(ui: &mut Ui, label: &str, value: &str, color: Color32) {
    ui::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new(label)
                .font(strong(12.5))
                .color(TEXT_SECONDARY),
        );
        ui.add_space(2.0);
        ui.label(RichText::new(value).font(heading(28.0)).color(color));
    });
}

// ===========================================================================
// Progress
// ===========================================================================

pub fn progress_ui(app: &mut LioraApp, ui: &mut Ui) {
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let phase = app.snap.phase().to_string();
            let role = app.snap.local_role.clone();
            let peer = app
                .snap
                .peer_alias
                .clone()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or_else(|| "the other device".to_string());
            let (headline, subtitle) = progress_copy(&phase, &role, &peer);
            ui::page_header(ui, &headline, &subtitle);

            if let Some(phrase) = app.snap.phrase.clone() {
                if !phrase.trim().is_empty() {
                    phrase_card(ui, &phrase, app.snap.peer_fingerprint.as_deref());
                    ui.add_space(12.0);
                }
            }

            // Explicit "Trust this device" opt-in (QR/CODE sessions only).
            if app.snap.can_trust_peer
                && !matches!(phase.as_str(), "completed" | "declined" | "cancelled" | "failed")
            {
                ui::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Trust this device?")
                                    .font(strong(14.0))
                                    .color(TEXT),
                            );
                            ui.label(
                                RichText::new(
                                    "Save its public key so it can reconnect later without a code. You can revoke it in Trusted.",
                                )
                                .font(body(12.0))
                                .color(TEXT_SECONDARY),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui::button(ui, "Trust", ui::ButtonKind::Primary) {
                                app.trust_peer();
                            }
                        });
                    });
                });
                ui.add_space(12.0);
            }

            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if phase == "paused" {
                        let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                        ui::paint_icon(ui.painter(), Icon::Clock, rect, SOLAR);
                    } else {
                        ui.add(egui::Spinner::new().size(20.0).color(ION));
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(phase_label(&phase))
                            .font(strong(14.0))
                            .color(if phase == "paused" { SOLAR } else { TEXT }),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(id) = &app.snap.session_id_short {
                            if !id.trim().is_empty() {
                                ui.label(
                                    RichText::new(format!("Session {}", ui::clean_text(id)))
                                        .font(mono(12.0))
                                        .color(TEXT_DIM),
                                );
                            }
                        }
                        ui.label(
                            RichText::new(format!("Peer: {}", ui::clean_text(&peer)))
                                .font(body(12.5))
                                .color(TEXT_SECONDARY),
                        );
                    });
                });

                ui.add_space(14.0);

                let progress: Option<Progress> = app.snap.progress.clone();
                if let Some(p) = progress {
                    let fraction = if p.total_bytes > 0 {
                        (p.done_bytes as f32 / p.total_bytes as f32).clamp(0.0, 1.0)
                    } else {
                        (p.percent as f32 / 100.0).clamp(0.0, 1.0)
                    };
                    let percent = if p.percent > 0.0 {
                        (p.percent as f32).clamp(0.0, 100.0)
                    } else {
                        fraction * 100.0
                    };

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{percent:.0}%"))
                                .font(heading(38.0))
                                .color(TEXT),
                        );
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.add_space(8.0);
                            let role_word = if role == "receiver" { "received" } else { "sent" };
                            ui.label(
                                RichText::new(format!(
                                    "{} of {} {role_word}",
                                    ui::format_bytes(p.done_bytes),
                                    ui::format_bytes(p.total_bytes)
                                ))
                                .font(strong(13.5))
                                .color(TEXT),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} of {} file{}",
                                    p.files_done,
                                    p.files_total,
                                    if p.files_total == 1 { "" } else { "s" }
                                ))
                                .font(body(12.5))
                                .color(TEXT_SECONDARY),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Elapsed {}",
                                    ui::format_duration(p.elapsed_ms)
                                ))
                                .font(body(12.5))
                                .color(TEXT_SECONDARY),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.vertical(|ui| {
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new(ui::format_speed(p.bytes_per_sec))
                                        .font(heading(20.0))
                                        .color(ION),
                                );
                                let eta = ui::format_eta(
                                    p.total_bytes.saturating_sub(p.done_bytes),
                                    p.bytes_per_sec,
                                );
                                ui.label(
                                    RichText::new(if eta.is_empty() {
                                        "Speed".to_string()
                                    } else {
                                        eta
                                    })
                                    .font(body(12.0))
                                    .color(TEXT_SECONDARY),
                                );
                            });
                        });
                    });

                    ui.add_space(8.0);
                    ui::beam_progress(ui, fraction, 10.0);
                    ui.add_space(10.0);

                    if !p.current_file.trim().is_empty() && phase != "paused" {
                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            ui::paint_icon(ui.painter(), Icon::File, rect, SKY);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!(
                                        "Current file: {}",
                                        ui::short_text(&p.current_file, 70)
                                    ))
                                    .font(body(13.0))
                                    .color(TEXT_SECONDARY),
                                )
                                .truncate(),
                            )
                            .on_hover_text(ui::clean_text(&p.current_file));
                        });
                        ui.add_space(6.0);
                    }
                } else {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(18.0).color(SKY));
                        ui.label(
                            RichText::new("Waiting for progress details from the engine…")
                                .font(body(13.5))
                                .color(TEXT_SECONDARY),
                        );
                    });
                    ui.add_space(10.0);
                    ui::beam_progress(ui, 0.0, 10.0);
                }

                ui.add_space(14.0);
                ui::hline(ui);
                ui.add_space(12.0);

                ui.horizontal(|ui| {
                    match phase.as_str() {
                        "transferring" => {
                            if ui::button(ui, "Pause", ui::ButtonKind::Secondary) {
                                app.pause_transfer();
                            }
                        }
                        "paused" => {
                            if ui::button(ui, "Resume", ui::ButtonKind::Primary) {
                                app.resume_transfer();
                            }
                        }
                        _ => {}
                    }
                    if ui::button(ui, "Cancel", ui::ButtonKind::Danger) {
                        app.cancel_session();
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(match phase.as_str() {
                                "paused" => "Paused — nothing is lost. Resume when both devices are ready.",
                                "transferring" => "Keep both devices on the same Wi‑Fi until this finishes.",
                                "waiting_accept" => "You can cancel safely while waiting.",
                                _ => "Keep both devices on the same Wi‑Fi and the app open.",
                            })
                            .font(body(12.0))
                            .color(TEXT_DIM),
                        );
                    });
                });
            });

            ui.add_space(12.0);
            if phase == "waiting_accept" && role == "sender" {
                ui::banner(
                    ui,
                    ui::BannerKind::Info,
                    "Nothing is sent until the receiver accepts",
                    "The receiver is reviewing your file list. They’ll see every file, its category and any unsafe-file warnings before deciding.",
                );
            } else if phase == "connecting" {
                ui::banner(
                    ui,
                    ui::BannerKind::Info,
                    "Verify the phrase out loud if you can",
                    "Both devices derive the same short phrase from the encrypted handshake. If the phrases differ, cancel immediately.",
                );
            }
            ui.add_space(8.0);
        });
}

fn phase_label(phase: &str) -> &'static str {
    match phase {
        "connecting" => "Pairing",
        "selecting" => "Selecting files",
        "awaiting_manifest" => "Waiting for file list",
        "manifest_review" => "Review",
        "waiting_accept" => "Waiting for acceptance",
        "preparing" => "Preparing",
        "transferring" => "Transferring",
        "paused" => "Paused",
        "reconnecting" => "Reconnecting",
        _ => "Session",
    }
}

fn progress_copy(phase: &str, role: &str, peer: &str) -> (String, String) {
    let peer = ui::clean_text(peer);
    match phase {
        "connecting" => (
            "Pairing securely…".to_string(),
            format!(
                "Establishing an encrypted session with {peer}. Confirm the verification phrase matches on both devices."
            ),
        ),
        "selecting" => {
            if role == "receiver" {
                (
                    "Waiting for the sender to choose files…".to_string(),
                    format!(
                        "{peer} is picking what to send. The file list will appear here for you to review."
                    ),
                )
            } else {
                (
                    "Choose files to send".to_string(),
                    "Select files and create a sender offer to continue.".to_string(),
                )
            }
        }
        "awaiting_manifest" => (
            "Waiting for the file list…".to_string(),
            format!("{peer} is preparing the list of files. Nothing is transferred yet."),
        ),
        "manifest_review" => (
            "Review the file list".to_string(),
            "Check the files and accept or decline before anything is saved.".to_string(),
        ),
        "waiting_accept" => {
            if role == "receiver" {
                (
                    "Waiting for the sender…".to_string(),
                    format!("Waiting for {peer} to continue after your review."),
                )
            } else {
                (
                    "Waiting for the receiver to accept…".to_string(),
                    format!("Nothing is sent until {peer} accepts the file list."),
                )
            }
        }
        "preparing" => (
            "Preparing the transfer…".to_string(),
            "Setting up encrypted streams and destination folders.".to_string(),
        ),
        "transferring" => {
            if role == "receiver" {
                (
                    "Receiving files…".to_string(),
                    format!("Receiving encrypted files from {peer} over your local network."),
                )
            } else {
                (
                    "Sending files…".to_string(),
                    format!("Sending encrypted files directly to {peer} over your local network."),
                )
            }
        }
        "paused" => (
            "Transfer paused".to_string(),
            "Nothing is lost. Resume when both devices are ready, or cancel to stop.".to_string(),
        ),
        "reconnecting" => (
            "Reconnecting…".to_string(),
            "The connection dropped. Trying to resume the transfer where it left off.".to_string(),
        ),
        _ => (
            "Session in progress".to_string(),
            "Keep both devices on the same Wi‑Fi.".to_string(),
        ),
    }
}

// ===========================================================================
// Result
// ===========================================================================

pub fn result_ui(app: &mut LioraApp, ui: &mut Ui) {
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let phase = app.snap.phase().to_string();
            let result: Option<TransferResult> = app.snap.result.clone();
            let (kind, title, message, reason, files, files_delivered, bytes_delivered) =
                match &result {
                    Some(r) => (
                        if r.kind.is_empty() { phase.clone() } else { r.kind.clone() },
                        if r.title.trim().is_empty() {
                            default_title(&phase).to_string()
                        } else {
                            r.title.clone()
                        },
                        if r.message.trim().is_empty() {
                            default_message(&phase).to_string()
                        } else {
                            r.message.clone()
                        },
                        r.reason,
                        r.files.clone(),
                        r.files_delivered,
                        r.bytes_delivered,
                    ),
                    None => (
                        phase.clone(),
                        default_title(&phase).to_string(),
                        app.snap
                            .error
                            .clone()
                            .unwrap_or_else(|| default_message(&phase).to_string()),
                        None,
                        Vec::new(),
                        0,
                        0,
                    ),
                };

            let (color, icon, headline) = match kind.as_str() {
                "completed" => (ION, Icon::Check, "Transfer complete"),
                "declined" => (SOLAR, Icon::Close, "Transfer declined"),
                "cancelled" => (TEXT_SECONDARY, Icon::Close, "Transfer cancelled"),
                _ => (ROSE, Icon::Warning, "Transfer failed"),
            };

            let subtitle = {
                let mut bits: Vec<String> = Vec::new();
                if let Some(peer) = &app.snap.peer_alias {
                    if !peer.trim().is_empty() {
                        bits.push(format!("with {}", ui::clean_text(peer)));
                    }
                }
                if let Some(id) = &app.snap.session_id_short {
                    if !id.trim().is_empty() {
                        bits.push(format!("session {}", ui::clean_text(id)));
                    }
                }
                if bits.is_empty() {
                    "Your Liora session has ended.".to_string()
                } else {
                    format!("Your Liora session has ended ({}).", bits.join(" · "))
                }
            };
            ui::page_header(ui, headline, &subtitle);

            // ---- Outcome card -------------------------------------------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
                    ui.painter().circle_filled(rect.center(), 28.0, ui::tint(color, 40));
                    ui.painter().circle_stroke(rect.center(), 27.0, Stroke::new(1.5, ui::tint(color, 140)));
                    ui::paint_icon(ui.painter(), icon, rect.shrink(15.0), color);
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(ui::clean_text(&title)).font(heading(25.0)).color(TEXT));
                        ui.add_space(2.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(ui::clean_text(&message))
                                    .font(body(14.0))
                                    .color(TEXT_SECONDARY),
                            )
                            .wrap(),
                        );
                        if let Some(code) = reason {
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(format!("Reference code: {code}"))
                                    .font(mono(11.5))
                                    .color(TEXT_DIM),
                            );
                        }
                    });
                });

                if kind == "completed" && (files_delivered > 0 || bytes_delivered > 0) {
                    ui.add_space(14.0);
                    ui::hline(ui);
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        ui::badge(
                            ui,
                            &format!(
                                "{} file{} delivered",
                                files_delivered,
                                if files_delivered == 1 { "" } else { "s" }
                            ),
                            ION,
                        );
                        ui::badge(
                            ui,
                            &format!("{} verified", ui::format_bytes(bytes_delivered)),
                            SKY,
                        );
                        if app.snap.local_role == "sender" {
                            ui.label(
                                RichText::new("The receiver’s filesystem paths are never disclosed to the sender.")
                                    .font(body(12.0))
                                    .color(TEXT_DIM),
                            );
                        }
                    });
                }
            });

            // ---- Saved files --------------------------------------------
            if !files.is_empty() {
                ui.add_space(14.0);
                ui::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui::section_title(ui, "Saved files");
                        ui::badge(
                            ui,
                            &format!("{} file{}", files.len(), if files.len() == 1 { "" } else { "s" }),
                            ION,
                        );
                    });
                    ui.add_space(4.0);
                    egui::Frame::NONE
                        .fill(CANVAS)
                        .stroke(Stroke::new(1.0, BORDER_SOFT))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ScrollArea::vertical()
                                .id_salt("result-files")
                                .max_height(310.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    egui::Grid::new("result-files-grid")
                                        .num_columns(5)
                                        .striped(true)
                                        .spacing([12.0, 7.0])
                                        .show(ui, |ui| {
                                            for h in ["FILE", "CATEGORY", "SIZE", "SAVED TO", ""] {
                                                ui.label(
                                                    RichText::new(h)
                                                        .font(strong(11.5))
                                                        .color(TEXT_DIM),
                                                );
                                            }
                                            ui.end_row();

                                            for f in &files {
                                                let name = ui::clean_text(if f.name.trim().is_empty() {
                                                    &f.relative_path
                                                } else {
                                                    &f.name
                                                });
                                                ui.add_sized(
                                                    [190.0, 20.0],
                                                    egui::Label::new(
                                                        RichText::new(ui::short_text(&name, 34))
                                                            .font(body(13.0))
                                                            .color(if f.blocked { TEXT_SECONDARY } else { TEXT }),
                                                    )
                                                    .truncate(),
                                                )
                                                .on_hover_text(name);

                                                if f.blocked {
                                                    ui::badge(ui, "Blocked", ROSE);
                                                } else {
                                                    let cat = if f.category_dir.trim().is_empty() {
                                                        ui::title_case(&f.category)
                                                    } else {
                                                        ui::clean_text(&f.category_dir)
                                                    };
                                                    ui.label(
                                                        RichText::new(cat)
                                                            .font(body(12.5))
                                                            .color(ui::category_color(&f.category)),
                                                    );
                                                }

                                                ui.label(
                                                    RichText::new(ui::format_bytes(f.size))
                                                        .font(mono(12.5))
                                                        .color(TEXT_SECONDARY),
                                                );

                                                let path = ui::clean_text(&f.final_path);
                                                let parent = PathBuf::from(&f.final_path)
                                                    .parent()
                                                    .map(|p| p.display().to_string())
                                                    .unwrap_or_default();
                                                let shown = if path.is_empty() {
                                                    if f.blocked { "Not saved".into() } else { "—".into() }
                                                } else {
                                                    ui::short_text(&parent, 34)
                                                };
                                                ui.add_sized(
                                                    [200.0, 20.0],
                                                    egui::Label::new(
                                                        RichText::new(shown)
                                                            .font(mono(11.5))
                                                            .color(TEXT_SECONDARY),
                                                    )
                                                    .truncate(),
                                                )
                                                .on_hover_text(path.clone());

                                                if !f.final_path.trim().is_empty() {
                                                    if ui::link_button(ui, "Show", SKY) {
                                                        engine::open_in_file_manager(
                                                            std::path::Path::new(&f.final_path),
                                                            true,
                                                        );
                                                    }
                                                } else {
                                                    ui.label("");
                                                }
                                                ui.end_row();
                                            }
                                        });
                                });
                        });
                });
            }

            // ---- Actions ------------------------------------------------
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if ui::button(ui, "Open Downloads folder", ui::ButtonKind::Secondary) {
                    app.open_downloads();
                }
                if kind == "completed" && app.snap.local_role == "sender" {
                    if ui::button(ui, "Send more", ui::ButtonKind::Secondary) {
                        app.dismiss_result();
                        app.go(crate::app::Screen::Send);
                    }
                }
                if ui::button(ui, "Done", ui::ButtonKind::Primary) {
                    app.dismiss_result();
                }
            });
            ui.add_space(8.0);
        });
}

fn default_title(phase: &str) -> &'static str {
    match phase {
        "completed" => "Transfer complete",
        "declined" => "Transfer declined",
        "cancelled" => "Transfer cancelled",
        "failed" => "Transfer failed",
        _ => "Session ended",
    }
}

fn default_message(phase: &str) -> &'static str {
    match phase {
        "completed" => "All files were delivered and verified.",
        "declined" => "The receiver declined the files. Nothing was saved.",
        "cancelled" => "The session was cancelled before it finished.",
        "failed" => {
            "The transfer couldn’t finish. Check that both devices are still on the same network and try again."
        }
        _ => "This session has ended.",
    }
}

// ===========================================================================
// Shared phrase card
// ===========================================================================

fn phrase_card(ui: &mut Ui, phrase: &str, fingerprint: Option<&str>) {
    let phrase = ui::clean_text(phrase.trim());
    let fingerprint = fingerprint
        .map(|f| ui::clean_text(f.trim()))
        .filter(|f| !f.is_empty());
    egui::Frame::NONE
        .fill(ui::tint(ION, 18))
        .stroke(Stroke::new(1.0, ui::tint(ION, 90)))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                ui::paint_icon(ui.painter(), Icon::Shield, rect, ION);
                ui.label(
                    RichText::new("Verification phrase")
                        .font(strong(13.0))
                        .color(ION),
                );
            });
            ui.add_space(4.0);
            ui.label(RichText::new(phrase).font(heading(26.0)).color(TEXT));
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(
                    RichText::new("Both devices must show the same words. If they differ, cancel immediately.")
                        .font(body(12.5))
                        .color(TEXT_SECONDARY),
                )
                .wrap(),
            );
            if let Some(fp) = fingerprint {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Device fingerprint")
                            .font(strong(11.5))
                            .color(TEXT_DIM),
                    );
                    ui.label(RichText::new(fp).font(mono(12.0)).color(TEXT_SECONDARY));
                });
            }
        });
}

// Keep clippy quiet about the unused import when building without warnings.
#[allow(dead_code)]
fn _unused(_: ToastKind) {}

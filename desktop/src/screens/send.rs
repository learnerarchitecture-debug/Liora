//! Send: choose files, create a sender offer, or join a receiver's offer.

use eframe::egui::{
    self, Align, Color32, CornerRadius, Layout, Margin, RichText, Stroke, Ui, vec2,
};

use crate::app::LioraApp;
use crate::screens::active_session_strip;
use crate::theme::*;
use crate::ui::{self, Icon};

pub fn ui(app: &mut LioraApp, ui: &mut Ui) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            active_session_strip(app, ui);
            ui::page_header(
                ui,
                "Send",
                "Pick the files, then pair with the receiver on the same Wi‑Fi or LAN.",
            );

            // ---- Step 1: files ------------------------------------------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    step_badge(ui, "1");
                    ui::section_title(ui, "Choose what to send");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui::button(ui, "Choose files…", ui::ButtonKind::Secondary) {
                            app.choose_files();
                        }
                        if ui::button(ui, "Choose folder…", ui::ButtonKind::Secondary) {
                            app.choose_folder();
                        }
                        if !app.selected_paths.is_empty()
                            && ui::button(ui, "Clear", ui::ButtonKind::Ghost)
                        {
                            app.clear_outgoing();
                        }
                    });
                });
                ui.add_space(4.0);

                let selected = app.selected_paths.clone();
                if selected.is_empty() && app.snap.outgoing.is_empty() {
                    ui::soft_card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui::empty_state(
                            ui,
                            "Nothing selected yet",
                            "Choose files or a folder, or drag and drop them anywhere in this window. Folders are sent with their structure intact.",
                        );
                    });
                } else {
                    egui::Frame::NONE
                        .fill(CANVAS)
                        .stroke(Stroke::new(1.0, BORDER_SOFT))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            egui::ScrollArea::vertical()
                                .id_salt("outgoing-files")
                                .max_height(186.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    for (i, path) in selected.iter().enumerate() {
                                        let is_dir = path.is_dir();
                                        let name = path
                                            .file_name()
                                            .map(|n| n.to_string_lossy().into_owned())
                                            .unwrap_or_else(|| path.to_string_lossy().into_owned());
                                        let meta = if is_dir {
                                            "Folder".to_string()
                                        } else {
                                            match std::fs::metadata(path) {
                                                Ok(m) => ui::format_bytes(m.len()),
                                                Err(_) => String::new(),
                                            }
                                        };
                                        ui.horizontal(|ui| {
                                            let (rect, _) =
                                                ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
                                            ui::paint_icon(
                                                ui.painter(),
                                                if is_dir { Icon::Folder } else { Icon::File },
                                                rect,
                                                if is_dir { IRIS_HOVER } else { SKY },
                                            );
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(ui::short_text(&name, 64))
                                                        .font(body(13.5))
                                                        .color(TEXT),
                                                )
                                                .truncate(),
                                            )
                                            .on_hover_text(ui::clean_text(&name));
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if ui::button(ui, "Remove", ui::ButtonKind::Ghost) {
                                                    app.remove_outgoing_at(i);
                                                }
                                                if !meta.is_empty() {
                                                    ui.label(
                                                        RichText::new(meta)
                                                            .font(mono(12.5))
                                                            .color(TEXT_SECONDARY),
                                                    );
                                                }
                                            });
                                        });
                                    }
                                });
                        });
                    ui.add_space(8.0);
                    let items = selected.len().max(app.snap.outgoing.len());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} item{} selected",
                                items,
                                if items == 1 { "" } else { "s" }
                            ))
                            .font(strong(13.5))
                            .color(TEXT),
                        );
                        ui.label(RichText::new("·").color(TEXT_DIM));
                        ui.label(
                            RichText::new(ui::format_bytes(app.snap.outgoing_bytes))
                                .font(mono(13.5))
                                .color(ION),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui::link_button(ui, "Add folder…", SKY) {
                                app.choose_folder();
                            }
                            if ui::link_button(ui, "Add files…", SKY) {
                                app.choose_files();
                            }
                        });
                    });
                }
            });

            ui.add_space(14.0);

            // ---- Step 2: pair -------------------------------------------
            ui.columns(2, |cols| {
                // Option A: sender-hosted offer.
                let ui = &mut cols[0];
                ui::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(292.0);
                    ui.horizontal(|ui| {
                        step_badge(ui, "2");
                        ui::section_title(ui, "Create a sender offer");
                    });
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Show a QR code and an 8-character code. The receiver scans or types it within 30 seconds.",
                            )
                            .font(body(13.5))
                            .color(TEXT_SECONDARY),
                        )
                        .wrap(),
                    );
                    ui.add_space(12.0);
                    let count = app
                        .selected_paths
                        .len()
                        .max(app.snap.outgoing.len());
                    let has_files = count > 0 || !app.selected_paths.is_empty();
                    ui::soft_card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
                            ui::paint_icon(
                                ui.painter(),
                                if has_files { Icon::Check } else { Icon::Warning },
                                rect,
                                if has_files { ION } else { SOLAR },
                            );
                            if has_files {
                                ui.label(
                                    RichText::new(format!(
                                        "{} item{} queued · {}",
                                        count,
                                        if count == 1 { "" } else { "s" },
                                        ui::format_bytes(app.snap.outgoing_bytes)
                                    ))
                                    .font(strong(13.0))
                                    .color(TEXT),
                                );
                            } else {
                                ui.label(
                                    RichText::new("Choose at least one file or folder above first.")
                                        .font(strong(13.0))
                                        .color(SOLAR),
                                );
                            }
                        });
                    });
                    ui.add_space(12.0);
                    if ui::button_enabled(
                        ui,
                        "Create sender offer",
                        ui::ButtonKind::Primary,
                        has_files,
                    ) {
                        app.create_offer("sender");
                    }
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Your device becomes the host. The receiver joins with your code or QR.")
                            .font(body(12.0))
                            .color(TEXT_DIM),
                    );
                });

                // Option B: join the receiver's offer.
                let ui = &mut cols[1];
                ui::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(292.0);
                    ui.horizontal(|ui| {
                        step_badge(ui, "2");
                        ui::section_title(ui, "Join the receiver’s offer");
                    });
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Paste the receiver’s QR link, or type the code shown on their screen.",
                            )
                            .font(body(13.5))
                            .color(TEXT_SECONDARY),
                        )
                        .wrap(),
                    );
                    ui.add_space(10.0);

                    ui::field_caption(ui, "Receiver’s QR link");
                    let qr_resp = ui.add(
                        egui::TextEdit::singleline(&mut app.qr_send)
                            .hint_text("liora://…")
                            .font(mono(13.5))
                            .desired_width(f32::INFINITY)
                            .margin(Margin::symmetric(12, 9)),
                    );
                    ui.add_space(6.0);
                    let mut join_qr_clicked = ui::button(ui, "Join QR", ui::ButtonKind::Secondary);
                    if qr_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        join_qr_clicked = true;
                    }
                    if join_qr_clicked {
                        app.join_qr(&app.qr_send.clone());
                    }

                    ui.add_space(4.0);
                    ui::or_divider(ui);
                    ui.add_space(2.0);

                    ui::field_caption(ui, "Receiver’s code");
                    let code_resp = ui.add(
                        egui::TextEdit::singleline(&mut app.code_send)
                            .hint_text("XXXX-XXXX")
                            .font(mono(18.0))
                            .char_limit(9)
                            .desired_width(f32::INFINITY)
                            .margin(Margin::symmetric(12, 9)),
                    );
                    if code_resp.changed() {
                        app.code_send = ui::normalize_code_input(&app.code_send);
                    }
                    ui.add_space(6.0);
                    let mut join_code_clicked = ui::button(ui, "Join with code", ui::ButtonKind::Secondary);
                    if code_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        join_code_clicked = true;
                    }
                    if join_code_clicked {
                        app.join_code(&app.code_send.clone(), "receiver");
                    }
                });
            });

            ui.add_space(14.0);
            ui::banner(
                ui,
                ui::BannerKind::Info,
                "Same Wi‑Fi or LAN required",
                "Both devices must be on the same local network. Liora connects directly and encrypts the transfer end-to-end — nothing is uploaded to a server.",
            );
            ui.add_space(8.0);
        });
}

pub(crate) fn step_badge(ui: &mut Ui, label: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(26.0, 26.0), egui::Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), 13.0, ui::tint(IRIS, 46));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        strong(13.0),
        IRIS_HOVER,
    );
}

#[allow(dead_code)]
pub(crate) fn accent(color: Color32) -> Color32 {
    color
}

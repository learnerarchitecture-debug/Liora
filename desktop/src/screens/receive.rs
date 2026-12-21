//! Receive: create a receiver offer, or join a sender's offer.

use eframe::egui::{self, Align, Layout, Margin, RichText, Ui, vec2};

use crate::app::LioraApp;
use crate::screens::active_session_strip;
use crate::screens::send::step_badge;
use crate::theme::*;
use crate::ui::{self, Icon};

pub fn ui(app: &mut LioraApp, ui: &mut Ui) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            active_session_strip(app, ui);
            ui::page_header(
                ui,
                "Receive",
                "Open a receiver offer so a sender can reach you, or join the sender’s offer.",
            );

            // ---- Option A: receiver-hosted offer ------------------------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    step_badge(ui, "1");
                    ui::section_title(ui, "Create a receiver offer");
                });
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Your device becomes the host and waits for a sender. Share the QR code or the 8-character code — it stays valid for 30 seconds.",
                        )
                        .font(body(14.0))
                        .color(TEXT_SECONDARY),
                    )
                    .wrap(),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui::button(ui, "Create receiver offer", ui::ButtonKind::Primary) {
                        app.create_offer("receiver");
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Nothing is saved until you review and accept the file list.")
                            .font(body(12.5))
                            .color(TEXT_DIM),
                    );
                });
            });

            ui.add_space(14.0);

            // ---- Option B: join the sender's offer ----------------------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    step_badge(ui, "2");
                    ui::section_title(ui, "Join the sender’s offer");
                });
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Already have a QR link or code from the sender’s screen? Paste it or type it here.",
                        )
                        .font(body(14.0))
                        .color(TEXT_SECONDARY),
                    )
                    .wrap(),
                );
                ui.add_space(12.0);

                ui.columns(2, |cols| {
                    // QR link.
                    let ui = &mut cols[0];
                    ui::soft_card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui::field_caption(ui, "Sender’s QR link");
                        let qr_resp = ui.add(
                            egui::TextEdit::singleline(&mut app.qr_recv)
                                .hint_text("liora://…")
                                .font(mono(13.5))
                                .desired_width(f32::INFINITY)
                                .margin(Margin::symmetric(12, 9)),
                        );
                        ui.add_space(8.0);
                        let mut clicked = ui::button(ui, "Join QR", ui::ButtonKind::Secondary);
                        if qr_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            clicked = true;
                        }
                        if clicked {
                            app.join_qr(&app.qr_recv.clone());
                        }
                        ui.label(
                            RichText::new("Paste the whole liora:// link from the sender.")
                                .font(body(12.0))
                                .color(TEXT_DIM),
                        );
                    });

                    // Code.
                    let ui = &mut cols[1];
                    ui::soft_card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui::field_caption(ui, "Sender’s code");
                        let code_resp = ui.add(
                            egui::TextEdit::singleline(&mut app.code_recv)
                                .hint_text("XXXX-XXXX")
                                .font(mono(18.0))
                                .char_limit(9)
                                .desired_width(f32::INFINITY)
                                .margin(Margin::symmetric(12, 9)),
                        );
                        if code_resp.changed() {
                            app.code_recv = ui::normalize_code_input(&app.code_recv);
                        }
                        ui.add_space(8.0);
                        let mut clicked = ui::button(ui, "Join with code", ui::ButtonKind::Secondary);
                        if code_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            clicked = true;
                        }
                        if clicked {
                            app.join_code(&app.code_recv.clone(), "sender");
                        }
                        ui.label(
                            RichText::new("Type the 8 characters exactly as shown, without spaces.")
                                .font(body(12.0))
                                .color(TEXT_DIM),
                        );
                    });
                });
            });

            ui.add_space(14.0);

            // ---- Saved destination + LAN note ---------------------------
            ui::banner(
                ui,
                ui::BannerKind::Info,
                "Review before saving",
                "When a sender connects, you’ll see the full file list, categories and any unsafe-file warnings before anything is saved.",
            );
            ui.add_space(10.0);
            ui::soft_card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
                    ui::paint_icon(ui.painter(), Icon::Folder, rect, ION);
                    ui.label(
                        RichText::new("Received files are sorted into category folders inside:")
                            .font(body(13.0))
                            .color(TEXT_SECONDARY),
                    );
                });
                let root = if app.snap.download_root.trim().is_empty() {
                    app.engine.download_root.display().to_string()
                } else {
                    app.snap.download_root.clone()
                };
                ui.add(
                    egui::Label::new(RichText::new(root).font(mono(12.5)).color(TEXT))
                        .wrap()
                        .selectable(true),
                );
            });
            ui.add_space(8.0);
        });
}

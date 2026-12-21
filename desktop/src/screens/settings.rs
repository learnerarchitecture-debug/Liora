//! Settings: device alias, storage locations, about and shortcuts.

use std::path::PathBuf;

use eframe::egui::{self, Align, Layout, Margin, RichText, ScrollArea, Sense, Ui, vec2};

use crate::app::{LioraApp, ToastKind, VERSION};
use crate::engine;
use crate::theme::*;
use crate::ui::{self, Icon};

pub fn ui(app: &mut LioraApp, ui: &mut Ui) {
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui::page_header(
                ui,
                "Settings",
                "Your device identity, storage locations and app information.",
            );

            // ---- Alias ---------------------------------------------------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                    ui::paint_icon(ui.painter(), Icon::Shield, rect, IRIS_HOVER);
                    ui::section_title(ui, "Device alias");
                });
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Shown to the other device while pairing. Keep it recognizable, not personal.",
                        )
                        .font(body(13.0))
                        .color(TEXT_SECONDARY),
                    )
                    .wrap(),
                );
                ui.add_space(10.0);
                ui::field_caption(ui, "Alias");
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut app.alias_input)
                        .hint_text("e.g. Ayush’s Laptop")
                        .font(body(15.0))
                        .char_limit(48)
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(12, 10)),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let can_save = !app.alias_input.trim().is_empty();
                    if ui::button_enabled(ui, "Save alias", ui::ButtonKind::Primary, can_save) {
                        app.save_alias();
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && can_save {
                        app.save_alias();
                    }
                    ui.label(
                        RichText::new(format!(
                            "Currently advertised as “{}”",
                            ui::clean_text(if app.snap.local_alias.trim().is_empty() {
                                app.engine.alias.as_str()
                            } else {
                                app.snap.local_alias.as_str()
                            })
                        ))
                        .font(body(12.5))
                        .color(TEXT_DIM),
                    );
                });
            });

            ui.add_space(14.0);

            // ---- Storage -------------------------------------------------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                    ui::paint_icon(ui.painter(), Icon::Folder, rect, ION);
                    ui::section_title(ui, "Storage");
                });
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Received files are sorted into category folders inside your download folder after you accept. Your identity and small app state live in the data folder.",
                        )
                        .font(body(13.0))
                        .color(TEXT_SECONDARY),
                    )
                    .wrap(),
                );
                ui.add_space(12.0);

                let data_dir = app.engine.data_dir.display().to_string();
                let download_root = if app.snap.download_root.trim().is_empty() {
                    app.engine.download_root.display().to_string()
                } else {
                    app.snap.download_root.clone()
                };

                // Clone the paths into locals: `path_row` takes `&mut LioraApp`,
                // so borrowing `app.engine.*` inline would conflict with it.
                let data_dir_buf = app.engine.data_dir.clone();
                path_row(app, ui, "Data folder", &data_dir, &data_dir_buf);
                ui.add_space(8.0);
                let download_root_buf = app.engine.download_root.clone();
                path_row(app, ui, "Download folder", &download_root, &download_root_buf);
            });

            ui.add_space(14.0);

            // ---- About ---------------------------------------------------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(58.0, 58.0), Sense::hover());
                    ui::paint_mark(ui.painter(), rect, true);
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Liora").font(heading(26.0)).color(TEXT));
                        ui.label(
                            RichText::new("Yours alone. Nearby.")
                                .font(heading(15.0))
                                .color(mix(SKY, ION, 0.55)),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui::badge(ui, &format!("Version {VERSION}"), TEXT_SECONDARY);
                    });
                });
                ui.add_space(12.0);
                ui.label(
                    RichText::new("Private by design. No account, no cloud, no tracking.")
                        .font(strong(15.0))
                        .color(TEXT),
                );
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Liora moves files directly between devices on your local network. There is no server in the middle, no sign-up, and nothing to sync. Every session is paired with a one-time code and confirmed with a short phrase both devices must match.",
                        )
                        .font(body(13.5))
                        .color(TEXT_SECONDARY),
                    )
                    .wrap(),
                );
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    ui::badge(ui, "No account", ION);
                    ui::badge(ui, "No cloud", SKY);
                    ui::badge(ui, "No tracking", IRIS_HOVER);
                });
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Native Windows app · Rust + egui · Built by Ayush Gupta")
                        .font(body(12.0))
                        .color(TEXT_DIM),
                );
            });

            ui.add_space(14.0);

            // ---- Shortcuts ----------------------------------------------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui::section_title(ui, "Keyboard shortcuts");
                ui.add_space(6.0);
                egui::Grid::new("shortcut-grid")
                    .num_columns(2)
                    .spacing([28.0, 6.0])
                    .show(ui, |ui| {
                        for (keys, action) in [
                            ("Ctrl + 1 … 5", "Jump to Home, Send, Receive, Radar or Settings"),
                            ("Ctrl + O", "Choose files to send"),
                            ("Enter / Space", "Activate the focused button"),
                            ("Esc", "Go back from a tab detour or close a confirmation"),
                        ] {
                            ui.label(RichText::new(keys).font(mono(12.5)).color(SKY));
                            ui.label(RichText::new(action).font(body(13.0)).color(TEXT_SECONDARY));
                            ui.end_row();
                        }
                    });
            });
            ui.add_space(8.0);
        });
}

fn path_row(app: &mut LioraApp, ui: &mut Ui, label: &str, path: &str, path_buf: &PathBuf) {
    ui::soft_card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(label)
                    .font(strong(12.5))
                    .color(TEXT_SECONDARY),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui::button(ui, "Open", ui::ButtonKind::Ghost) {
                    let _ = std::fs::create_dir_all(path_buf);
                    engine::open_in_file_manager(path_buf, false);
                }
                if ui::button(ui, "Copy", ui::ButtonKind::Ghost) {
                    ui.ctx().copy_text(path.to_string());
                    app.toast(ToastKind::Info, "Path copied.");
                }
            });
        });
        ui.add(
            egui::Label::new(
                RichText::new(path)
                    .font(mono(12.5))
                    .color(TEXT),
            )
            .wrap()
            .selectable(true),
        );
    });
    let _ = Sense::hover();
    let _ = vec2(0.0, 0.0);
}

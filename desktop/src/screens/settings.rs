//! Settings: device alias, storage locations, about and shortcuts.

use std::path::PathBuf;

use eframe::egui::{self, Align, Layout, Margin, RichText, ScrollArea, Sense, Ui, vec2};

use crate::app::{LioraApp, ToastKind, VERSION};
use crate::engine;
use crate::theme::*;
use crate::ui::{self, Icon};
use crate::update::{self, UpdateStatus};

pub fn ui(app: &mut LioraApp, ui: &mut Ui) {
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui::page_header(
                ui,
                "Settings",
                "Your device identity, storage locations and app information.",
            );

            // ---- Updates (top of Settings so it is always visible) -------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                update_section(app, ui);
            });

            ui.add_space(14.0);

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

                ui.add_space(12.0);
                ui::field_caption(ui, "Save layout");
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Category folders group files by type. Single folder saves everything under one root you pick. \"As shared\" recreates the sender's folders and file names exactly as they were shared — no category sorting.",
                        )
                        .font(body(12.5))
                        .color(TEXT_SECONDARY),
                    )
                    .wrap(),
                );
                ui.add_space(6.0);
                let mut layout = app.snap.storage_layout.clone();
                let mut changed = false;
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .radio_value(&mut layout, "categories".to_string(), "Category folders")
                        .changed()
                    {
                        changed = true;
                    }
                    if ui
                        .radio_value(&mut layout, "single_folder".to_string(), "Single folder")
                        .changed()
                    {
                        changed = true;
                    }
                    if ui
                        .radio_value(&mut layout, "as_shared".to_string(), "As shared")
                        .changed()
                    {
                        changed = true;
                    }
                });
                if changed && layout != app.snap.storage_layout {
                    app.set_storage_layout(&layout, None);
                }
                ui.add_space(6.0);
                if ui::button(ui, "Choose save folder…", ui::ButtonKind::Secondary) {
                    app.choose_storage_root();
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("Current root: {download_root}"))
                        .font(body(12.0))
                        .color(TEXT_DIM),
                );
            });

            ui.add_space(14.0);

            // ---- Transfer speed -----------------------------------------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                    ui::paint_icon(ui.painter(), Icon::Clock, rect, ION);
                    ui::section_title(ui, "Transfer speed");
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(if app.snap.bandwidth_limit_bps == 0 {
                        "Unlimited — Liora uses as much of the local link as it can.".to_string()
                    } else {
                        format!(
                            "Capped at {}/s.",
                            ui::format_bytes(app.snap.bandwidth_limit_bps)
                        )
                    })
                    .font(body(13.0))
                    .color(TEXT),
                );
                ui.add_space(6.0);
                ui::field_caption(ui, "Limit");
                let mut chosen: Option<u64> = None;
                ui.horizontal_wrapped(|ui| {
                    for (label, bps) in [
                        ("Unlimited", 0u64),
                        ("2 MB/s", 2 * 1024 * 1024),
                        ("5 MB/s", 5 * 1024 * 1024),
                        ("10 MB/s", 10 * 1024 * 1024),
                        ("20 MB/s", 20 * 1024 * 1024),
                        ("50 MB/s", 50 * 1024 * 1024),
                    ] {
                        let selected = app.snap.bandwidth_limit_bps == bps;
                        if ui::button(
                            ui,
                            label,
                            if selected {
                                ui::ButtonKind::Primary
                            } else {
                                ui::ButtonKind::Secondary
                            },
                        ) {
                            chosen = Some(bps);
                        }
                    }
                });
                if let Some(bps) = chosen {
                    if bps != app.snap.bandwidth_limit_bps {
                        app.set_bandwidth_limit(bps);
                    }
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "A lower limit keeps the device responsive and leaves room for other traffic. Remembered across restarts.",
                    )
                    .font(body(12.0))
                    .color(TEXT_DIM),
                );
            });

            ui.add_space(14.0);

            // ---- Appearance ---------------------------------------------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                    ui::paint_icon(ui.painter(), Icon::Settings, rect, IRIS_HOVER);
                    ui::section_title(ui, "Appearance");
                });
                ui.add_space(6.0);
                ui::field_caption(ui, "Theme");
                let mut theme = app.prefs.theme_mode.clone();
                let mut theme_changed = false;
                ui.horizontal(|ui| {
                    if ui.radio_value(&mut theme, "system".to_string(), "System").changed() {
                        theme_changed = true;
                    }
                    if ui.radio_value(&mut theme, "light".to_string(), "Light").changed() {
                        theme_changed = true;
                    }
                    if ui.radio_value(&mut theme, "dark".to_string(), "Dark").changed() {
                        theme_changed = true;
                    }
                });
                if theme_changed {
                    let mode = match theme.as_str() {
                        "light" => ThemeMode::Light,
                        "dark" => ThemeMode::Dark,
                        _ => ThemeMode::System,
                    };
                    app.set_theme_mode(ui.ctx(), mode);
                }
                ui.add_space(6.0);
                let mut reduced = app.prefs.reduced_motion;
                if ui
                    .checkbox(
                        &mut reduced,
                        RichText::new("Reduce motion (calmer transitions)")
                            .font(body(13.5))
                            .color(TEXT),
                    )
                    .changed()
                {
                    app.prefs.reduced_motion = reduced;
                    app.save_prefs();
                }
            });

            ui.add_space(14.0);

            // ---- Language -------------------------------------------------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                    ui::paint_icon(ui.painter(), Icon::Settings, rect, IRIS_HOVER);
                    ui::section_title(ui, "Language");
                });
                ui.add_space(6.0);
                let mut lang = app.ui_language.clone();
                ui.horizontal(|ui| {
                    if ui.radio_value(&mut lang, "en".to_string(), "English").changed() {
                        app.ui_language = lang.clone();
                        app.prefs.language = lang;
                        app.save_prefs();
                    }
                    ui.label(
                        RichText::new("(Hindi — coming after v1.0)")
                            .font(body(12.5))
                            .color(TEXT_DIM),
                    );
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "The interface is built for localization: strings are centralized and numbers/dates are formatted per locale. English ships in v1.0.",
                    )
                    .font(body(12.0))
                    .color(TEXT_DIM),
                );
            });

            ui.add_space(14.0);

            // ---- Behaviour ----------------------------------------------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                    ui::paint_icon(ui.painter(), Icon::Settings, rect, IRIS_HOVER);
                    ui::section_title(ui, "Behaviour");
                });
                ui.add_space(6.0);
                let mut auto_open = app.prefs.auto_open_folder;
                if ui
                    .checkbox(
                        &mut auto_open,
                        RichText::new("Open the download folder when a receive completes")
                            .font(body(13.5))
                            .color(TEXT),
                    )
                    .changed()
                {
                    app.prefs.auto_open_folder = auto_open;
                    app.save_prefs();
                }
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Run a command after each transfer")
                        .font(strong(13.0))
                        .color(TEXT),
                );
                let mut command = app.prefs.post_transfer_command.clone();
                let edited = ui
                    .add(
                        egui::TextEdit::singleline(&mut command)
                            .hint_text("e.g. your backup script — LIORA_DOWNLOAD_ROOT is set for it")
                            .font(mono(12.0)),
                    )
                    .lost_focus();
                if edited && command != app.prefs.post_transfer_command {
                    app.prefs.post_transfer_command = command.clone();
                    app.save_prefs();
                }
                ui.add_space(2.0);
                ui.label(
                    RichText::new(
                        "Off by default. Runs through the system shell on this PC once each time a \
                         transfer completes. Only add commands you trust.",
                    )
                    .font(body(11.5))
                    .color(TEXT_DIM),
                );
                ui.add_space(4.0);
                let mut launch = app.prefs.launch_at_login;
                if ui
                    .checkbox(
                        &mut launch,
                        RichText::new("Start Liora when I sign in to this computer")
                            .font(body(13.5))
                            .color(TEXT),
                    )
                    .changed()
                {
                    app.set_launch_at_login(launch);
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Both options are off by default and stored only on this device.")
                        .font(body(12.0))
                        .color(TEXT_DIM),
                );
            });

            ui.add_space(14.0);

            // ---- Security ------------------------------------------------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                    ui::paint_icon(ui.painter(), Icon::Shield, rect, ION);
                    ui::section_title(ui, "Security");
                });
                ui.add_space(6.0);
                for (title, detail) in [
                    (
                        "Pairing capture shield",
                        "While a pairing QR or code is on screen, Windows excludes the Liora window from screenshots and recording.",
                    ),
                    (
                        "Verified updates",
                        "Updates fail closed: the installer must match GitHub's published SHA-256 digest before it is saved or launched, and installing always takes a tap.",
                    ),
                    (
                        "Local-only sessions",
                        "Every transfer stays on your LAN with TLS 1.3 (X25519MLKEM768), hybrid signatures and a one-time code. No account, cloud or telemetry.",
                    ),
                ] {
                    ui.label(RichText::new(title).font(strong(13.0)).color(TEXT));
                    ui.add(
                        egui::Label::new(
                            RichText::new(detail)
                                .font(body(12.5))
                                .color(TEXT_SECONDARY),
                        )
                        .wrap(),
                    );
                    ui.add_space(6.0);
                }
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
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "The transfer engine is Beam — Liora's direct, private, end-to-end-encrypted LAN stack (wire protocol liora/1).",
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
                    RichText::new("Native Windows app · Rust + egui · Built by Ayush Gupta · © 2026 Ayush Gupta")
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

fn update_section(app: &mut LioraApp, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Updates").font(strong(14.5)).color(TEXT));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui::badge(ui, "Foreground check only", ION);
        });
    });
    ui.add_space(3.0);
    ui.add(
        egui::Label::new(
            RichText::new(
                "Liora checks GitHub once when it opens in the foreground (and whenever you ask) — never in the background. It contacts only the official GitHub repository; no identifiers, accounts or telemetry are involved.",
            )
            .font(body(12.5))
            .color(TEXT_SECONDARY),
        )
        .wrap(),
    );
    ui.add_space(10.0);

    let status = app.update.status.clone();
    match status {
        UpdateStatus::Idle => {
            ui.label(
                RichText::new(format!(
                    "You're running Liora {VERSION}. Check GitHub Releases for a newer version."
                ))
                .font(body(13.0))
                .color(TEXT_SECONDARY),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui::button(ui, "Check for updates", ui::ButtonKind::Primary) {
                    app.update.check(&ctx, VERSION);
                }
                if ui::button(ui, "View releases on GitHub", ui::ButtonKind::Ghost) {
                    app.update.open_releases_page();
                }
            });
        }
        UpdateStatus::Checking => {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(16.0).color(SKY));
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Checking GitHub Releases…")
                        .font(body(13.0))
                        .color(TEXT_SECONDARY),
                );
            });
        }
        UpdateStatus::UpToDate { latest } => {
            ui.label(
                RichText::new(format!(
                    "You're up to date — the latest release is v{latest}."
                ))
                .font(body(13.0))
                .color(ION),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui::button(ui, "Check again", ui::ButtonKind::Secondary) {
                    app.update.check(&ctx, VERSION);
                }
                if ui::button(ui, "View releases", ui::ButtonKind::Ghost) {
                    app.update.open_releases_page();
                }
            });
        }
        UpdateStatus::NoReleases => {
            ui.label(
                RichText::new(
                    "No GitHub releases have been published yet — you're running a test build.",
                )
                .font(body(13.0))
                .color(SOLAR),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui::button(ui, "Check again", ui::ButtonKind::Secondary) {
                    app.update.check(&ctx, VERSION);
                }
                if ui::button(ui, "Open repository", ui::ButtonKind::Ghost) {
                    app.update.open_releases_page();
                }
            });
        }
        UpdateStatus::Available { release, asset } => {
            let digest_ok = asset.as_ref().and_then(|a| a.digest_hex()).is_some();
            ui.label(
                RichText::new(format!("Liora v{} is available", release.version))
                    .font(strong(15.0))
                    .color(TEXT),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(format!(
                    "You're on v{VERSION}. Nothing is downloaded unless you choose to install it."
                ))
                .font(body(12.5))
                .color(TEXT_SECONDARY),
            );
            if !release.notes.is_empty() {
                ui.add_space(6.0);
                ui::soft_card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::ScrollArea::vertical()
                        .max_height(140.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(ui::clean_text(&release.notes))
                                        .font(body(12.5))
                                        .color(TEXT_SECONDARY),
                                )
                                .wrap(),
                            );
                        });
                });
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if asset.is_some()
                    && digest_ok
                    && ui::button(ui, "Download & install update", ui::ButtonKind::Primary)
                {
                    app.update.download_and_install(&ctx, VERSION);
                }
                if ui::button(ui, "Open release page", ui::ButtonKind::Secondary) {
                    app.update.open_url(&release.html_url);
                }
                if ui::button(ui, "Check again", ui::ButtonKind::Ghost) {
                    app.update.check(&ctx, VERSION);
                }
            });
            if asset.is_none() {
                ui.add_space(4.0);
                let note = if cfg!(target_os = "windows") {
                    "This release has no Windows installer attached — use the release page instead."
                } else {
                    "In-app updates aren't available for this platform yet — download the package from the release page instead."
                };
                ui.label(RichText::new(note).font(body(12.0)).color(TEXT_DIM));
            } else if !digest_ok {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "This release doesn't publish a SHA-256 digest for the installer, so Liora won't download it automatically — use the release page instead.",
                    )
                    .font(body(12.0))
                    .color(SOLAR),
                );
            } else {
                ui.add_space(4.0);
                ui.label(
                    RichText::new("The download will be verified against the release's SHA-256 digest before it is offered.")
                        .font(body(12.0))
                        .color(ION),
                );
            }
        }
        UpdateStatus::Downloading {
            release,
            asset,
            received,
            total,
        } => {
            ui.label(
                RichText::new(format!("Downloading {}…", asset.name))
                    .font(body(13.0))
                    .color(TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            let fraction = match total {
                Some(t) if t > 0 => (received as f32 / t as f32).clamp(0.0, 1.0),
                _ => 0.0,
            };
            ui.add(
                egui::ProgressBar::new(fraction)
                    .show_percentage()
                    .animate(true),
            );
            ui.add_space(4.0);
            let detail = match total {
                Some(t) if t > 0 => {
                    format!("{} of {}", ui::format_bytes(received), ui::format_bytes(t))
                }
                _ => format!("{} downloaded", ui::format_bytes(received)),
            };
            ui.label(
                RichText::new(format!("Liora v{} · {detail}", release.version))
                    .font(body(12.0))
                    .color(TEXT_DIM),
            );
        }
        UpdateStatus::Downloaded {
            release,
            path,
            launched,
        } => {
            if launched {
                ui.label(
                    RichText::new(format!("Liora v{} installer launched", release.version))
                        .font(body(13.0))
                        .color(ION),
                );
                ui.label(
                    RichText::new(
                        "Follow the installer's prompts to finish updating. Liora may need to close while files are replaced.",
                    )
                    .font(body(12.5))
                    .color(TEXT_SECONDARY),
                );
            } else {
                ui.label(
                    RichText::new("Installer downloaded")
                        .font(body(13.0))
                        .color(TEXT),
                );
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new(path.display().to_string())
                    .font(mono(11.5))
                    .color(TEXT_DIM),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui::button(ui, "Open installer again", ui::ButtonKind::Secondary) {
                    match update::launch_installer(&path) {
                        Ok(()) => app.toast(ToastKind::Info, "Installer launched."),
                        Err(e) => app.toast(ToastKind::Error, e),
                    }
                }
                if ui::button(ui, "Show in folder", ui::ButtonKind::Ghost) {
                    engine::open_in_file_manager(&path, true);
                }
                if ui::button(ui, "Open release page", ui::ButtonKind::Ghost) {
                    app.update.open_url(&release.html_url);
                }
                if ui::button(ui, "Check again", ui::ButtonKind::Ghost) {
                    app.update.check(&ctx, VERSION);
                }
            });
        }
        UpdateStatus::Failed { message } => {
            ui.label(
                RichText::new(format!("Update check failed: {message}"))
                    .font(body(13.0))
                    .color(ROSE),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui::button(ui, "Try again", ui::ButtonKind::Secondary) {
                    app.update.check(&ctx, VERSION);
                }
                if ui::button(ui, "Open releases page", ui::ButtonKind::Ghost) {
                    app.update.open_releases_page();
                }
            });
        }
    }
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
            egui::Label::new(RichText::new(path).font(mono(12.5)).color(TEXT))
                .wrap()
                .selectable(true),
        );
    });
    let _ = Sense::hover();
    let _ = vec2(0.0, 0.0);
}

//! Trusted: locally trusted devices, trusted-only mode, trusted receive, and
//! nearby armed peers (doc 03 §2.1 "Trusted", doc 06 §6.4).

use eframe::egui::{self, RichText, Ui};

use crate::app::LioraApp;
use crate::screens::active_session_strip;
use crate::theme::*;
use crate::ui::{self, Icon};

/// Format a Unix-milliseconds timestamp as a short local date/time label.
fn fmt_ms(ms: u64) -> String {
    if ms == 0 {
        return "—".into();
    }
    let secs = ms / 1000;
    let (y, mo, d, h, mi) = unix_to_parts(secs);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}")
}

/// Minimal civil-from-days conversion (no external date crate needed).
fn unix_to_parts(secs: u64) -> (u64, u64, u64, u64, u64) {
    let days = (secs / 86400) as i64;
    let tod = secs % 86400;
    let h = tod / 3600;
    let mi = (tod % 3600) / 60;
    // Howard Hinnant's civil_from_days algorithm.
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as u64, m, d, h, mi)
}

pub fn ui(app: &mut LioraApp, ui: &mut Ui) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            active_session_strip(app, ui);
            ui::page_header(
                ui,
                "Trusted",
                "Devices you've paired before can reconnect without a new code. Trust is explicit and revocable.",
            );

            // ---- Trust-store integrity warning ---------------------------
            if let Some(w) = app.snap.trust_warning.clone() {
                ui::banner(ui, ui::BannerKind::Warning, "Trusted list reset", &w);
                ui.add_space(10.0);
            }

            // ---- Trust this device (opt-in after QR/CODE) ----------------
            if app.snap.can_trust_peer {
                ui::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.colored_label(ION, "＋");
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Trust the device you just paired?")
                                    .font(strong(14.5))
                                    .color(TEXT),
                            );
                            ui.label(
                                RichText::new(
                                    "It will be able to reconnect later without a QR code or 8-character code. You can revoke it any time.",
                                )
                                .font(body(12.5))
                                .color(TEXT_SECONDARY),
                            );
                        });
                    });
                    ui.add_space(10.0);
                    if ui::button(ui, "Trust this device", ui::ButtonKind::Primary) {
                        app.trust_peer();
                    }
                });
                ui.add_space(14.0);
            }

            // ---- Trusted-only mode ---------------------------------------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
                    ui::paint_icon(ui.painter(), Icon::Shield, rect, if app.snap.trusted_only { ION } else { TEXT_SECONDARY });
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Trusted-only mode")
                                .font(strong(14.5))
                                .color(TEXT),
                        );
                        ui.label(
                            RichText::new(
                                "Block new QR/code pairing. Only devices on your trusted list can connect.",
                            )
                            .font(body(12.5))
                            .color(TEXT_SECONDARY),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut on = app.snap.trusted_only;
                        if ui.toggle_value(&mut on, "").clicked() {
                            app.set_trusted_only(on);
                        }
                    });
                });
            });

            ui.add_space(14.0);

            // ---- Trusted receive -----------------------------------------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                let always = app.snap.trusted_receive_always;
                let persistent = app.snap.trusted_receive.persistent;
                let armed = app.snap.trusted_receive.armed;
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
                    ui::paint_icon(ui.painter(), Icon::Radar, rect, if armed { ION } else { TEXT_SECONDARY });
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Trusted receive")
                                .font(strong(14.5))
                                .color(TEXT),
                        );
                        if persistent {
                            ui.label(
                                RichText::new(format!(
                                    "Always on — listening on port {}. You still approve every transfer.",
                                    app.snap.trusted_receive.port
                                ))
                                .font(body(12.5))
                                .color(ION),
                            );
                        } else if armed {
                            let secs = app.snap.trusted_receive.expires_in_ms / 1000;
                            ui.label(
                                RichText::new(format!(
                                    "Armed — listening on port {} for {}s. Only trusted devices can connect.",
                                    app.snap.trusted_receive.port, secs
                                ))
                                .font(body(12.5))
                                .color(ION),
                            );
                        } else {
                            ui.label(
                                RichText::new(
                                    "Let trusted devices reconnect to you without a code. You still approve every transfer.",
                                )
                                .font(body(12.5))
                                .color(TEXT_SECONDARY),
                            );
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut on = always;
                        if ui.toggle_value(&mut on, "").clicked() {
                            app.set_trusted_receive_always(on);
                        }
                    });
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(if always {
                        "Always receive: stay ready without re-arming. Pauses when Liora closes; you still approve each transfer."
                    } else {
                        "Turn on \"Always receive\" to stay ready, or arm a one-off 5-minute window below."
                    })
                    .font(body(12.0))
                    .color(TEXT_DIM),
                );
                let has_trusted = app.snap.has_trusted_devices();
                let disabled = !has_trusted || app.snap.trust_warning.is_some();
                if disabled {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            if app.snap.trust_warning.is_some() {
                                "Re-pair a device first."
                            } else {
                                "Trust a device first."
                            },
                        )
                        .font(body(12.0))
                        .color(TEXT_DIM),
                    );
                }
                if !always {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if armed {
                            if ui::button(ui, "Stop", ui::ButtonKind::Secondary) {
                                app.stop_trusted_receive();
                            }
                        } else if ui::button_enabled(
                            ui,
                            "Arm for 5 minutes",
                            ui::ButtonKind::Primary,
                            !disabled,
                        ) {
                            app.arm_trusted_receive();
                        }
                    });
                }
            });

            ui.add_space(14.0);

            // ---- Nearby armed trusted peers ------------------------------
            // Clone the reachable endpoints up front so the Send buttons can
            // borrow `app` mutably without conflicting with the peer list.
            let armed_peers: Vec<(String, Vec<String>, u16)> = app
                .snap
                .peers
                .iter()
                .filter(|p| p.can_trusted_receive)
                .map(|p| (p.name.clone(), p.addresses.clone(), p.port))
                .collect();
            if !armed_peers.is_empty() {
                ui::section_title(ui, "Nearby, ready to receive");
                ui.add_space(6.0);
                for (name, addresses, port) in armed_peers {
                    ui::soft_card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(name.clone())
                                        .font(strong(14.0))
                                        .color(TEXT),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "Armed for trusted receive · {}",
                                        addresses.join(", ")
                                    ))
                                    .font(body(12.0))
                                    .color(TEXT_SECONDARY),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui::button(ui, "Send", ui::ButtonKind::Primary) {
                                    if let Some(addr) = addresses.first() {
                                        app.join_trusted(addr, port);
                                    }
                                }
                            });
                        });
                    });
                    ui.add_space(8.0);
                }
                ui.add_space(6.0);
            }

            // ---- Trusted device list -------------------------------------
            ui::section_title(ui, "Trusted devices");
            ui.add_space(6.0);
            if app.snap.trusted_devices.is_empty() {
                ui::soft_card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
                        ui::paint_icon(ui.painter(), Icon::Shield, rect, TEXT_DIM);
                        ui.label(
                            RichText::new(
                                "No trusted devices yet. Pair once with a QR code or 8-character code, then choose “Trust this device.”",
                            )
                            .font(body(13.0))
                            .color(TEXT_SECONDARY),
                        );
                    });
                });
            } else {
                for device in app.snap.trusted_devices.clone() {
                    ui::card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(device.alias.clone())
                                        .font(strong(15.0))
                                        .color(TEXT),
                                );
                                ui.label(
                                    RichText::new(format!("Fingerprint  {}", device.fingerprint))
                                        .font(mono(12.0))
                                        .color(TEXT_SECONDARY),
                                );
                                ui.label(
                                    RichText::new(format!("Phrase  {}", device.phrase))
                                        .font(mono(12.0))
                                        .color(TEXT_DIM),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "Trusted {} · last used {}",
                                        fmt_ms(device.paired_at_ms),
                                        fmt_ms(device.last_seen_ms)
                                    ))
                                    .font(body(11.5))
                                    .color(TEXT_DIM),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let mut auto = device.auto_accept;
                                let resp = ui.toggle_value(&mut auto, "Auto-accept");
                                let resp = ui::hover_tip(
                                    resp,
                                    "Skip the Approve tap for files from this device. \
                                     The manifest is still validated and the dangerous-file gate still runs.",
                                );
                                if resp.clicked() {
                                    app.set_device_auto_accept(&device.id, auto);
                                }
                                if ui::button(ui, "Forget", ui::ButtonKind::Danger) {
                                    app.forget_peer(&device.id);
                                }
                            });
                        });
                    });
                    ui.add_space(8.0);
                }
            }

            ui.add_space(10.0);
            ui.label(
                RichText::new(
                    "Trust entries store only public keys, an alias, and the verification phrase — never session keys or files. Forgetting a device ends any active session with it.",
                )
                .font(body(12.0))
                .color(TEXT_DIM),
            );
            ui.add_space(8.0);
        });
}

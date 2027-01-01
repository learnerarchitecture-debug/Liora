//! Radar: read-only reachability scan of the local network. "Look, don't touch."

use eframe::egui::{self, Align, Layout, RichText, ScrollArea, Ui, vec2};

use crate::app::{LioraApp, Screen};
use crate::theme::*;
use crate::ui::{self, Icon};

pub fn ui(app: &mut LioraApp, ui: &mut Ui) {
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui::page_header(
                ui,
                "Radar",
                "A quick, polite look at which devices are reachable on your local network.",
            );

            // ---- Notice --------------------------------------------------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(46.0, 46.0), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 23.0, ui::tint(SKY, 34));
                    ui::paint_icon(ui.painter(), Icon::Radar, rect.shrink(11.0), SKY);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Look, don’t touch.").font(heading(24.0)).color(TEXT));
                        ui.add_space(2.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "Liora only checks whether hosts are reachable with a TCP connect. It never logs in, reads data, exploits services, or changes anything on other devices.",
                                )
                                .font(body(13.5))
                                .color(TEXT_SECONDARY),
                            )
                            .wrap(),
                        );
                    });
                });
            });

            ui.add_space(14.0);

            // ---- Scan controls ------------------------------------------
            let radar = app.snap.radar.clone();
            // Discovered Liora devices advertise an alias + LAN addresses; map
            // each address to its name so reachable devices can be labelled.
            let peer_names: std::collections::HashMap<String, String> = app
                .snap
                .peers
                .iter()
                .flat_map(|p| p.addresses.iter().map(move |a| (a.clone(), p.name.clone())))
                .collect();
            let liora_peers = app.snap.peers.clone();
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if radar.scanning {
                        ui::button_enabled(ui, "Scanning…", ui::ButtonKind::Primary, false);
                        ui.add(egui::Spinner::new().size(20.0).color(ION));
                    } else if ui::button(ui, "Scan LAN", ui::ButtonKind::Primary) {
                        app.radar_scan();
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Only your own local subnet is scanned, one address at a time.")
                            .font(body(12.5))
                            .color(TEXT_DIM),
                    );
                });

                ui.add_space(12.0);
                ui.columns(3, |cols| {
                    info_stat(
                        &mut cols[0],
                        "Interface",
                        if radar.iface.trim().is_empty() { "—" } else { radar.iface.trim() },
                    );
                    info_stat(
                        &mut cols[1],
                        "Network (CIDR)",
                        if radar.cidr.trim().is_empty() { "—" } else { radar.cidr.trim() },
                    );
                    info_stat(
                        &mut cols[2],
                        "Probed",
                        &if radar.total == 0 {
                            "—".to_string()
                        } else {
                            format!("{} / {}", radar.probed, radar.total)
                        },
                    );
                });

                if radar.total > 0 {
                    ui.add_space(10.0);
                    let frac = (radar.probed as f32 / radar.total as f32).clamp(0.0, 1.0);
                    ui::beam_progress(ui, frac, 8.0);
                }
            });

            if let Some(err) = &radar.error {
                if !err.trim().is_empty() {
                    ui.add_space(12.0);
                    ui::banner(ui, ui::BannerKind::Warning, "Radar note", err);
                }
            }

            ui.add_space(14.0);

            // ---- Nearby Liora devices -----------------------------------
            if !liora_peers.is_empty() {
                ui::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui::section_title(ui, "Liora devices nearby");
                        ui::badge(
                            ui,
                            &format!("{} device{}", liora_peers.len(), if liora_peers.len() == 1 { "" } else { "s" }),
                            ION,
                        );
                    });
                    ui.add_space(6.0);
                    for p in &liora_peers {
                        ui.horizontal(|ui| {
                            ui::paint_icon(
                                ui.painter(),
                                Icon::Shield,
                                egui::Rect::from_center_size(
                                    ui.cursor().left_center() + vec2(10.0, 0.0),
                                    vec2(20.0, 20.0),
                                ),
                                ION,
                            );
                            ui.add_space(26.0);
                            ui.label(RichText::new(ui::clean_text(&p.name)).font(strong(14.0)).color(TEXT));
                            let addrs = if p.addresses.is_empty() {
                                "Address hidden".to_string()
                            } else {
                                format!("{}  ·  port {}", p.addresses.join(" · "), p.port)
                            };
                            ui.label(RichText::new(ui::clean_text(&addrs)).font(body(12.5)).color(TEXT_SECONDARY));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if p.can_pair {
                                    ui::badge(ui, "Ready", ION);
                                }
                                // Quick connect: jump to the send flow for this
                                // device (pick files, then it joins this peer).
                                if ui::button(ui, "Send", ui::ButtonKind::Secondary) {
                                    app.go(Screen::Send);
                                }
                            });
                        });
                        ui.add_space(4.0);
                    }
                });
                ui.add_space(14.0);
            }

            // ---- Hosts table --------------------------------------------
            ui::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui::section_title(ui, "Reachable hosts");
                    ui::badge(
                        ui,
                        &format!("{} host{}", radar.hosts.len(), if radar.hosts.len() == 1 { "" } else { "s" }),
                        if radar.hosts.is_empty() { TEXT_SECONDARY } else { ION },
                    );
                });
                ui.add_space(6.0);

                if radar.hosts.is_empty() {
                    if radar.scanning {
                        ui.horizontal(|ui| {
                            ui.add(egui::Spinner::new().size(18.0).color(SKY));
                            ui.label(
                                RichText::new(format!(
                                    "Probing {} — hosts will appear here as they answer…",
                                    if radar.cidr.trim().is_empty() {
                                        "your local network"
                                    } else {
                                        radar.cidr.trim()
                                    }
                                ))
                                .font(body(13.5))
                                .color(TEXT_SECONDARY),
                            );
                        });
                        ui.add_space(10.0);
                    } else {
                        ui::empty_state(
                            ui,
                            "No hosts found yet",
                            "Run a scan to see which devices are reachable. Phones and computers may stay silent even when they’re online.",
                        );
                    }
                } else {
                    egui::Frame::NONE
                        .fill(CANVAS)
                        .stroke(egui::Stroke::new(1.0, BORDER_SOFT))
                        .corner_radius(egui::CornerRadius::same(12))
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ScrollArea::vertical()
                                .id_salt("radar-hosts")
                                .max_height(360.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    egui::Grid::new("radar-grid")
                                        .num_columns(4)
                                        .striped(true)
                                        .spacing([18.0, 8.0])
                                        .show(ui, |ui| {
                                            for h in ["DEVICE", "IP ADDRESS", "OPEN PORTS", "HINTS"] {
                                                ui.label(
                                                    RichText::new(h)
                                                        .font(strong(11.5))
                                                        .color(TEXT_DIM),
                                                );
                                            }
                                            ui.end_row();

                                            for host in &radar.hosts {
                                                let device = peer_names
                                                    .get(&host.ip)
                                                    .map(|n| ui::clean_text(n))
                                                    .unwrap_or_else(|| "—".to_string());
                                                let is_liora = device != "—";
                                                ui.label(
                                                    RichText::new(device)
                                                        .font(strong(13.0))
                                                        .color(if is_liora { ION } else { TEXT_DIM }),
                                                );
                                                ui.label(
                                                    RichText::new(ui::clean_text(&host.ip))
                                                        .font(mono(13.5))
                                                        .color(TEXT),
                                                );
                                                let ports = if host.open_ports.is_empty() {
                                                    "—".to_string()
                                                } else {
                                                    host.open_ports
                                                        .iter()
                                                        .map(|p| p.to_string())
                                                        .collect::<Vec<_>>()
                                                        .join(", ")
                                                };
                                                ui.label(
                                                    RichText::new(ports)
                                                        .font(mono(12.5))
                                                        .color(if host.open_ports.is_empty() {
                                                            TEXT_DIM
                                                        } else {
                                                            SKY
                                                        }),
                                                );
                                                ui.horizontal_wrapped(|ui| {
                                                    if host.hints.is_empty() {
                                                        ui.label(
                                                            RichText::new("reachable")
                                                                .font(body(12.5))
                                                                .color(TEXT_SECONDARY),
                                                        );
                                                    } else {
                                                        for hint in &host.hints {
                                                            ui::chip(
                                                                ui,
                                                                &ui::clean_text(hint),
                                                                ION,
                                                            );
                                                        }
                                                    }
                                                });
                                                ui.end_row();
                                            }
                                        });
                                });
                        });
                }
            });

            ui.add_space(14.0);
            ui::banner(
                ui,
                ui::BannerKind::Info,
                "Why some devices don’t show up",
                "Many phones and laptops ignore probes when idle or on guest Wi‑Fi. Radar is a convenience, not a security scanner — Liora never needs it to transfer files.",
            );
            ui.add_space(8.0);
        });
}

fn info_stat(ui: &mut Ui, label: &str, value: &str) {
    ui::soft_card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new(label)
                .font(strong(12.0))
                .color(TEXT_SECONDARY),
        );
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                RichText::new(ui::short_text(value, 32))
                    .font(mono(14.0))
                    .color(TEXT),
            )
            .truncate(),
        )
        .on_hover_text(value);
    });
}

#[allow(dead_code)]
fn _layout_hint(ui: &mut Ui) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.add_space(0.0);
    });
    let _ = vec2(0.0, 0.0);
}

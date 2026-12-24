//! Home: brand hero, primary Send / Receive actions, alias and nearby peers.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Margin, RichText, Sense, Stroke,
    StrokeKind, Ui, vec2,
};

use crate::app::{LioraApp, Screen};
use crate::screens::active_session_strip;
use crate::theme::*;
use crate::ui::{self, Icon};

pub fn ui(app: &mut LioraApp, ui: &mut Ui) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            active_session_strip(app, ui);

            // ---- Hero + primary actions ---------------------------------
            egui::Frame::NONE
                .fill(SURFACE)
                .stroke(Stroke::new(1.0, BORDER_SOFT))
                .corner_radius(CornerRadius::same(24))
                .inner_margin(Margin::same(28))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.columns(2, |cols| {
                        // Left: brand hero.
                        let ui = &mut cols[0];
                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(vec2(82.0, 82.0), Sense::hover());
                            ui::paint_mark(ui.painter(), rect, true);
                            ui.add_space(4.0);
                            ui.vertical(|ui| {
                                ui.add_space(8.0);
                                ui.label(RichText::new("Liora").font(heading(44.0)).color(TEXT));
                                ui.label(
                                    RichText::new("Yours alone. Nearby.")
                                        .font(heading(17.0))
                                        .color(mix(SKY, ION, 0.55)),
                                );
                            });
                        });
                        ui.add_space(14.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "Send files directly to a nearby device over your local network — encrypted, with no account and no cloud.",
                                )
                                .font(body(14.5))
                                .color(TEXT_SECONDARY),
                            )
                            .wrap(),
                        );
                        ui.add_space(14.0);
                        ui.horizontal_wrapped(|ui| {
                            ui::badge(ui, "No account", ION);
                            ui::badge(ui, "No cloud", SKY);
                            ui::badge(ui, "No tracking", IRIS_HOVER);
                        });

                        // Right: Send / Receive tiles.
                        let ui = &mut cols[1];
                        if action_tile(
                            ui,
                            Icon::Send,
                            "Send files",
                            "Choose files or a folder, then show a QR or code to the receiver.",
                            IRIS,
                            SKY,
                        ) {
                            app.go(Screen::Send);
                        }
                        ui.add_space(10.0);
                        if action_tile(
                            ui,
                            Icon::Receive,
                            "Receive files",
                            "Open a receiver offer and review what arrives before saving.",
                            SKY,
                            ION,
                        ) {
                            app.go(Screen::Receive);
                        }
                    });
                });

            ui.add_space(16.0);

            // ---- Alias strip --------------------------------------------
            ui::soft_card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                    ui::paint_icon(ui.painter(), Icon::Shield, rect, ION);
                    let alias = if app.snap.local_alias.trim().is_empty() {
                        app.alias_input.as_str()
                    } else {
                        app.snap.local_alias.as_str()
                    };
                    ui.label(
                        RichText::new(format!("You appear as “{}”", ui::clean_text(alias)))
                            .font(strong(14.0))
                            .color(TEXT),
                    );
                    ui.label(
                        RichText::new("to devices you pair with")
                            .font(body(13.0))
                            .color(TEXT_SECONDARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui::link_button(ui, "Change in Settings", SKY) {
                            app.go(Screen::Settings);
                        }
                    });
                });
            });

            ui.add_space(20.0);

            // ---- Nearby peers -------------------------------------------
            ui.horizontal(|ui| {
                ui::section_title(ui, "Nearby on your network");
                ui::badge(
                    ui,
                    &format!("{} found", app.snap.peers.len()),
                    if app.snap.peers.is_empty() { TEXT_SECONDARY } else { ION },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui::link_button(ui, "Open Radar →", SKY) {
                        app.go(Screen::Radar);
                    }
                });
            });
            ui.add_space(6.0);

            if app.snap.peers.is_empty() {
                ui::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui::empty_state(
                        ui,
                        "No Liora devices discovered yet",
                        "Ask the other person to open Liora on the same Wi‑Fi, then create an offer from Send or Receive.",
                    );
                });
            } else {
                ui::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for (i, peer) in app.snap.peers.iter().enumerate() {
                        if i > 0 {
                            ui.add_space(6.0);
                            ui::hline(ui);
                            ui.add_space(6.0);
                        }
                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
                            ui.painter().circle_filled(rect.center(), 18.0, tint(SKY, 30));
                            ui::paint_icon(ui.painter(), Icon::Radar, rect.shrink(9.0), SKY);
                            ui.add_space(2.0);
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(ui::short_text(&peer.name, 32))
                                            .font(strong(14.5))
                                            .color(TEXT),
                                    );
                                    let role_color = match peer.role.as_str() {
                                        "available" => ION,
                                        "pairing" => SOLAR,
                                        _ => SKY,
                                    };
                                    ui::badge(
                                        ui,
                                        &ui::title_case(if peer.role.is_empty() { "nearby" } else { &peer.role }),
                                        role_color,
                                    );
                                    if peer.can_pair {
                                        ui::badge(ui, "Ready with code", ION);
                                    }
                                });
                                let addrs = if peer.addresses.is_empty() {
                                    "Address hidden".to_string()
                                } else {
                                    peer.addresses
                                        .iter()
                                        .map(|a| ui::clean_text(a))
                                        .collect::<Vec<_>>()
                                        .join(" · ")
                                };
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "{}  ·  port {}  ·  seen {}s ago",
                                            addrs, peer.port, peer.age_secs
                                        ))
                                        .font(body(12.5))
                                        .color(TEXT_SECONDARY),
                                    )
                                    .truncate(),
                                );
                            });
                        });
                    }
                });
            }

            ui.add_space(20.0);

            // ---- Radar + privacy cards ----------------------------------
            ui.columns(2, |cols| {
                let ui = &mut cols[0];
                ui::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(128.0);
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                        ui::paint_icon(ui.painter(), Icon::Radar, rect, SKY);
                        ui.label(RichText::new("LAN Radar").font(heading(17.0)).color(TEXT));
                    });
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Look, don’t touch. See which devices are reachable on your network — nothing is probed beyond reachability.",
                            )
                            .font(body(13.0))
                            .color(TEXT_SECONDARY),
                        )
                        .wrap(),
                    );
                    ui.add_space(8.0);
                    if ui::button(ui, "Open Radar", ui::ButtonKind::Secondary) {
                        app.go(Screen::Radar);
                    }
                });

                let ui = &mut cols[1];
                ui::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(128.0);
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                        ui::paint_icon(ui.painter(), Icon::Shield, rect, ION);
                        ui.label(RichText::new("Private by design").font(heading(17.0)).color(TEXT));
                    });
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Transfers stay on your Wi‑Fi. Both devices show the same verification phrase before anything moves.",
                            )
                            .font(body(13.0))
                            .color(TEXT_SECONDARY),
                        )
                        .wrap(),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui::badge(ui, "No account", ION);
                        ui::badge(ui, "No cloud", SKY);
                        ui::badge(ui, "No tracking", IRIS_HOVER);
                    });
                });
            });

            ui.add_space(14.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("No account  ·  No cloud  ·  No tracking")
                        .font(body(12.0))
                        .color(TEXT_DIM),
                );
            });
            ui.add_space(8.0);
        });
}

/// Large clickable action tile with icon badge, title, description and arrow.
fn action_tile(ui: &mut Ui, icon: Icon, title: &str, desc: &str, c1: Color32, c2: Color32) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 96.0), Sense::click());
    let hovered = resp.hovered();
    let radius = CornerRadius::same(18);
    let fill = if hovered {
        mix(SURFACE, SURFACE_RAISED, 0.75)
    } else {
        CANVAS
    };
    ui.painter().rect_filled(rect, radius, fill);
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, if hovered { IRIS } else { BORDER }),
        StrokeKind::Inside,
    );

    // Icon badge with a soft gradient disc.
    let icon_center = rect.left_center() + vec2(42.0, 0.0);
    let disc = egui::Rect::from_center_size(icon_center, vec2(46.0, 46.0));
    ui.painter().circle_filled(icon_center, 23.0, tint(c1, 42));
    ui.painter()
        .circle_stroke(icon_center, 22.0, Stroke::new(1.0, tint(c2, 110)));
    ui::paint_icon(ui.painter(), icon, disc.shrink(12.0), mix(c1, c2, 0.4));

    let text_left = rect.left() + 82.0;
    ui.painter().text(
        egui::pos2(text_left, rect.center().y - 13.0),
        Align2::LEFT_CENTER,
        title,
        heading(19.0),
        TEXT,
    );
    let galley = ui.painter().layout(
        desc.to_owned(),
        body(12.5),
        TEXT_SECONDARY,
        (rect.width() - 132.0).max(60.0),
    );
    ui.painter().galley(
        egui::pos2(text_left, rect.center().y - 1.0),
        galley,
        TEXT_SECONDARY,
    );

    // Trailing arrow.
    let ax = rect.right() - 28.0;
    let ay = rect.center().y;
    let arrow_color = if hovered { ION } else { TEXT_SECONDARY };
    ui.painter().line_segment(
        [egui::pos2(ax - 8.0, ay), egui::pos2(ax + 8.0, ay)],
        Stroke::new(2.0, arrow_color),
    );
    ui.painter().add(egui::Shape::line(
        vec![
            egui::pos2(ax + 1.0, ay - 7.0),
            egui::pos2(ax + 8.0, ay),
            egui::pos2(ax + 1.0, ay + 7.0),
        ],
        Stroke::new(2.0, arrow_color),
    ));

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    resp.clicked()
}

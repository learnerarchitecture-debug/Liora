//! Screen implementations. Each module adds `ui(&mut LioraApp, &mut Ui)`
//! functions; all state changes go through the command helpers in `app.rs`.

pub mod home;
pub mod radar;
pub mod receive;
pub mod security;
pub mod send;
pub mod session;
pub mod settings;
pub mod trusted;

use eframe::egui::{self, RichText, Ui};

use crate::app::LioraApp;
use crate::theme::*;
use crate::ui;

/// Small reusable "an active session is running" strip shown when the user
/// temporarily detours to a tab while a pairing/transfer is in flight.
pub(crate) fn active_session_strip(app: &mut LioraApp, ui: &mut Ui) {
    if !app.snap.has_session_view() || !app.session_detour {
        return;
    }
    ui::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.add(egui::Spinner::new().size(18.0).color(SKY));
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("A Liora session is active")
                        .font(strong(14.5))
                        .color(TEXT),
                );
                ui.label(
                    RichText::new(format!("Current phase: {}", app.snap.phase()))
                        .font(body(12.5))
                        .color(TEXT_SECONDARY),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui::button(ui, "Return to session", ui::ButtonKind::Primary) {
                    app.show_session();
                }
            });
        });
    });
    ui.add_space(12.0);
}

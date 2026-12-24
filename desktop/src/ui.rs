//! Shared widgets and brand painting helpers.
//!
//! Everything here is pure egui painting: no WebView, no JS, no image assets
//! beyond the window icon. The Liora mark is drawn as vector arcs + spark.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, Response, RichText, Sense,
    Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2, pos2, vec2,
};
use qrcode::Color as QrModule;

use crate::theme::*;
// Re-export `tint` so other modules can call `ui::tint(..)`. A plain glob
// import is private to this module and would not be reachable through `ui::`.
pub use crate::theme::tint;

// ---------------------------------------------------------------------------
// Formatting
// ---------------------------------------------------------------------------

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{:.2} GB", b / GB)
    }
}

pub fn format_speed(bytes_per_sec: u64) -> String {
    format!("{}/s", format_bytes(bytes_per_sec))
}

/// `m:ss` countdown text.
pub fn format_mmss(ms: u64) -> String {
    let secs = ms.div_ceil(1000);
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// `h:mm:ss` (past an hour) or `m:ss` elapsed-duration text.
pub fn format_duration(ms: u64) -> String {
    let secs = ms / 1000;
    let hours = secs / 3600;
    let minutes = (secs % 3600) / 60;
    let seconds = secs % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

pub fn format_eta(remaining_bytes: u64, bytes_per_sec: u64) -> String {
    if bytes_per_sec == 0 || remaining_bytes == 0 {
        return String::new();
    }
    let secs = remaining_bytes.div_ceil(bytes_per_sec);
    if secs < 60 {
        format!("~{secs}s left")
    } else if secs < 3600 {
        format!("~{}m {:02}s left", secs / 60, secs % 60)
    } else {
        format!("~{}h {:02}m left", secs / 3600, (secs % 3600) / 60)
    }
}

/// Strip control characters and bidi overrides from untrusted display text.
pub fn clean_text(s: &str) -> String {
    s.chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(
                    *c as u32,
                    0x200E | 0x200F | 0x061C | 0x202A..=0x202E | 0x2066..=0x2069
                )
        })
        .collect()
}

/// Middle-ellipsis truncation that is safe for multibyte text.
pub fn short_text(s: &str, max_chars: usize) -> String {
    let s = clean_text(s);
    let count = s.chars().count();
    if count <= max_chars || max_chars < 4 {
        return s;
    }
    let head = (max_chars - 1) / 2;
    let tail = max_chars - 1 - head;
    let start: String = s.chars().take(head).collect();
    let end: String = s.chars().skip(count - tail).collect();
    format!("{start}…{end}")
}

pub fn title_case(key: &str) -> String {
    let mut out = String::new();
    let mut upper_next = true;
    for ch in key.replace('_', " ").replace('-', " ").chars() {
        if ch == ' ' {
            upper_next = true;
            out.push(' ');
        } else if upper_next {
            out.extend(ch.to_uppercase());
            upper_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

/// Color associated with a category key (chips, file icons).
pub fn category_color(category: &str) -> Color32 {
    match category.to_ascii_lowercase().as_str() {
        "images" | "image" | "photos" => SKY,
        "videos" | "video" => IRIS_HOVER,
        "audio" | "music" => ION,
        "documents" | "document" | "docs" => Color32::from_rgb(0x9D, 0xB8, 0xFF),
        "archives" | "archive" => SOLAR,
        "code" | "programs" | "executables" | "apps" => ROSE,
        _ => TEXT_SECONDARY,
    }
}

/// Normalize a pairing code to `XXXX-XXXX` while typing.
pub fn normalize_code_input(input: &str) -> String {
    let raw: String = input
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .take(8)
        .collect();
    if raw.len() > 4 {
        format!("{}-{}", &raw[..4], &raw[4..])
    } else {
        raw
    }
}

/// Normalize a pairing code for sending: `XXXX-XXXX` (8 alphanumerics).
pub fn normalize_code_for_send(input: &str) -> Option<String> {
    let raw: String = input
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if raw.len() == 8 {
        Some(format!("{}-{}", &raw[..4], &raw[4..]))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Painting: beam gradient, mark, icons
// ---------------------------------------------------------------------------

/// Horizontal three-stop Beam gradient filling `rect` (square corners).
pub fn paint_beam_rect(painter: &egui::Painter, rect: Rect) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let stops = [(0.0, IRIS), (0.48, SKY), (1.0, ION)];
    let color_at = |t: f32| -> Color32 {
        let t = t.clamp(0.0, 1.0);
        if t <= 0.48 {
            mix(stops[0].1, stops[1].1, t / 0.48)
        } else {
            mix(stops[1].1, stops[2].1, (t - 0.48) / 0.52)
        }
    };
    let steps = 24usize;
    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let x0 = rect.left() + rect.width() * t0;
        let x1 = rect.left() + rect.width() * t1;
        let c0 = color_at((t0 + t1) * 0.5);
        let slice = Rect::from_min_max(pos2(x0, rect.top()), pos2(x1 + 0.5, rect.bottom()));
        painter.rect_filled(slice, 0.0, c0);
    }
}

fn corner_inset(x: f32, width: f32, radius: f32) -> f32 {
    let r = radius.min(width * 0.5);
    if r <= 0.0 {
        return 0.0;
    }
    let dx = if x < r {
        r - x
    } else if x > width - r {
        x - (width - r)
    } else {
        0.0
    };
    if dx <= 0.0 {
        0.0
    } else {
        r - (r * r - dx * dx).max(0.0).sqrt()
    }
}

/// Rounded rectangle filled with the horizontal Beam gradient, approximated
/// with thin vertical slices so the corners stay properly rounded.
pub fn paint_beam_round_rect(painter: &egui::Painter, rect: Rect, radius: f32) {
    if rect.width() <= 0.5 || rect.height() <= 0.5 {
        return;
    }
    let w = rect.width();
    let h = rect.height();
    let r = radius.min(w * 0.5).min(h * 0.5);
    let slice_w = 2.0_f32;
    let n = ((w / slice_w).ceil() as usize).max(1);
    for i in 0..n {
        let x0 = i as f32 * slice_w;
        let x1 = (x0 + slice_w).min(w);
        let mid = (x0 + x1) * 0.5;
        // Use the outer edge for the inset so the corner curvature is kept.
        let edge = if mid < w * 0.5 { x0 } else { x1 };
        let inset = corner_inset(edge, w, r);
        let color = beam_at(mid / w);
        let min = pos2(rect.left() + x0, rect.top() + inset);
        let max = pos2(rect.left() + x1 + 0.4, rect.bottom() - inset);
        if max.x > min.x && max.y > min.y {
            painter.rect_filled(Rect::from_min_max(min, max), 0.0, color);
        }
    }
}

/// Thin beam divider line.
pub fn beam_line(ui: &mut Ui, height: f32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    paint_beam_round_rect(ui.painter(), rect, height * 0.5);
}

/// Draw the Liora "Seal and the Spark" mark inside `rect` (keeps aspect).
pub fn paint_mark(painter: &egui::Painter, rect: Rect, glow: bool) {
    let side = rect.width().min(rect.height());
    if side <= 2.0 {
        return;
    }
    let center = rect.center();
    let s = side;
    let stroke_w = (s * 0.072).max(1.4);
    let radius = s * 0.37;

    if glow {
        painter.circle_filled(center, s * 0.48, tint(IRIS, 16));
        painter.circle_filled(center, s * 0.40, tint(SKY, 12));
    }

    let arc = |from_deg: f32, to_deg: f32, t_start: f32, t_end: f32| {
        let steps = 40usize;
        let mut prev: Option<Pos2> = None;
        for i in 0..=steps {
            let k = i as f32 / steps as f32;
            let deg = from_deg + (to_deg - from_deg) * k;
            let a = deg.to_radians();
            let p = pos2(center.x + radius * a.cos(), center.y - radius * a.sin());
            if let Some(q) = prev {
                let t = (i as f32 - 0.5) / steps as f32;
                let color = beam_at(t_start + (t_end - t_start) * t);
                painter.line_segment([q, p], Stroke::new(stroke_w, color));
            }
            prev = Some(p);
        }
    };

    // Left arc (purple -> blue) and right arc (blue -> teal), gaps top/bottom.
    arc(68.0, 292.0, 0.0, 0.46);
    arc(112.0, -112.0, 0.46, 1.0);

    // Round caps.
    for (deg, t) in [(68.0_f32, 0.0), (292.0, 0.46), (112.0, 0.46), (-112.0, 1.0)] {
        let a = deg.to_radians();
        let p = pos2(center.x + radius * a.cos(), center.y - radius * a.sin());
        painter.circle_filled(p, stroke_w * 0.5, beam_at(t));
    }

    // Four-point spark.
    let pts = vec![
        pos2(center.x, center.y - s * 0.285),
        pos2(center.x + s * 0.035, center.y - s * 0.045),
        pos2(center.x + s * 0.225, center.y),
        pos2(center.x + s * 0.035, center.y + s * 0.045),
        pos2(center.x, center.y + s * 0.285),
        pos2(center.x - s * 0.035, center.y + s * 0.045),
        pos2(center.x - s * 0.225, center.y),
        pos2(center.x - s * 0.035, center.y - s * 0.045),
    ];
    painter.add(Shape::convex_polygon(pts, TEXT, Stroke::NONE));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Home,
    Send,
    Receive,
    Radar,
    Settings,
    Folder,
    Check,
    Close,
    Warning,
    Shield,
    File,
    Clock,
}

/// Paint a small line icon inside `rect`.
pub fn paint_icon(painter: &egui::Painter, icon: Icon, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let w = (s * 0.095).max(1.5);
    let st = Stroke::new(w, color);
    let r = s * 0.36;
    let p = |x: f32, y: f32| pos2(c.x + x * s, c.y + y * s);
    match icon {
        Icon::Home => {
            painter.add(Shape::line(
                vec![p(-0.36, -0.04), p(0.0, -0.36), p(0.36, -0.04)],
                st,
            ));
            painter.add(Shape::line(
                vec![
                    p(-0.26, -0.10),
                    p(-0.26, 0.32),
                    p(0.26, 0.32),
                    p(0.26, -0.10),
                ],
                st,
            ));
            painter.add(Shape::line(
                vec![p(-0.07, 0.32), p(-0.07, 0.08), p(0.07, 0.08), p(0.07, 0.32)],
                st,
            ));
        }
        Icon::Send => {
            painter.line_segment([p(0.0, 0.34), p(0.0, -0.30)], st);
            painter.add(Shape::line(
                vec![p(-0.24, -0.06), p(0.0, -0.32), p(0.24, -0.06)],
                st,
            ));
        }
        Icon::Receive => {
            painter.line_segment([p(0.0, -0.34), p(0.0, 0.30)], st);
            painter.add(Shape::line(
                vec![p(-0.24, 0.06), p(0.0, 0.32), p(0.24, 0.06)],
                st,
            ));
        }
        Icon::Radar => {
            painter.circle_stroke(c, r, Stroke::new(w * 0.9, color));
            painter.circle_stroke(c, r * 0.52, Stroke::new(w * 0.8, tint(color, 190)));
            painter.circle_filled(c, w * 0.9, color);
            painter.line_segment(
                [c, pos2(c.x + r * 0.72, c.y - r * 0.72)],
                Stroke::new(w * 0.9, color),
            );
        }
        Icon::Settings => {
            painter.circle_stroke(c, r * 0.42, st);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let (sin, cos) = a.sin_cos();
                painter.line_segment(
                    [
                        pos2(c.x + cos * r * 0.62, c.y + sin * r * 0.62),
                        pos2(c.x + cos * r, c.y + sin * r),
                    ],
                    st,
                );
            }
        }
        Icon::Folder => {
            painter.add(Shape::line(
                vec![
                    p(-0.38, -0.22),
                    p(-0.08, -0.22),
                    p(0.0, -0.12),
                    p(0.38, -0.12),
                    p(0.38, 0.28),
                    p(-0.38, 0.28),
                    p(-0.38, -0.22),
                ],
                st,
            ));
        }
        Icon::Check => {
            painter.add(Shape::line(
                vec![p(-0.30, 0.02), p(-0.08, 0.24), p(0.32, -0.24)],
                st,
            ));
        }
        Icon::Close => {
            painter.line_segment([p(-0.28, -0.28), p(0.28, 0.28)], st);
            painter.line_segment([p(0.28, -0.28), p(-0.28, 0.28)], st);
        }
        Icon::Warning => {
            painter.add(Shape::line(
                vec![p(0.0, -0.34), p(0.38, 0.30), p(-0.38, 0.30), p(0.0, -0.34)],
                st,
            ));
            painter.line_segment([p(0.0, -0.10), p(0.0, 0.10)], st);
            painter.circle_filled(p(0.0, 0.21), w * 0.62, color);
        }
        Icon::Shield => {
            painter.add(Shape::line(
                vec![
                    p(0.0, -0.36),
                    p(0.30, -0.22),
                    p(0.30, 0.04),
                    p(0.0, 0.36),
                    p(-0.30, 0.04),
                    p(-0.30, -0.22),
                    p(0.0, -0.36),
                ],
                st,
            ));
            painter.add(Shape::line(
                vec![p(-0.11, 0.0), p(-0.02, 0.10), p(0.13, -0.10)],
                Stroke::new(w * 0.85, color),
            ));
        }
        Icon::File => {
            painter.add(Shape::line(
                vec![
                    p(-0.26, -0.36),
                    p(0.10, -0.36),
                    p(0.28, -0.18),
                    p(0.28, 0.36),
                    p(-0.26, 0.36),
                    p(-0.26, -0.36),
                ],
                st,
            ));
            painter.add(Shape::line(
                vec![p(0.10, -0.36), p(0.10, -0.18), p(0.28, -0.18)],
                st,
            ));
        }
        Icon::Clock => {
            painter.circle_stroke(c, r, st);
            painter.line_segment([c, p(0.0, -0.20)], st);
            painter.line_segment([c, p(0.16, 0.08)], st);
        }
    }
}

// ---------------------------------------------------------------------------
// Buttons
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Danger,
    Ghost,
}

/// Custom-painted button with Beam gradient primary style, focus ring and
/// Enter/Space activation. Returns true when clicked or keyboard-activated.
pub fn button(ui: &mut Ui, label: &str, kind: ButtonKind) -> bool {
    button_ex(ui, label, kind, true, 0.0, 42.0)
}

pub fn button_enabled(ui: &mut Ui, label: &str, kind: ButtonKind, enabled: bool) -> bool {
    button_ex(ui, label, kind, enabled, 0.0, 42.0)
}

pub fn button_sized(ui: &mut Ui, label: &str, kind: ButtonKind, min_width: f32) -> bool {
    button_ex(ui, label, kind, true, min_width, 42.0)
}

pub fn button_sized_enabled(
    ui: &mut Ui,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
    min_width: f32,
) -> bool {
    button_ex(ui, label, kind, enabled, min_width, 42.0)
}

fn button_ex(
    ui: &mut Ui,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
    min_width: f32,
    height: f32,
) -> bool {
    let font = strong(15.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), TEXT);
    let width = (galley.size().x + 44.0).max(min_width).max(48.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), sense);

    if enabled {
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    }

    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();
    let focused = enabled && resp.has_focus();
    let radius = 12.0_f32;

    if !enabled {
        ui.painter().rect_filled(rect, radius, SURFACE);
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, BORDER_SOFT),
            StrokeKind::Inside,
        );
        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, label, font, TEXT_DIM);
        return false;
    }

    match kind {
        ButtonKind::Primary => {
            paint_beam_round_rect(ui.painter(), rect, radius);
            if hovered {
                ui.painter().rect_filled(
                    rect,
                    radius,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 26),
                );
            }
            if pressed {
                ui.painter().rect_filled(
                    rect,
                    radius,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 26),
                );
            }
            ui.painter()
                .text(rect.center(), Align2::CENTER_CENTER, label, font, INK);
        }
        ButtonKind::Secondary => {
            let fill = if pressed {
                SURFACE_RAISED
            } else if hovered {
                mix(SURFACE, SURFACE_RAISED, 0.6)
            } else {
                SURFACE
            };
            let stroke = if hovered { IRIS } else { BORDER };
            ui.painter().rect_filled(rect, radius, fill);
            ui.painter()
                .rect_stroke(rect, radius, Stroke::new(1.0, stroke), StrokeKind::Inside);
            ui.painter()
                .text(rect.center(), Align2::CENTER_CENTER, label, font, TEXT);
        }
        ButtonKind::Danger => {
            let fill = if pressed {
                tint(ROSE, 70)
            } else if hovered {
                tint(ROSE, 52)
            } else {
                tint(ROSE, 30)
            };
            ui.painter().rect_filled(rect, radius, fill);
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, tint(ROSE, 190)),
                StrokeKind::Inside,
            );
            ui.painter()
                .text(rect.center(), Align2::CENTER_CENTER, label, font, TEXT);
        }
        ButtonKind::Ghost => {
            if hovered || pressed {
                ui.painter()
                    .rect_filled(rect, radius, tint(SURFACE_RAISED, 190));
            }
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                font,
                if hovered { TEXT } else { TEXT_SECONDARY },
            );
        }
    }

    if focused {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            radius + 2.0,
            Stroke::new(2.0, IRIS_HOVER),
            StrokeKind::Outside,
        );
    }
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let keyboard =
        focused && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space));
    resp.clicked() || keyboard
}

/// Small inline text link/button (no frame).
pub fn link_button(ui: &mut Ui, label: &str, color: Color32) -> bool {
    let resp = ui.add(
        egui::Button::new(RichText::new(label).font(strong(13.5)).color(color))
            .frame(false)
            .min_size(vec2(0.0, 28.0)),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

// ---------------------------------------------------------------------------
// Containers, badges, text
// ---------------------------------------------------------------------------

pub fn card_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER_SOFT))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::same(20))
}

pub fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) -> egui::InnerResponse<()> {
    card_frame().show(ui, add)
}

pub fn soft_card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) -> egui::InnerResponse<()> {
    egui::Frame::NONE
        .fill(CANVAS)
        .stroke(Stroke::new(1.0, BORDER_SOFT))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
        .show(ui, add)
}

/// Colored status pill: tinted background + label (never color-only meaning).
pub fn badge(ui: &mut Ui, label: &str, color: Color32) {
    egui::Frame::NONE
        .fill(tint(color, 30))
        .stroke(Stroke::new(1.0, tint(color, 90)))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(label).font(strong(12.0)).color(color));
        });
}

/// Neutral chip.
pub fn chip(ui: &mut Ui, label: &str, color: Color32) {
    egui::Frame::NONE
        .fill(tint(color, 22))
        .stroke(Stroke::new(1.0, tint(color, 70)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(9, 4))
        .show(ui, |ui| {
            ui.label(
                RichText::new(label)
                    .font(body(12.5))
                    .color(mix(color, TEXT, 0.35)),
            );
        });
}

/// Banner callout (info / warning / danger / success / error).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BannerKind {
    Info,
    Success,
    Warning,
    Danger,
}

pub fn banner(ui: &mut Ui, kind: BannerKind, title: &str, body: &str) {
    let (color, icon) = match kind {
        BannerKind::Info => (SKY, Icon::Shield),
        BannerKind::Success => (ION, Icon::Check),
        BannerKind::Warning => (SOLAR, Icon::Warning),
        BannerKind::Danger => (ROSE, Icon::Warning),
    };
    egui::Frame::NONE
        .fill(tint(color, 22))
        .stroke(Stroke::new(1.0, tint(color, 95)))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                paint_icon(ui.painter(), icon, rect, color);
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    if !title.is_empty() {
                        ui.label(
                            RichText::new(clean_text(title))
                                .font(strong(14.0))
                                .color(color),
                        );
                    }
                    if !body.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(clean_text(body))
                                    .font(crate::theme::body(13.5))
                                    .color(TEXT),
                            )
                            .wrap(),
                        );
                    }
                });
            });
        });
}

pub fn page_header(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).font(heading(30.0)).color(TEXT));
    if !subtitle.is_empty() {
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                RichText::new(subtitle)
                    .font(body(14.5))
                    .color(TEXT_SECONDARY),
            )
            .wrap(),
        );
    }
    ui.add_space(10.0);
    beam_line(ui, 3.0);
    ui.add_space(14.0);
}

pub fn section_title(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).font(heading(19.0)).color(TEXT));
}

/// The "Live" status dot + label.
pub fn status_dot(ui: &mut Ui, label: &str, color: Color32) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 4.0, color);
        ui.label(RichText::new(label).font(body(12.5)).color(TEXT_SECONDARY));
    });
}

// ---------------------------------------------------------------------------
// QR code
// ---------------------------------------------------------------------------

const QR_DARK: Color32 = Color32::from_rgb(0x0B, 0x10, 0x20);

/// Build a crisp nearest-neighbour texture for `uri` (with a 4-module quiet zone).
pub fn make_qr_texture(ctx: &egui::Context, uri: &str) -> Option<TextureHandle> {
    if uri.trim().is_empty() {
        return None;
    }
    let code = qrcode::QrCode::new(uri.as_bytes()).ok()?;
    let width = code.width();
    let colors = code.to_colors();
    let quiet = 4usize;
    let size = width + quiet * 2;
    let mut pixels = vec![Color32::WHITE; size * size];
    for y in 0..width {
        for x in 0..width {
            if colors[y * width + x] == QrModule::Dark {
                pixels[(y + quiet) * size + (x + quiet)] = QR_DARK;
            }
        }
    }
    let image = egui::ColorImage::new([size, size], pixels);
    Some(ctx.load_texture("liora-qr", image, TextureOptions::NEAREST))
}

/// Paint the QR texture at `side` square, centered in a white rounded card.
/// Returns the painted rect.
pub fn qr_card(ui: &mut Ui, texture: Option<&TextureHandle>, side: f32, caption: &str) -> Rect {
    let pad = 16.0;
    let caption_h = if caption.is_empty() { 0.0 } else { 24.0 };
    let total = side + pad * 2.0 + caption_h;
    let (rect, _) = ui.allocate_exact_size(vec2(total, total), Sense::hover());
    ui.painter().rect_filled(rect, 20.0, Color32::WHITE);
    let qr_rect = Rect::from_min_size(rect.min + vec2(pad, pad), vec2(side, side));
    if let Some(tex) = texture {
        ui.painter().image(
            tex.id(),
            qr_rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        ui.painter()
            .rect_filled(qr_rect, 8.0, Color32::from_rgb(0xEE, 0xF1, 0xF8));
        ui.painter().text(
            qr_rect.center(),
            Align2::CENTER_CENTER,
            "QR unavailable",
            strong(14.0),
            TEXT_SECONDARY,
        );
    }
    if !caption.is_empty() {
        ui.painter().text(
            pos2(rect.center().x, qr_rect.bottom() + caption_h * 0.5 + 2.0),
            Align2::CENTER_CENTER,
            caption,
            strong(15.0),
            QR_DARK,
        );
    }
    rect
}

/// Circular countdown ring. `remaining_ms` out of `total_ms`.
pub fn countdown_ring(ui: &mut Ui, remaining_ms: u64, total_ms: u64, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let c = rect.center();
    let r = size * 0.5 - 3.0;
    let frac = if total_ms > 0 {
        (remaining_ms as f32 / total_ms as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let color = if remaining_ms <= 5_000 {
        ROSE
    } else if remaining_ms <= 10_000 {
        SOLAR
    } else {
        ION
    };
    ui.painter()
        .circle_stroke(c, r, Stroke::new(4.0, SURFACE_RAISED));
    if frac > 0.0 {
        let steps = 48usize;
        let sweep = frac * std::f32::consts::TAU;
        let mut prev: Option<Pos2> = None;
        for i in 0..=steps {
            let a = -std::f32::consts::FRAC_PI_2 + sweep * (i as f32 / steps as f32);
            let p = pos2(c.x + r * a.cos(), c.y + r * a.sin());
            if let Some(q) = prev {
                ui.painter().line_segment([q, p], Stroke::new(4.0, color));
            }
            prev = Some(p);
        }
    }
    let secs = remaining_ms.div_ceil(1000);
    ui.painter().text(
        c,
        Align2::CENTER_CENTER,
        format!("{secs}"),
        strong(size * 0.34),
        color,
    );
}

/// Simple gradient progress bar with track.
pub fn beam_progress(ui: &mut Ui, fraction: f32, height: f32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let radius = height * 0.5;
    ui.painter().rect_filled(rect, radius, SURFACE_RAISED);
    let frac = fraction.clamp(0.0, 1.0);
    if frac > 0.0 {
        let fill_w = (width * frac).max(height.min(width * frac));
        let fill = Rect::from_min_size(rect.min, vec2(fill_w, height));
        paint_beam_round_rect(ui.painter(), fill, radius);
    }
}

/// Row helper: a horizontal line with label/value aligned at the edges.
pub fn kv_row(ui: &mut Ui, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(key).font(body(13.5)).color(TEXT_SECONDARY));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(
                egui::Label::new(RichText::new(value).font(body(13.5)).color(TEXT))
                    .truncate()
                    .selectable(true),
            );
        });
    });
}

/// Label a text input with a small caption above it.
pub fn field_caption(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(strong(12.5)).color(TEXT_SECONDARY));
}

/// Centered "or" divider with hairlines on both sides.
pub fn or_divider(ui: &mut Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 22.0), Sense::hover());
    let c = rect.center();
    ui.painter().line_segment(
        [pos2(rect.left(), c.y), pos2(c.x - 20.0, c.y)],
        Stroke::new(1.0, BORDER_SOFT),
    );
    ui.painter().line_segment(
        [pos2(c.x + 20.0, c.y), pos2(rect.right(), c.y)],
        Stroke::new(1.0, BORDER_SOFT),
    );
    ui.painter()
        .text(c, Align2::CENTER_CENTER, "or", body(12.0), TEXT_DIM);
}

/// Thin separator using theme colors.
pub fn hline(ui: &mut Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        Stroke::new(1.0, BORDER_SOFT),
    );
}

/// Convert a Response into a tooltip-bearing one (no-op helper for clarity).
pub fn hover_tip(resp: Response, tip: &str) -> Response {
    resp.on_hover_text(tip)
}

/// Read-only monospace code display with letter spacing feel.
pub fn code_text(code: &str, size: f32) -> RichText {
    RichText::new(clean_text(code)).font(mono(size)).color(TEXT)
}

/// Painted copy button for paths/URIs. Returns true if clicked.
pub fn copy_button(ui: &mut Ui, label: &str) -> bool {
    let resp = ui.add(
        egui::Button::new(
            RichText::new(label)
                .font(strong(12.5))
                .color(TEXT_SECONDARY),
        )
        .fill(CANVAS)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(9))
        .min_size(vec2(0.0, 28.0)),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

/// Painted danger/checked markers used in tables.
pub fn small_marker(ui: &mut Ui, color: Color32, danger: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), 8.5, tint(color, 46));
    if danger {
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            "!",
            strong(11.5),
            color,
        );
    } else {
        paint_icon(ui.painter(), Icon::Check, rect.shrink(4.0), color);
    }
}

/// Empty-state block.
pub fn empty_state(ui: &mut Ui, title: &str, body: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(14.0);
        ui.label(RichText::new(title).font(heading(17.0)).color(TEXT));
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                RichText::new(body)
                    .font(crate::theme::body(13.5))
                    .color(TEXT_SECONDARY),
            )
            .wrap(),
        );
        ui.add_space(12.0);
    });
}

/// Font helper for wide numeric readouts.
pub fn big_number_font(size: f32) -> FontId {
    heading(size)
}

/// Pill-shaped toggle-free label with optional icon painted manually.
pub fn icon_badge(ui: &mut Ui, icon: Icon, label: &str, color: Color32) {
    egui::Frame::NONE
        .fill(tint(color, 26))
        .stroke(Stroke::new(1.0, tint(color, 80)))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                paint_icon(ui.painter(), icon, rect, color);
                ui.label(RichText::new(label).font(strong(12.0)).color(color));
            });
        });
}

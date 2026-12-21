//! Liora brand theme: dark navy ink surfaces, Beam gradient accents
//! (#6E5BFF -> #5B8CFF -> #3DF5C5), Sora headings and Manrope body text.
//! Palette values follow `brand/tokens.json` (semantic.dark).

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Visuals,
};

// Core palette (brand/tokens.json -> color.core + semantic.dark).
pub const BG: Color32 = Color32::from_rgb(0x07, 0x0A, 0x14);
pub const CANVAS: Color32 = Color32::from_rgb(0x0B, 0x10, 0x20);
pub const SURFACE: Color32 = Color32::from_rgb(0x12, 0x1A, 0x2E);
pub const SURFACE_RAISED: Color32 = Color32::from_rgb(0x1C, 0x27, 0x40);
pub const BORDER: Color32 = Color32::from_rgb(0x23, 0x2F, 0x4C);
pub const BORDER_SOFT: Color32 = Color32::from_rgb(0x1A, 0x24, 0x3C);

pub const TEXT: Color32 = Color32::from_rgb(0xF2, 0xF5, 0xFF);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0x9A, 0xA4, 0xBE);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x6E, 0x7A, 0x96);

pub const IRIS: Color32 = Color32::from_rgb(0x6E, 0x5B, 0xFF);
pub const IRIS_HOVER: Color32 = Color32::from_rgb(0x8B, 0x7C, 0xFF);
pub const IRIS_DEEP: Color32 = Color32::from_rgb(0x56, 0x46, 0xE5);
pub const SKY: Color32 = Color32::from_rgb(0x5B, 0x8C, 0xFF);
pub const ION: Color32 = Color32::from_rgb(0x3D, 0xF5, 0xC5);
pub const ION_DEEP: Color32 = Color32::from_rgb(0x14, 0xC9, 0xA3);
pub const SOLAR: Color32 = Color32::from_rgb(0xFF, 0xB4, 0x54);
pub const ROSE: Color32 = Color32::from_rgb(0xFF, 0x5C, 0x7A);
pub const INK: Color32 = Color32::from_rgb(0x07, 0x0A, 0x14);

/// Beam gradient stops.
pub const BEAM: [Color32; 3] = [IRIS, SKY, ION];

pub fn heading(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Sora".into()))
}

pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Manrope Strong".into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Interpolate the three-stop Beam gradient at `t` in `[0, 1]`.
pub fn beam_at(t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.48 {
        mix(IRIS, SKY, t / 0.48)
    } else {
        mix(SKY, ION, (t - 0.48) / 0.52)
    }
}

/// Linear blend between two colors.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgb(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()))
}

/// Same hue with a custom alpha (for tinted chips/cards).
pub fn tint(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

/// Register bundled fonts and the global egui style.
pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Downloaded variable fonts (Google Fonts, OFL) + brand static semibolds.
    fonts.font_data.insert(
        "Manrope".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Manrope.ttf"
        ))),
    );
    fonts.font_data.insert(
        "Manrope SemiBold".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Manrope-SemiBold.ttf"
        ))),
    );
    fonts.font_data.insert(
        "Sora".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Sora.ttf"
        ))),
    );
    fonts.font_data.insert(
        "Sora SemiBold".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Sora-SemiBold.ttf"
        ))),
    );

    let proportional = fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .clone();
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "Manrope".to_owned());

    let mut sora_chain = vec!["Sora SemiBold".to_owned(), "Sora".to_owned()];
    sora_chain.extend(proportional.iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name("Sora".into()), sora_chain);

    let mut strong_chain = vec!["Manrope SemiBold".to_owned()];
    strong_chain.extend(proportional.iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name("Manrope Strong".into()), strong_chain);

    // Keep egui's default icon font reachable from every custom family.
    let icon_fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .and_then(|f| f.iter().find(|n| n.as_str() == "egui-icons").cloned());
    if let Some(icon) = icon_fallback {
        for family in [
            FontFamily::Name("Sora".into()),
            FontFamily::Name("Manrope Strong".into()),
        ] {
            fonts.families.entry(family).or_default().push(icon.clone());
        }
    }

    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Dark);

    let mut style = egui::Style::default();
    style.visuals = Visuals::dark();
    style.visuals.panel_fill = BG;
    style.visuals.window_fill = SURFACE;
    style.visuals.extreme_bg_color = BG;
    style.visuals.faint_bg_color = SURFACE;
    style.visuals.code_bg_color = SURFACE;
    style.visuals.override_text_color = Some(TEXT);
    style.visuals.window_stroke = Stroke::new(1.0, BORDER);
    style.visuals.window_corner_radius = CornerRadius::same(16);
    style.visuals.menu_corner_radius = CornerRadius::same(12);
    style.visuals.hyperlink_color = SKY;
    style.visuals.warn_fg_color = SOLAR;
    style.visuals.error_fg_color = ROSE;
    style.visuals.selection.bg_fill = tint(IRIS, 150);
    style.visuals.selection.stroke = Stroke::new(1.0, IRIS_HOVER);

    let radius = CornerRadius::same(10);
    style.visuals.widgets.noninteractive.bg_fill = SURFACE;
    style.visuals.widgets.noninteractive.weak_bg_fill = SURFACE;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SOFT);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    style.visuals.widgets.noninteractive.corner_radius = radius;

    style.visuals.widgets.inactive.bg_fill = SURFACE;
    style.visuals.widgets.inactive.weak_bg_fill = SURFACE;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    style.visuals.widgets.inactive.corner_radius = radius;
    style.visuals.widgets.inactive.expansion = 0.0;

    style.visuals.widgets.hovered.bg_fill = SURFACE_RAISED;
    style.visuals.widgets.hovered.weak_bg_fill = SURFACE_RAISED;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, IRIS);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    style.visuals.widgets.hovered.corner_radius = radius;
    style.visuals.widgets.hovered.expansion = 0.0;

    style.visuals.widgets.active.bg_fill = SURFACE_RAISED;
    style.visuals.widgets.active.weak_bg_fill = SURFACE_RAISED;
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, IRIS_HOVER);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
    style.visuals.widgets.active.corner_radius = radius;

    style.visuals.widgets.open.bg_fill = SURFACE_RAISED;
    style.visuals.widgets.open.weak_bg_fill = SURFACE_RAISED;
    style.visuals.widgets.open.bg_stroke = Stroke::new(1.0, BORDER);
    style.visuals.widgets.open.fg_stroke = Stroke::new(1.0, TEXT);
    style.visuals.widgets.open.corner_radius = radius;

    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
    style.spacing.button_padding = egui::vec2(16.0, 9.0);
    style.spacing.window_margin = egui::Margin::same(16);
    style.spacing.menu_margin = egui::Margin::same(8);
    style.spacing.interact_size.y = 34.0;
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.floating = true;

    style.text_styles.insert(TextStyle::Heading, heading(28.0));
    style.text_styles.insert(TextStyle::Body, body(15.0));
    style.text_styles.insert(TextStyle::Button, strong(15.0));
    style.text_styles.insert(TextStyle::Small, body(12.5));
    style.text_styles.insert(TextStyle::Monospace, mono(13.5));

    ctx.set_global_style(style);
}

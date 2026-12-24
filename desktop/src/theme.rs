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

// Light-mode surface palette (brand accents stay the same in both themes).
pub const L_BG: Color32 = Color32::from_rgb(0xF4, 0xF6, 0xFC);
pub const L_CANVAS: Color32 = Color32::from_rgb(0xEC, 0xEF, 0xF8);
pub const L_SURFACE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const L_SURFACE_RAISED: Color32 = Color32::from_rgb(0xF0, 0xF2, 0xFA);
pub const L_BORDER: Color32 = Color32::from_rgb(0xD5, 0xDB, 0xEA);
pub const L_BORDER_SOFT: Color32 = Color32::from_rgb(0xE3, 0xE7, 0xF2);
pub const L_TEXT: Color32 = Color32::from_rgb(0x14, 0x1A, 0x2E);
pub const L_TEXT_SECONDARY: Color32 = Color32::from_rgb(0x4A, 0x55, 0x70);
pub const L_TEXT_DIM: Color32 = Color32::from_rgb(0x77, 0x81, 0x9C);

/// Appearance theme mode (mirrors `prefs::ThemeMode` without a cyclic dep).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

/// Resolve a theme mode against the OS preference.
pub fn resolve_mode(ctx: &egui::Context, mode: ThemeMode) -> ThemeMode {
    match mode {
        ThemeMode::System => match ctx.system_theme() {
            Some(egui::Theme::Light) => ThemeMode::Light,
            _ => ThemeMode::Dark,
        },
        other => other,
    }
}

/// True when the resolved mode is light.
pub fn is_light(resolved: ThemeMode) -> bool {
    resolved == ThemeMode::Light
}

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

/// Register bundled fonts and the global egui style for a theme mode.
pub fn install(ctx: &egui::Context, mode: ThemeMode) {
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
    apply_style(ctx, mode);
}

/// Apply the egui visual style for a resolved theme mode. The Beam accent
/// palette (IRIS/SKY/ION) is identical in both themes; only the neutral
/// surfaces/text switch. Called at startup and whenever the user changes the
/// appearance preference.
pub fn apply_style(ctx: &egui::Context, mode: ThemeMode) {
    let light = is_light(mode);
    ctx.set_theme(if light {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    });

    let bg = if light { L_BG } else { BG };
    let surface = if light { L_SURFACE } else { SURFACE };
    let surface_raised = if light {
        L_SURFACE_RAISED
    } else {
        SURFACE_RAISED
    };
    let border = if light { L_BORDER } else { BORDER };
    let border_soft = if light { L_BORDER_SOFT } else { BORDER_SOFT };
    let text = if light { L_TEXT } else { TEXT };

    let mut style = egui::Style::default();
    style.visuals = if light {
        Visuals::light()
    } else {
        Visuals::dark()
    };
    style.visuals.panel_fill = bg;
    style.visuals.window_fill = surface;
    style.visuals.extreme_bg_color = bg;
    style.visuals.faint_bg_color = surface;
    style.visuals.override_text_color = Some(text);
    style.visuals.window_stroke = Stroke::new(1.0, border);
    style.visuals.window_corner_radius = CornerRadius::same(16);
    style.visuals.menu_corner_radius = CornerRadius::same(12);
    style.visuals.hyperlink_color = SKY;
    style.visuals.warn_fg_color = SOLAR;
    style.visuals.error_fg_color = ROSE;
    style.visuals.selection.bg_fill = tint(IRIS, 150);
    style.visuals.selection.stroke = Stroke::new(1.0, IRIS_HOVER);

    let radius = CornerRadius::same(10);
    style.visuals.widgets.noninteractive.bg_fill = surface;
    style.visuals.widgets.noninteractive.weak_bg_fill = surface;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, border_soft);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, text);
    style.visuals.widgets.noninteractive.corner_radius = radius;

    style.visuals.widgets.inactive.bg_fill = surface;
    style.visuals.widgets.inactive.weak_bg_fill = surface;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, border);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, text);
    style.visuals.widgets.inactive.corner_radius = radius;
    style.visuals.widgets.inactive.expansion = 0.0;

    style.visuals.widgets.hovered.bg_fill = surface_raised;
    style.visuals.widgets.hovered.weak_bg_fill = surface_raised;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, IRIS);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, text);
    style.visuals.widgets.hovered.corner_radius = radius;
    style.visuals.widgets.hovered.expansion = 0.0;

    style.visuals.widgets.active.bg_fill = surface_raised;
    style.visuals.widgets.active.weak_bg_fill = surface_raised;
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, IRIS_HOVER);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0, text);
    style.visuals.widgets.active.corner_radius = radius;

    style.visuals.widgets.open.bg_fill = surface_raised;
    style.visuals.widgets.open.weak_bg_fill = surface_raised;
    style.visuals.widgets.open.bg_stroke = Stroke::new(1.0, border);
    style.visuals.widgets.open.fg_stroke = Stroke::new(1.0, text);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beam_gradient_hits_its_three_stops() {
        assert_eq!(beam_at(0.0), IRIS);
        assert_eq!(beam_at(0.48), SKY);
        assert_eq!(beam_at(1.0), ION);
    }

    #[test]
    fn beam_gradient_clamps_out_of_range_inputs() {
        assert_eq!(beam_at(-1.0), IRIS);
        assert_eq!(beam_at(2.0), ION);
    }

    #[test]
    fn mix_and_tint_are_bounded() {
        assert_eq!(mix(IRIS, ION, 0.0), IRIS);
        assert_eq!(mix(IRIS, ION, 1.0), ION);
        assert_eq!(mix(IRIS, ION, 2.0), ION);
        let opaque = tint(IRIS, 255);
        assert_eq!(
            (opaque.r(), opaque.g(), opaque.b(), opaque.a()),
            (IRIS.r(), IRIS.g(), IRIS.b(), 255)
        );
        let half = tint(IRIS, 128);
        assert_eq!(half.a(), 128);
        assert!(half.r() <= IRIS.r());
    }

    #[test]
    fn light_mode_flag_only_true_for_light() {
        assert!(is_light(ThemeMode::Light));
        assert!(!is_light(ThemeMode::Dark));
        assert!(!is_light(ThemeMode::System));
    }

    #[test]
    fn light_and_dark_surfaces_are_distinct() {
        assert_ne!(BG, L_BG);
        assert_ne!(TEXT, L_TEXT);
        assert!(L_BG.r() > 200 && L_BG.g() > 200 && L_BG.b() > 200);
        assert!(BG.r() < 30 && BG.g() < 30 && BG.b() < 40);
    }
}

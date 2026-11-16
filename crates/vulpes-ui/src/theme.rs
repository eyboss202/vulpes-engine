//! The Vulpes **Technical Studio** theme (master prompt §3.1, ADR 0009):
//! dark navy/graphite foundations, blue primary accent, restrained orange
//! for highlights and warnings, high-contrast text, compact spacing.

use std::sync::Arc;

use egui::epaint::Shadow;
use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke, Style,
    TextStyle, Theme, Visuals,
};

/// The palette. All UI code uses these instead of literal colors.
pub mod palette {
    use egui::Color32;

    /// Window/app background (deepest).
    pub const BG_APP: Color32 = Color32::from_rgb(11, 16, 24);
    /// Panel background.
    pub const BG_PANEL: Color32 = Color32::from_rgb(18, 25, 36);
    /// Raised surfaces: cards, popups, inactive buttons.
    pub const BG_RAISED: Color32 = Color32::from_rgb(26, 34, 47);
    /// Hovered surfaces.
    pub const BG_HOVER: Color32 = Color32::from_rgb(35, 46, 63);
    /// Text fields and other inset surfaces.
    pub const BG_INSET: Color32 = Color32::from_rgb(13, 19, 28);
    /// Hairline borders.
    pub const BORDER: Color32 = Color32::from_rgb(40, 52, 69);
    /// Emphasized borders (focus-adjacent, active).
    pub const BORDER_STRONG: Color32 = Color32::from_rgb(62, 78, 100);

    /// Primary text.
    pub const TEXT: Color32 = Color32::from_rgb(228, 233, 240);
    /// Secondary text (labels, captions).
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(154, 166, 182);
    /// Placeholder / tertiary text (≥ 4.5:1 on panels).
    pub const TEXT_FAINT: Color32 = Color32::from_rgb(124, 137, 155);

    /// Primary accent (links, focus, selection outlines).
    pub const ACCENT: Color32 = Color32::from_rgb(86, 152, 255);
    /// Accent fill for primary buttons (white text on it).
    pub const ACCENT_FILL: Color32 = Color32::from_rgb(37, 99, 214);
    /// Accent fill, hovered.
    pub const ACCENT_FILL_HOVER: Color32 = Color32::from_rgb(44, 106, 222);
    /// Subtle accent background (selected rows).
    pub const ACCENT_SOFT: Color32 = Color32::from_rgb(28, 52, 92);

    /// Restrained orange: highlights, warnings, important actions.
    pub const ORANGE: Color32 = Color32::from_rgb(240, 140, 60);
    /// Errors.
    pub const ERROR: Color32 = Color32::from_rgb(244, 98, 92);
    /// Success / OK states.
    pub const SUCCESS: Color32 = Color32::from_rgb(76, 194, 120);
    /// Text on accent or error fills.
    pub const ON_FILL: Color32 = Color32::WHITE;
}

/// Spacing scale (logical pixels).
pub mod spacing {
    /// Extra small gap.
    pub const XS: f32 = 4.0;
    /// Small gap (default between items).
    pub const SM: f32 = 8.0;
    /// Medium gap (between groups).
    pub const MD: f32 = 12.0;
    /// Large gap (between sections).
    pub const LG: f32 = 20.0;
    /// Extra large (page margins).
    pub const XL: f32 = 32.0;
}

/// Corner radius used for controls.
pub const RADIUS: u8 = 4;

/// Font family for headings (Inter SemiBold).
pub fn heading_family() -> FontFamily {
    FontFamily::Name("vulpes-heading".into())
}

/// Text style for small captions.
pub fn small_style() -> TextStyle {
    TextStyle::Small
}

const INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
const JETBRAINS_MONO: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");

/// Font definitions: Inter for UI text, Inter SemiBold for headings,
/// JetBrains Mono for code, ids and logs (all SIL OFL 1.1, see
/// `THIRD_PARTY_NOTICES.md`).
pub fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    for (name, bytes) in [
        ("Inter", INTER_REGULAR),
        ("Inter-SemiBold", INTER_SEMIBOLD),
        ("JetBrainsMono", JETBRAINS_MONO),
    ] {
        fonts
            .font_data
            .insert(name.to_string(), Arc::new(FontData::from_static(bytes)));
    }
    fonts.families.insert(
        FontFamily::Proportional,
        vec!["Inter".into(), "JetBrainsMono".into()],
    );
    fonts.families.insert(
        FontFamily::Monospace,
        vec!["JetBrainsMono".into(), "Inter".into()],
    );
    fonts.families.insert(
        heading_family(),
        vec!["Inter-SemiBold".into(), "Inter".into()],
    );
    fonts
}

fn widget(bg: Color32, stroke: Color32, fg: Color32) -> egui::style::WidgetVisuals {
    egui::style::WidgetVisuals {
        bg_fill: bg,
        weak_bg_fill: bg,
        bg_stroke: Stroke::new(1.0, stroke),
        corner_radius: CornerRadius::same(RADIUS),
        fg_stroke: Stroke::new(1.0, fg),
        expansion: 0.0,
    }
}

/// The Technical Studio visuals.
pub fn visuals() -> Visuals {
    use palette::*;
    let mut v = Visuals::dark();
    v.dark_mode = true;
    v.override_text_color = None;
    v.weak_text_color = Some(TEXT_MUTED);
    v.hyperlink_color = ACCENT;
    v.faint_bg_color = BG_RAISED;
    v.extreme_bg_color = BG_INSET;
    v.text_edit_bg_color = Some(BG_INSET);
    v.code_bg_color = BG_INSET;
    v.warn_fg_color = ORANGE;
    v.error_fg_color = ERROR;
    v.panel_fill = BG_PANEL;
    v.window_fill = BG_PANEL;
    v.window_stroke = Stroke::new(1.0, BORDER_STRONG);
    v.window_corner_radius = CornerRadius::same(6);
    v.menu_corner_radius = CornerRadius::same(RADIUS);
    v.window_shadow = Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(110),
    };
    v.popup_shadow = Shadow {
        offset: [0, 3],
        blur: 10,
        spread: 0,
        color: Color32::from_black_alpha(100),
    };
    v.selection.bg_fill = ACCENT_SOFT;
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.widgets.noninteractive = widget(BG_PANEL, BORDER, TEXT);
    v.widgets.inactive = widget(BG_RAISED, BORDER, TEXT);
    v.widgets.hovered = widget(BG_HOVER, BORDER_STRONG, TEXT);
    v.widgets.active = widget(ACCENT_SOFT, ACCENT, TEXT);
    v.widgets.open = widget(BG_HOVER, BORDER_STRONG, TEXT);
    v.striped = true;
    v.slider_trailing_fill = true;
    v
}

/// The complete style (visuals, text styles, spacing).
pub fn style() -> Style {
    let mut style = Style {
        visuals: visuals(),
        ..Style::default()
    };
    style.text_styles = [
        (TextStyle::Heading, FontId::new(20.0, heading_family())),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (
            TextStyle::Button,
            FontId::new(14.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Small,
            FontId::new(12.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Monospace,
            FontId::new(13.0, FontFamily::Monospace),
        ),
    ]
    .into();
    let s = &mut style.spacing;
    s.item_spacing = egui::vec2(spacing::SM, 6.0);
    s.button_padding = egui::vec2(10.0, 4.0);
    s.window_margin = Margin::same(12);
    s.menu_margin = Margin::same(6);
    s.interact_size = egui::vec2(36.0, 24.0);
    s.indent = 16.0;
    s.slider_width = 160.0;
    s.combo_width = 160.0;
    style.interaction.tooltip_delay = 0.4;
    style
}

/// Installs fonts and style into `ctx` and applies `ui_scale` on top of
/// the OS scale factor. Call once at startup (and again when the scale
/// setting changes).
pub fn install(ctx: &egui::Context, ui_scale: f32) {
    ctx.set_fonts(fonts());
    ctx.set_theme(Theme::Dark);
    ctx.set_style_of(Theme::Dark, style());
    ctx.set_zoom_factor(ui_scale);
}

/// WCAG 2.x contrast ratio between two opaque colors.
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    fn channel(c: u8) -> f32 {
        let c = f32::from(c) / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    fn luminance(c: Color32) -> f32 {
        0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
    }
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::palette::*;
    use super::*;

    #[test]
    fn body_text_meets_wcag_aa() {
        for bg in [BG_APP, BG_PANEL, BG_RAISED, BG_HOVER, BG_INSET] {
            assert!(contrast_ratio(TEXT, bg) >= 7.0, "TEXT on {bg:?}");
            assert!(
                contrast_ratio(TEXT_MUTED, bg) >= 4.5,
                "TEXT_MUTED on {bg:?}"
            );
        }
        for bg in [BG_APP, BG_PANEL, BG_INSET] {
            assert!(
                contrast_ratio(TEXT_FAINT, bg) >= 4.5,
                "TEXT_FAINT on {bg:?}"
            );
        }
    }

    #[test]
    fn status_colors_are_readable() {
        for fg in [ACCENT, ORANGE, ERROR, SUCCESS] {
            for bg in [BG_PANEL, BG_RAISED] {
                assert!(contrast_ratio(fg, bg) >= 4.5, "{fg:?} on {bg:?}");
            }
        }
        assert!(contrast_ratio(ON_FILL, ACCENT_FILL) >= 4.5);
        assert!(contrast_ratio(ON_FILL, ACCENT_FILL_HOVER) >= 4.5);
        assert!(contrast_ratio(TEXT, ACCENT_SOFT) >= 4.5);
    }

    #[test]
    fn contrast_ratio_extremes() {
        let r = contrast_ratio(Color32::WHITE, Color32::BLACK);
        assert!((r - 21.0).abs() < 0.01);
        assert!((contrast_ratio(TEXT, TEXT) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn fonts_are_valid_and_complete() {
        let defs = fonts();
        for family in [
            FontFamily::Proportional,
            FontFamily::Monospace,
            heading_family(),
        ] {
            let names = &defs.families[&family];
            assert!(names.iter().all(|n| defs.font_data.contains_key(n)));
        }
        // Loading the fonts into a context must not panic.
        let ctx = egui::Context::default();
        install(&ctx, 1.0);
        let mut out = ctx.run_ui(Default::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.heading("Vulpes");
                ui.monospace("6f1c0d3e-6a4b-4f6e-9d2a-1b2c3d4e5f60");
            });
        });
        out.textures_delta.clear();
    }
}

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Margin, Stroke, Style, Visuals,
};
use std::sync::Arc;

// Basalt console palette, aligned with basalt-desktop's UI constants
// (BG 0x0e1114, FG 0xe9ecee, DIM 0x74777e, ACCENT 0xff7a3d, LINE 0x28313a)
pub const BG_ROOT: Color32 = Color32::from_rgb(14, 17, 20); // basalt-desktop BG
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(11, 13, 16);
pub const BG_CARD: Color32 = Color32::from_rgb(17, 20, 24);
pub const BG_CARD_ALT: Color32 = Color32::from_rgb(22, 26, 31);
pub const BG_INPUT: Color32 = Color32::from_rgb(10, 12, 15);
pub const RAISED: Color32 = Color32::from_rgb(32, 38, 45);

pub const BORDER: Color32 = Color32::from_rgb(40, 49, 58); // basalt-desktop LINE
pub const BORDER_SOFT: Color32 = Color32::from_rgb(27, 32, 38);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(233, 236, 238); // INK
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(167, 176, 184);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(116, 119, 126); // DIM

pub const ACCENT: Color32 = Color32::from_rgb(255, 122, 61); // ember
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(255, 181, 71); // ember-hot
pub const GREEN: Color32 = Color32::from_rgb(163, 184, 75); // olivine
pub const AMBER: Color32 = Color32::from_rgb(233, 195, 65); // sulfur
pub const RED: Color32 = Color32::from_rgb(217, 58, 91); // garnet
pub const BLUE: Color32 = Color32::from_rgb(110, 156, 201); // glass

pub fn apply_theme(ctx: &egui::Context) {
    // Geist / Geist Mono — the console's own typefaces (OFL, vercel/geist-font)
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "geist".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/Geist.ttf"
        ))),
    );
    fonts.font_data.insert(
        "geist_mono".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/GeistMono.ttf"
        ))),
    );
    if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
        list.insert(0, "geist".to_owned());
    }
    if let Some(list) = fonts.families.get_mut(&FontFamily::Monospace) {
        list.insert(0, "geist_mono".to_owned());
    }
    // Phosphor icons (used by the sidebar, toolbar and status chips)
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Bold);
    ctx.set_fonts(fonts);

    let mut style = Style::default();
    let mut visuals = Visuals::dark();

    visuals.window_fill = BG_CARD;
    visuals.panel_fill = BG_ROOT;
    visuals.faint_bg_color = BG_CARD;
    visuals.extreme_bg_color = BG_INPUT;
    visuals.code.bg_color = BG_INPUT;

    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SOFT);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = BG_CARD_ALT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(7);

    visuals.widgets.hovered.bg_fill = RAISED;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.7));
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(7);

    visuals.widgets.active.bg_fill = ACCENT.gamma_multiply(0.28);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(7);

    visuals.widgets.open.bg_fill = BG_CARD_ALT;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.open.corner_radius = CornerRadius::same(7);

    visuals.window_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(120),
    };
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: [0, 4],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(110),
    };
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(8);

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.window_margin = Margin::same(14);
    style.spacing.menu_margin = Margin::same(6);
    ctx.set_global_style(style);
}

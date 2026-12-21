use egui::{Color32, FontData, FontDefinitions, FontFamily, Margin, Rounding, Stroke, Style, Visuals};

// Basalt console palette, taken from serve/web/app.css of the Basalt repo
pub const BG_ROOT: Color32 = Color32::from_rgb(9, 11, 13);        // --basalt-950
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(12, 15, 18);    // --basalt-900
pub const BG_CARD: Color32 = Color32::from_rgb(12, 15, 18);       // --surface
pub const BG_CARD_ALT: Color32 = Color32::from_rgb(18, 22, 26);   // --basalt-800
pub const BG_INPUT: Color32 = Color32::from_rgb(9, 11, 13);
pub const RAISED: Color32 = Color32::from_rgb(30, 37, 43);        // --basalt-700

pub const BORDER: Color32 = Color32::from_rgb(26, 32, 38);        // --line
pub const BORDER_SOFT: Color32 = Color32::from_rgb(20, 25, 30);   // --line-soft

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(233, 236, 238);   // --fg
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(167, 176, 184); // --fg-2
pub const TEXT_MUTED: Color32 = Color32::from_rgb(126, 137, 147);     // --fg-3

pub const ACCENT: Color32 = Color32::from_rgb(255, 122, 61);      // --ember
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(255, 181, 71); // --ember-hot
pub const GREEN: Color32 = Color32::from_rgb(163, 184, 75);       // --olivine
pub const AMBER: Color32 = Color32::from_rgb(233, 195, 65);       // --sulfur
pub const RED: Color32 = Color32::from_rgb(217, 58, 91);          // --garnet
pub const BLUE: Color32 = Color32::from_rgb(110, 156, 201);       // --glass

pub fn apply_theme(ctx: &egui::Context) {
    // Geist / Geist Mono — the console's own typefaces (OFL, vercel/geist-font)
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "geist".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/Geist.ttf")),
    );
    fonts.font_data.insert(
        "geist_mono".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/GeistMono.ttf")),
    );
    if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
        list.insert(0, "geist".to_owned());
    }
    if let Some(list) = fonts.families.get_mut(&FontFamily::Monospace) {
        list.insert(0, "geist_mono".to_owned());
    }
    ctx.set_fonts(fonts);

    let mut style = Style::default();
    let mut visuals = Visuals::dark();

    visuals.window_fill = BG_ROOT;
    visuals.panel_fill = BG_ROOT;
    visuals.faint_bg_color = BG_CARD;
    visuals.extreme_bg_color = BG_INPUT;
    visuals.code_bg_color = BG_INPUT;

    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SOFT);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.rounding = Rounding::same(8.0);

    visuals.widgets.inactive.bg_fill = BG_CARD_ALT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.rounding = Rounding::same(7.0);

    visuals.widgets.hovered.bg_fill = RAISED;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.7));
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.rounding = Rounding::same(7.0);

    visuals.widgets.active.bg_fill = ACCENT.gamma_multiply(0.28);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.rounding = Rounding::same(7.0);

    visuals.window_shadow = egui::epaint::Shadow::NONE;
    visuals.popup_shadow = egui::epaint::Shadow::NONE;

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.window_margin = Margin::same(12.0);

    ctx.set_style(style);
}
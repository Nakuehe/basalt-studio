use egui::{Color32, Margin, Rounding, Stroke, Style, Visuals};

// LM Studio–inspired dark slate palette
pub const BG_ROOT: Color32 = Color32::from_rgb(13, 14, 18);
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(18, 19, 25);
pub const BG_CARD: Color32 = Color32::from_rgb(24, 26, 34);
pub const BG_CARD_ALT: Color32 = Color32::from_rgb(30, 33, 44);
pub const BG_INPUT: Color32 = Color32::from_rgb(16, 17, 23);

pub const BORDER: Color32 = Color32::from_rgb(44, 48, 62);
pub const BORDER_SOFT: Color32 = Color32::from_rgb(34, 37, 48);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(236, 239, 248);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(154, 162, 184);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(104, 112, 134);

pub const ACCENT: Color32 = Color32::from_rgb(112, 92, 246);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(132, 115, 252);
pub const GREEN: Color32 = Color32::from_rgb(52, 211, 153);
pub const AMBER: Color32 = Color32::from_rgb(251, 191, 36);
pub const RED: Color32 = Color32::from_rgb(248, 113, 113);

pub fn apply_theme(ctx: &egui::Context) {
    let mut style = Style::default();
    let mut visuals = Visuals::dark();

    visuals.window_fill = BG_ROOT;
    visuals.panel_fill = BG_ROOT;
    visuals.faint_bg_color = BG_CARD;
    visuals.extreme_bg_color = BG_INPUT;
    visuals.code_bg_color = BG_INPUT;

    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SOFT);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.noninteractive.rounding = Rounding::same(8.0);

    visuals.widgets.inactive.bg_fill = BG_CARD_ALT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.rounding = Rounding::same(7.0);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(42, 46, 62);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT.gamma_multiply(0.7));
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.hovered.rounding = Rounding::same(7.0);

    visuals.widgets.active.bg_fill = ACCENT.gamma_multiply(0.28);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.active.rounding = Rounding::same(7.0);

    visuals.window_shadow = egui::epaint::Shadow::NONE;
    visuals.popup_shadow = egui::epaint::Shadow::NONE;

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.window_margin = Margin::same(12.0);

    ctx.set_style(style);
}

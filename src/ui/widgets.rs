//! Shared UI components: cards, badges, nav items, progress meters,
//! floating toasts and confirmation modals (basalt-desktop-style confirm cards).

use crate::{theme, Tab};
use egui::{
    Align, Align2, Area, Color32, CornerRadius, FontId, Frame, Id, Layout, Margin, Order, Pos2,
    Rect, Response, RichText, Sense, Stroke, Vec2,
};
use std::time::Instant;

pub(crate) fn card<R>(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: Option<&str>,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let inner = Frame::NONE
        .fill(theme::BG_CARD)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SOFT))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(title)
                    .size(14.5)
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            if let Some(sub) = subtitle {
                ui.label(RichText::new(sub).size(11.5).color(theme::TEXT_MUTED));
            }
            ui.add_space(6.0);
            add_contents(ui)
        })
        .inner;
    ui.add_space(8.0);
    inner
}

pub(crate) fn kv_row(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    widget: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(220.0, 26.0), Layout::top_down(Align::Min), |ui| {
            ui.label(RichText::new(label).size(12.5).color(theme::TEXT_PRIMARY));
            if !hint.is_empty() {
                ui.label(RichText::new(hint).size(10.5).color(theme::TEXT_MUTED));
            }
        });
        ui.with_layout(Layout::left_to_right(Align::Center), widget);
    });
    ui.add_space(4.0);
}

pub(crate) fn page_header(ui: &mut egui::Ui, icon: &str, title: &str, subtitle: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(icon).size(20.0).color(theme::ACCENT));
        ui.label(
            RichText::new(title)
                .size(20.0)
                .strong()
                .color(theme::TEXT_PRIMARY),
        );
    });
    ui.label(RichText::new(subtitle).size(12.5).color(theme::TEXT_MUTED));
    ui.add_space(12.0);
}

pub(crate) fn badge(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    Frame::NONE
        .fill(bg)
        .corner_radius(CornerRadius::same(99))
        .inner_margin(Margin::symmetric(9, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).strong().color(fg));
        });
}

pub(crate) fn stat_card(ui: &mut egui::Ui, title: &str, value: &str, sub: &str) {
    Frame::NONE
        .fill(theme::BG_CARD)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SOFT))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(title)
                    .size(10.0)
                    .strong()
                    .color(theme::TEXT_MUTED),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(value)
                    .size(18.0)
                    .strong()
                    .monospace()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.label(RichText::new(sub).size(11.0).color(theme::TEXT_SECONDARY));
        });
}

/// Sidebar navigation row with a phosphor icon and an active accent bar.
pub(crate) fn nav_item(ui: &mut egui::Ui, current: &mut Tab, target: Tab, icon: &str, label: &str) {
    let active = *current == target;
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 31.0), Sense::click());
    let painter = ui.painter();

    let bg = if active {
        theme::ACCENT.gamma_multiply(0.16)
    } else if resp.hovered() {
        theme::BG_CARD_ALT
    } else {
        Color32::TRANSPARENT
    };
    painter.rect_filled(rect, CornerRadius::same(7), bg);
    if active {
        painter.rect_filled(
            Rect::from_min_size(
                rect.left_top() + Vec2::new(0.0, 6.0),
                Vec2::new(3.0, rect.height() - 12.0),
            ),
            CornerRadius::same(2),
            theme::ACCENT,
        );
    }
    let icon_color = if active {
        theme::ACCENT
    } else {
        theme::TEXT_MUTED
    };
    painter.text(
        rect.left_center() + Vec2::new(12.0, 0.0),
        Align2::LEFT_CENTER,
        icon,
        FontId::proportional(14.5),
        icon_color,
    );
    let text_color = if active {
        Color32::WHITE
    } else {
        theme::TEXT_SECONDARY
    };
    painter.text(
        rect.left_center() + Vec2::new(34.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        text_color,
    );

    let resp = resp.on_hover_text(label);
    if resp.clicked() {
        *current = target;
    }
}

/// Horizontal usage meter with a label row (used for VRAM/RAM/disk).
pub(crate) fn meter(ui: &mut egui::Ui, label: &str, right: &str, fraction: f32, color: Color32) {
    let frac = fraction.clamp(0.0, 1.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(11.5).color(theme::TEXT_SECONDARY));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(right)
                    .size(11.5)
                    .monospace()
                    .color(theme::TEXT_PRIMARY),
            );
        });
    });
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), theme::BG_INPUT);
    if frac > 0.002 {
        let fill_w = (rect.width() * frac).max(4.0);
        painter.rect_filled(
            Rect::from_min_size(rect.left_top(), Vec2::new(fill_w, rect.height())),
            CornerRadius::same(4),
            color,
        );
    }
    ui.add_space(4.0);
}

/// Read-only key/value line for info panels.
pub(crate) fn info_row(ui: &mut egui::Ui, label: &str, value: &str, mono: bool) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(180.0, 18.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(RichText::new(label).size(12.0).color(theme::TEXT_MUTED));
            },
        );
        let rt = RichText::new(value).size(12.0).color(theme::TEXT_PRIMARY);
        let rt = if mono { rt.monospace() } else { rt };
        ui.label(rt);
    });
}

pub(crate) fn icon_button(ui: &mut egui::Ui, icon: &str, tooltip: &str) -> Response {
    let btn = egui::Button::new(RichText::new(icon).size(15.0))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(6))
        .min_size(Vec2::new(28.0, 26.0));
    ui.add(btn).on_hover_text(tooltip)
}

/// The Basalt hex-flower mark, drawn as vectors so it stays crisp and
/// visible on dark chrome at any size (center ember, six slate petals).
pub(crate) fn hex_flower(painter: &egui::Painter, rect: Rect) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) / 2.0;
    let hr = r / 2.55;
    let petal = Color32::from_rgb(97, 109, 119);
    let petal_edge = Color32::from_rgb(58, 66, 74);
    let center = theme::ACCENT;
    let center_edge = theme::ACCENT_HOVER;
    let dx = hr * 1.80;
    let dy = hr * 1.56;
    let offsets: [(f32, f32, Color32, Color32); 7] = [
        (-dx / 2.0, -dy, petal, petal_edge),
        (dx / 2.0, -dy, petal, petal_edge),
        (-dx, 0.0, petal, petal_edge),
        (dx, 0.0, petal, petal_edge),
        (-dx / 2.0, dy, petal, petal_edge),
        (dx / 2.0, dy, petal, petal_edge),
        (0.0, 0.0, center, center_edge),
    ];
    for (ox, oy, fill, edge) in offsets {
        let hc = Pos2::new(c.x + ox, c.y + oy);
        let mut pts = Vec::with_capacity(6);
        for k in 0..6 {
            let a = (90.0 + 60.0 * k as f32).to_radians();
            pts.push(Pos2::new(
                hc.x + a.cos() * hr * 0.94,
                hc.y + a.sin() * hr * 0.94,
            ));
        }
        let mut shape = egui::epaint::PathShape::closed_line(pts, Stroke::new(1.0_f32, edge));
        shape.fill = fill;
        painter.add(shape);
    }
}

/// Paint the topographic backdrop texture across the ui's full rect.
pub(crate) fn topo_backdrop(ui: &mut egui::Ui, tex: &egui::TextureHandle) {
    let rect = ui.max_rect();
    ui.painter().image(
        tex.id(),
        rect,
        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
}

// ---------------------------------------------------------------------------
// Toasts
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToastKind {
    Success,
    Error,
    Info,
}

pub(crate) struct Toast {
    pub msg: String,
    pub kind: ToastKind,
    pub born: Instant,
}

pub(crate) const TOAST_LIFE_SECS: f32 = 3.6;

pub(crate) fn render_toasts(ctx: &egui::Context, toasts: &[Toast]) {
    // An egui Area is interactive by default, and egui's hit-test gives the whole
    // interaction to the topmost layer containing the pointer — widgets in layers
    // below are ignored. The toast Area's rect grew over the whole right edge of
    // maximized windows, so every click on the header buttons (STOP SERVER,
    // restart, copy URL) was swallowed. No toasts -> no Area at all; while toasts
    // show, the Area stays passive (interactable(false)) so it never takes clicks.
    if toasts.is_empty() {
        return;
    }
    Area::new(Id::unique("basalt_toasts"))
        .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-18.0, -58.0))
        .order(Order::Foreground)
        .interactable(false)
        .show(ctx, |ui| {
            ui.set_width(320.0);
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                for t in toasts.iter().rev() {
                    let age = t.born.elapsed().as_secs_f32();
                    let alpha = if age > TOAST_LIFE_SECS - 0.5 {
                        ((TOAST_LIFE_SECS - age) / 0.5).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    let (icon, color) = match t.kind {
                        ToastKind::Success => (egui_phosphor::regular::CHECK_CIRCLE, theme::GREEN),
                        ToastKind::Error => (egui_phosphor::regular::X_CIRCLE, theme::RED),
                        ToastKind::Info => (egui_phosphor::regular::INFO, theme::ACCENT),
                    };
                    Frame::NONE
                        .fill(theme::BG_CARD_ALT.gamma_multiply(alpha.max(0.02)))
                        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.55 * alpha)))
                        .corner_radius(CornerRadius::same(9))
                        .inner_margin(Margin::symmetric(12, 9))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(icon)
                                        .size(15.0)
                                        .color(color.gamma_multiply(alpha)),
                                );
                                ui.label(
                                    RichText::new(&t.msg)
                                        .size(12.0)
                                        .color(theme::TEXT_PRIMARY.gamma_multiply(alpha)),
                                );
                            });
                        });
                    ui.add_space(6.0);
                }
            });
        });
}

// ---------------------------------------------------------------------------
// Confirmation modal (basalt-desktop uses confirm cards for destructive acts)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ConfirmAction {
    ResetConfig,
    /// Stable preset id (not a list index: the list can change while the
    /// dialog is open, e.g. an auto-save or another edit).
    DeleteProfile(u64),
    ClearChat,
    StopServer,
    ClearLogs,
    ResetSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConfirmResult {
    Open,
    Confirmed,
    Cancelled,
}

pub(crate) fn render_confirm(
    ctx: &egui::Context,
    action: &ConfirmAction,
    body: &str,
) -> ConfirmResult {
    let (title, confirm_label, danger) = match action {
        ConfirmAction::ResetConfig => ("Reset configuration", "Reset", true),
        ConfirmAction::DeleteProfile(_) => ("Delete preset", "Delete", true),
        ConfirmAction::ClearChat => ("Clear conversation", "Clear", true),
        ConfirmAction::StopServer => ("Stop server", "Stop", true),
        ConfirmAction::ClearLogs => ("Clear console logs", "Clear", false),
        ConfirmAction::ResetSettings => ("Reset app settings", "Reset", true),
    };

    // The dialog owns keyboard input while open: drop focus from any text
    // field behind it so typing cannot land in the app underneath.
    if let Some(focused) = ctx.memory(|m| m.focused()) {
        ctx.memory_mut(|m| m.surrender_focus(focused));
    }

    let screen = ctx.content_rect();
    let mut result = ConfirmResult::Open;

    // Full-screen blocking backdrop in the top layer. Unlike the old paint-only
    // dim layer, this area *senses clicks*: egui hands the press to the topmost
    // layer, so widgets in the panels behind never receive it while the dialog
    // is open. Clicking the backdrop cancels.
    egui::Area::new(Id::unique("modal_backdrop"))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(150));
            if resp.clicked() {
                result = ConfirmResult::Cancelled;
            }
        });

    // Created after the backdrop in the same layer, so the dialog paints on top
    // of it and receives clicks inside its own rect.
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(
            Frame::NONE
                .fill(theme::BG_CARD)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(18))
                .shadow(ctx.global_style().visuals.window_shadow),
        )
        .show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(RichText::new(body).size(13.0).color(theme::TEXT_SECONDARY));
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let confirm_color = if danger { theme::RED } else { theme::ACCENT };
                    let btn = egui::Button::new(
                        RichText::new(confirm_label)
                            .size(12.5)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(confirm_color)
                    .corner_radius(CornerRadius::same(7))
                    .min_size(Vec2::new(84.0, 28.0));
                    if ui.add(btn).clicked() {
                        result = ConfirmResult::Confirmed;
                    }
                    let cancel = egui::Button::new(RichText::new("Cancel").size(12.5))
                        .fill(theme::BG_CARD_ALT)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .corner_radius(CornerRadius::same(7))
                        .min_size(Vec2::new(84.0, 28.0));
                    if ui.add(cancel).clicked() {
                        result = ConfirmResult::Cancelled;
                    }
                });
            });
        });

    if result == ConfirmResult::Open {
        if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            result = ConfirmResult::Confirmed;
        } else if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            result = ConfirmResult::Cancelled;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, PointerButton, RawInput};

    /// Render two passes (egui hit-tests input against the previous pass's widget
    /// rects, so a press only lands once the layout exists) and report whether the
    /// widget under `pos` receives the pointer press.
    fn press_reaches(widget_rect: Rect, toasts: &[Toast], pos: Pos2) -> bool {
        let ctx = Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0));
        for pass in 0..2 {
            let mut input = RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            if pass == 1 {
                input.events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                });
            }
            let mut down = false;
            let output = ctx.run_ui(input, |ui| {
                let out = egui::CentralPanel::default()
                    .show(ui, |ui| ui.allocate_rect(widget_rect, Sense::click()));
                render_toasts(&ctx, toasts);
                down = out.inner.is_pointer_button_down_on();
            });
            output.drop_without_applying_deltas();
            if pass == 1 {
                return down;
            }
        }
        true
    }

    /// Regression test for the v0.4.3 "dead header buttons" bug: the toast Area is
    /// interactive by default and its rect grew over the whole right edge of
    /// maximized windows, so egui's "topmost layer wins" hit-test swallowed every
    /// click on STOP SERVER / restart / copy. With no toasts there must be no Area
    /// at all, and a showing toast must never reach across the window.
    #[test]
    fn toast_area_never_swallows_clicks() {
        // Case 1 (the reported bug): no toast showing -> a press anywhere in the
        // window must reach the widget underneath.
        let widget_rect = Rect::from_center_size(Pos2::new(1000.0, 720.0), Vec2::splat(40.0));
        assert!(
            press_reaches(widget_rect, &[], Pos2::new(1000.0, 720.0)),
            "click was swallowed while no toast was showing"
        );

        // Case 2: while a toast shows (bottom-right zone), widgets far from it stay
        // clickable — the toast Area must not stretch across the window.
        let toast = Toast {
            msg: "test".to_string(),
            kind: ToastKind::Info,
            born: Instant::now(),
        };
        let far_widget = Rect::from_center_size(Pos2::new(400.0, 300.0), Vec2::splat(40.0));
        assert!(
            press_reaches(
                far_widget,
                std::slice::from_ref(&toast),
                Pos2::new(400.0, 300.0)
            ),
            "a showing toast blocked a click far from the toast zone"
        );

        // Case 3: even directly under the toast (bottom-right zone), the click
        // must reach the widget below — the toast layer is passive.
        let under_toast = Rect::from_center_size(Pos2::new(1000.0, 720.0), Vec2::splat(40.0));
        assert!(
            press_reaches(under_toast, &[toast], Pos2::new(1000.0, 720.0)),
            "a showing toast swallowed a click on the widget underneath it"
        );
    }

    /// While the confirm dialog is open, a press on a widget behind it must
    /// never reach that widget (the old dim layer was paint-only, so clicks
    /// landed on whatever was underneath the modal).
    #[test]
    fn confirm_modal_blocks_clicks_to_widgets_behind() {
        let ctx = Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0));
        // Top-left corner, outside the centered dialog.
        let widget_rect = Rect::from_min_size(Pos2::new(8.0, 8.0), Vec2::new(180.0, 36.0));
        let pos = widget_rect.center();
        let mut clicked = false;
        let mut last_result = ConfirmResult::Open;
        // The auto-sized dialog needs a warm-up frame to learn its real size;
        // press on the pass after that so hit-testing sees the settled layout.
        for pass in 0..4 {
            let mut input = RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            if pass == 2 {
                input.events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                });
            }
            if pass == 3 {
                input.events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                });
            }
            let output = ctx.run_ui(input, |ui| {
                let out = egui::CentralPanel::default()
                    .show(ui, |ui| ui.allocate_rect(widget_rect, Sense::click()));
                if out.inner.clicked() {
                    clicked = true;
                }
                last_result = render_confirm(&ctx, &ConfirmAction::ClearChat, "Clear everything?");
            });
            output.drop_without_applying_deltas();
        }
        assert!(
            !clicked,
            "a widget behind the open confirm dialog received a click"
        );
        // The press landed on the backdrop, which cancels the dialog.
        assert_eq!(last_result, ConfirmResult::Cancelled);

        // Sanity check: the same press reaches the widget when no modal is open.
        assert!(press_reaches(widget_rect, &[], widget_rect.center()));
    }

    fn confirm_result_for_key(key: egui::Key) -> ConfirmResult {
        let ctx = Context::default();
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0))),
            ..Default::default()
        };
        input.events.push(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        });
        let mut result = ConfirmResult::Open;
        let output = ctx.run_ui(input, |_ui| {
            result = render_confirm(&ctx, &ConfirmAction::ClearChat, "Clear everything?");
        });
        output.drop_without_applying_deltas();
        result
    }

    #[test]
    fn confirm_dialog_handles_enter_and_escape() {
        assert_eq!(
            confirm_result_for_key(egui::Key::Enter),
            ConfirmResult::Confirmed
        );
        assert_eq!(
            confirm_result_for_key(egui::Key::Escape),
            ConfirmResult::Cancelled
        );
    }
}

//! First-run gate styled after the Basalt console startup screen:
//! topographic backdrop, hex-flower mark, big heading, one card, ember CTA.

use crate::ui::widgets::{self as w};
use crate::{theme, BasaltStudioApp};
use egui::{
    Align, Color32, Frame, Layout, Margin, RichText, Rounding, Sense, Stroke, Vec2,
};
use std::path::Path;

impl BasaltStudioApp {
    pub(crate) fn ui_first_run(&mut self, ui: &mut egui::Ui) {
        w::topo_backdrop(ui, &self.topo_tex);

        let avail = ui.available_size();
        ui.add_space((avail.y * 0.28).max(24.0));
        ui.add_space(64.0);
        ui.allocate_ui_with_layout(
            Vec2::new(700.0, avail.y),
            Layout::top_down(Align::Min),
            |ui| {
                ui.horizontal(|ui| {
                    let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                    w::hex_flower(ui.painter(), logo_rect);
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("Reading the machine.")
                            .size(28.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Point Basalt Studio at your engine folder and a model — everything stays on this computer.",
                    )
                    .size(14.0)
                    .color(theme::TEXT_SECONDARY),
                );
                ui.add_space(24.0);

                Frame::none()
                    .fill(Color32::from_rgba_premultiplied(23, 27, 31, 232))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SOFT))
                    .rounding(Rounding::same(10.0))
                    .inner_margin(Margin::same(18.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());

                        let dir_ok = Path::new(self.store.active_config.basalt_dir.trim()).is_dir();
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if dir_ok {
                                    egui_phosphor::regular::CHECK_CIRCLE
                                } else {
                                    egui_phosphor::regular::CIRCLE_DASHED
                                })
                                .size(15.0)
                                .color(if dir_ok { theme::GREEN } else { theme::TEXT_MUTED }),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut self.store.active_config.basalt_dir)
                                    .desired_width(400.0)
                                    .hint_text("Basalt folder (contains bin/basalt…)"),
                            );
                            if ui
                                .button(format!("{}  Browse", egui_phosphor::regular::FOLDER_OPEN))
                                .clicked()
                            {
                                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                    self.store.active_config.basalt_dir =
                                        folder.to_string_lossy().to_string();
                                    self.dirty = true;
                                }
                            }
                        });
                        ui.add_space(10.0);

                        let model_ok = Path::new(self.store.active_config.model_path.trim()).exists();
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if model_ok {
                                    egui_phosphor::regular::CHECK_CIRCLE
                                } else {
                                    egui_phosphor::regular::CIRCLE_DASHED
                                })
                                .size(15.0)
                                .color(if model_ok { theme::GREEN } else { theme::TEXT_MUTED }),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut self.store.active_config.model_path)
                                    .desired_width(400.0)
                                    .hint_text(".basalt model file"),
                            );
                            if ui
                                .button(format!("{}  Browse", egui_phosphor::regular::FOLDER_OPEN))
                                .clicked()
                            {
                                if let Some(file) = rfd::FileDialog::new()
                                    .add_filter("Basalt Model", &["basalt"])
                                    .pick_file()
                                {
                                    self.store.active_config.model_path =
                                        file.to_string_lossy().to_string();
                                    self.dirty = true;
                                }
                            }
                        });
                    });
                ui.add_space(20.0);

                let dir_ok = Path::new(self.store.active_config.basalt_dir.trim()).is_dir();
                let model_ok = Path::new(self.store.active_config.model_path.trim()).exists();
                let ready = dir_ok && model_ok;
                let btn = egui::Button::new(
                    RichText::new("Get started")
                        .size(14.0)
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(if ready {
                    theme::ACCENT
                } else {
                    theme::ACCENT.gamma_multiply(0.55)
                })
                .rounding(Rounding::same(8.0))
                .min_size(Vec2::new(124.0, 36.0));
                if ui.add_enabled(ready, btn).clicked() {
                    let _ = self.store.save();
                    self.dirty = false;
                    self.dirty_since = None;
                    self.toast("Welcome aboard — tune everything from the sidebar.");
                }
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!(
                        "Basalt Studio v{} — Rust native • zero WebView",
                        env!("CARGO_PKG_VERSION")
                    ))
                    .size(11.0)
                    .color(theme::TEXT_MUTED),
                );
            },
        );
    }
}

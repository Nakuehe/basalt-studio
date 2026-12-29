//! Models tab: directory scan, search/sort, model cards, alias.

use crate::config::{format_bytes, scan_models_dir};
use crate::runner::reveal_file;
use crate::ui::widgets::{self as w, badge, card, kv_row, page_header};
use crate::{theme, BasaltStudioApp};
use egui::{Align, CornerRadius, Frame, Layout, Margin, RichText, Stroke};

impl BasaltStudioApp {
    pub(crate) fn ui_models(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            egui_phosphor::regular::CUBE,
            "Models (.basalt)",
            "Scan your models directory and switch between .basalt packs.",
        );

        card(ui, "Models Directory", None, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.models_dir)
                            .desired_width(420.0)
                            .hint_text("e.g. D:\\models"),
                    )
                    .changed()
                {
                    self.mark_dirty();
                }
                if ui
                    .button(format!(
                        "{}  Browse Folder",
                        egui_phosphor::regular::FOLDER_OPEN
                    ))
                    .clicked()
                {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        self.store.models_dir = dir.to_string_lossy().to_string();
                        self.models = scan_models_dir(&self.store.models_dir);
                        self.mark_dirty();
                    }
                }
                if ui
                    .button(format!(
                        "{}  Rescan",
                        egui_phosphor::regular::ARROW_CLOCKWISE
                    ))
                    .clicked()
                {
                    self.models = scan_models_dir(&self.store.models_dir);
                    self.toast(format!("Found {} model(s).", self.models.len()));
                    self.mark_dirty();
                }
                if !self.store.models_dir.trim().is_empty()
                    && w::icon_button(ui, egui_phosphor::regular::FOLDER, "Open folder").clicked()
                {
                    let dir = self.store.models_dir.clone();
                    crate::runner::open_in_file_manager(&dir);
                }
            });
        });

        card(ui, "Active Model & Alias", None, |ui| {
            kv_row(ui, "Current Path", "", |ui| {
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.model_path)
                            .desired_width(460.0),
                    )
                    .changed()
                {
                    self.mark_dirty();
                }
            });
            kv_row(
                ui,
                "API Alias (--alias)",
                "Leave empty to use the model's built-in name",
                |ui| {
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.store.active_config.alias)
                                .desired_width(240.0),
                        )
                        .changed()
                    {
                        self.mark_dirty();
                    }
                },
            );
        });

        // ---- toolbar: filter + sort + totals ----
        let total_bytes: u64 = self.models.iter().map(|m| m.size_bytes).sum();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "{}  Discovered Models ({})",
                    egui_phosphor::regular::STACK,
                    self.models.len()
                ))
                .size(14.5)
                .strong()
                .color(theme::TEXT_PRIMARY),
            );
            if total_bytes > 0 {
                badge(
                    ui,
                    &format!("{} total", format_bytes(total_bytes)),
                    theme::BG_CARD_ALT,
                    theme::TEXT_SECONDARY,
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut sort = self.model_sort.clone();
                egui::ComboBox::from_id_salt("model_sort")
                    .selected_text(format!("Sort: {}", sort))
                    .width(120.0)
                    .show_ui(ui, |ui| {
                        for opt in ["name", "size (largest)", "size (smallest)"] {
                            ui.selectable_value(&mut sort, opt.to_string(), opt);
                        }
                    });
                self.model_sort = sort;
                ui.add(
                    egui::TextEdit::singleline(&mut self.model_filter)
                        .hint_text(format!(
                            "{}  Filter...",
                            egui_phosphor::regular::MAGNIFYING_GLASS
                        ))
                        .desired_width(180.0),
                );
            });
        });
        ui.add_space(6.0);

        // ---- model list ----
        let filter = self.model_filter.to_lowercase();
        let sort = self.model_sort.clone();
        let mut shown: Vec<usize> = self
            .models
            .iter()
            .enumerate()
            .filter(|(_, m)| filter.is_empty() || m.name.to_lowercase().contains(&filter))
            .map(|(i, _)| i)
            .collect();
        match sort.as_str() {
            "size (largest)" => {
                shown.sort_by(|a, b| self.models[*b].size_bytes.cmp(&self.models[*a].size_bytes))
            }
            "size (smallest)" => {
                shown.sort_by(|a, b| self.models[*a].size_bytes.cmp(&self.models[*b].size_bytes))
            }
            _ => {}
        }

        if self.models.is_empty() {
            card(ui, "No models", None, |ui| {
                ui.label(
                    RichText::new(
                        "No .basalt files found. Pick a models directory above (searched up to 3 levels deep).",
                    )
                    .size(12.0)
                    .color(theme::TEXT_MUTED),
                );
            });
        } else if shown.is_empty() {
            ui.label(
                RichText::new(format!(
                    "No model matches \"{}\".",
                    self.model_filter.clone()
                ))
                .size(12.0)
                .color(theme::TEXT_MUTED),
            );
        } else {
            let mut selected_path: Option<String> = None;
            let mut reveal_path: Option<String> = None;
            let active = self.store.active_config.model_path.clone();
            for i in shown {
                let m = &self.models[i];
                let is_active = active.eq_ignore_ascii_case(&m.path);
                Frame::NONE
                    .fill(if is_active {
                        theme::ACCENT.gamma_multiply(0.14)
                    } else {
                        theme::BG_CARD_ALT
                    })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if is_active {
                            theme::ACCENT
                        } else {
                            theme::BORDER
                        },
                    ))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(egui_phosphor::regular::CUBE)
                                    .size(16.0)
                                    .color(if is_active {
                                        theme::ACCENT
                                    } else {
                                        theme::TEXT_MUTED
                                    }),
                            );
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(&m.name)
                                        .strong()
                                        .size(13.5)
                                        .color(theme::TEXT_PRIMARY),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{}  •  {}",
                                        format_bytes(m.size_bytes),
                                        m.path
                                    ))
                                    .size(11.0)
                                    .color(theme::TEXT_MUTED),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if is_active {
                                    badge(
                                        ui,
                                        "SELECTED",
                                        theme::GREEN.gamma_multiply(0.18),
                                        theme::GREEN,
                                    );
                                } else if ui
                                    .button(format!("{}  Select", egui_phosphor::regular::CHECK))
                                    .clicked()
                                {
                                    selected_path = Some(m.path.clone());
                                }
                                if w::icon_button(
                                    ui,
                                    egui_phosphor::regular::FOLDER_OPEN,
                                    "Reveal in folder",
                                )
                                .clicked()
                                {
                                    reveal_path = Some(m.path.clone());
                                }
                            });
                        });
                    });
                ui.add_space(6.0);
            }
            if let Some(p) = selected_path {
                self.store.active_config.model_path = p;
                self.mark_dirty();
                self.toast("Model updated.");
            }
            if let Some(p) = reveal_path {
                reveal_file(&p);
            }
        }
    }
}

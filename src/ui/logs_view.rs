//! Console logs tab: timestamps, level filter, export.

use crate::runner::LogLevel;
use crate::ui::widgets::{self as w};
use crate::{theme, BasaltStudioApp};
use egui::{Align, Frame, Layout, Margin, RichText, Rounding, ScrollArea, Stroke};

impl BasaltStudioApp {
    pub(crate) fn ui_logs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(egui_phosphor::regular::TERMINAL_WINDOW)
                    .size(20.0)
                    .color(theme::ACCENT),
            );
            ui.label(
                RichText::new("Console Logs")
                    .size(20.0)
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.label(
                RichText::new(format!("{} lines", self.logs.len()))
                    .size(11.5)
                    .monospace()
                    .color(theme::TEXT_MUTED),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .button(format!("{}  Clear", egui_phosphor::regular::BROOM))
                    .clicked()
                {
                    self.modal = Some(w::ConfirmAction::ClearLogs);
                }
                if ui
                    .button(format!(
                        "{}  Export",
                        egui_phosphor::regular::FILE_ARROW_DOWN
                    ))
                    .clicked()
                {
                    self.export_logs();
                }
                if ui
                    .button(format!("{}  Copy All", egui_phosphor::regular::COPY))
                    .clicked()
                {
                    let all: String = self
                        .logs
                        .iter()
                        .map(|l| format!("[{}] {:?} {}", l.time, l.level, l.text))
                        .collect::<Vec<_>>()
                        .join("\n");
                    ui.output_mut(|o| o.copied_text = all);
                    self.toast("All logs copied.");
                }
                ui.checkbox(&mut self.log_auto_scroll, "Auto-scroll");
                let mut level = self.log_level.clone();
                egui::ComboBox::from_id_salt("log_level_filter")
                    .selected_text(format!("Level: {}", level))
                    .width(90.0)
                    .show_ui(ui, |ui| {
                        for opt in ["all", "info", "warn", "error", "studio"] {
                            ui.selectable_value(&mut level, opt.to_string(), opt);
                        }
                    });
                self.log_level = level;
                ui.add(
                    egui::TextEdit::singleline(&mut self.log_filter)
                        .hint_text(format!(
                            "{}  Filter logs...",
                            egui_phosphor::regular::MAGNIFYING_GLASS
                        ))
                        .desired_width(170.0),
                );
            });
        });
        ui.add_space(8.0);

        let filter = self.log_filter.to_lowercase();
        let level_filter = self.log_level.clone();
        let passes_level = |lv: LogLevel| match level_filter.as_str() {
            "info" => lv == LogLevel::Info,
            "warn" => lv == LogLevel::Warn,
            "error" => lv == LogLevel::Error,
            "studio" => lv == LogLevel::Studio,
            _ => true,
        };

        Frame::none()
            .fill(theme::BG_INPUT)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .rounding(Rounding::same(8.0))
            .inner_margin(Margin::same(10.0))
            .show(ui, |ui| {
                let height = (ui.available_height() - 10.0).max(320.0);
                ScrollArea::vertical()
                    .max_height(height)
                    .stick_to_bottom(self.log_auto_scroll)
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for entry in &self.logs {
                            if !passes_level(entry.level) {
                                continue;
                            }
                            if !filter.is_empty() && !entry.text.to_lowercase().contains(&filter) {
                                continue;
                            }
                            let (color, tag) = match entry.level {
                                LogLevel::Error => (theme::RED, "ERR"),
                                LogLevel::Warn => (theme::AMBER, "WRN"),
                                LogLevel::Studio => (theme::ACCENT_HOVER, "STD"),
                                LogLevel::Info => (theme::TEXT_SECONDARY, "INF"),
                            };
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.label(
                                    RichText::new(if entry.time.is_empty() {
                                        "--------"
                                    } else {
                                        &entry.time
                                    })
                                    .monospace()
                                    .size(11.0)
                                    .color(theme::TEXT_MUTED),
                                );
                                ui.label(
                                    RichText::new(tag)
                                        .monospace()
                                        .size(10.5)
                                        .strong()
                                        .color(color),
                                );
                                ui.label(
                                    RichText::new(&entry.text)
                                        .monospace()
                                        .size(11.5)
                                        .color(color),
                                );
                            });
                        }
                    });
            });
    }

    pub(crate) fn export_logs(&mut self) {
        if self.logs.is_empty() {
            self.toast_error("No logs to export.");
            return;
        }
        let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S").to_string();
        let text: String = self
            .logs
            .iter()
            .map(|l| format!("[{}] {:?}  {}", l.time, l.level, l.text))
            .collect::<Vec<_>>()
            .join("\n");
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("basalt_studio_{}.log", stamp))
            .add_filter("Log file", &["log", "txt"])
            .save_file()
        {
            match std::fs::write(&path, text) {
                Ok(()) => self.toast("Logs exported."),
                Err(e) => self.toast_error(format!("Export failed: {e}")),
            }
        }
    }
}

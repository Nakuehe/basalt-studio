//! Console logs tab: timestamps, level filter, export.

use crate::runner::{LogEntry, LogLevel};
use crate::ui::widgets::{self as w};
use crate::{theme, BasaltStudioApp};
use egui::{Align, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Stroke};

/// Indices of the log entries that pass the level and text filters. The text
/// check uses the lowercase copy cached on each entry, so filtering a full
/// backlog costs no allocations per frame.
fn visible_log_indices(logs: &[LogEntry], filter_lower: &str, level: &str) -> Vec<usize> {
    let passes_level = |lv: LogLevel| match level {
        "info" => lv == LogLevel::Info,
        "warn" => lv == LogLevel::Warn,
        "error" => lv == LogLevel::Error,
        "studio" => lv == LogLevel::Studio,
        _ => true,
    };
    logs.iter()
        .enumerate()
        .filter(|(_, e)| {
            passes_level(e.level) && (filter_lower.is_empty() || e.lower.contains(filter_lower))
        })
        .map(|(i, _)| i)
        .collect()
}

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
                    ui.ctx().copy_text(all);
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
        let visible = visible_log_indices(&self.logs, &filter, &self.log_level);
        let logs = &self.logs;
        let auto_scroll = self.log_auto_scroll;

        Frame::NONE
            .fill(theme::BG_INPUT)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                let height = (ui.available_height() - 10.0).max(320.0);
                // Virtualized: only the rows in view are laid out and painted,
                // so a 4000-line backlog no longer builds thousands of widgets
                // (and shapes) on every frame.
                let row_height = 18.0;
                ScrollArea::vertical()
                    .id_salt("console_logs")
                    .max_height(height)
                    .stick_to_bottom(auto_scroll)
                    .auto_shrink([false; 2])
                    .show_rows(ui, row_height, visible.len(), |ui, row_range| {
                        for row in row_range {
                            let entry = &logs[visible[row]];
                            let (color, tag) = match entry.level {
                                LogLevel::Error => (theme::RED, "ERR"),
                                LogLevel::Warn => (theme::AMBER, "WRN"),
                                LogLevel::Studio => (theme::ACCENT_HOVER, "STD"),
                                LogLevel::Info => (theme::TEXT_SECONDARY, "INF"),
                            };
                            ui.allocate_ui_with_layout(
                                egui::vec2(ui.available_width(), row_height),
                                Layout::left_to_right(Align::Center),
                                |ui| {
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
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&entry.text)
                                                .monospace()
                                                .size(11.5)
                                                .color(color),
                                        )
                                        .extend(),
                                    );
                                },
                            );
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

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(level: LogLevel, text: &str) -> LogEntry {
        LogEntry {
            time: "12:00:00".into(),
            level,
            lower: text.to_lowercase(),
            text: text.into(),
        }
    }

    #[test]
    fn visible_log_indices_filter_by_level_and_case_insensitive_text() {
        let logs = vec![
            entry(LogLevel::Info, "Server Listening on 8080"),
            entry(LogLevel::Warn, "Slow prefill"),
            entry(LogLevel::Error, "CUDA out of memory"),
            entry(LogLevel::Studio, "[Basalt Studio] Starting server"),
        ];
        assert_eq!(visible_log_indices(&logs, "", "all"), vec![0, 1, 2, 3]);
        assert_eq!(visible_log_indices(&logs, "server", "all"), vec![0, 3]);
        assert_eq!(visible_log_indices(&logs, "server", "studio"), vec![3]);
        // The caller lowercases the filter once per frame.
        assert_eq!(visible_log_indices(&logs, "memory", "error"), vec![2]);
        assert!(visible_log_indices(&logs, "nope", "all").is_empty());
    }
}

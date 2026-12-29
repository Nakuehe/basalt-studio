//! App Settings tab: appearance scale, behavior toggles, data locations,
//! keyboard shortcuts, about.

use crate::config::AppStore;
use crate::runner::open_url;
use crate::ui::widgets::{self as w, card, info_row, kv_row, page_header};
use crate::{theme, BasaltStudioApp};
use egui::RichText;

impl BasaltStudioApp {
    pub(crate) fn ui_app_settings(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            egui_phosphor::regular::GEAR,
            "Settings",
            "Application behavior, appearance and data — engine options live in the sidebar tabs.",
        );

        card(ui, "Appearance", None, |ui| {
            kv_row(ui, "UI Scale", "Global zoom for the whole app", |ui| {
                let mut scale = self.store.settings.ui_scale;
                if ui
                    .add(egui::Slider::new(&mut scale, 0.8..=1.6).text("×"))
                    .changed()
                {
                    self.store.settings.ui_scale = (scale * 20.0).round() / 20.0;
                    self.mark_dirty();
                }
                if w::icon_button(
                    ui,
                    egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE,
                    "Reset to 1.0",
                )
                .clicked()
                {
                    self.store.settings.ui_scale = 1.0;
                    self.mark_dirty();
                }
            });
        });

        card(ui, "Behavior", None, |ui| {
            kv_row(
                ui,
                "Auto-save",
                "Persist config ~1.5s after the last edit",
                |ui| {
                    if ui
                        .checkbox(&mut self.store.settings.auto_save, "Auto-save changes")
                        .changed()
                    {
                        self.mark_dirty();
                    }
                },
            );
            kv_row(
                ui,
                "Confirm before stop",
                "Ask before killing a running server",
                |ui| {
                    if ui
                        .checkbox(
                            &mut self.store.settings.confirm_stop,
                            "Show confirmation dialog",
                        )
                        .changed()
                    {
                        self.mark_dirty();
                    }
                },
            );
            kv_row(
                ui,
                "Console log limit",
                "Older lines are dropped past this count",
                |ui| {
                    let mut limit = self.store.settings.log_limit as i32;
                    if ui
                        .add(
                            egui::DragValue::new(&mut limit)
                                .speed(100)
                                .range(500..=50_000),
                        )
                        .changed()
                    {
                        self.store.settings.log_limit = limit as usize;
                        self.pm.log_limit = limit.max(500) as usize;
                        self.mark_dirty();
                    }
                },
            );
        });

        card(
            ui,
            "Data & Privacy",
            Some("Everything stays on this computer"),
            |ui| {
                let cfg_path = AppStore::config_path();
                info_row(ui, "Config file", &cfg_path.to_string_lossy(), true);
                info_row(ui, "Chat history", "In memory only (export to keep)", false);
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(format!(
                            "{}  Reveal config file",
                            egui_phosphor::regular::FOLDER_OPEN
                        ))
                        .clicked()
                    {
                        crate::runner::reveal_file(&cfg_path.to_string_lossy());
                    }
                    if ui
                        .button(format!(
                            "{}  Reset app settings",
                            egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE
                        ))
                        .clicked()
                    {
                        self.modal = Some(w::ConfirmAction::ResetSettings);
                    }
                });
            },
        );

        card(ui, "Keyboard Shortcuts", None, |ui| {
            let rows: &[(&str, &str)] = &[
                ("Ctrl + S", "Save configuration"),
                (
                    "1 … 9, 0",
                    "Jump between tabs (no modifier, when no field is focused)",
                ),
                ("Enter", "Send chat message / confirm dialog"),
                ("Shift + Enter", "New line in the composer"),
                ("Escape", "Stop streaming / cancel dialog"),
            ];
            for (k, v) in rows {
                ui.horizontal(|ui| {
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(*k)
                            .monospace()
                            .size(11.5)
                            .color(theme::ACCENT_HOVER),
                    );
                    ui.label(RichText::new(*v).size(12.0).color(theme::TEXT_SECONDARY));
                });
                ui.add_space(2.0);
            }
        });

        card(ui, "About", None, |ui| {
            info_row(ui, "Basalt Studio", env!("CARGO_PKG_VERSION"), true);
            info_row(ui, "Runtime", "Rust native • egui • zero WebView", false);
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button(format!(
                        "{}  Basalt engine",
                        egui_phosphor::regular::GITHUB_LOGO
                    ))
                    .clicked()
                {
                    open_url("https://github.com/jesdga95/basalt");
                }
                if ui
                    .button(format!(
                        "{}  Basalt Studio repo",
                        egui_phosphor::regular::GITHUB_LOGO
                    ))
                    .clicked()
                {
                    open_url("https://github.com/Nakuehe/basalt-studio");
                }
                if ui
                    .button(format!("{}  Basalt Desktop", egui_phosphor::regular::GLOBE))
                    .clicked()
                {
                    open_url("https://github.com/jesdga95/basalt-desktop");
                }
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "MIT License — UI language inspired by the Basalt console & Basalt Desktop.",
                )
                .size(11.0)
                .color(theme::TEXT_MUTED),
            );
        });
    }
}

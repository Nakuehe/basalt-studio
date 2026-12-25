//! Dashboard tab: overview stats, onboarding, paths, preflight, endpoint, command.

use crate::config::format_context_short;
use crate::runner::{open_url, ProcessManager, ServerState};
use crate::ui::widgets::{self as w, badge, card, kv_row, page_header, stat_card};
use crate::{theme, BasaltStudioApp};
use egui::{Color32, Frame, Margin, RichText, Rounding, Stroke, Vec2};
use std::path::Path;

impl BasaltStudioApp {
    pub(crate) fn ui_dashboard(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            egui_phosphor::regular::GAUGE,
            "Basalt Server Overview",
            "Lightweight native Rust launcher and configurator for the Basalt LLM engine.",
        );

        // ---- first-run onboarding banner (basalt-desktop has a first-run page) ----
        if self.store.active_config.basalt_dir.trim().is_empty() {
            Frame::none()
                .fill(theme::ACCENT.gamma_multiply(0.08))
                .stroke(Stroke::new(1.0_f32, theme::ACCENT.gamma_multiply(0.45)))
                .rounding(Rounding::same(10.0))
                .inner_margin(Margin::same(14.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(egui_phosphor::regular::ROCKET_LAUNCH)
                                .size(22.0)
                                .color(theme::ACCENT),
                        );
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Welcome to Basalt Studio")
                                    .size(14.0)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new(
                                    "1. Pick your Basalt folder (with bin/basalt)   2. Select a .basalt model   3. Press START SERVER",
                                )
                                .size(12.0)
                                .color(theme::TEXT_SECONDARY),
                            );
                        });
                    });
                });
            ui.add_space(10.0);
        }

        let cfg = &self.store.active_config;
        ui.columns(4, |cols| {
            stat_card(
                &mut cols[0],
                "CONTEXT",
                &format_context_short(cfg.max_context),
                &format!("{} tokens", cfg.max_context),
            );
            stat_card(
                &mut cols[1],
                "KV CACHE",
                &cfg.kv,
                if cfg.kv_resident > 0 {
                    "Streaming RAM"
                } else {
                    "VRAM resident"
                },
            );
            stat_card(
                &mut cols[2],
                "SPEC DRAFT",
                &cfg.spec.to_string(),
                "tokens / window",
            );
            stat_card(
                &mut cols[3],
                "PORT / HOST",
                &cfg.port.to_string(),
                &cfg.host,
            );
        });
        ui.add_space(10.0);

        // ---- Paths & Startup ----
        card(
            ui,
            "Paths & Startup",
            Some("Configure your Basalt directory and model file"),
            |ui| {
                let mut changed = false;
                kv_row(
                    ui,
                    "Basalt Directory",
                    "Folder containing bin/basalt (bin\\basalt.exe on Windows)",
                    |ui| {
                        changed |= ui
                            .add(
                                egui::TextEdit::singleline(&mut self.store.active_config.basalt_dir)
                                    .desired_width(420.0),
                            )
                            .changed();
                        if ui
                            .button(format!("{}  Browse...", egui_phosphor::regular::FOLDER_OPEN))
                            .clicked()
                        {
                            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                self.store.active_config.basalt_dir =
                                    folder.to_string_lossy().to_string();
                                changed = true;
                            }
                        }
                        if !self.store.active_config.basalt_dir.trim().is_empty()
                            && w::icon_button(ui, egui_phosphor::regular::FOLDER, "Open folder")
                                .clicked()
                        {
                            crate::runner::open_in_file_manager(
                                &self.store.active_config.basalt_dir.clone(),
                            );
                        }
                    },
                );
                kv_row(ui, "Model File (.basalt)", "Active model path", |ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.store.active_config.model_path)
                                .desired_width(420.0),
                        )
                        .changed();
                    if ui
                        .button(format!("{}  Browse...", egui_phosphor::regular::FOLDER_OPEN))
                        .clicked()
                    {
                        if let Some(file) = rfd::FileDialog::new()
                            .add_filter("Basalt Model", &["basalt"])
                            .pick_file()
                        {
                            self.store.active_config.model_path = file.to_string_lossy().to_string();
                            changed = true;
                        }
                    }
                });
                kv_row(
                    ui,
                    "Python Sync (uv sync)",
                    "Disable for faster startup if .venv is already synced",
                    |ui| {
                        changed |= ui
                            .checkbox(
                                &mut self.store.active_config.run_uv_sync,
                                "Run `uv sync` before starting Basalt",
                            )
                            .changed();
                    },
                );
                if changed {
                    self.dirty = true;
                }
            },
        );

        // ---- Preflight & Endpoint ----
        let cfg = self.store.active_config.clone();
        let exe_ok = cfg.basalt_exe_path().exists();
        let model_ok = Path::new(cfg.model_path.trim()).exists();
        let exe_name = cfg
            .basalt_exe_path()
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("basalt")
            .to_string();
        let issues = ProcessManager::preflight(&cfg);
        let port_free = ProcessManager::port_available(cfg.port);
        let server_down = matches!(self.pm.state, ServerState::Stopped | ServerState::Error(_));

        card(ui, "Preflight Check & Endpoint", None, |ui| {
            ui.horizontal_wrapped(|ui| {
                let (c1, t1) = if exe_ok {
                    (theme::GREEN, format!("{}  {} found", egui_phosphor::regular::CHECK_CIRCLE, exe_name))
                } else {
                    (theme::RED, format!("{}  {} missing", egui_phosphor::regular::X_CIRCLE, exe_name))
                };
                let (c2, t2) = if model_ok {
                    (
                        theme::GREEN,
                        format!("{}  .basalt model found", egui_phosphor::regular::CHECK_CIRCLE),
                    )
                } else {
                    (
                        theme::RED,
                        format!("{}  .basalt model missing", egui_phosphor::regular::X_CIRCLE),
                    )
                };
                badge(ui, &t1, c1.gamma_multiply(0.15), c1);
                badge(ui, &t2, c2.gamma_multiply(0.15), c2);
                if server_down {
                    let (pc, pt) = if port_free {
                        (theme::GREEN, format!("port {} free", cfg.port))
                    } else {
                        (theme::RED, format!("port {} in use", cfg.port))
                    };
                    badge(ui, &pt, pc.gamma_multiply(0.15), pc);
                }
            });

            // non-fatal warnings from preflight
            let warns: Vec<&String> = issues.iter().filter(|i| !i.fatal).map(|i| &i.message).collect();
            for msg in warns {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(egui_phosphor::regular::WARNING)
                            .size(13.0)
                            .color(theme::AMBER),
                    );
                    ui.label(RichText::new(msg).size(11.5).color(theme::AMBER));
                });
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("OpenAI Base URL:").color(theme::TEXT_MUTED));
                ui.label(
                    RichText::new(format!("{}/v1", cfg.local_url()))
                        .monospace()
                        .color(theme::TEXT_PRIMARY),
                );
                if w::icon_button(ui, egui_phosphor::regular::COPY, "Copy base URL").clicked() {
                    ui.output_mut(|o| o.copied_text = format!("{}/v1", cfg.local_url()));
                    self.toast("Base URL /v1 copied.");
                }
                let web_url = if !cfg.web_port.trim().is_empty() {
                    let host = if cfg.web_host.trim().is_empty() || cfg.web_host == "0.0.0.0" {
                        "127.0.0.1"
                    } else {
                        cfg.web_host.trim()
                    };
                    Some(format!("http://{}:{}", host, cfg.web_port.trim()))
                } else {
                    None
                };
                if let Some(url) = web_url {
                    if ui
                        .button(format!("{}  Open Web UI", egui_phosphor::regular::GLOBE))
                        .on_disabled_hover_text("Dedicated web UI port")
                        .clicked()
                    {
                        open_url(&url);
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Health Check:").color(theme::TEXT_MUTED));
                let h_txt = if self.pm.health_loaded {
                    "Loaded (Ready to serve)"
                } else if self.pm.is_busy() {
                    "Loading model onto GPU..."
                } else if self.pm.is_stopping() {
                    "Stopping..."
                } else {
                    "Not running"
                };
                ui.label(
                    RichText::new(h_txt)
                        .color(if self.pm.health_loaded {
                            theme::GREEN
                        } else {
                            theme::TEXT_SECONDARY
                        }),
                );
                if let Some(up) = self.pm.uptime() {
                    ui.label(
                        RichText::new(format!("up {}", crate::hardware::format_uptime(up)))
                            .monospace()
                            .size(11.0)
                            .color(theme::TEXT_MUTED),
                    );
                }
            });
            if !self.pm.health_raw.is_empty() {
                egui::CollapsingHeader::new(
                    RichText::new("Raw /health JSON")
                        .size(11.5)
                        .color(theme::TEXT_MUTED),
                )
                .default_open(false)
                .show(ui, |ui| {
                    Frame::none()
                        .fill(theme::BG_INPUT)
                        .rounding(Rounding::same(6.0))
                        .inner_margin(Margin::same(8.0))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(&self.pm.health_raw.clone())
                                    .monospace()
                                    .size(11.0)
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                });
            }
            if let ServerState::Error(msg) = &self.pm.state {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(egui_phosphor::regular::X_CIRCLE)
                            .size(13.0)
                            .color(theme::RED),
                    );
                    ui.label(RichText::new(msg).size(12.0).color(theme::RED));
                });
            }
        });

        // ---- Quick actions ----
        card(ui, "Quick Actions", None, |ui| {
            ui.horizontal_wrapped(|ui| {
                let busy = self.pm.is_busy() || self.pm.is_stopping();
                if !busy {
                    let start = egui::Button::new(
                        RichText::new(format!("{}  START SERVER", egui_phosphor::regular::PLAY))
                            .size(12.5)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(theme::ACCENT)
                    .rounding(Rounding::same(7.0))
                    .min_size(Vec2::new(150.0, 30.0));
                    if ui.add(start).clicked() {
                        self.start_server();
                        self.tab = crate::Tab::Logs;
                    }
                } else {
                    let stop = egui::Button::new(
                        RichText::new(format!("{}  STOP SERVER", egui_phosphor::regular::STOP))
                            .size(12.5)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(theme::RED)
                    .rounding(Rounding::same(7.0))
                    .min_size(Vec2::new(150.0, 30.0));
                    if ui.add(stop).clicked() {
                        self.request_stop();
                    }
                }
                if ui
                    .button(format!(
                        "{}  Restart",
                        egui_phosphor::regular::ARROW_CLOCKWISE
                    ))
                    .on_disabled_hover_text("Server is not running")
                    .clicked()
                    && busy
                {
                    self.restart_server();
                }
                if ui
                    .button(format!("{}  Open Chat", egui_phosphor::regular::CHAT_TEXT))
                    .clicked()
                {
                    self.tab = crate::Tab::Chat;
                }
                if ui
                    .button(format!(
                        "{}  Console Logs",
                        egui_phosphor::regular::TERMINAL_WINDOW
                    ))
                    .clicked()
                {
                    self.tab = crate::Tab::Logs;
                }
                if ui
                    .button(format!(
                        "{}  System Monitor",
                        egui_phosphor::regular::PULSE
                    ))
                    .clicked()
                {
                    self.tab = crate::Tab::System;
                }
            });
        });

        // ---- Generated command line ----
        card(
            ui,
            "Generated Command Line",
            Some("Updates live as you change any option"),
            |ui| {
                let cmd = self.store.active_config.build_command_preview();
                Frame::none()
                    .fill(theme::BG_INPUT)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .rounding(Rounding::same(6.0))
                    .inner_margin(Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(&cmd)
                                .monospace()
                                .size(11.5)
                                .color(theme::TEXT_PRIMARY)
                                .weak(),
                        );
                    });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui
                        .button(format!("{}  Copy Command", egui_phosphor::regular::COPY))
                        .clicked()
                    {
                        ui.output_mut(|o| o.copied_text = cmd.clone());
                        self.toast("Command copied.");
                    }
                    if ui
                        .button(format!(
                            "{}  Export .bat",
                            egui_phosphor::regular::FILE_CODE
                        ))
                        .clicked()
                    {
                        self.export_bat();
                    }
                    if ui
                        .button(format!(
                            "{}  Reset to defaults",
                            egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE
                        ))
                        .clicked()
                    {
                        self.modal = Some(w::ConfirmAction::ResetConfig);
                    }
                });
            },
        );
    }
}

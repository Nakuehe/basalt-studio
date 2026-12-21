#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod runner;
mod theme;

use config::{
    format_bytes, format_context_short, scan_models_dir, AppStore, BasaltConfig, ModelFileInfo,
    SavedProfile,
};
use eframe::egui;
use egui::{Align, Color32, Frame, Layout, Margin, RichText, Rounding, ScrollArea, Stroke, Vec2};
use runner::{LogEntry, ProcessManager, ServerState};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Dashboard,
    Models,
    ContextKv,
    DraftingPerf,
    MemoryCache,
    ServerApi,
    Sampling,
    GpuExtra,
    Logs,
    Profiles,
}

const LOGO_RGBA: &[u8] = include_bytes!("../assets/logo_64.rgba");

struct BasaltStudioApp {
    store: AppStore,
    tab: Tab,
    pm: ProcessManager,
    logs: Vec<LogEntry>,
    models: Vec<ModelFileInfo>,
    new_profile_name: String,
    log_filter: String,
    log_auto_scroll: bool,
    show_api_key: bool,
    toast: Option<(String, Instant)>,
    dirty: bool,
    logo_tex: egui::TextureHandle,
}

impl BasaltStudioApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply_theme(&cc.egui_ctx);
        let logo_img = egui::ColorImage::from_rgba_unmultiplied([64, 64], LOGO_RGBA);
        let logo_tex = cc
            .egui_ctx
            .load_texture("basalt_logo", logo_img, egui::TextureOptions::LINEAR);
        let store = AppStore::load();
        let models = scan_models_dir(&store.models_dir);
        let logs = vec![LogEntry {
            is_err: false,
            text: "[Basalt Studio] Ready. Select your Basalt folder and .basalt model in Dashboard.".into(),
        }];
        Self {
            store,
            tab: Tab::Dashboard,
            pm: ProcessManager::new(),
            logs,
            models,
            new_profile_name: String::new(),
            log_filter: String::new(),
            log_auto_scroll: true,
            show_api_key: false,
            toast: None,
            dirty: false,
            logo_tex,
        }
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn save_store(&mut self) {
        match self.store.save() {
            Ok(()) => {
                self.dirty = false;
                self.set_toast("Configuration saved.");
            }
            Err(e) => self.set_toast(format!("Failed to save config: {}", e)),
        }
    }

    fn card<R>(ui: &mut egui::Ui, title: &str, subtitle: Option<&str>, add_contents: impl FnOnce(&mut egui::Ui) -> R) {
        Frame::none()
            .fill(theme::BG_CARD)
            .stroke(Stroke::new(1.0_f32, theme::BORDER_SOFT))
            .rounding(Rounding::same(10.0))
            .inner_margin(Margin::same(14.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(title).size(14.5).strong().color(theme::TEXT_PRIMARY));
                if let Some(sub) = subtitle {
                    ui.label(RichText::new(sub).size(11.5).color(theme::TEXT_MUTED));
                }
                ui.add_space(6.0);
                add_contents(ui);
            });
        ui.add_space(8.0);
    }

    fn kv_row(ui: &mut egui::Ui, label: &str, hint: &str, widget: impl FnOnce(&mut egui::Ui)) {
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(220.0, 26.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.label(RichText::new(label).size(12.5).color(theme::TEXT_PRIMARY));
                    if !hint.is_empty() {
                        ui.label(RichText::new(hint).size(10.5).color(theme::TEXT_MUTED));
                    }
                },
            );
            ui.with_layout(Layout::left_to_right(Align::Center), widget);
        });
        ui.add_space(4.0);
    }
}

impl eframe::App for BasaltStudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let had_events = self.pm.poll_events(&mut self.logs);
        if self.pm.is_busy() || had_events {
            ctx.request_repaint_after(Duration::from_millis(120));
        }

        if let Some((_, ts)) = &self.toast {
            if ts.elapsed() > Duration::from_secs(3) + Duration::from_millis(500) {
                self.toast = None;
            }
        }

        // Top Header Bar
        egui::TopBottomPanel::top("header")
            .frame(
                Frame::none()
                    .fill(theme::BG_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SOFT))
                    .inner_margin(Margin::symmetric(16.0, 10.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.image((self.logo_tex.id(), Vec2::new(26.0, 26.0)));
                    ui.add_space(4.0);
                    ui.label(RichText::new("BASALT STUDIO").size(16.0).strong().color(theme::TEXT_PRIMARY));
                    ui.add_space(8.0);
                    badge(ui, &self.store.active_config.model_filename(), theme::BG_CARD_ALT, theme::TEXT_SECONDARY);
                    badge(
                        ui,
                        &format!("ctx {}", format_context_short(self.store.active_config.max_context)),
                        theme::BG_CARD_ALT,
                        theme::TEXT_SECONDARY,
                    );
                    badge(
                        ui,
                        &format!("kv {}", self.store.active_config.kv),
                        theme::BG_CARD_ALT,
                        theme::TEXT_SECONDARY,
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let running = self.pm.is_busy();
                        let btn_text = if running { "STOP SERVER" } else { "START SERVER" };
                        let btn_color = if running { theme::RED } else { theme::ACCENT };
                        let btn = egui::Button::new(
                            RichText::new(btn_text).size(12.5).strong().color(Color32::WHITE),
                        )
                        .fill(btn_color)
                        .rounding(Rounding::same(7.0))
                        .min_size(Vec2::new(124.0, 30.0));

                        if ui.add(btn).clicked() {
                            if running {
                                self.pm.stop();
                                self.set_toast("Stopping server...");
                            } else {
                                let _ = self.store.save();
                                self.dirty = false;
                                let cfg = self.store.active_config.clone();
                                self.pm.start(cfg, &mut self.logs);
                                self.tab = Tab::Logs;
                            }
                        }

                        if ui.button("Copy URL").clicked() {
                            ui.output_mut(|o| o.copied_text = self.store.active_config.local_url());
                            self.set_toast("API URL copied.");
                        }

                        let (label, color) = match &self.pm.state {
                            ServerState::Stopped => ("Stopped", theme::TEXT_MUTED),
                            ServerState::SyncingPython => ("Syncing uv...", theme::AMBER),
                            ServerState::Starting => ("Starting...", theme::AMBER),
                            ServerState::Running => ("Running", theme::GREEN),
                            ServerState::Error(_) => ("Error", theme::RED),
                        };
                        badge(ui, label, color.gamma_multiply(0.18), color);
                    });
                });
            });

        // Bottom Live Command Preview Bar
        egui::TopBottomPanel::bottom("cmd_bar")
            .frame(
                Frame::none()
                    .fill(theme::BG_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SOFT))
                    .inner_margin(Margin::symmetric(14.0, 8.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("CMD:").size(11.0).strong().color(theme::TEXT_MUTED));
                    let preview = self.store.active_config.build_command_preview();
                    let short = if preview.len() > 130 {
                        format!("{}...", &preview[..130])
                    } else {
                        preview.clone()
                    };
                    ui.label(RichText::new(short).monospace().size(11.0).color(theme::TEXT_SECONDARY))
                        .on_hover_text(&preview);

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let save_lbl = if self.dirty { "Save Config *" } else { "Save Config" };
                        if ui.button(save_lbl).clicked() {
                            self.save_store();
                        }
                        if ui.button("Copy Command").clicked() {
                            ui.output_mut(|o| o.copied_text = preview);
                            self.set_toast("Command copied to clipboard.");
                        }
                        if let Some((msg, _)) = &self.toast {
                            ui.label(RichText::new(msg).size(11.5).color(theme::GREEN));
                        }
                    });
                });
            });

        // Left Sidebar (LM Studio style navigation)
        egui::SidePanel::left("sidebar")
            .resizable(false)
            .exact_width(188.0)
            .frame(
                Frame::none()
                    .fill(theme::BG_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SOFT))
                    .inner_margin(Margin::symmetric(10.0, 12.0)),
            )
            .show(ctx, |ui| {
                ui.label(RichText::new("CONTROL").size(10.5).strong().color(theme::TEXT_MUTED));
                ui.add_space(4.0);
                nav_item(ui, &mut self.tab, Tab::Dashboard, "Dashboard");
                nav_item(ui, &mut self.tab, Tab::Models, "Models (.basalt)");
                nav_item(ui, &mut self.tab, Tab::Logs, &format!("Console Logs ({})", self.logs.len()));

                ui.add_space(12.0);
                ui.label(RichText::new("ENGINE").size(10.5).strong().color(theme::TEXT_MUTED));
                ui.add_space(4.0);
                nav_item(ui, &mut self.tab, Tab::ContextKv, "Context & KV Cache");
                nav_item(ui, &mut self.tab, Tab::DraftingPerf, "Drafting & Prefill");
                nav_item(ui, &mut self.tab, Tab::MemoryCache, "Memory & Experts");
                nav_item(ui, &mut self.tab, Tab::Sampling, "Sampling & Thinking");
                nav_item(ui, &mut self.tab, Tab::GpuExtra, "GPUs & Advanced");

                ui.add_space(12.0);
                ui.label(RichText::new("SERVER").size(10.5).strong().color(theme::TEXT_MUTED));
                ui.add_space(4.0);
                nav_item(ui, &mut self.tab, Tab::ServerApi, "Server & API");
                nav_item(ui, &mut self.tab, Tab::Profiles, "Presets & Export");

                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.label(
                        RichText::new("Rust Native • Zero WebView")
                            .size(10.0)
                            .color(theme::TEXT_MUTED),
                    );
                    if let Some(pid) = self.pm.pid {
                        ui.label(
                            RichText::new(format!("PID: {}", pid))
                                .size(10.5)
                                .monospace()
                                .color(theme::GREEN),
                        );
                    }
                });
            });

        // Main Content Area
        egui::CentralPanel::default()
            .frame(Frame::none().fill(theme::BG_ROOT).inner_margin(Margin::same(18.0)))
            .show(ctx, |ui| {
                ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                    match self.tab {
                        Tab::Dashboard => self.ui_dashboard(ui),
                        Tab::Models => self.ui_models(ui),
                        Tab::ContextKv => self.ui_context_kv(ui),
                        Tab::DraftingPerf => self.ui_drafting_perf(ui),
                        Tab::MemoryCache => self.ui_memory_cache(ui),
                        Tab::ServerApi => self.ui_server_api(ui),
                        Tab::Sampling => self.ui_sampling(ui),
                        Tab::GpuExtra => self.ui_gpu_extra(ui),
                        Tab::Logs => self.ui_logs(ui),
                        Tab::Profiles => self.ui_profiles(ui),
                    }
                });
            });
    }
}

impl BasaltStudioApp {
    fn ui_dashboard(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Basalt Server Overview").size(20.0).strong().color(theme::TEXT_PRIMARY));
        ui.label(RichText::new("Lightweight native Rust launcher and configurator for the Basalt LLM engine.").size(12.5).color(theme::TEXT_MUTED));
        ui.add_space(12.0);

        ui.columns(4, |cols| {
            stat_card(&mut cols[0], "CONTEXT", &format_context_short(self.store.active_config.max_context), &format!("{} tokens", self.store.active_config.max_context));
            stat_card(&mut cols[1], "KV CACHE", &self.store.active_config.kv, if self.store.active_config.kv_resident > 0 { "Streaming RAM" } else { "VRAM resident" });
            stat_card(&mut cols[2], "SPEC DRAFT", &self.store.active_config.spec.to_string(), "tokens / window");
            stat_card(&mut cols[3], "PORT / HOST", &self.store.active_config.port.to_string(), &self.store.active_config.host);
        });
        ui.add_space(10.0);

        Self::card(ui, "Paths & Startup", Some("Configure your Basalt directory and model file"), |ui| {
            let mut changed = false;
            Self::kv_row(ui, "Basalt Directory", "Folder containing bin/basalt (bin\\basalt.exe on Windows)", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.basalt_dir).desired_width(420.0)).changed();
                if ui.button("Browse...").clicked() {
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        self.store.active_config.basalt_dir = folder.to_string_lossy().to_string();
                        changed = true;
                    }
                }
            });
            Self::kv_row(ui, "Model File (.basalt)", "Active model path", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.model_path).desired_width(420.0)).changed();
                if ui.button("Browse...").clicked() {
                    if let Some(file) = rfd::FileDialog::new().add_filter("Basalt Model", &["basalt"]).pick_file() {
                        self.store.active_config.model_path = file.to_string_lossy().to_string();
                        changed = true;
                    }
                }
            });
            Self::kv_row(ui, "Python Sync (uv sync)", "Disable for faster startup if .venv is already synced", |ui| {
                changed |= ui.checkbox(&mut self.store.active_config.run_uv_sync, "Run `uv sync` before starting Basalt").changed();
            });
            if changed {
                self.dirty = true;
            }
        });

        let exe_ok = self.store.active_config.basalt_exe_path().exists();
        let model_ok = Path::new(self.store.active_config.model_path.trim()).exists();
        let exe_name = self
            .store
            .active_config
            .basalt_exe_path()
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("basalt")
            .to_string();
        Self::card(ui, "Preflight Check & Endpoint", None, |ui| {
            ui.horizontal(|ui| {
                let (c1, t1) = if exe_ok {
                    (theme::GREEN, format!("OK  {} found", exe_name))
                } else {
                    (theme::RED, format!("MISSING  {}", exe_name))
                };
                let (c2, t2) = if model_ok { (theme::GREEN, "OK  .basalt model found") } else { (theme::RED, "MISSING  .basalt model") };
                badge(ui, &t1, c1.gamma_multiply(0.15), c1);
                badge(ui, &t2, c2.gamma_multiply(0.15), c2);
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("OpenAI Base URL:").color(theme::TEXT_MUTED));
                ui.label(RichText::new(format!("{}/v1", self.store.active_config.local_url())).monospace().color(theme::TEXT_PRIMARY));
                if ui.button("Copy").clicked() {
                    ui.output_mut(|o| o.copied_text = format!("{}/v1", self.store.active_config.local_url()));
                    self.set_toast("Base URL /v1 copied.");
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Health Check:").color(theme::TEXT_MUTED));
                let h_txt = if self.pm.health_loaded {
                    "Loaded (Ready to serve)"
                } else if self.pm.is_busy() {
                    "Loading model onto GPU..."
                } else {
                    "Not running"
                };
                ui.label(RichText::new(h_txt).color(if self.pm.health_loaded { theme::GREEN } else { theme::TEXT_SECONDARY }));
            });
            if !self.pm.health_raw.is_empty() {
                ui.label(RichText::new(&self.pm.health_raw).monospace().size(11.0).color(theme::TEXT_MUTED));
            }
        });

        Self::card(ui, "Generated Command Line", Some("Updates live as you change any option"), |ui| {
            let cmd = self.store.active_config.build_command_preview();
            Frame::none()
                .fill(theme::BG_INPUT)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .rounding(Rounding::same(6.0))
                .inner_margin(Margin::same(10.0))
                .show(ui, |ui| {
                    ui.label(RichText::new(&cmd).monospace().size(11.5).color(theme::TEXT_PRIMARY));
                });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Copy Command").clicked() {
                    ui.output_mut(|o| o.copied_text = cmd);
                    self.set_toast("Command copied.");
                }
                if ui.button("Reset to defaults").clicked() {
                    self.store.active_config = BasaltConfig::default_generic();
                    self.dirty = true;
                    self.set_toast("Reset to default configuration.");
                }
            });
        });
    }

    fn ui_models(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Models (.basalt)").size(20.0).strong().color(theme::TEXT_PRIMARY));
        ui.label(RichText::new("Scan your models directory and switch between .basalt packs.").size(12.5).color(theme::TEXT_MUTED));
        ui.add_space(12.0);

        Self::card(ui, "Models Directory", None, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.store.models_dir).desired_width(420.0));
                if ui.button("Browse Folder").clicked() {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        self.store.models_dir = dir.to_string_lossy().to_string();
                        self.models = scan_models_dir(&self.store.models_dir);
                        self.dirty = true;
                    }
                }
                if ui.button("Rescan").clicked() {
                    self.models = scan_models_dir(&self.store.models_dir);
                    self.set_toast(format!("Found {} model(s).", self.models.len()));
                }
            });
        });

        Self::card(ui, "Active Model & Alias", None, |ui| {
            Self::kv_row(ui, "Current Path", "", |ui| {
                if ui.add(egui::TextEdit::singleline(&mut self.store.active_config.model_path).desired_width(460.0)).changed() {
                    self.dirty = true;
                }
            });
            Self::kv_row(ui, "API Alias (--alias)", "Leave empty to use the model's built-in name", |ui| {
                if ui.add(egui::TextEdit::singleline(&mut self.store.active_config.alias).desired_width(240.0)).changed() {
                    self.dirty = true;
                }
            });
        });

        Self::card(ui, &format!("Discovered Models ({})", self.models.len()), None, |ui| {
            if self.models.is_empty() {
                ui.label(RichText::new("No .basalt files found in this directory.").color(theme::TEXT_MUTED));
            } else {
                let mut selected_path: Option<String> = None;
                for m in &self.models {
                    let is_active = self.store.active_config.model_path.eq_ignore_ascii_case(&m.path);
                    Frame::none()
                        .fill(if is_active { theme::ACCENT.gamma_multiply(0.18) } else { theme::BG_CARD_ALT })
                        .stroke(Stroke::new(1.0_f32, if is_active { theme::ACCENT } else { theme::BORDER }))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(Margin::symmetric(12.0, 10.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&m.name).strong().size(13.5).color(theme::TEXT_PRIMARY));
                                    ui.label(RichText::new(format!("{}  •  {}", format_bytes(m.size_bytes), m.path)).size(11.0).color(theme::TEXT_MUTED));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if is_active {
                                        badge(ui, "SELECTED", theme::GREEN.gamma_multiply(0.18), theme::GREEN);
                                    } else if ui.button("Select Model").clicked() {
                                        selected_path = Some(m.path.clone());
                                    }
                                });
                            });
                        });
                    ui.add_space(6.0);
                }
                if let Some(p) = selected_path {
                    self.store.active_config.model_path = p;
                    self.dirty = true;
                    self.set_toast("Model updated.");
                }
            }
        });
    }

    fn ui_context_kv(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Context & KV Cache").size(20.0).strong().color(theme::TEXT_PRIMARY));
        ui.label(RichText::new("Configure context length, KV quantization format, pooling, and RoPE/YaRN scaling.").size(12.5).color(theme::TEXT_MUTED));
        ui.add_space(12.0);

        let mut changed = false;
        Self::card(ui, "Context Length (--max-context)", Some("Pick a preset or drag to an exact token count"), |ui| {
            ui.horizontal_wrapped(|ui| {
                let presets: &[(u32, &str)] = &[
                    (8_192, "8K"),
                    (16_384, "16K"),
                    (32_768, "32K"),
                    (65_536, "64K"),
                    (131_072, "128K"),
                    (262_144, "256K"),
                    (524_288, "512K"),
                    (1_048_576, "1M"),
                ];
                for &(val, label) in presets {
                    let active = self.store.active_config.max_context == val;
                    let btn = egui::Button::new(RichText::new(label).color(if active { Color32::WHITE } else { theme::TEXT_PRIMARY }))
                        .fill(if active { theme::ACCENT } else { theme::BG_CARD_ALT });
                    if ui.add(btn).clicked() {
                        self.store.active_config.max_context = val;
                        changed = true;
                    }
                }
            });
            ui.add_space(8.0);
            Self::kv_row(ui, "Max Context (tokens)", "Model maximum (Qwen4: 1,048,576)", |ui| {
                changed |= ui.add(egui::Slider::new(&mut self.store.active_config.max_context, 2048..=1_048_576).logarithmic(true)).changed();
            });
            Self::kv_row(ui, "KV Format (--kv)", "int8 is recommended for Qwen4-35B-A3B", |ui| {
                egui::ComboBox::from_id_salt("kv_format")
                    .selected_text(&self.store.active_config.kv)
                    .show_ui(ui, |ui| {
                        for opt in ["int8", "fp16", "nvfp4", "k8v4", "k8v5", "fp8", "f32"] {
                            changed |= ui.selectable_value(&mut self.store.active_config.kv, opt.to_string(), opt).changed();
                        }
                    });
            });
            Self::kv_row(ui, "KV Resident (--kv-resident)", "0 = all in VRAM (min 20,480 when enabled)", |ui| {
                changed |= ui.add(egui::DragValue::new(&mut self.store.active_config.kv_resident).speed(1024)).changed();
            });
            Self::kv_row(ui, "KV Pool (--kv-pool)", "Empty, true, full, or token count", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.kv_pool).desired_width(180.0)).changed();
            });
            Self::kv_row(ui, "Max Running Slots (--max-running)", "Concurrent request slots (1..64)", |ui| {
                changed |= ui.add(egui::Slider::new(&mut self.store.active_config.max_running, 1..=64)).changed();
            });
        });

        Self::card(ui, "RoPE & YaRN Scaling", Some("For extending context beyond the trained limit (Flash-Next / Qwen3.8-27B)"), |ui| {
            Self::kv_row(ui, "RoPE Scaling (--rope-scaling)", "", |ui| {
                let current = if self.store.active_config.rope_scaling.is_empty() { "default" } else { &self.store.active_config.rope_scaling };
                egui::ComboBox::from_id_salt("rope_scaling")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for opt in ["", "none", "linear", "yarn"] {
                            let lbl = if opt.is_empty() { "default" } else { opt };
                            changed |= ui.selectable_value(&mut self.store.active_config.rope_scaling, opt.to_string(), lbl).changed();
                        }
                    });
            });
            Self::kv_row(ui, "RoPE Scale (--rope-scale)", "e.g., 2.0 or 4.0", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.rope_scale).desired_width(140.0)).changed();
            });
            Self::kv_row(ui, "RoPE Freq Base / Scale", "Leave empty for model defaults", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.rope_freq_base).hint_text("base").desired_width(100.0)).changed();
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.rope_freq_scale).hint_text("scale").desired_width(100.0)).changed();
            });
            Self::kv_row(ui, "YaRN Orig Ctx / Ext / Attn", "", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.yarn_orig_ctx).hint_text("orig-ctx").desired_width(85.0)).changed();
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.yarn_ext_factor).hint_text("ext").desired_width(70.0)).changed();
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.yarn_attn_factor).hint_text("attn").desired_width(70.0)).changed();
            });
            Self::kv_row(ui, "YaRN Beta Fast / Slow", "", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.yarn_beta_fast).hint_text("fast (32)").desired_width(90.0)).changed();
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.yarn_beta_slow).hint_text("slow (1)").desired_width(90.0)).changed();
            });
        });

        if changed {
            self.dirty = true;
        }
    }

    fn ui_drafting_perf(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Drafting & Prefill").size(20.0).strong().color(theme::TEXT_PRIMARY));
        ui.label(RichText::new("Tune speculative decoding and prompt processing speed.").size(12.5).color(theme::TEXT_MUTED));
        ui.add_space(12.0);

        let mut changed = false;
        Self::card(ui, "Speculative Decoding", None, |ui| {
            Self::kv_row(ui, "Spec Window (--spec)", "0 or 1 disables drafting. Qwen4 default: 8", |ui| {
                changed |= ui.add(egui::Slider::new(&mut self.store.active_config.spec, 0..=16)).changed();
            });
            Self::kv_row(ui, "Drafter (--drafter)", "Qwen4: dmtp / dflash2 / mtp", |ui| {
                let current = if self.store.active_config.drafter.is_empty() { "default" } else { &self.store.active_config.drafter };
                egui::ComboBox::from_id_salt("drafter")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for opt in ["", "dmtp", "dflash2", "mtp"] {
                            let lbl = if opt.is_empty() { "default" } else { opt };
                            changed |= ui.selectable_value(&mut self.store.active_config.drafter, opt.to_string(), lbl).changed();
                        }
                    });
            });
            Self::kv_row(ui, "Suffix Draft (--suffix-draft)", "0 disables prompt lookup. Default: 3", |ui| {
                changed |= ui.add(egui::Slider::new(&mut self.store.active_config.suffix_draft, 0..=16)).changed();
            });
            Self::kv_row(ui, "MTP Max T / Window", "Leave empty for default", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.mtp_max_t).hint_text("max-t").desired_width(90.0)).changed();
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.mtp_window).hint_text("window (32768)").desired_width(110.0)).changed();
            });
            Self::kv_row(ui, "Relaxed Drafting", "Changes output (true or 0..1)", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.relaxed_drafting).desired_width(120.0)).changed();
            });
            Self::kv_row(ui, "Route Tail Skip / Prior", "Lossy routing options for MoE models", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.route_tail_skip).hint_text("tail-skip").desired_width(100.0)).changed();
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.route_prior).hint_text("prior").desired_width(100.0)).changed();
            });
        });

        Self::card(ui, "Prompt Processing (Prefill)", None, |ui| {
            Self::kv_row(ui, "Prefill (--prefill)", "auto, auto:8192, auto:16384, or token count", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.prefill).desired_width(160.0)).changed();
            });
            Self::kv_row(ui, "Prefill CPU Share", "0.0 to 1.0 (default 0.6)", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.prefill_cpu_share).desired_width(120.0)).changed();
            });
            Self::kv_row(ui, "Short Read (--short-read)", "Default 64 (0 = off)", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.short_read).desired_width(120.0)).changed();
            });
            Self::kv_row(ui, "No Prompt Skip", "DeepSeek only", |ui| {
                changed |= ui.checkbox(&mut self.store.active_config.no_prompt_skip, "Disable prompt-skip").changed();
            });
        });

        if changed {
            self.dirty = true;
        }
    }

    fn ui_memory_cache(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Memory, Expert Cache & Conversation Cache").size(20.0).strong().color(theme::TEXT_PRIMARY));
        ui.label(RichText::new("Control VRAM/RAM reserves, expert placement, and prompt/conversation caching.").size(12.5).color(theme::TEXT_MUTED));
        ui.add_space(12.0);

        let mut changed = false;
        Self::card(ui, "VRAM & RAM Reserve", None, |ui| {
            Self::kv_row(ui, "VRAM Reserve (MiB)", "Empty = auto (Windows Qwen4: 700)", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.vram_reserve_mib).desired_width(140.0)).changed();
            });
            Self::kv_row(ui, "RAM Reserve (MiB)", "Free RAM kept for OS (default 2048)", |ui| {
                changed |= ui.add(egui::DragValue::new(&mut self.store.active_config.ram_reserve_mib).speed(128)).changed();
            });
            Self::kv_row(ui, "Expert Cache (--expert-cache)", "auto or number of experts kept in VRAM", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.expert_cache).desired_width(140.0)).changed();
            });
            Self::kv_row(ui, "Resident Experts / Mmap", "Flash-Next only", |ui| {
                changed |= ui.checkbox(&mut self.store.active_config.resident_experts, "resident-experts").changed();
                changed |= ui.checkbox(&mut self.store.active_config.mmap_experts, "mmap-experts").changed();
            });
            Self::kv_row(ui, "Resident Budget (GiB)", "Max GiB of experts in RAM", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.resident_budget_gib).desired_width(120.0)).changed();
            });
            Self::kv_row(ui, "PLE IO (--ple-io)", "Qwen4/DeepSeek/Hy4: direct or ram", |ui| {
                let current = if self.store.active_config.ple_io.is_empty() { "default" } else { &self.store.active_config.ple_io };
                egui::ComboBox::from_id_salt("ple_io")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for opt in ["", "direct", "ram"] {
                            let lbl = if opt.is_empty() { "default" } else { opt };
                            changed |= ui.selectable_value(&mut self.store.active_config.ple_io, opt.to_string(), lbl).changed();
                        }
                    });
            });
            Self::kv_row(ui, "PLE Row Cache / Inflight", "", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.ple_row_cache).hint_text("1048576").desired_width(100.0)).changed();
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.ple_inflight).hint_text("256").desired_width(80.0)).changed();
            });
        });

        Self::card(ui, "Conversation & Prompt Cache", None, |ui| {
            Self::kv_row(ui, "Prompt Cache Checkpoints", "Default: 6 (0 = off)", |ui| {
                changed |= ui.add(egui::Slider::new(&mut self.store.active_config.prompt_cache, 0..=32)).changed();
            });
            Self::kv_row(ui, "Checkpoint Pool (MiB)", "Empty = 4096", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.checkpoint_pool_mib).desired_width(120.0)).changed();
            });
            Self::kv_row(ui, "Conv Cache RAM (MiB)", "0 = off", |ui| {
                changed |= ui.add(egui::DragValue::new(&mut self.store.active_config.conversation_cache_mib).speed(256)).changed();
            });
            Self::kv_row(ui, "Conv Cache Slots / Eviction", "", |ui| {
                changed |= ui.add(egui::DragValue::new(&mut self.store.active_config.conversation_cache_slots)).changed();
                egui::ComboBox::from_id_salt("evict")
                    .selected_text(&self.store.active_config.conversation_cache_eviction)
                    .show_ui(ui, |ui| {
                        for opt in ["lru", "value"] {
                            changed |= ui.selectable_value(&mut self.store.active_config.conversation_cache_eviction, opt.to_string(), opt).changed();
                        }
                    });
            });
            Self::kv_row(ui, "Conv Cache Disk (MiB)", "0 = off", |ui| {
                changed |= ui.add(egui::DragValue::new(&mut self.store.active_config.conversation_cache_disk_mib).speed(512)).changed();
            });
            Self::kv_row(ui, "Disk Cache Folder", "Leave empty for default", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.conversation_cache_dir).desired_width(300.0)).changed();
            });
        });

        if changed {
            self.dirty = true;
        }
    }

    fn ui_server_api(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Server, Network & Vision").size(20.0).strong().color(theme::TEXT_PRIMARY));
        ui.label(RichText::new("Configure LAN binding, API key, CORS, Vision encoder, and server behavior.").size(12.5).color(theme::TEXT_MUTED));
        ui.add_space(12.0);

        let mut changed = false;
        Self::card(ui, "Network & Security", None, |ui| {
            Self::kv_row(ui, "Host (--host)", "0.0.0.0 for LAN, 127.0.0.1 for local only", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.host).desired_width(180.0)).changed();
            });
            Self::kv_row(ui, "Port (--port)", "HTTP API port", |ui| {
                changed |= ui.add(egui::DragValue::new(&mut self.store.active_config.port).range(1..=65535)).changed();
            });
            Self::kv_row(ui, "API Key (--api-key)", "Required when binding to 0.0.0.0", |ui| {
                let edit = egui::TextEdit::singleline(&mut self.store.active_config.api_key)
                    .password(!self.show_api_key)
                    .desired_width(220.0);
                changed |= ui.add(edit).changed();
                ui.checkbox(&mut self.show_api_key, "Show");
            });
            Self::kv_row(ui, "API Key File (--api-key-file)", "Takes precedence over --api-key if set", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.api_key_file).desired_width(300.0)).changed();
            });
            Self::kv_row(ui, "Dedicated Web UI (host / port)", "Separate web UI from API port", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.web_host).hint_text("127.0.0.1").desired_width(110.0)).changed();
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.web_port).hint_text("port").desired_width(80.0)).changed();
            });
            Self::kv_row(ui, "Allowed Hosts (CSV)", "e.g., * or mypc.local", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.allowed_hosts).desired_width(260.0)).changed();
            });
            Self::kv_row(ui, "CORS Origins (CSV)", "e.g., http://localhost:3000", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.cors_origins).desired_width(260.0)).changed();
            });
        });

        Self::card(ui, "Server Behavior", None, |ui| {
            ui.horizontal_wrapped(|ui| {
                changed |= ui.checkbox(&mut self.store.active_config.grammar, "Grammar / Tool JSON").changed();
                changed |= ui.checkbox(&mut self.store.active_config.gbnf_grammar, "GBNF Grammar").changed();
                changed |= ui.checkbox(&mut self.store.active_config.more_samplers, "More Samplers").changed();
                changed |= ui.checkbox(&mut self.store.active_config.fit_max_tokens, "Fit Max Tokens").changed();
                changed |= ui.checkbox(&mut self.store.active_config.lazy, "Lazy Load").changed();
                changed |= ui.checkbox(&mut self.store.active_config.open_browser, "Auto-open Web UI").changed();
                changed |= ui.checkbox(&mut self.store.active_config.debug, "Debug Logs").changed();
                changed |= ui.checkbox(&mut self.store.active_config.request_lines, "Echo Request Lines").changed();
            });
            ui.add_space(6.0);
            Self::kv_row(ui, "Script Filter", "", |ui| {
                egui::ComboBox::from_id_salt("script_filter")
                    .selected_text(&self.store.active_config.script_filter)
                    .show_ui(ui, |ui| {
                        for opt in ["off", "auto", "ban-cjk", "ban-latin"] {
                            changed |= ui.selectable_value(&mut self.store.active_config.script_filter, opt.to_string(), opt).changed();
                        }
                    });
            });
            Self::kv_row(ui, "Max Payload (MiB) / Stall (s)", "", |ui| {
                changed |= ui.add(egui::DragValue::new(&mut self.store.active_config.max_payload_mib).suffix(" MiB")).changed();
                changed |= ui.add(egui::DragValue::new(&mut self.store.active_config.stall_seconds).suffix(" s")).changed();
            });
            Self::kv_row(ui, "Idle Unload (seconds)", "Empty = never unload", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.idle_unload).desired_width(120.0)).changed();
            });
        });

        Self::card(ui, "Vision (Images & Video)", Some("Image & video input — needs a model with a vision projector"), |ui| {
            Self::kv_row(ui, "Mode (--vision)", "off, dynamic (in-engine), cpu, or a GPU number (sidecar)", |ui| {
                egui::ComboBox::from_id_salt("vision")
                    .selected_text(&self.store.active_config.vision)
                    .show_ui(ui, |ui| {
                        for opt in ["off", "dynamic", "cpu", "0", "1"] {
                            changed |= ui.selectable_value(&mut self.store.active_config.vision, opt.to_string(), opt).changed();
                        }
                    });
                changed |= ui.checkbox(&mut self.store.active_config.media_cache, "media-cache").changed();
            });
            Self::kv_row(ui, "Vision Exe (--vision-exe)", "Custom basalt-vision path for a cpu/GPU sidecar", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.vision_exe).desired_width(280.0)).changed();
            });
            Self::kv_row(ui, "Video Max Tokens", "64..262144 (default 8192)", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.video_max_tokens).desired_width(120.0)).changed();
            });
            Self::kv_row(ui, "Image URL Hosts (--image-url-host)", "CSV, e.g. images.example.com — hosts allowed to fetch images from", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.image_url_hosts).desired_width(280.0)).changed();
            });
            Self::kv_row(ui, "Image Folders (--image-dir)", "CSV local folders allowed as image input", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.image_dirs).desired_width(280.0)).changed();
            });
        });

        if changed {
            self.dirty = true;
        }
    }

    fn ui_sampling(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Sampling & Thinking Defaults").size(20.0).strong().color(theme::TEXT_PRIMARY));
        ui.label(RichText::new("Defaults for requests that omit these fields. Empty = model defaults.").size(12.5).color(theme::TEXT_MUTED));
        ui.add_space(12.0);

        let mut changed = false;
        Self::card(ui, "Sampling", None, |ui| {
            Self::kv_row(ui, "Temperature / Top P / Top K", "", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.temperature).hint_text("temp").desired_width(80.0)).changed();
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.top_p).hint_text("top_p").desired_width(80.0)).changed();
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.top_k).hint_text("top_k").desired_width(80.0)).changed();
            });
            Self::kv_row(ui, "Min P / Seed", "", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.min_p).hint_text("min_p").desired_width(80.0)).changed();
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.seed).hint_text("seed").desired_width(100.0)).changed();
            });
            Self::kv_row(ui, "Rep / Pres / Freq Penalty", "", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.repetition_penalty).hint_text("rep").desired_width(80.0)).changed();
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.presence_penalty).hint_text("pres").desired_width(80.0)).changed();
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.frequency_penalty).hint_text("freq").desired_width(80.0)).changed();
            });
            Self::kv_row(ui, "Penalty Last N", "0..4096", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.penalty_last_n).desired_width(100.0)).changed();
            });
        });

        Self::card(ui, "Reasoning / Thinking", None, |ui| {
            Self::kv_row(ui, "Reasoning Effort", "", |ui| {
                let current = if self.store.active_config.reasoning_effort.is_empty() { "default" } else { &self.store.active_config.reasoning_effort };
                egui::ComboBox::from_id_salt("reasoning_effort")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for opt in ["", "none", "low", "medium", "high", "xhigh", "max"] {
                            let lbl = if opt.is_empty() { "default" } else { opt };
                            changed |= ui.selectable_value(&mut self.store.active_config.reasoning_effort, opt.to_string(), lbl).changed();
                        }
                    });
            });
            Self::kv_row(ui, "Thinking Temperature", "", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.thinking_temperature).desired_width(120.0)).changed();
            });
            Self::kv_row(ui, "Reasoning Budget Tokens", "0 = unlimited", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.reasoning_budget_tokens).desired_width(120.0)).changed();
            });
            Self::kv_row(ui, "Thinking Loop Tokens", "Default 256 (0 = off)", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.thinking_loop_tokens).desired_width(120.0)).changed();
            });
            Self::kv_row(ui, "Answer Room", "auto or fixed token reserve", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.answer_room).desired_width(120.0)).changed();
            });
        });

        if changed {
            self.dirty = true;
        }
    }

    fn ui_gpu_extra(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Multi-GPU & Advanced Flags").size(20.0).strong().color(theme::TEXT_PRIMARY));
        ui.label(RichText::new("Configure multiple GPUs and append any arbitrary basalt.exe CLI flags.").size(12.5).color(theme::TEXT_MUTED));
        ui.add_space(12.0);

        let mut changed = false;
        Self::card(ui, "GPU Configuration", None, |ui| {
            Self::kv_row(ui, "GPU (--gpu)", "Empty = GPU 0. e.g., 0,1 or all", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.gpu).desired_width(160.0)).changed();
            });
            Self::kv_row(ui, "GPU Mode (--gpu-mode)", "Required when using 2+ GPUs", |ui| {
                let current = if self.store.active_config.gpu_mode.is_empty() { "default" } else { &self.store.active_config.gpu_mode };
                egui::ComboBox::from_id_salt("gpu_mode")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for opt in ["", "peer", "split", "pool"] {
                            let lbl = if opt.is_empty() { "default" } else { opt };
                            changed |= ui.selectable_value(&mut self.store.active_config.gpu_mode, opt.to_string(), lbl).changed();
                        }
                    });
            });
            Self::kv_row(ui, "GPU Share (--gpu-share)", "e.g., 3,1", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.gpu_share).desired_width(140.0)).changed();
            });
            Self::kv_row(ui, "Peer Reserve (MiB)", "Default 600", |ui| {
                changed |= ui.add(egui::TextEdit::singleline(&mut self.store.active_config.peer_reserve_mib).desired_width(120.0)).changed();
            });
        });

        Self::card(ui, "Extra CLI Flags", Some("Pass any additional basalt.exe serve flags separated by spaces"), |ui| {
            changed |= ui.add(
                egui::TextEdit::multiline(&mut self.store.active_config.extra_args)
                    .desired_width(f32::INFINITY)
                    .desired_rows(4)
                    .hint_text("--control-vector path.gguf --adapt-every 2 ..."),
            )
            .changed();
        });

        if changed {
            self.dirty = true;
        }
    }

    fn ui_logs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Console Logs").size(20.0).strong().color(theme::TEXT_PRIMARY));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Clear Logs").clicked() {
                    self.logs.clear();
                }
                if ui.button("Copy All").clicked() {
                    let all: String = self.logs.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
                    ui.output_mut(|o| o.copied_text = all);
                    self.set_toast("All logs copied.");
                }
                ui.checkbox(&mut self.log_auto_scroll, "Auto-scroll");
                ui.add(egui::TextEdit::singleline(&mut self.log_filter).hint_text("Filter logs...").desired_width(160.0));
            });
        });
        ui.add_space(8.0);

        let filter = self.log_filter.to_lowercase();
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
                        for entry in &self.logs {
                            if !filter.is_empty() && !entry.text.to_lowercase().contains(&filter) {
                                continue;
                            }
                            let color = if entry.is_err {
                                theme::RED
                            } else if entry.text.starts_with("[Basalt Studio]") || entry.text.starts_with('>') {
                                theme::ACCENT_HOVER
                            } else {
                                theme::TEXT_SECONDARY
                            };
                            ui.label(RichText::new(&entry.text).monospace().size(11.5).color(color));
                        }
                    });
            });
    }

    fn ui_profiles(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Presets & Export").size(20.0).strong().color(theme::TEXT_PRIMARY));
        ui.label(RichText::new("Save named configuration presets or export to .bat / basalt_config.json.").size(12.5).color(theme::TEXT_MUTED));
        ui.add_space(12.0);

        Self::card(ui, "Save Current Config as Preset", None, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.new_profile_name).hint_text("e.g., Qwen4 512K nvfp4...").desired_width(280.0));
                if ui.button("Save Preset").clicked() {
                    let name = self.new_profile_name.trim().to_string();
                    if !name.is_empty() {
                        self.store.profiles.push(SavedProfile {
                            name,
                            config: self.store.active_config.clone(),
                        });
                        self.new_profile_name.clear();
                        self.save_store();
                    }
                }
            });
        });

        Self::card(ui, "Saved Presets", None, |ui| {
            let mut apply_idx: Option<usize> = None;
            let mut remove_idx: Option<usize> = None;
            for (i, p) in self.store.profiles.iter().enumerate() {
                Frame::none()
                    .fill(theme::BG_CARD_ALT)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(Margin::symmetric(12.0, 8.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&p.name).strong().color(theme::TEXT_PRIMARY));
                                ui.label(
                                    RichText::new(format!(
                                        "{}  •  ctx {}  •  kv {}  •  spec {}  •  port {}",
                                        p.config.model_filename(),
                                        format_context_short(p.config.max_context),
                                        p.config.kv,
                                        p.config.spec,
                                        p.config.port
                                    ))
                                    .size(11.0)
                                    .color(theme::TEXT_MUTED),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button("Delete").clicked() {
                                    remove_idx = Some(i);
                                }
                                if ui.button("Apply").clicked() {
                                    apply_idx = Some(i);
                                }
                            });
                        });
                    });
                ui.add_space(6.0);
            }
            if let Some(idx) = apply_idx {
                self.store.active_config = self.store.profiles[idx].config.clone();
                self.dirty = true;
                self.set_toast(format!("Applied preset: {}", self.store.profiles[idx].name));
            }
            if let Some(idx) = remove_idx {
                self.store.profiles.remove(idx);
                self.save_store();
            }
        });

        Self::card(ui, "Export Configuration", None, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Export .bat Script").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name("start_basalt_custom.bat")
                        .add_filter("Windows Batch", &["bat"])
                        .save_file()
                    {
                        match fs::write(&path, self.store.active_config.export_bat()) {
                            Ok(()) => self.set_toast("Exported .bat script."),
                            Err(e) => self.set_toast(format!("Export failed: {}", e)),
                        }
                    }
                }
                if ui.button("Export basalt_config.json (v2)").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name("basalt_config.json")
                        .add_filter("JSON", &["json"])
                        .save_file()
                    {
                        match fs::write(&path, self.store.active_config.export_basalt_json()) {
                            Ok(()) => self.set_toast("Exported basalt_config.json."),
                            Err(e) => self.set_toast(format!("Export failed: {}", e)),
                        }
                    }
                }
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("Auto-save file: {}", AppStore::config_path().display()))
                    .size(11.0)
                    .color(theme::TEXT_MUTED),
            );
        });
    }
}

fn nav_item(ui: &mut egui::Ui, current: &mut Tab, target: Tab, label: &str) {
    let active = *current == target;
    let fill = if active { theme::ACCENT.gamma_multiply(0.22) } else { Color32::TRANSPARENT };
    let stroke = if active { Stroke::new(1.0_f32, theme::ACCENT.gamma_multiply(0.65)) } else { Stroke::NONE };
    let text_color = if active { Color32::WHITE } else { theme::TEXT_SECONDARY };
    let btn = egui::Button::new(RichText::new(label).size(12.5).color(text_color))
        .fill(fill)
        .stroke(stroke)
        .rounding(Rounding::same(7.0))
        .min_size(Vec2::new(ui.available_width(), 30.0));
    if ui.add(btn).clicked() {
        *current = target;
    }
}

fn badge(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    Frame::none()
        .fill(bg)
        .rounding(Rounding::same(99.0))
        .inner_margin(Margin::symmetric(9.0, 4.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).strong().color(fg));
        });
}

fn stat_card(ui: &mut egui::Ui, title: &str, value: &str, sub: &str) {
    Frame::none()
        .fill(theme::BG_CARD)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SOFT))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(10.0).strong().color(theme::TEXT_MUTED));
            ui.add_space(2.0);
            ui.label(RichText::new(value).size(18.0).strong().monospace().color(theme::TEXT_PRIMARY));
            ui.label(RichText::new(sub).size(11.0).color(theme::TEXT_SECONDARY));
        });
}

fn main() -> eframe::Result<()> {
    let icon = egui::IconData {
        rgba: LOGO_RGBA.to_vec(),
        width: 64,
        height: 64,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Basalt Studio")
            .with_icon(icon)
            .with_inner_size([1120.0, 740.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Basalt Studio",
        options,
        Box::new(|cc| Ok(Box::new(BasaltStudioApp::new(cc)))),
    )
}

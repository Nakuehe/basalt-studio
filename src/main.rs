#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chat_client;
mod config;
mod hardware;
mod runner;
mod theme;
mod topo;
mod ui;

use config::{
    format_context_short, scan_models_dir, AppSettings, AppStore, BasaltConfig, ModelFileInfo,
};
use eframe::egui;
use egui::{
    Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, ScrollArea, Sense, Stroke, Vec2,
};
use hardware::HardwareMonitor;
use runner::{LogEntry, LogLevel, ProcessManager, ServerState};
use std::time::{Duration, Instant};
use ui::chat_view::ChatState;
use ui::widgets::{self as w, ConfirmAction, ConfirmResult, Toast, ToastKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Dashboard,
    Chat,
    Models,
    Logs,
    ContextKv,
    DraftingPerf,
    MemoryCache,
    Sampling,
    GpuExtra,
    ServerApi,
    Profiles,
    System,
    Settings,
}

const LOGO_RGBA: &[u8] = include_bytes!("../assets/logo_64.rgba");

pub(crate) struct BasaltStudioApp {
    pub store: AppStore,
    pub tab: Tab,
    pub pm: ProcessManager,
    pub logs: Vec<LogEntry>,
    pub models: Vec<ModelFileInfo>,
    pub new_profile_name: String,
    pub log_filter: String,
    pub log_level: String,
    pub log_auto_scroll: bool,
    pub show_api_key: bool,
    pub toasts: Vec<Toast>,
    pub dirty: bool,
    pub dirty_since: Option<Instant>,
    pub save_retry_at: Option<Instant>,
    pub applied_scale: f32,
    pub topo_tex: egui::TextureHandle,
    /// Receives the background-generated backdrop texture once, then `None`.
    topo_rx: Option<std::sync::mpsc::Receiver<egui::ColorImage>>,
    pub hw: HardwareMonitor,
    pub chat: ChatState,
    pub modal: Option<ConfirmAction>,
    pub renaming_profile: Option<(usize, String)>,
    /// Profile id whose rename field should grab focus and select all on its
    /// next frame (set when the pencil button opens the editor).
    pub rename_focus_pending: Option<u64>,
    pub model_filter: String,
    pub model_sort: String,
}

impl BasaltStudioApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply_theme(&cc.egui_ctx);
        // Signature topographic backdrop of the Basalt console. Generating
        // the 1600x1000 image is CPU-heavy, so paint a flat placeholder first
        // and swap in the real texture when the background worker finishes.
        let topo_tex = cc.egui_ctx.load_texture(
            "basalt_topo",
            egui::ColorImage::new([1, 1], vec![theme::BG_ROOT]),
            egui::TextureOptions::LINEAR,
        );
        let (topo_tx, topo_rx) = std::sync::mpsc::channel();
        {
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                let img = topo::topo_image(1600, 1000);
                if topo_tx.send(img).is_ok() {
                    ctx.request_repaint();
                }
            });
        }
        let (store, load_warning) = AppStore::load();
        let scale = store.settings.ui_scale.clamp(0.8, 1.6);
        cc.egui_ctx.set_pixels_per_point(scale);
        let models = scan_models_dir(&store.models_dir);
        let mut pm = ProcessManager::new();
        pm.log_limit = store.settings.log_limit.max(500);
        let ready_msg =
            "[Basalt Studio] Ready. Select your Basalt folder and .basalt model in Dashboard.";
        let logs = vec![LogEntry {
            time: chrono::Local::now().format("%H:%M:%S").to_string(),
            level: LogLevel::Studio,
            lower: ready_msg.to_lowercase(),
            text: ready_msg.into(),
        }];
        let mut app = Self {
            store,
            tab: Tab::Dashboard,
            pm,
            logs,
            models,
            new_profile_name: String::new(),
            log_filter: String::new(),
            log_level: "all".to_string(),
            log_auto_scroll: true,
            show_api_key: false,
            toasts: Vec::new(),
            dirty: false,
            dirty_since: None,
            save_retry_at: None,
            applied_scale: scale,
            topo_tex,
            topo_rx: Some(topo_rx),
            hw: HardwareMonitor::new(),
            chat: ChatState::default(),
            modal: None,
            renaming_profile: None,
            rename_focus_pending: None,
            model_filter: String::new(),
            model_sort: "name".to_string(),
        };
        if let Some(warning) = load_warning {
            let text = format!("[Basalt Studio] {warning}");
            app.logs.push(LogEntry {
                time: chrono::Local::now().format("%H:%M:%S").to_string(),
                level: LogLevel::Warn,
                lower: text.to_lowercase(),
                text,
            });
            app.push_toast(ToastKind::Error, warning);
        }
        app
    }

    /// Mark the config as changed and (re)start the auto-save debounce timer.
    /// Every edit must go through this so the save only fires once the user has
    /// stopped typing for the debounce interval.
    pub(crate) fn mark_dirty(&mut self) {
        self.dirty = true;
        self.dirty_since = Some(Instant::now());
    }

    // ---- toasts -------------------------------------------------------------

    pub(crate) fn toast(&mut self, msg: impl Into<String>) {
        self.push_toast(ToastKind::Success, msg.into());
    }

    pub(crate) fn toast_error(&mut self, msg: impl Into<String>) {
        self.push_toast(ToastKind::Error, msg.into());
    }

    pub(crate) fn toast_info(&mut self, msg: impl Into<String>) {
        self.push_toast(ToastKind::Info, msg.into());
    }

    fn push_toast(&mut self, kind: ToastKind, msg: String) {
        self.toasts.push(Toast {
            msg,
            kind,
            born: Instant::now(),
        });
        while self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
    }

    // ---- server control ------------------------------------------------------

    pub(crate) fn start_server(&mut self) {
        if let Err(e) = self.store.save() {
            self.toast_error(format!("Failed to save config: {e}"));
        } else {
            self.dirty = false;
            self.dirty_since = None;
        }
        let cfg = self.store.active_config.clone();
        self.pm.start(cfg, &mut self.logs);
        if let ServerState::Error(e) = &self.pm.state {
            self.toast_error(e.clone());
        } else {
            self.toast_info("Starting Basalt server…");
        }
    }

    pub(crate) fn request_stop(&mut self) {
        if self.store.settings.confirm_stop
            && matches!(
                self.pm.state,
                ServerState::Running | ServerState::Starting | ServerState::SyncingPython
            )
        {
            self.modal = Some(ConfirmAction::StopServer);
        } else {
            self.stop_now();
        }
    }

    pub(crate) fn stop_now(&mut self) {
        self.pm.stop();
        self.toast_info("Stopping server…");
    }

    pub(crate) fn restart_server(&mut self) {
        if let Err(e) = self.store.save() {
            self.toast_error(format!("Failed to save config: {e}"));
        } else {
            self.dirty = false;
            self.dirty_since = None;
        }
        let cfg = self.store.active_config.clone();
        self.pm.restart(cfg, &mut self.logs);
        self.toast_info("Restarting server…");
    }

    pub(crate) fn save_store(&mut self) {
        match self.store.save() {
            Ok(()) => {
                self.dirty = false;
                self.dirty_since = None;
                self.toast("Configuration saved.");
            }
            Err(e) => self.toast_error(format!("Failed to save config: {e}")),
        }
    }

    fn run_confirm(&mut self, action: &ConfirmAction) {
        match action {
            ConfirmAction::ResetConfig => {
                self.store.active_config = BasaltConfig::default_generic();
                self.mark_dirty();
                self.toast("Reset to default configuration.");
            }
            ConfirmAction::DeleteProfile(id) => {
                // Delete by stable id, never by the index captured when the
                // dialog opened: the list may have changed in the meantime.
                if let Some(pos) = self.store.profiles.iter().position(|p| p.id == *id) {
                    let name = self.store.profiles[pos].name.clone();
                    self.store.profiles.remove(pos);
                    self.renaming_profile = None;
                    self.rename_focus_pending = None;
                    self.save_store();
                    self.toast(format!("Preset deleted: {name}"));
                }
            }
            ConfirmAction::ClearChat => {
                self.chat.stop();
                self.chat.clear_history();
                self.chat.stats = Default::default();
                self.chat.started = None;
                self.toast("Conversation cleared.");
            }
            ConfirmAction::StopServer => self.stop_now(),
            ConfirmAction::ClearLogs => {
                self.logs.clear();
                self.toast("Logs cleared.");
            }
            ConfirmAction::ResetSettings => {
                self.store.settings = AppSettings::default();
                let _ = self.store.save();
                self.toast("App settings reset.");
            }
        }
    }

    fn modal_body(&self, action: &ConfirmAction) -> String {
        match action {
            ConfirmAction::ResetConfig => {
                "Replace the active configuration with Basalt defaults? Paths, model selection and every engine option will be reset.".into()
            }
            ConfirmAction::DeleteProfile(id) => {
                let name = self
                    .store
                    .profiles
                    .iter()
                    .find(|p| p.id == *id)
                    .map(|p| p.name.as_str())
                    .unwrap_or("?");
                format!("Delete preset \"{name}\"? This cannot be undone.")
            }
            ConfirmAction::ClearChat => {
                "Remove all messages in this conversation? This cannot be undone.".into()
            }
            ConfirmAction::StopServer => {
                "Stop the Basalt server? Active requests will be terminated.".into()
            }
            ConfirmAction::ClearLogs => "Clear all console log lines?".into(),
            ConfirmAction::ResetSettings => {
                "Restore application settings (auto-save, confirmations, log limit, UI scale) to their defaults?".into()
            }
        }
    }
}

impl eframe::App for BasaltStudioApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // ---- background pumps -------------------------------------------------
        if let Some(rx) = &self.topo_rx {
            match rx.try_recv() {
                Ok(img) => {
                    self.topo_tex =
                        ctx.load_texture("basalt_topo", img, egui::TextureOptions::LINEAR);
                    self.topo_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.topo_rx = None,
            }
        }
        self.pm.poll_events(&mut self.logs);
        self.chat.poll();
        self.hw.poll();

        // ---- UI scale ---------------------------------------------------------
        let want_scale = self.store.settings.ui_scale.clamp(0.8, 1.6);
        if (want_scale - self.applied_scale).abs() > 0.001 {
            ctx.set_pixels_per_point(want_scale);
            self.applied_scale = want_scale;
        }
        self.pm.log_limit = self.store.settings.log_limit.max(500);

        // ---- auto-save (debounced) --------------------------------------------
        // mark_dirty() restarts dirty_since on every edit, so this only fires
        // once the user has stopped editing for the debounce interval.
        if self.dirty && self.dirty_since.is_none() {
            self.dirty_since = Some(Instant::now());
        }
        if self.dirty {
            if self.store.settings.auto_save
                && self
                    .dirty_since
                    .map(|t| t.elapsed() > Duration::from_millis(1500))
                    .unwrap_or(false)
                && self
                    .save_retry_at
                    .map(|t| t.elapsed() > Duration::from_secs(10))
                    .unwrap_or(true)
            {
                match self.store.save() {
                    Ok(()) => {
                        self.dirty = false;
                        self.dirty_since = None;
                        self.save_retry_at = None;
                        self.toast_info("Auto-saved.");
                    }
                    Err(e) => {
                        self.toast_error(format!("Failed to auto-save: {e}"));
                        self.save_retry_at = Some(Instant::now());
                    }
                }
            }
        } else {
            self.dirty_since = None;
        }

        // ---- toast expiry ------------------------------------------------------
        self.toasts
            .retain(|t| t.born.elapsed().as_secs_f32() < w::TOAST_LIFE_SECS);

        // ---- keyboard shortcuts (global: harmless everywhere) --------------------
        if self.modal.is_none() {
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
                self.save_store();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && self.chat.streaming {
                self.chat.stop();
            }
        }

        // ---- header -------------------------------------------------------------
        egui::Panel::top("header")
            .frame(
                Frame::NONE
                    .fill(theme::BG_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SOFT))
                    .inner_margin(Margin::symmetric(16, 10)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                    w::hex_flower(ui.painter(), logo_rect);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("BASALT STUDIO")
                            .size(16.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                            .size(10.5)
                            .color(theme::TEXT_MUTED),
                    );
                    ui.add_space(8.0);
                    w::badge(
                        ui,
                        &self.store.active_config.model_filename(),
                        theme::BG_CARD_ALT,
                        theme::TEXT_SECONDARY,
                    );
                    w::badge(
                        ui,
                        &format!(
                            "ctx {}",
                            format_context_short(self.store.active_config.max_context)
                        ),
                        theme::BG_CARD_ALT,
                        theme::TEXT_SECONDARY,
                    );
                    w::badge(
                        ui,
                        &format!("kv {}", self.store.active_config.kv),
                        theme::BG_CARD_ALT,
                        theme::TEXT_SECONDARY,
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let running = self.pm.is_busy();
                        let stopping = self.pm.is_stopping();
                        let btn_text = if running || stopping {
                            format!("{}  STOP SERVER", egui_phosphor::regular::STOP)
                        } else {
                            format!("{}  START SERVER", egui_phosphor::regular::PLAY)
                        };
                        let btn_color = if running || stopping {
                            theme::RED
                        } else {
                            theme::ACCENT
                        };
                        let btn = egui::Button::new(
                            RichText::new(btn_text)
                                .size(12.5)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(btn_color)
                        .corner_radius(CornerRadius::same(7))
                        .min_size(Vec2::new(150.0, 30.0));
                        if ui.add_enabled(!stopping, btn).clicked() {
                            if running {
                                self.request_stop();
                            } else {
                                self.start_server();
                            }
                        }

                        // restart
                        let restart_resp = w::icon_button(
                            ui,
                            egui_phosphor::regular::ARROW_CLOCKWISE,
                            "Restart server (stop + start)",
                        );
                        // Also starts a stopped server — pm.restart handles both;
                        // the old `&& running` gate left the button silently dead.
                        if restart_resp.clicked() {
                            self.restart_server();
                        }

                        // open web UI if configured
                        let cfg = self.store.active_config.clone();
                        if !cfg.web_port.trim().is_empty() {
                            let host =
                                if cfg.web_host.trim().is_empty() || cfg.web_host == "0.0.0.0" {
                                    "127.0.0.1"
                                } else {
                                    cfg.web_host.trim()
                                };
                            let url = format!("http://{}:{}", host, cfg.web_port.trim());
                            if w::icon_button(ui, egui_phosphor::regular::GLOBE, "Open web UI")
                                .clicked()
                            {
                                runner::open_url(&url);
                            }
                        }

                        if w::icon_button(ui, egui_phosphor::regular::COPY, "Copy API URL")
                            .clicked()
                        {
                            ui.ctx().copy_text(cfg.local_url());
                            self.toast("API URL copied.");
                        }

                        status_pill(ui, &self.pm);
                    });
                });
            });

        // ---- bottom command bar ---------------------------------------------------
        egui::Panel::bottom("cmd_bar")
            .frame(
                Frame::NONE
                    .fill(theme::BG_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SOFT))
                    .inner_margin(Margin::symmetric(14, 8)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("CMD:")
                            .size(11.0)
                            .strong()
                            .color(theme::TEXT_MUTED),
                    );
                    let preview = self.store.active_config.build_command_preview();
                    let max_chars = 130;
                    let short: String = preview.chars().take(max_chars).collect();
                    let short = if preview.chars().count() > max_chars {
                        format!("{short}…")
                    } else {
                        short
                    };
                    ui.label(
                        RichText::new(short)
                            .monospace()
                            .size(11.0)
                            .color(theme::TEXT_SECONDARY),
                    )
                    .on_hover_text(&preview);

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let save_btn = egui::Button::new(
                            RichText::new(format!(
                                "{}  Save Config{}",
                                egui_phosphor::regular::FLOPPY_DISK,
                                if self.dirty { " •" } else { "" }
                            ))
                            .size(12.0)
                            .color(if self.dirty {
                                Color32::WHITE
                            } else {
                                theme::TEXT_PRIMARY
                            }),
                        )
                        .fill(if self.dirty {
                            theme::ACCENT
                        } else {
                            theme::BG_CARD_ALT
                        })
                        .corner_radius(CornerRadius::same(7));
                        if ui.add(save_btn).clicked() {
                            self.save_store();
                        }
                        if w::icon_button(ui, egui_phosphor::regular::COPY, "Copy full command")
                            .clicked()
                        {
                            ui.ctx().copy_text(preview.clone());
                            self.toast("Command copied to clipboard.");
                        }
                    });
                });
            });

        // ---- sidebar ----------------------------------------------------------------
        egui::Panel::left("sidebar")
            .resizable(false)
            .exact_size(208.0)
            .frame(
                Frame::NONE
                    .fill(theme::BG_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SOFT))
                    .inner_margin(Margin::symmetric(10, 12)),
            )
            .show(ui, |ui| {
                // Number-tab shortcuts fire only when no widget holds focus, so
                // typing in a text field never jumps tabs.
                if self.modal.is_none() && ui.memory(|m| m.focused()).is_none() {
                    let num_tab = ui.ctx().input(|i| {
                        if i.key_pressed(egui::Key::Num1) {
                            Some(Tab::Dashboard)
                        } else if i.key_pressed(egui::Key::Num2) {
                            Some(Tab::Chat)
                        } else if i.key_pressed(egui::Key::Num3) {
                            Some(Tab::Models)
                        } else if i.key_pressed(egui::Key::Num4) {
                            Some(Tab::Logs)
                        } else if i.key_pressed(egui::Key::Num5) {
                            Some(Tab::ContextKv)
                        } else if i.key_pressed(egui::Key::Num6) {
                            Some(Tab::DraftingPerf)
                        } else if i.key_pressed(egui::Key::Num7) {
                            Some(Tab::MemoryCache)
                        } else if i.key_pressed(egui::Key::Num8) {
                            Some(Tab::Sampling)
                        } else if i.key_pressed(egui::Key::Num9) {
                            Some(Tab::GpuExtra)
                        } else if i.key_pressed(egui::Key::Num0) {
                            Some(Tab::ServerApi)
                        } else {
                            None
                        }
                    });
                    if let Some(t) = num_tab {
                        self.tab = t;
                    }
                }
                ui.label(
                    RichText::new("CONTROL")
                        .size(10.5)
                        .strong()
                        .color(theme::TEXT_MUTED),
                );
                ui.add_space(4.0);
                w::nav_item(
                    ui,
                    &mut self.tab,
                    Tab::Dashboard,
                    egui_phosphor::regular::GAUGE,
                    "Dashboard",
                );
                w::nav_item(
                    ui,
                    &mut self.tab,
                    Tab::Chat,
                    egui_phosphor::regular::CHAT_TEXT,
                    "Chat",
                );
                w::nav_item(
                    ui,
                    &mut self.tab,
                    Tab::Models,
                    egui_phosphor::regular::CUBE,
                    "Models (.basalt)",
                );
                w::nav_item(
                    ui,
                    &mut self.tab,
                    Tab::Logs,
                    egui_phosphor::regular::TERMINAL_WINDOW,
                    &format!("Console Logs ({})", self.logs.len()),
                );

                ui.add_space(12.0);
                ui.label(
                    RichText::new("ENGINE")
                        .size(10.5)
                        .strong()
                        .color(theme::TEXT_MUTED),
                );
                ui.add_space(4.0);
                w::nav_item(
                    ui,
                    &mut self.tab,
                    Tab::ContextKv,
                    egui_phosphor::regular::ARROWS_OUT,
                    "Context & KV Cache",
                );
                w::nav_item(
                    ui,
                    &mut self.tab,
                    Tab::DraftingPerf,
                    egui_phosphor::regular::LIGHTNING,
                    "Drafting & Prefill",
                );
                w::nav_item(
                    ui,
                    &mut self.tab,
                    Tab::MemoryCache,
                    egui_phosphor::regular::DATABASE,
                    "Memory & Experts",
                );
                w::nav_item(
                    ui,
                    &mut self.tab,
                    Tab::Sampling,
                    egui_phosphor::regular::SLIDERS_HORIZONTAL,
                    "Sampling & Thinking",
                );
                w::nav_item(
                    ui,
                    &mut self.tab,
                    Tab::GpuExtra,
                    egui_phosphor::regular::CPU,
                    "GPUs & Advanced",
                );

                ui.add_space(12.0);
                ui.label(
                    RichText::new("SERVER")
                        .size(10.5)
                        .strong()
                        .color(theme::TEXT_MUTED),
                );
                ui.add_space(4.0);
                w::nav_item(
                    ui,
                    &mut self.tab,
                    Tab::ServerApi,
                    egui_phosphor::regular::GLOBE,
                    "Server & API",
                );
                w::nav_item(
                    ui,
                    &mut self.tab,
                    Tab::Profiles,
                    egui_phosphor::regular::BOOKMARK_SIMPLE,
                    "Presets & Export",
                );

                ui.add_space(12.0);
                ui.label(
                    RichText::new("SYSTEM")
                        .size(10.5)
                        .strong()
                        .color(theme::TEXT_MUTED),
                );
                ui.add_space(4.0);
                w::nav_item(
                    ui,
                    &mut self.tab,
                    Tab::System,
                    egui_phosphor::regular::PULSE,
                    "System Monitor",
                );
                w::nav_item(
                    ui,
                    &mut self.tab,
                    Tab::Settings,
                    egui_phosphor::regular::GEAR,
                    "Settings",
                );

                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Rust Native • Zero WebView")
                            .size(10.0)
                            .color(theme::TEXT_MUTED),
                    );
                    if let Some(up) = self.pm.uptime() {
                        ui.label(
                            RichText::new(format!("up {}", hardware::format_uptime(up)))
                                .size(10.5)
                                .monospace()
                                .color(theme::TEXT_SECONDARY),
                        );
                    }
                    if let Some(pid) = self.pm.pid {
                        ui.label(
                            RichText::new(format!("PID: {pid}"))
                                .size(10.5)
                                .monospace()
                                .color(theme::GREEN),
                        );
                    }
                });
            });

        // ---- central content ----------------------------------------------------------
        egui::CentralPanel::default()
            .frame(Frame::NONE.inner_margin(Margin::same(18)))
            .show(ui, |ui| {
                w::topo_backdrop(ui, &self.topo_tex);
                match self.tab {
                    Tab::Chat => self.ui_chat(ui),
                    Tab::Logs => self.ui_logs(ui),
                    _ => {
                        ScrollArea::vertical()
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                match self.tab {
                                    Tab::Dashboard => self.ui_dashboard(ui),
                                    Tab::Models => self.ui_models(ui),
                                    Tab::ContextKv => self.ui_context_kv(ui),
                                    Tab::DraftingPerf => self.ui_drafting_perf(ui),
                                    Tab::MemoryCache => self.ui_memory_cache(ui),
                                    Tab::ServerApi => self.ui_server_api(ui),
                                    Tab::Sampling => self.ui_sampling(ui),
                                    Tab::GpuExtra => self.ui_gpu_extra(ui),
                                    Tab::Profiles => self.ui_profiles(ui),
                                    Tab::System => self.ui_system(ui),
                                    Tab::Settings => self.ui_app_settings(ui),
                                    Tab::Chat | Tab::Logs => unreachable!(),
                                }
                            });
                    }
                }
            });

        // ---- modal --------------------------------------------------------------------
        if let Some(action) = self.modal.clone() {
            let body = self.modal_body(&action);
            match w::render_confirm(&ctx, &action, &body) {
                ConfirmResult::Confirmed => {
                    self.modal = None;
                    self.run_confirm(&action);
                }
                ConfirmResult::Cancelled => self.modal = None,
                ConfirmResult::Open => {}
            }
        }

        // ---- toasts ----------------------------------------------------------------------
        w::render_toasts(&ctx, &self.toasts);

        // ---- repaint policy ----------------------------------------------------------------
        let animating = self.chat.streaming
            || self.modal.is_some()
            || matches!(
                self.pm.state,
                ServerState::Running
                    | ServerState::Starting
                    | ServerState::SyncingPython
                    | ServerState::Stopping
            )
            || !self.toasts.is_empty();
        ctx.request_repaint_after(Duration::from_millis(if animating { 100 } else { 400 }));
    }
}

/// Header status pill with a pulsing dot while transitional.
fn status_pill(ui: &mut egui::Ui, pm: &ProcessManager) {
    let (label, color, pulse) = match &pm.state {
        ServerState::Stopped => ("Stopped", theme::TEXT_MUTED, false),
        ServerState::SyncingPython => ("Syncing uv…", theme::AMBER, true),
        ServerState::Starting => ("Starting…", theme::AMBER, true),
        ServerState::Running if !pm.health_loaded => ("Loading model…", theme::AMBER, true),
        ServerState::Running => ("Running", theme::GREEN, false),
        ServerState::Stopping => ("Stopping…", theme::TEXT_MUTED, true),
        ServerState::Error(_) => ("Error", theme::RED, false),
    };
    let resp = Frame::NONE
        .fill(color.gamma_multiply(0.12))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(99))
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                let t = ui.ctx().input(|i| i.time);
                let r = if pulse {
                    3.2 + 1.4 * ((t * 4.0).sin().abs() as f32)
                } else {
                    3.6
                };
                ui.painter().circle_filled(rect.center(), r, color);
                ui.label(RichText::new(label).size(11.5).strong().color(color));
                if let Some(up) = pm.uptime() {
                    ui.label(
                        RichText::new(hardware::format_uptime(up))
                            .size(11.0)
                            .monospace()
                            .color(theme::TEXT_MUTED),
                    );
                }
            });
        })
        .response;
    if let ServerState::Error(msg) = &pm.state {
        resp.on_hover_text(msg);
    }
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
            .with_inner_size([1220.0, 780.0])
            .with_min_inner_size([980.0, 640.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Basalt Studio",
        options,
        Box::new(|cc| Ok(Box::new(BasaltStudioApp::new(cc)))),
    )
}

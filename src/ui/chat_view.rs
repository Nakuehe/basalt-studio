//! Chat playground tab — streams against the local OpenAI-compatible server,
//! mirroring basalt-desktop's chat: streaming replies, folded thinking,
//! edit & resend, regenerate, stop with Escape, image attachments.

use crate::chat_client::{self, ApiMessage, ChatCancel, ChatEvent, ChatRequest, Usage};
use crate::config::BasaltConfig;
use crate::runner::ServerState;
use crate::ui::widgets::{self as w, card};
use crate::{theme, BasaltStudioApp};
use egui::text::LayoutJob;
use egui::{
    Align, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText, ScrollArea, Stroke, Vec2,
};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
    pub reasoning: String,
    /// data URLs for attached images (user messages)
    pub images: Vec<String>,
    pub image_names: Vec<String>,
    pub failed: bool,
    pub thinking_open: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ChatStats {
    pub elapsed_secs: f32,
    pub tok_per_sec: f32,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub deltas: u64,
}

pub struct ChatState {
    pub messages: Vec<ChatMessage>,
    pub input: String,
    pub streaming: bool,
    /// Set while a reply is streaming; cancelling also shuts down the worker's
    /// HTTP agent so a read blocked on the socket returns at once.
    pub cancel: Option<ChatCancel>,
    pub rx: Option<Receiver<ChatEvent>>,
    pub models_rx: Option<Receiver<ChatEvent>>,
    pub started: Option<Instant>,
    pub stats: ChatStats,
    pub models: Vec<String>,
    pub models_error: Option<String>,
    pub models_loading: bool,
    /// Run id for which an automatic model-list fetch was already attempted.
    pub models_auto_run: u64,
    /// Last engine run id seen; a new run re-arms the automatic fetch.
    pub models_seen_run: u64,
    /// Model path the current `models` list and selection belong to.
    pub models_model_path: String,
    pub selected_model: String,
    pub system_prompt: String,
    pub temperature: String,
    pub max_tokens: String,
    pub show_settings: bool,
    pub show_thinking: bool,
    pub pending_images: Vec<(String, String)>, // (file name, data url)
    pub follow: bool,
    /// Parsed inline-markdown layout jobs, keyed by style and line text.
    md_cache: MarkdownCache,
}

impl Default for ChatState {
    fn default() -> Self {
        Self {
            messages: Vec::new(),
            input: String::new(),
            streaming: false,
            cancel: None,
            rx: None,
            models_rx: None,
            started: None,
            stats: ChatStats::default(),
            models: Vec::new(),
            models_error: None,
            models_loading: false,
            models_auto_run: 0,
            models_seen_run: 0,
            models_model_path: String::new(),
            selected_model: String::new(),
            system_prompt: String::new(),
            temperature: String::new(),
            max_tokens: String::new(),
            show_settings: false,
            show_thinking: true,
            pending_images: Vec::new(),
            follow: true,
            md_cache: MarkdownCache::default(),
        }
    }
}

impl ChatState {
    pub fn effective_model(&self, cfg: &BasaltConfig) -> String {
        if !self.selected_model.trim().is_empty() {
            return self.selected_model.trim().to_string();
        }
        if !cfg.alias.trim().is_empty() {
            return cfg.alias.trim().to_string();
        }
        // fall back to the model file stem — basalt usually serves under that id
        std::path::Path::new(cfg.model_path.trim())
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("basalt")
            .to_string()
    }

    /// Keep model-list state in sync with the engine lifecycle:
    /// - a different model file drops the cached list and selection;
    /// - a new engine run re-arms the one-shot automatic fetch and clears a
    ///   previous error (so a failed/slow run gets retried on restart, and a
    ///   changed alias is picked up even though the list was cached).
    pub fn sync_engine(&mut self, run_id: u64, model_path: &str) {
        let path = model_path.trim();
        if path != self.models_model_path {
            self.models_model_path = path.to_string();
            self.reset_models();
            self.models_seen_run = run_id;
        }
        if run_id != self.models_seen_run {
            self.models_seen_run = run_id;
            self.models_auto_run = 0;
            self.models_error = None;
        }
    }

    /// Drop the cached `/v1/models` list and the selected model id. A model id
    /// served by the previous model file must never be sent to the new one.
    pub fn reset_models(&mut self) {
        self.models.clear();
        self.selected_model.clear();
        self.models_error = None;
        self.models_loading = false;
        self.models_rx = None;
        self.models_auto_run = 0;
    }

    /// True while the engine is Running and the list should be fetched once
    /// for this run. Never re-fires after an error or an empty answer until
    /// the run or model changes (or the user hits Refresh). A list cached from
    /// a previous run is refreshed in the background; `poll` keeps the current
    /// selection when the server still offers it.
    pub fn wants_auto_models(&self, running: bool, run_id: u64) -> bool {
        running
            && !self.models_loading
            && self.models_error.is_none()
            && self.models_auto_run != run_id
    }

    pub fn request_models(&mut self, cfg: &BasaltConfig) {
        if self.models_loading {
            return;
        }
        self.models_loading = true;
        self.models_error = None;
        let (tx, rx) = channel();
        self.models_rx = Some(rx);
        let cfg = cfg.clone();
        std::thread::spawn(move || {
            chat_client::fetch_models(&cfg.local_url(), &cfg.effective_api_key(), tx);
        });
    }

    pub fn send(&mut self, cfg: &BasaltConfig) -> Result<(), String> {
        if self.streaming {
            return Err("Already streaming".into());
        }
        let text = self.input.trim().to_string();
        if text.is_empty() && self.pending_images.is_empty() {
            return Err("Nothing to send".into());
        }
        let images: Vec<String> = self.pending_images.iter().map(|(_, d)| d.clone()).collect();
        let names: Vec<String> = self.pending_images.iter().map(|(n, _)| n.clone()).collect();
        self.pending_images.clear();
        self.messages.push(ChatMessage {
            role: Role::User,
            content: text,
            reasoning: String::new(),
            images,
            image_names: names,
            failed: false,
            thinking_open: false,
        });
        self.input.clear();
        self.begin_stream(cfg);
        Ok(())
    }

    pub fn regenerate(&mut self, cfg: &BasaltConfig) {
        if self.streaming {
            return;
        }
        // drop the trailing assistant reply, then stream again over the same history
        while matches!(self.messages.last(), Some(m) if m.role == Role::Assistant) {
            self.messages.pop();
        }
        if self.messages.is_empty() {
            return;
        }
        self.begin_stream(cfg);
    }

    /// Drop the whole conversation and the parsed-markdown cache behind it.
    /// Callers stop any in-flight reply first.
    pub fn clear_history(&mut self) {
        self.messages.clear();
        self.md_cache = MarkdownCache::default();
    }

    /// Truncate from `idx` (a user message) and put its text and attached
    /// images back in the composer so resending keeps the attachments.
    pub fn edit_and_resend(&mut self, idx: usize) {
        if self.streaming {
            return;
        }
        if idx >= self.messages.len() {
            return;
        }
        let text = self.messages[idx].content.clone();
        let restored: Vec<(String, String)> = self.messages[idx]
            .image_names
            .iter()
            .cloned()
            .zip(self.messages[idx].images.iter().cloned())
            .collect();
        self.messages.truncate(idx);
        self.input = text;
        self.pending_images.extend(restored);
    }

    fn begin_stream(&mut self, cfg: &BasaltConfig) {
        let api_msgs: Vec<ApiMessage> = self
            .messages
            .iter()
            .map(|m| ApiMessage {
                role: match m.role {
                    Role::User => "user",
                    Role::Assistant => "assistant",
                }
                .to_string(),
                text: m.content.clone(),
                images: m.images.clone(),
            })
            .collect();
        let req = ChatRequest {
            base_url: cfg.local_url(),
            api_key: cfg.effective_api_key(),
            model: self.effective_model(cfg),
            system: self.system_prompt.clone(),
            messages: api_msgs,
            temperature: self.temperature.trim().parse().ok(),
            max_tokens: self.max_tokens.trim().parse().ok(),
        };
        self.messages.push(ChatMessage {
            role: Role::Assistant,
            content: String::new(),
            reasoning: String::new(),
            images: Vec::new(),
            image_names: Vec::new(),
            failed: false,
            thinking_open: false,
        });
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.cancel = Some(chat_client::spawn_chat(req, tx));
        self.streaming = true;
        self.started = Some(Instant::now());
        self.stats = ChatStats::default();
    }

    pub fn stop(&mut self) {
        // Cancel flags the worker *and* shuts down its HTTP agent, waking a
        // read blocked on the socket (e.g. during a long prefill) so the
        // connection closes right away. The UI recovers immediately either
        // way: the receiver is dropped, so late events are discarded instead
        // of landing in a newer reply.
        if let Some(cancel) = self.cancel.take() {
            cancel.cancel();
        }
        self.rx = None;
        self.streaming = false;
    }

    /// Poll stream + model-list events.
    pub fn poll(&mut self) {
        if let Some(rx) = self.models_rx.take() {
            let rx = rx;
            loop {
                match rx.try_recv() {
                    Ok(ChatEvent::Models(names)) => {
                        self.models_loading = false;
                        if !names.is_empty()
                            && !names.iter().any(|n| n == self.selected_model.trim())
                        {
                            // Also replaces a stale selection left over from a
                            // previous model / server run.
                            self.selected_model = names[0].clone();
                        }
                        self.models = names;
                    }
                    Ok(ChatEvent::ModelsError(e)) => {
                        self.models_loading = false;
                        self.models_error = Some(e);
                    }
                    Ok(_) => {}
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        self.models_rx = Some(rx);
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.models_loading = false;
                        break;
                    }
                }
            }
        }

        if let Some(rx) = self.rx.take() {
            let rx = rx;
            let mut keep = true;
            loop {
                match rx.try_recv() {
                    Ok(ev) => match ev {
                        ChatEvent::Delta { content, reasoning } => {
                            if !content.is_empty() {
                                self.stats.deltas += 1;
                            }
                            if let Some(last) = self.messages.last_mut() {
                                if last.role == Role::Assistant {
                                    last.content.push_str(&content);
                                    last.reasoning.push_str(&reasoning);
                                }
                            }
                        }
                        ChatEvent::Done { usage } => {
                            self.streaming = false;
                            keep = false;
                            if let Some(u) = usage {
                                self.apply_usage(u);
                            } else {
                                self.finish_stats();
                            }
                        }
                        ChatEvent::Error(msg) => {
                            self.streaming = false;
                            keep = false;
                            self.finish_stats();
                            if let Some(last) = self.messages.last_mut() {
                                if last.role == Role::Assistant {
                                    if last.content.is_empty() {
                                        last.content = msg;
                                    } else {
                                        last.content
                                            .push_str(&format!("\n\n[stream error] {}", msg));
                                    }
                                    last.failed = true;
                                }
                            }
                        }
                        _ => {}
                    },
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        // The worker vanished without sending Done/Error (server
                        // crashed, connection dropped, thread panicked). Never
                        // leave an empty assistant bubble that looks successful.
                        self.streaming = false;
                        keep = false;
                        self.finish_stats();
                        if let Some(last) = self.messages.last_mut() {
                            if last.role == Role::Assistant {
                                if last.content.is_empty() {
                                    last.content = "The stream ended unexpectedly (the server closed the connection).".into();
                                } else {
                                    last.content.push_str(
                                        "\n\n[stream error] connection closed unexpectedly",
                                    );
                                }
                                last.failed = true;
                            }
                        }
                        break;
                    }
                }
            }
            if keep && self.streaming {
                self.rx = Some(rx);
            } else {
                // Done / Error / disconnected: release the cancel handle too.
                self.cancel = None;
            }
        }
    }

    fn apply_usage(&mut self, u: Usage) {
        self.stats.prompt_tokens = u.prompt_tokens;
        self.stats.completion_tokens = u.completion_tokens;
        let elapsed = self
            .started
            .map(|t| t.elapsed().as_secs_f32())
            .unwrap_or(0.0);
        self.stats.elapsed_secs = elapsed;
        if elapsed > 0.05 && u.completion_tokens > 0 {
            self.stats.tok_per_sec = u.completion_tokens as f32 / elapsed;
        } else {
            self.finish_stats();
        }
    }

    fn finish_stats(&mut self) {
        let elapsed = self
            .started
            .map(|t| t.elapsed().as_secs_f32())
            .unwrap_or(0.0);
        self.stats.elapsed_secs = elapsed;
        if self.stats.tok_per_sec <= 0.0 && elapsed > 0.05 {
            self.stats.tok_per_sec = self.stats.deltas as f32 / elapsed;
        }
    }

    pub fn export_markdown(&self) -> String {
        let mut out = String::from("# Basalt Studio — Chat export\n\n");
        for m in &self.messages {
            let who = match m.role {
                Role::User => "User",
                Role::Assistant => "Assistant",
            };
            out.push_str(&format!("## {}\n\n{}\n\n", who, m.content));
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

impl BasaltStudioApp {
    pub(crate) fn ui_chat(&mut self, ui: &mut egui::Ui) {
        let cfg = self.store.active_config.clone();
        let server_state = self.pm.state.clone();
        let run_id = self.pm.current_run();
        self.chat.sync_engine(run_id, &cfg.model_path);

        // header row: title + model picker + actions
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(egui_phosphor::regular::CHAT_TEXT)
                    .size(20.0)
                    .color(theme::ACCENT),
            );
            ui.label(
                RichText::new("Chat")
                    .size(20.0)
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.add_space(8.0);
            match &server_state {
                ServerState::Running => {
                    if self.pm.health_loaded {
                        w::badge(ui, "READY", theme::GREEN.gamma_multiply(0.18), theme::GREEN);
                    } else {
                        w::badge(
                            ui,
                            "LOADING MODEL",
                            theme::AMBER.gamma_multiply(0.18),
                            theme::AMBER,
                        );
                    }
                }
                ServerState::Starting | ServerState::SyncingPython => {
                    w::badge(
                        ui,
                        "STARTING",
                        theme::AMBER.gamma_multiply(0.18),
                        theme::AMBER,
                    );
                }
                ServerState::Stopping => {
                    w::badge(
                        ui,
                        "STOPPING",
                        theme::TEXT_MUTED.gamma_multiply(0.2),
                        theme::TEXT_MUTED,
                    );
                }
                ServerState::Error(_) => {
                    w::badge(ui, "ERROR", theme::RED.gamma_multiply(0.18), theme::RED);
                }
                ServerState::Stopped => {
                    w::badge(
                        ui,
                        "STOPPED",
                        theme::TEXT_MUTED.gamma_multiply(0.2),
                        theme::TEXT_MUTED,
                    );
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if w::icon_button(ui, egui_phosphor::regular::GEAR_SIX, "Chat settings").clicked() {
                    self.chat.show_settings = !self.chat.show_settings;
                }
                if w::icon_button(
                    ui,
                    egui_phosphor::regular::ARROW_CLOCKWISE,
                    "Refresh model list",
                )
                .clicked()
                {
                    // A manual refresh counts as this run's fetch: an empty
                    // answer must not immediately re-trigger the auto-fetch.
                    self.chat.models_auto_run = run_id;
                    self.chat.request_models(&cfg);
                }
                if w::icon_button(
                    ui,
                    egui_phosphor::regular::FILE_MD,
                    "Export chat as Markdown",
                )
                .clicked()
                {
                    self.export_chat();
                }
                if w::icon_button(ui, egui_phosphor::regular::BROOM, "Clear conversation").clicked()
                    && !self.chat.messages.is_empty()
                {
                    self.modal = Some(w::ConfirmAction::ClearChat);
                }
            });
        });
        ui.add_space(4.0);

        // model row
        ui.horizontal(|ui| {
            ui.label(RichText::new("Model").size(12.0).color(theme::TEXT_MUTED));
            let models = self.chat.models.clone();
            let mut sel = self.chat.selected_model.clone();
            let combo_label = if sel.is_empty() {
                format!("{} (auto)", self.chat.effective_model(&cfg))
            } else {
                sel.clone()
            };
            egui::ComboBox::from_id_salt("chat_model")
                .selected_text(combo_label)
                .width(260.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut sel, String::new(), "(auto — server default)");
                    for m in &models {
                        ui.selectable_value(&mut sel, m.clone(), m);
                    }
                });
            if sel != self.chat.selected_model {
                self.chat.selected_model = sel;
            }
            if self.chat.models_loading {
                ui.spinner();
            }
            if self
                .chat
                .wants_auto_models(matches!(server_state, ServerState::Running), run_id)
            {
                // Lazily fetch the model list once per engine run. A failed or
                // empty answer is not retried automatically (the old code
                // re-fired /v1/models every frame, hammering the server).
                self.chat.models_auto_run = run_id;
                self.chat.request_models(&cfg);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.chat.streaming {
                    let tok_s = self.chat.stats.deltas as f32
                        / self
                            .chat
                            .started
                            .map(|t| t.elapsed().as_secs_f32())
                            .unwrap_or(1.0)
                            .max(0.1);
                    ui.label(
                        RichText::new(format!("Streaming… {:.0} tok/s", tok_s))
                            .size(11.5)
                            .monospace()
                            .color(theme::ACCENT_HOVER),
                    );
                } else if self.chat.stats.completion_tokens > 0 || self.chat.stats.deltas > 0 {
                    let s = &self.chat;
                    ui.label(
                        RichText::new(format!(
                            "{:.1} tok/s • {} out • {} in • {:.1}s",
                            s.stats.tok_per_sec,
                            if s.stats.completion_tokens > 0 {
                                s.stats.completion_tokens
                            } else {
                                s.stats.deltas
                            },
                            s.stats.prompt_tokens,
                            s.stats.elapsed_secs
                        ))
                        .size(11.0)
                        .monospace()
                        .color(theme::TEXT_MUTED),
                    );
                }
            });
        });
        // Own line: an in-row error label would push the stats group off the right edge.
        if let Some(err) = &self.chat.models_error {
            ui.add(
                egui::Label::new(RichText::new(err.as_str()).size(11.0).color(theme::RED))
                    .truncate(),
            )
            .on_hover_text(err.as_str());
        }
        ui.add_space(8.0);

        // settings panel
        if self.chat.show_settings {
            card(
                ui,
                "Generation Settings",
                Some("Applied per chat request; empty = server default"),
                |ui| {
                    w::kv_row(ui, "System Prompt", "Prepended to every request", |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.chat.system_prompt)
                                .desired_width(f32::INFINITY)
                                .desired_rows(2)
                                .hint_text("You are a helpful assistant."),
                        );
                    });
                    w::kv_row(ui, "Temperature", "e.g. 0.7", |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.chat.temperature)
                                .hint_text("default")
                                .desired_width(90.0),
                        );
                    });
                    w::kv_row(ui, "Max Tokens", "Response cap", |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.chat.max_tokens)
                                .hint_text("default")
                                .desired_width(110.0),
                        );
                    });
                    w::kv_row(
                        ui,
                        "Show Thinking",
                        "Fold reasoning_content into a toggle",
                        |ui| {
                            ui.checkbox(&mut self.chat.show_thinking, "Display reasoning blocks");
                        },
                    );
                },
            );
        }

        if !matches!(server_state, ServerState::Running) && self.chat.messages.is_empty() {
            // empty-state hint (basalt-desktop shows first-run guidance too)
            card(ui, "Chat Playground", None, |ui| {
                ui.label(
                    RichText::new(
                        "Start the server, then talk to your model here — streaming replies, folded thinking, image attachments (needs Vision enabled), regenerate and edit & resend.",
                    )
                    .size(12.5)
                    .color(theme::TEXT_MUTED),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let start = egui::Button::new(
                        RichText::new(format!("{}  START SERVER", egui_phosphor::regular::PLAY))
                            .size(12.5)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(theme::ACCENT)
                    .corner_radius(CornerRadius::same(7))
                    .min_size(Vec2::new(160.0, 30.0));
                    if ui.add(start).clicked() {
                        self.start_server();
                    }
                    if ui
                        .button(format!(
                            "{}  Server & API settings",
                            egui_phosphor::regular::GLOBE
                        ))
                        .clicked()
                    {
                        self.tab = crate::Tab::ServerApi;
                    }
                });
            });
        }

        // ---- messages ----
        let composer_reserve = 120.0;
        let available = (ui.available_height() - composer_reserve).max(140.0);
        // `follow` is the single source of truth for sticking to the tail.
        // Scrolling up pauses it (also while a reply is streaming); scrolling
        // back to the bottom resumes it.
        let scroll_out = ScrollArea::vertical()
            .max_height(available)
            .stick_to_bottom(self.chat.follow)
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if self.chat.messages.is_empty() {
                    ui.add_space(24.0);
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new("Send a message to begin")
                                .size(13.0)
                                .color(theme::TEXT_MUTED),
                        );
                    });
                }
                // Borrow the messages in place: cloning every message (with its
                // whole answer text and base64 images) each frame was O(chat
                // size) per frame. One-shot actions are applied after the loop.
                // Parsed inline-markdown jobs are cached per line; only the
                // in-flight reply (whose tail changes every delta) bypasses it.
                let n = self.chat.messages.len();
                let show_thinking = self.chat.show_thinking;
                let streaming = self.chat.streaming;
                let mut action: Option<ChatMsgAction> = None;
                for i in 0..n {
                    let is_last = i + 1 == n;
                    render_chat_message(
                        ui,
                        &self.chat.messages[i],
                        i,
                        is_last,
                        show_thinking,
                        streaming,
                        !(is_last && streaming),
                        &mut self.chat.md_cache,
                        &mut action,
                    );
                    ui.add_space(8.0);
                }
                action
            });
        // keep following the tail while the view is scrolled to the bottom
        let at_bottom = scroll_out.state.clamped_offset().y + scroll_out.inner_rect.height()
            >= scroll_out.content_size.y - 40.0;
        self.chat.follow = at_bottom;
        match scroll_out.inner {
            Some(ChatMsgAction::EditAndResend(idx)) => self.chat.edit_and_resend(idx),
            Some(ChatMsgAction::ToggleThinking(idx, open)) => {
                if let Some(m) = self.chat.messages.get_mut(idx) {
                    m.thinking_open = open;
                }
            }
            Some(ChatMsgAction::Regenerate) => {
                self.chat.regenerate(&cfg);
                self.chat.follow = true;
            }
            Some(ChatMsgAction::Copied) => self.toast("Reply copied."),
            None => {}
        }

        // ---- composer ----
        ui.add_space(4.0);
        if !self.chat.pending_images.is_empty() {
            ui.horizontal_wrapped(|ui| {
                let mut remove: Option<usize> = None;
                for (i, (name, _)) in self.chat.pending_images.iter().enumerate() {
                    Frame::NONE
                        .fill(theme::BG_CARD_ALT)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(Margin::symmetric(9, 5))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(egui_phosphor::regular::IMAGE)
                                    .size(12.0)
                                    .color(theme::BLUE),
                            );
                            ui.label(RichText::new(name).size(11.5).color(theme::TEXT_SECONDARY));
                            if w::icon_button(ui, egui_phosphor::regular::X, "Remove").clicked() {
                                remove = Some(i);
                            }
                        });
                }
                if let Some(i) = remove {
                    self.chat.pending_images.remove(i);
                }
            });
        }

        Frame::NONE
            .fill(theme::BG_CARD)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());

                // Enter-to-send: consume the key event before the TextEdit sees it
                let composer_id = egui::Id::unique("chat_composer");
                let focused = ui.memory(|m| m.focused()) == Some(composer_id);
                let mut send_now = false;
                if focused {
                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
                    if enter {
                        ui.input_mut(|i| {
                            i.events.retain(|e| {
                                !matches!(
                                    e,
                                    egui::Event::Key {
                                        key: egui::Key::Enter,
                                        pressed: true,
                                        ..
                                    }
                                )
                            })
                        });
                        send_now = true;
                    }
                }

                ui.horizontal(|ui| {
                    // attach image
                    if w::icon_button(
                        ui,
                        egui_phosphor::regular::PAPERCLIP,
                        "Attach image (Vision)",
                    )
                    .clicked()
                    {
                        self.attach_image();
                    }

                    let edit = egui::TextEdit::multiline(&mut self.chat.input)
                        .id(composer_id)
                        // Reserve the 40px action column + 8px spacing: an INFINITY-wide
                        // edit eats the whole row and pushes send/stop past the window edge.
                        .desired_width((ui.available_width() - 48.0).max(120.0))
                        .desired_rows(2)
                        .hint_text(
                            "Message your model…   (Enter sends • Shift+Enter newline • Esc stops)",
                        )
                        .frame(Frame::NONE);
                    ui.add(edit);

                    ui.vertical(|ui| {
                        if self.chat.streaming {
                            let stop_btn = egui::Button::new(
                                RichText::new(egui_phosphor::regular::STOP_CIRCLE)
                                    .size(18.0)
                                    .color(theme::RED),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE)
                            .min_size(Vec2::new(40.0, 36.0));
                            if ui.add(stop_btn).on_hover_text("Stop (Esc)").clicked() {
                                self.chat.stop();
                            }
                        } else {
                            let can_send = !self.chat.input.trim().is_empty()
                                || !self.chat.pending_images.is_empty();
                            let send_btn = egui::Button::new(
                                RichText::new(egui_phosphor::regular::PAPER_PLANE_TILT)
                                    .size(16.0)
                                    .color(Color32::WHITE),
                            )
                            .fill(if can_send {
                                theme::ACCENT
                            } else {
                                theme::RAISED
                            })
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(8))
                            .min_size(Vec2::new(40.0, 36.0));
                            let resp = ui.add_enabled(can_send, send_btn);
                            if resp.on_hover_text("Send").clicked() {
                                send_now = true;
                            }
                        }
                    });
                });

                if send_now && !self.chat.streaming {
                    if let Ok(()) = self.chat.send(&cfg) {
                        self.chat.follow = true
                    }
                }
            });
    }

    fn attach_image(&mut self) {
        let picked = rfd::FileDialog::new()
            .add_filter("Images", &["png", "jpg", "jpeg", "webp", "gif", "bmp"])
            .pick_file();
        if let Some(path) = picked {
            match chat_client::image_data_url(&path) {
                Ok(data) => {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "image".into());
                    self.chat.pending_images.push((name, data));
                    if self.store.active_config.vision.trim() == "off"
                        || self.store.active_config.vision.trim().is_empty()
                    {
                        self.toast_error(
                            "Vision is off — enable it in Server & API before sending images.",
                        );
                    }
                }
                Err(e) => self.toast_error(e),
            }
        }
    }

    fn export_chat(&mut self) {
        if self.chat.messages.is_empty() {
            self.toast_error("Nothing to export yet.");
            return;
        }
        let md = self.chat.export_markdown();
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("basalt_chat.md")
            .add_filter("Markdown", &["md"])
            .save_file()
        {
            match std::fs::write(&path, md) {
                Ok(()) => self.toast("Chat exported."),
                Err(e) => self.toast_error(format!("Export failed: {e}")),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Message rows
// ---------------------------------------------------------------------------

/// One-shot action emitted by a message row. Applied after the scroll area
/// closes, so rows can borrow `messages` in place instead of cloning them.
enum ChatMsgAction {
    EditAndResend(usize),
    ToggleThinking(usize, bool),
    Regenerate,
    Copied,
}

#[allow(clippy::too_many_arguments)]
fn render_chat_message(
    ui: &mut egui::Ui,
    msg: &ChatMessage,
    idx: usize,
    is_last: bool,
    show_thinking: bool,
    streaming: bool,
    cacheable: bool,
    md_cache: &mut MarkdownCache,
    action: &mut Option<ChatMsgAction>,
) {
    match msg.role {
        Role::User => {
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                let max_w = (ui.available_width() * 0.82).max(160.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(max_w, 0.0),
                    Layout::top_down(Align::Max),
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            // Edit & resend is disabled while a reply streams:
                            // `edit_and_resend` refuses mid-stream, and a dimmed
                            // button shows that instead of silently dropping clicks.
                            let edit_resp = ui
                                .add_enabled_ui(!streaming, |ui| {
                                    w::icon_button(
                                        ui,
                                        egui_phosphor::regular::PENCIL_SIMPLE,
                                        "Edit & resend",
                                    )
                                })
                                .inner
                                .on_disabled_hover_text("Stop the reply before editing");
                            if edit_resp.clicked() {
                                *action = Some(ChatMsgAction::EditAndResend(idx));
                            }
                            Frame::NONE
                                .fill(theme::ACCENT.gamma_multiply(0.13))
                                .stroke(Stroke::new(1.0_f32, theme::ACCENT.gamma_multiply(0.4)))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(12, 8))
                                .show(ui, |ui| {
                                    ui.set_max_width(max_w - 46.0);
                                    for name in &msg.image_names {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} {}",
                                                egui_phosphor::regular::IMAGE,
                                                name
                                            ))
                                            .size(11.0)
                                            .color(theme::BLUE),
                                        );
                                    }
                                    if !msg.content.is_empty() {
                                        render_markdown(ui, &msg.content, md_cache, cacheable);
                                    }
                                });
                        });
                    },
                );
            });
        }
        Role::Assistant => {
            let failed = msg.failed;
            Frame::NONE
                .fill(if failed {
                    theme::RED.gamma_multiply(0.07)
                } else {
                    theme::BG_CARD
                })
                .stroke(Stroke::new(
                    1.0_f32,
                    if failed {
                        theme::RED.gamma_multiply(0.5)
                    } else {
                        theme::BORDER_SOFT
                    },
                ))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(13, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());

                    // folded thinking block
                    if !msg.reasoning.is_empty() && show_thinking {
                        let mut open = msg.thinking_open || (is_last && streaming);
                        let header = if is_last && streaming {
                            "Thinking…"
                        } else {
                            "Thought process"
                        };
                        let header_resp = Frame::NONE
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(4, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    ui.label(
                                        RichText::new(if open {
                                            egui_phosphor::regular::CARET_DOWN
                                        } else {
                                            egui_phosphor::regular::CARET_RIGHT
                                        })
                                        .size(12.0)
                                        .color(theme::TEXT_MUTED),
                                    );
                                    ui.label(
                                        RichText::new(header)
                                            .size(11.5)
                                            .italics()
                                            .color(theme::TEXT_MUTED),
                                    );
                                });
                            })
                            .response
                            .interact(egui::Sense::click());
                        if header_resp.clicked() {
                            open = !open;
                        }
                        // While the last reply streams its reasoning is forced
                        // open; the state is persisted through the action.
                        if open != msg.thinking_open {
                            *action = Some(ChatMsgAction::ToggleThinking(idx, open));
                        }
                        if open {
                            Frame::NONE
                                .fill(theme::BG_INPUT)
                                .corner_radius(CornerRadius::same(7))
                                .inner_margin(Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        RichText::new(&msg.reasoning)
                                            .size(11.5)
                                            .italics()
                                            .color(theme::TEXT_MUTED),
                                    );
                                });
                            ui.add_space(6.0);
                        }
                    }

                    if msg.content.is_empty() && is_last && streaming {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                RichText::new("Waiting for the model…")
                                    .size(12.0)
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                    } else {
                        render_markdown(ui, &msg.content, md_cache, cacheable);
                    }

                    // footer tools on the last assistant message
                    if is_last && !streaming && !msg.content.is_empty() {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if w::icon_button(ui, egui_phosphor::regular::COPY, "Copy reply")
                                .clicked()
                            {
                                ui.ctx().copy_text(msg.content.clone());
                                *action = Some(ChatMsgAction::Copied);
                            }
                            if w::icon_button(
                                ui,
                                egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE,
                                "Regenerate",
                            )
                            .clicked()
                            {
                                *action = Some(ChatMsgAction::Regenerate);
                            }
                        });
                    }
                });
        }
    }
}

// ---------------------------------------------------------------------------
// Markdown-lite renderer (code fences, headings, bullets, inline bold/code)
// ---------------------------------------------------------------------------

/// Per-line cache of parsed inline-markdown layout jobs. Finished messages
/// never change, so parsing them again on every repaint was pure waste. The
/// cache is bounded; a streaming tail bypasses it (its last line changes on
/// every delta).
#[derive(Default)]
struct MarkdownCache {
    /// style -> (line text -> parsed job)
    buckets:
        std::collections::HashMap<InlineStyle, std::collections::HashMap<String, Arc<LayoutJob>>>,
    entries: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct InlineStyle {
    color: Color32,
    size_bits: u32,
    strong: bool,
}

impl MarkdownCache {
    const MAX_ENTRIES: usize = 4096;

    fn job(&mut self, text: &str, color: Color32, size: f32, strong: bool) -> Arc<LayoutJob> {
        let style = InlineStyle {
            color,
            size_bits: size.to_bits(),
            strong,
        };
        if let Some(job) = self.buckets.get(&style).and_then(|b| b.get(text)) {
            return Arc::clone(job);
        }
        if self.entries >= Self::MAX_ENTRIES {
            self.buckets.clear();
            self.entries = 0;
        }
        let job = Arc::new(inline_job(text, color, size, strong));
        self.buckets
            .entry(style)
            .or_default()
            .insert(text.to_owned(), Arc::clone(&job));
        self.entries += 1;
        job
    }
}

fn render_markdown(ui: &mut egui::Ui, text: &str, cache: &mut MarkdownCache, cacheable: bool) {
    // even chunks are prose, odd chunks are fenced code (first line = language)
    for (i, chunk) in text.split("```").enumerate() {
        if i % 2 == 1 {
            let mut lines = chunk.splitn(2, '\n');
            let lang = lines.next().unwrap_or("").trim().to_string();
            let code = lines.next().unwrap_or(chunk).trim_end_matches('\n');
            code_block(ui, code, &lang);
        } else if !chunk.trim().is_empty() {
            render_text_block(ui, chunk, cache, cacheable);
        }
    }
}

fn inline_label(
    ui: &mut egui::Ui,
    cache: &mut MarkdownCache,
    cacheable: bool,
    text: &str,
    color: Color32,
    size: f32,
    strong: bool,
) {
    let job = if cacheable {
        cache.job(text, color, size, strong)
    } else {
        Arc::new(inline_job(text, color, size, strong))
    };
    ui.add(egui::Label::new(job).wrap());
}

fn render_text_block(ui: &mut egui::Ui, text: &str, cache: &mut MarkdownCache, cacheable: bool) {
    for line in text.lines() {
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            ui.add_space(4.0);
            continue;
        }
        if let Some(h) = trimmed.strip_prefix("### ") {
            inline_label(ui, cache, cacheable, h, theme::TEXT_PRIMARY, 14.0, true);
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            inline_label(ui, cache, cacheable, h, theme::TEXT_PRIMARY, 15.0, true);
        } else if let Some(h) = trimmed.strip_prefix("# ") {
            inline_label(ui, cache, cacheable, h, theme::TEXT_PRIMARY, 16.5, true);
        } else if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.label(RichText::new("•").color(theme::ACCENT));
                inline_label(
                    ui,
                    cache,
                    cacheable,
                    &trimmed[2..],
                    theme::TEXT_PRIMARY,
                    12.5,
                    false,
                );
            });
        } else if let Some((num, rest)) = split_numbered(trimmed) {
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!("{}.", num))
                        .monospace()
                        .size(12.5)
                        .color(theme::TEXT_SECONDARY),
                );
                inline_label(ui, cache, cacheable, rest, theme::TEXT_PRIMARY, 12.5, false);
            });
        } else if trimmed.starts_with("> ") {
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(3.0, 16.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(2), theme::ACCENT);
                inline_label(
                    ui,
                    cache,
                    cacheable,
                    &trimmed[2..],
                    theme::TEXT_SECONDARY,
                    12.5,
                    false,
                );
            });
        } else {
            inline_label(
                ui,
                cache,
                cacheable,
                trimmed,
                theme::TEXT_PRIMARY,
                12.5,
                false,
            );
        }
    }
}

fn split_numbered(line: &str) -> Option<(&str, &str)> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 || i > 3 {
        return None;
    }
    let rest = &line[i..];
    let rest = rest.strip_prefix(". ")?;
    Some((&line[..i], rest))
}

/// LayoutJob with **bold** and `code` inline parsing.
fn inline_job(text: &str, color: Color32, size: f32, strong: bool) -> egui::text::LayoutJob {
    use egui::text::{LayoutJob, TextFormat};
    let mut job = LayoutJob::default();
    let normal = TextFormat {
        font_id: FontId::proportional(size),
        color: if strong { Color32::WHITE } else { color },
        ..Default::default()
    };
    let bold_fmt = TextFormat {
        font_id: FontId::proportional(size),
        color: Color32::WHITE,
        ..Default::default()
    };
    let code_fmt = TextFormat {
        font_id: FontId::monospace(size - 0.5),
        color: theme::ACCENT_HOVER,
        background: theme::BG_INPUT,
        ..Default::default()
    };

    // tiny state machine over `code` and **bold** spans
    let mut rest = text;
    while !rest.is_empty() {
        let next_code = rest.find('`');
        let next_bold = rest.find("**");
        match [next_code, next_bold].into_iter().flatten().min() {
            None => {
                job.append(rest, 0.0, normal.clone());
                break;
            }
            Some(pos) => {
                if pos > 0 {
                    job.append(&rest[..pos], 0.0, normal.clone());
                }
                if Some(pos) == next_code {
                    let after = &rest[pos + 1..];
                    match after.find('`') {
                        Some(end) => {
                            job.append(&after[..end], 0.0, code_fmt.clone());
                            rest = &after[end + 1..];
                        }
                        None => {
                            job.append(&rest[pos..], 0.0, normal.clone());
                            break;
                        }
                    }
                } else {
                    let after = &rest[pos + 2..];
                    match after.find("**") {
                        Some(end) => {
                            job.append(&after[..end], 0.0, bold_fmt.clone());
                            rest = &after[end + 2..];
                        }
                        None => {
                            job.append(&rest[pos..], 0.0, normal.clone());
                            break;
                        }
                    }
                }
            }
        }
    }
    job
}

fn code_block(ui: &mut egui::Ui, code: &str, _lang: &str) {
    Frame::NONE
        .fill(theme::BG_INPUT)
        .stroke(Stroke::new(1.0_f32, theme::BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(11, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if w::icon_button(ui, egui_phosphor::regular::COPY, "Copy code").clicked() {
                        ui.ctx().copy_text(code.to_string());
                    }
                });
            });
            let scroll = ScrollArea::horizontal()
                .auto_shrink([false, true])
                .max_width(ui.available_width());
            scroll.show(ui, |ui| {
                ui.label(
                    RichText::new(code)
                        .monospace()
                        .size(11.5)
                        .color(theme::TEXT_SECONDARY),
                );
            });
        });
    ui.add_space(6.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_msg_state() -> ChatState {
        let mut s = ChatState::default();
        s.messages.push(ChatMessage {
            role: Role::User,
            content: "hello".into(),
            reasoning: String::new(),
            images: Vec::new(),
            image_names: Vec::new(),
            failed: false,
            thinking_open: false,
        });
        s.messages.push(ChatMessage {
            role: Role::Assistant,
            content: "hi there".into(),
            reasoning: String::new(),
            images: Vec::new(),
            image_names: Vec::new(),
            failed: false,
            thinking_open: false,
        });
        s
    }

    #[test]
    fn edit_and_resend_blocked_while_streaming() {
        let mut s = two_msg_state();
        s.streaming = true;
        s.edit_and_resend(0);
        assert_eq!(
            s.messages.len(),
            2,
            "messages must not be truncated mid-stream"
        );
        assert_eq!(s.messages[0].role, Role::User);
        assert_eq!(s.messages[0].content, "hello");
        assert_eq!(s.messages[1].role, Role::Assistant);
        assert_eq!(s.messages[1].content, "hi there");
        assert!(s.input.is_empty(), "composer must stay untouched");
    }

    #[test]
    fn edit_and_resend_truncates_when_idle() {
        let mut s = two_msg_state();
        s.streaming = false;
        s.edit_and_resend(0);
        // truncate(idx=0) drops the user message too — the composer gets its text back
        assert_eq!(s.messages.len(), 0);
        assert_eq!(s.input, "hello");
    }

    #[test]
    fn stop_severs_the_stream_and_unblocks_the_ui() {
        let mut s = ChatState {
            streaming: true,
            ..Default::default()
        };
        let (tx, rx) = std::sync::mpsc::channel::<ChatEvent>();
        s.rx = Some(rx);
        let cancel = chat_client::test_cancel();
        s.cancel = Some(cancel.clone());

        s.stop();

        assert!(
            !s.streaming,
            "composer must return to send mode immediately"
        );
        assert!(s.rx.is_none(), "late stream events must be discarded");
        assert!(s.cancel.is_none(), "cancel handle must be released");
        assert!(cancel.is_cancelled());
        // the worker's sender is dead, so it bails out on its next send
        assert!(tx.send(ChatEvent::Done { usage: None }).is_err());
    }

    #[test]
    fn edit_and_resend_restores_attached_images() {
        let mut s = two_msg_state();
        s.messages[0].images = vec!["data:image/png;base64,AAAA".into()];
        s.messages[0].image_names = vec!["shot.png".into()];

        s.edit_and_resend(0);

        assert!(s.messages.is_empty());
        assert_eq!(s.input, "hello");
        assert_eq!(
            s.pending_images,
            vec![(
                "shot.png".to_string(),
                "data:image/png;base64,AAAA".to_string()
            )]
        );
    }

    #[test]
    fn auto_models_fetch_runs_once_per_run_and_recovers_on_next_run() {
        let mut s = ChatState::default();
        assert!(!s.wants_auto_models(false, 0), "only fetch while running");

        s.sync_engine(1, "");
        assert!(s.wants_auto_models(true, 1));
        // ui_chat marks the attempt before firing the request.
        s.models_auto_run = 1;
        assert!(
            !s.wants_auto_models(true, 1),
            "an empty result must not re-trigger the fetch on every frame"
        );

        // A failed fetch is remembered and never auto-retried for this run.
        s.models_error = Some("connection refused".into());
        s.models_auto_run = 0;
        assert!(!s.wants_auto_models(true, 1));
        assert!(
            !s.wants_auto_models(true, 1),
            "error must not auto-retry in a loop"
        );

        // Restarting the engine (new run id) clears the error and re-arms.
        s.sync_engine(2, "");
        assert!(s.models_error.is_none());
        assert!(s.wants_auto_models(true, 2));
    }

    #[test]
    fn changing_model_path_clears_models_and_selection() {
        let mut s = ChatState::default();
        s.sync_engine(1, "C:/models/a.basalt");
        s.models = vec!["a".into()];
        s.selected_model = "a".into();
        s.models_error = Some("boom".into());
        s.models_auto_run = 1;

        s.sync_engine(1, "C:/models/b.basalt");
        assert!(s.models.is_empty());
        assert!(s.selected_model.is_empty());
        assert!(s.models_error.is_none());
        assert!(s.wants_auto_models(true, 1));
    }

    #[test]
    fn fetching_models_replaces_stale_selection() {
        let mut s = ChatState {
            selected_model: "ghost-model".into(),
            models_loading: true,
            ..Default::default()
        };
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(ChatEvent::Models(vec!["real-a".into(), "real-b".into()]))
            .unwrap();
        s.models_rx = Some(rx);
        s.poll();
        assert_eq!(s.models, vec!["real-a".to_string(), "real-b".to_string()]);
        assert_eq!(s.selected_model, "real-a");
        assert!(!s.models_loading);
        drop(tx);
    }

    fn empty_assistant_msg() -> ChatMessage {
        ChatMessage {
            role: Role::Assistant,
            content: String::new(),
            reasoning: String::new(),
            images: Vec::new(),
            image_names: Vec::new(),
            failed: false,
            thinking_open: false,
        }
    }

    #[test]
    fn disconnected_stream_marks_empty_reply_failed() {
        let mut s = ChatState {
            streaming: true,
            ..Default::default()
        };
        s.messages.push(empty_assistant_msg());
        let (tx, rx) = std::sync::mpsc::channel::<ChatEvent>();
        s.rx = Some(rx);
        drop(tx); // worker died without sending Done/Error

        s.poll();
        assert!(!s.streaming, "UI must leave streaming mode");
        let last = s.messages.last().unwrap();
        assert!(last.failed, "message must be flagged as failed");
        assert!(
            last.content.contains("unexpectedly"),
            "empty bubble must explain what happened: {:?}",
            last.content
        );
        assert!(s.stats.elapsed_secs >= 0.0);
    }

    #[test]
    fn disconnected_stream_keeps_partial_text_and_appends_error() {
        let mut s = ChatState {
            streaming: true,
            ..Default::default()
        };
        let mut msg = empty_assistant_msg();
        msg.content = "partial answer".into();
        s.messages.push(msg);
        let (tx, rx) = std::sync::mpsc::channel::<ChatEvent>();
        s.rx = Some(rx);
        tx.send(ChatEvent::Delta {
            content: "partial answer".into(),
            reasoning: String::new(),
        })
        .unwrap();
        drop(tx);

        s.poll();
        assert!(!s.streaming);
        let last = s.messages.last().unwrap();
        assert!(last.failed);
        assert!(last.content.starts_with("partial answer"));
        assert!(last.content.contains("[stream error]"));
    }
}

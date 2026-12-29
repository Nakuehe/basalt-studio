//! Presets & Export tab: save/apply/rename/duplicate/delete presets,
//! import/export preset libraries, export .bat and basalt_config.json.

use crate::config::{format_context_short, presets_without_secrets, SavedProfile};
use crate::ui::widgets::{self as w, card, page_header};
use crate::{theme, BasaltStudioApp};
use egui::{Align, CornerRadius, Frame, Layout, Margin, RichText, Stroke};
use std::fs;

/// Stable widget id for the rename field of one preset. Keyed by profile id
/// so list reordering or deletion cannot move focus to another row.
fn rename_field_id(profile_id: u64) -> egui::Id {
    egui::Id::unique(("rename_profile", profile_id))
}

/// Select `len` characters of the text field `id` (0..len) for the next frame.
fn select_chars(ctx: &egui::Context, id: egui::Id, len: usize) {
    let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(len),
        )));
    state.store(ctx, id);
}

impl BasaltStudioApp {
    pub(crate) fn ui_profiles(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            egui_phosphor::regular::BOOKMARK_SIMPLE,
            "Presets & Export",
            "Save named configuration presets or export to .bat / basalt_config.json.",
        );

        card(ui, "Save Current Config as Preset", None, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_profile_name)
                        .hint_text("e.g., Qwen4 512K nvfp4...")
                        .desired_width(300.0),
                );
                if ui
                    .button(format!(
                        "{}  Save Preset",
                        egui_phosphor::regular::FLOPPY_DISK
                    ))
                    .clicked()
                {
                    let name = self.new_profile_name.trim().to_string();
                    if !name.is_empty() {
                        let id = self.store.next_profile_id();
                        self.store.profiles.push(SavedProfile {
                            id,
                            name: name.clone(),
                            config: self.store.active_config.clone(),
                        });
                        self.new_profile_name.clear();
                        self.save_store();
                        self.toast(format!("Preset saved: {}", name));
                    } else {
                        self.toast_error("Give the preset a name first.");
                    }
                }
            });
        });

        card(
            ui,
            &format!("Saved Presets ({})", self.store.profiles.len()),
            None,
            |ui| {
                let mut apply_idx: Option<usize> = None;
                let mut remove_idx: Option<usize> = None;
                let mut update_idx: Option<usize> = None;
                let mut dupe_idx: Option<usize> = None;
                let mut rename_idx: Option<usize> = None;

                let n = self.store.profiles.len();
                for i in 0..n {
                    let (name, summary) = {
                        let p = &self.store.profiles[i];
                        (
                            p.name.clone(),
                            format!(
                                "{}  •  ctx {}  •  kv {}  •  spec {}  •  port {}",
                                p.config.model_filename(),
                                format_context_short(p.config.max_context),
                                p.config.kv,
                                p.config.spec,
                                p.config.port
                            ),
                        )
                    };
                    let editing = matches!(self.renaming_profile, Some((idx, _)) if idx == i);
                    Frame::NONE
                        .fill(theme::BG_CARD_ALT)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(egui_phosphor::regular::BOOKMARK_SIMPLE)
                                        .size(14.0)
                                        .color(theme::TEXT_MUTED),
                                );
                                ui.vertical(|ui| {
                                    if editing {
                                        let pid = self.store.profiles[i].id;
                                        let field_id = rename_field_id(pid);
                                        // Focus and select the whole name once,
                                        // on the first frame the field exists.
                                        let focus_now = self.rename_focus_pending == Some(pid);
                                        if focus_now {
                                            self.rename_focus_pending = None;
                                            ui.memory_mut(|m| m.request_focus(field_id));
                                        }
                                        let len = self
                                            .renaming_profile
                                            .as_ref()
                                            .map(|(_, s)| s.chars().count())
                                            .unwrap_or(0);
                                        let buf = &mut self.renaming_profile.as_mut().unwrap().1;
                                        let resp = ui.add(
                                            egui::TextEdit::singleline(buf)
                                                .id(field_id)
                                                .desired_width(240.0),
                                        );
                                        if focus_now {
                                            select_chars(ui.ctx(), field_id, len);
                                        }
                                        if resp.lost_focus() {
                                            rename_idx = Some(i);
                                        }
                                    } else {
                                        ui.label(
                                            RichText::new(&name)
                                                .strong()
                                                .color(theme::TEXT_PRIMARY),
                                        );
                                    }
                                    ui.label(
                                        RichText::new(summary).size(11.0).color(theme::TEXT_MUTED),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if w::icon_button(
                                        ui,
                                        egui_phosphor::regular::TRASH,
                                        "Delete preset",
                                    )
                                    .clicked()
                                    {
                                        remove_idx = Some(i);
                                    }
                                    if w::icon_button(
                                        ui,
                                        egui_phosphor::regular::PENCIL_SIMPLE,
                                        "Rename preset",
                                    )
                                    .clicked()
                                    {
                                        if editing {
                                            rename_idx = Some(i);
                                        } else {
                                            let pid = self.store.profiles[i].id;
                                            self.renaming_profile = Some((i, name.clone()));
                                            self.rename_focus_pending = Some(pid);
                                        }
                                    }
                                    if w::icon_button(
                                        ui,
                                        egui_phosphor::regular::COPY,
                                        "Duplicate preset",
                                    )
                                    .clicked()
                                    {
                                        dupe_idx = Some(i);
                                    }
                                    if w::icon_button(
                                        ui,
                                        egui_phosphor::regular::ARROW_CLOCKWISE,
                                        "Overwrite with current config",
                                    )
                                    .clicked()
                                    {
                                        update_idx = Some(i);
                                    }
                                    let apply = egui::Button::new(
                                        RichText::new("Apply")
                                            .size(12.0)
                                            .strong()
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(theme::ACCENT.gamma_multiply(0.85))
                                    .corner_radius(CornerRadius::same(6));
                                    if ui.add(apply).clicked() {
                                        apply_idx = Some(i);
                                    }
                                });
                            });
                        });
                    ui.add_space(6.0);
                }

                if let Some(idx) = apply_idx {
                    let name = self.store.profiles[idx].name.clone();
                    self.store.active_config = self.store.profiles[idx].config.clone();
                    self.mark_dirty();
                    self.toast(format!("Applied preset: {}", name));
                }
                if let Some(idx) = update_idx {
                    let name = self.store.profiles[idx].name.clone();
                    self.store.profiles[idx].config = self.store.active_config.clone();
                    self.save_store();
                    self.toast(format!("Preset updated: {}", name));
                }
                if let Some(idx) = dupe_idx {
                    let src = self.store.profiles[idx].clone();
                    let id = self.store.next_profile_id();
                    self.store.profiles.insert(
                        idx + 1,
                        SavedProfile {
                            id,
                            name: format!("{} (copy)", src.name),
                            config: src.config,
                        },
                    );
                    self.save_store();
                    self.toast("Preset duplicated.");
                }
                if let Some(idx) = rename_idx {
                    self.rename_focus_pending = None;
                    if let Some((ri, new_name)) = self.renaming_profile.take() {
                        if ri == idx && !new_name.trim().is_empty() {
                            self.store.profiles[idx].name = new_name.trim().to_string();
                            self.save_store();
                            self.toast("Preset renamed.");
                        }
                    }
                }
                if let Some(idx) = remove_idx {
                    self.modal = Some(w::ConfirmAction::DeleteProfile(self.store.profiles[idx].id));
                }
            },
        );

        card(ui, "Export / Import Configuration", None, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button(format!(
                        "{}  Export .bat Script",
                        egui_phosphor::regular::FILE_CODE
                    ))
                    .clicked()
                {
                    self.export_bat();
                }
                if ui
                    .button(format!(
                        "{}  Export basalt_config.json (v2)",
                        egui_phosphor::regular::CODE
                    ))
                    .clicked()
                {
                    self.export_basalt_json();
                }
                if ui
                    .button(format!(
                        "{}  Export presets library",
                        egui_phosphor::regular::UPLOAD_SIMPLE
                    ))
                    .clicked()
                {
                    self.export_presets();
                }
                if ui
                    .button(format!(
                        "{}  Import presets library",
                        egui_phosphor::regular::DOWNLOAD_SIMPLE
                    ))
                    .clicked()
                {
                    self.import_presets();
                }
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!(
                    "Auto-save file: {}",
                    crate::config::AppStore::config_path().display()
                ))
                .size(11.0)
                .color(theme::TEXT_MUTED),
            );
            ui.label(
                RichText::new(
                    "Preset libraries never include API keys, key-file paths or inline --api-key flags.",
                )
                .size(11.0)
                .color(theme::TEXT_MUTED),
            );
        });
    }

    pub(crate) fn export_bat(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("start_basalt_custom.bat")
            .add_filter("Windows Batch", &["bat"])
            .save_file()
        {
            match fs::write(&path, self.store.active_config.export_bat()) {
                Ok(()) => self.toast("Exported .bat script."),
                Err(e) => self.toast_error(format!("Export failed: {}", e)),
            }
        }
    }

    pub(crate) fn export_basalt_json(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("basalt_config.json")
            .add_filter("JSON", &["json"])
            .save_file()
        {
            match fs::write(&path, self.store.active_config.export_basalt_json()) {
                Ok(()) => self.toast("Exported basalt_config.json."),
                Err(e) => self.toast_error(format!("Export failed: {}", e)),
            }
        }
    }

    pub(crate) fn export_presets(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("basalt_studio_presets.json")
            .add_filter("JSON", &["json"])
            .save_file()
        {
            // Exported libraries are shared; strip API keys and key-file paths.
            let export = presets_without_secrets(&self.store.profiles);
            match serde_json::to_string_pretty(&export) {
                Ok(json) => match fs::write(&path, json) {
                    Ok(()) => self.toast(format!("Exported {} preset(s).", export.len())),
                    Err(e) => self.toast_error(format!("Export failed: {}", e)),
                },
                Err(e) => self.toast_error(format!("Serialize failed: {}", e)),
            }
        }
    }

    pub(crate) fn import_presets(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("JSON", &["json"])
            .pick_file()
        {
            match fs::read_to_string(&path) {
                Ok(text) => match serde_json::from_str::<Vec<SavedProfile>>(&text) {
                    Ok(imported) => {
                        let mut n = 0;
                        for p in imported {
                            // avoid duplicates: base name, else "(imported)" variant, else skip
                            if !self.store.profiles.iter().any(|e| e.name == p.name) {
                                self.store.profiles.push(p);
                                n += 1;
                            } else {
                                let imported_name = format!("{} (imported)", p.name);
                                if !self.store.profiles.iter().any(|e| e.name == imported_name) {
                                    self.store.profiles.push(SavedProfile {
                                        id: 0,
                                        name: imported_name,
                                        config: p.config,
                                    });
                                    n += 1;
                                }
                            }
                        }
                        // Ids from another library can collide with ours.
                        self.store.normalize_profiles();
                        self.save_store();
                        self.toast(format!("Imported {} preset(s).", n));
                    }
                    Err(e) => self.toast_error(format!("Not a presets file: {}", e)),
                },
                Err(e) => self.toast_error(format!("Read failed: {}", e)),
            }
        }
    }
}

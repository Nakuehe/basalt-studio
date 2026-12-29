//! System tab: live GPU / CPU / RAM / disk figures + storage overview,
//! mirroring basalt-desktop's Settings "Storage and caches" section.

use crate::config::{format_bytes, AppStore};
use crate::hardware::{engine_file_info, format_uptime};
use crate::ui::widgets::{self as w, card, info_row, meter, page_header};
use crate::{theme, BasaltStudioApp};
use egui::{Align, Layout, RichText};

fn gib(bytes: f64) -> String {
    format!("{:.1} GiB", bytes / 1024.0 / 1024.0 / 1024.0)
}

impl BasaltStudioApp {
    pub(crate) fn ui_system(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            egui_phosphor::regular::PULSE,
            "System Monitor",
            "Live GPU, RAM and CPU figures plus storage — refreshed every ~2 seconds.",
        );

        let snap = self.hw.latest.clone();
        let Some(snap) = snap else {
            ui.label(
                RichText::new("Collecting first hardware sample…")
                    .size(12.5)
                    .color(theme::TEXT_MUTED),
            );
            return;
        };

        // ---- GPUs ----
        if snap.gpus.is_empty() {
            card(ui, "NVIDIA GPUs", None, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(egui_phosphor::regular::WARNING)
                            .size(14.0)
                            .color(theme::AMBER),
                    );
                    ui.label(
                        RichText::new(
                            snap.gpu_error
                                .clone()
                                .unwrap_or_else(|| "No NVIDIA GPU reported.".into()),
                        )
                        .size(12.0)
                        .color(theme::TEXT_SECONDARY),
                    );
                });
                ui.label(
                    RichText::new(
                        "Basalt needs an NVIDIA Blackwell GPU (RTX 50 series) with an R580+ driver; stats are read from nvidia-smi.",
                    )
                    .size(11.0)
                    .color(theme::TEXT_MUTED),
                );
            });
        } else {
            ui.columns(snap.gpus.len().clamp(1, 2), |cols| {
                for (i, gpu) in snap.gpus.iter().enumerate() {
                    let col = &mut cols[i % cols.len()];
                    card(
                        col,
                        &format!("GPU {} — {}", gpu.index, gpu.name),
                        None,
                        |ui| {
                            let vram_frac = if gpu.mem_total_mib > 0.0 {
                                gpu.mem_used_mib / gpu.mem_total_mib
                            } else {
                                0.0
                            };
                            let vram_color = if vram_frac > 0.92 {
                                theme::RED
                            } else if vram_frac > 0.75 {
                                theme::AMBER
                            } else {
                                theme::ACCENT
                            };
                            meter(
                                ui,
                                "VRAM",
                                &format!(
                                    "{:.1} / {:.1} GiB",
                                    gpu.mem_used_mib / 1024.0,
                                    gpu.mem_total_mib / 1024.0
                                ),
                                vram_frac as f32,
                                vram_color,
                            );
                            meter(
                                ui,
                                "Utilization",
                                &format!("{:.0} %", gpu.util_pct),
                                gpu.util_pct as f32 / 100.0,
                                theme::BLUE,
                            );
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(egui_phosphor::regular::THERMOMETER)
                                        .size(13.0)
                                        .color(theme::TEXT_MUTED),
                                );
                                ui.label(
                                    RichText::new(format!("{:.0} °C", gpu.temp_c))
                                        .size(12.0)
                                        .monospace()
                                        .color(if gpu.temp_c > 85.0 {
                                            theme::RED
                                        } else if gpu.temp_c > 75.0 {
                                            theme::AMBER
                                        } else {
                                            theme::TEXT_PRIMARY
                                        }),
                                );
                                ui.add_space(14.0);
                                ui.label(
                                    RichText::new(egui_phosphor::regular::LIGHTNING)
                                        .size(13.0)
                                        .color(theme::TEXT_MUTED),
                                );
                                ui.label(
                                    RichText::new(format!("{:.0} W", gpu.power_w))
                                        .size(12.0)
                                        .monospace()
                                        .color(theme::TEXT_PRIMARY),
                                );
                            });
                        },
                    );
                }
            });
        }

        // ---- CPU / RAM ----
        ui.columns(2, |cols| {
            card(&mut cols[0], "CPU", None, |ui| {
                meter(
                    ui,
                    "Global usage",
                    &format!("{:.0} % • {} cores", snap.cpu_pct, snap.cpu_cores),
                    snap.cpu_pct / 100.0,
                    theme::BLUE,
                );
                if let Some(up) = self.pm.uptime() {
                    info_row(ui, "Server uptime", &format_uptime(up), true);
                }
                if let Some(pid) = self.pm.pid {
                    info_row(ui, "Engine PID", &pid.to_string(), true);
                }
            });
            card(&mut cols[1], "Memory", None, |ui| {
                let frac = if snap.ram_total > 0 {
                    snap.ram_used as f32 / snap.ram_total as f32
                } else {
                    0.0
                };
                meter(
                    ui,
                    "RAM",
                    &format!(
                        "{} / {}",
                        gib(snap.ram_used as f64),
                        gib(snap.ram_total as f64)
                    ),
                    frac,
                    if frac > 0.9 { theme::RED } else { theme::GREEN },
                );
            });
        });

        // ---- Disks ----
        if !snap.disks.is_empty() {
            card(ui, "Drives", None, |ui| {
                for d in &snap.disks {
                    let used = d.total_bytes.saturating_sub(d.free_bytes);
                    let frac = if d.total_bytes > 0 {
                        used as f32 / d.total_bytes as f32
                    } else {
                        0.0
                    };
                    meter(
                        ui,
                        &d.mount,
                        &format!(
                            "{} free of {}",
                            format_bytes(d.free_bytes),
                            format_bytes(d.total_bytes)
                        ),
                        frac,
                        if frac > 0.92 { theme::RED } else { theme::BLUE },
                    );
                    ui.add_space(4.0);
                }
            });
        }

        // ---- Storage & engine ----
        let cfg = self.store.active_config.clone();
        let exe_info = engine_file_info(&cfg.basalt_exe_path());
        let models_bytes: u64 = self.models.iter().map(|m| m.size_bytes).sum();
        card(
            ui,
            "Storage & Engine",
            Some("Engine binary, model files and configuration locations"),
            |ui| {
                info_row(
                    ui,
                    "Engine binary",
                    &if exe_info.exists {
                        format!(
                            "{}  ({}, modified {})",
                            exe_info.path,
                            format_bytes(exe_info.size_bytes),
                            exe_info.modified.unwrap_or_else(|| "?".into())
                        )
                    } else {
                        format!("{}  (missing)", exe_info.path)
                    },
                    true,
                );
                info_row(
                    ui,
                    "Scanned model files",
                    &format!(
                        "{} file(s), {}",
                        self.models.len(),
                        format_bytes(models_bytes)
                    ),
                    false,
                );
                let cfg_path = AppStore::config_path();
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::Vec2::new(180.0, 18.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.label(
                                RichText::new("App config")
                                    .size(12.0)
                                    .color(theme::TEXT_MUTED),
                            );
                        },
                    );
                    ui.label(
                        RichText::new(cfg_path.to_string_lossy().as_ref())
                            .size(12.0)
                            .monospace()
                            .color(theme::TEXT_PRIMARY),
                    );
                    if w::icon_button(
                        ui,
                        egui_phosphor::regular::FOLDER_OPEN,
                        "Reveal config file",
                    )
                    .clicked()
                    {
                        crate::runner::reveal_file(&cfg_path.to_string_lossy());
                    }
                });
                if !self
                    .store
                    .active_config
                    .conversation_cache_dir
                    .trim()
                    .is_empty()
                {
                    info_row(
                        ui,
                        "Conversation cache dir",
                        self.store.active_config.conversation_cache_dir.trim(),
                        true,
                    );
                }
            },
        );
    }
}

//! Engine configuration tabs (moved from main.rs v0.2, unchanged behavior):
//! Context & KV, Drafting & Prefill, Memory & Experts, Server & API,
//! Sampling & Thinking, GPUs & Advanced.

use crate::ui::widgets::{card, kv_row, page_header};
use crate::{theme, BasaltStudioApp};
use egui::Color32;

impl BasaltStudioApp {
    pub(crate) fn ui_context_kv(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            egui_phosphor::regular::ARROWS_OUT,
            "Context & KV Cache",
            "Configure context length, KV quantization format, pooling, and RoPE/YaRN scaling.",
        );

        let mut changed = false;
        card(
            ui,
            "Context Length (--max-context)",
            Some("Pick a preset or drag to an exact token count"),
            |ui| {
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
                        let btn = egui::Button::new(egui::RichText::new(label).color(if active {
                            Color32::WHITE
                        } else {
                            theme::TEXT_PRIMARY
                        }))
                        .fill(if active {
                            theme::ACCENT
                        } else {
                            theme::BG_CARD_ALT
                        });
                        if ui.add(btn).clicked() {
                            self.store.active_config.max_context = val;
                            changed = true;
                        }
                    }
                });
                ui.add_space(8.0);
                kv_row(
                    ui,
                    "Max Context (tokens)",
                    "Model maximum (Qwen4: 1,048,576)",
                    |ui| {
                        changed |= ui
                            .add(
                                egui::Slider::new(
                                    &mut self.store.active_config.max_context,
                                    2048..=1_048_576,
                                )
                                .logarithmic(true),
                            )
                            .changed();
                    },
                );
                kv_row(
                    ui,
                    "KV Format (--kv)",
                    "int8 is recommended for Qwen4-35B-A3B",
                    |ui| {
                        egui::ComboBox::from_id_salt("kv_format")
                            .selected_text(&self.store.active_config.kv)
                            .show_ui(ui, |ui| {
                                for opt in ["int8", "fp16", "nvfp4", "k8v4", "k8v5", "fp8", "f32"] {
                                    changed |= ui
                                        .selectable_value(
                                            &mut self.store.active_config.kv,
                                            opt.to_string(),
                                            opt,
                                        )
                                        .changed();
                                }
                            });
                    },
                );
                kv_row(
                    ui,
                    "KV Resident (--kv-resident)",
                    "0 = all in VRAM (min 20,480 when enabled)",
                    |ui| {
                        changed |= ui
                            .add(
                                egui::DragValue::new(&mut self.store.active_config.kv_resident)
                                    .speed(1024),
                            )
                            .changed();
                    },
                );
                kv_row(
                    ui,
                    "KV Pool (--kv-pool)",
                    "Empty, on, full, or token count",
                    |ui| {
                        changed |= ui
                            .add(
                                egui::TextEdit::singleline(&mut self.store.active_config.kv_pool)
                                    .desired_width(180.0),
                            )
                            .changed();
                    },
                );
                kv_row(
                    ui,
                    "Max Running Slots (--max-running)",
                    "Concurrent request slots (1..64)",
                    |ui| {
                        changed |= ui
                            .add(egui::Slider::new(
                                &mut self.store.active_config.max_running,
                                1..=64,
                            ))
                            .changed();
                    },
                );
            },
        );

        card(
            ui,
            "RoPE & YaRN Scaling",
            Some("For extending context beyond the trained limit (Flash-Next / Qwen3.8-27B)"),
            |ui| {
                kv_row(ui, "RoPE Scaling (--rope-scaling)", "", |ui| {
                    let current = if self.store.active_config.rope_scaling.is_empty() {
                        "default"
                    } else {
                        &self.store.active_config.rope_scaling
                    };
                    egui::ComboBox::from_id_salt("rope_scaling")
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            for opt in ["", "none", "linear", "yarn"] {
                                let lbl = if opt.is_empty() { "default" } else { opt };
                                changed |= ui
                                    .selectable_value(
                                        &mut self.store.active_config.rope_scaling,
                                        opt.to_string(),
                                        lbl,
                                    )
                                    .changed();
                            }
                        });
                });
                kv_row(ui, "RoPE Scale (--rope-scale)", "e.g., 2.0 or 4.0", |ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.store.active_config.rope_scale)
                                .desired_width(140.0),
                        )
                        .changed();
                });
                kv_row(
                    ui,
                    "RoPE Freq Base / Scale",
                    "Leave empty for model defaults",
                    |ui| {
                        changed |= ui
                            .add(
                                egui::TextEdit::singleline(
                                    &mut self.store.active_config.rope_freq_base,
                                )
                                .hint_text("base")
                                .desired_width(100.0),
                            )
                            .changed();
                        changed |= ui
                            .add(
                                egui::TextEdit::singleline(
                                    &mut self.store.active_config.rope_freq_scale,
                                )
                                .hint_text("scale")
                                .desired_width(100.0),
                            )
                            .changed();
                    },
                );
                kv_row(ui, "YaRN Orig Ctx / Ext / Attn", "", |ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.store.active_config.yarn_orig_ctx)
                                .hint_text("orig-ctx")
                                .desired_width(85.0),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(
                                &mut self.store.active_config.yarn_ext_factor,
                            )
                            .hint_text("ext")
                            .desired_width(70.0),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(
                                &mut self.store.active_config.yarn_attn_factor,
                            )
                            .hint_text("attn")
                            .desired_width(70.0),
                        )
                        .changed();
                });
                kv_row(ui, "YaRN Beta Fast / Slow", "", |ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(
                                &mut self.store.active_config.yarn_beta_fast,
                            )
                            .hint_text("fast (32)")
                            .desired_width(90.0),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(
                                &mut self.store.active_config.yarn_beta_slow,
                            )
                            .hint_text("slow (1)")
                            .desired_width(90.0),
                        )
                        .changed();
                });
            },
        );

        if changed {
            self.dirty = true;
        }
    }

    pub(crate) fn ui_drafting_perf(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            egui_phosphor::regular::LIGHTNING,
            "Drafting & Prefill",
            "Tune speculative decoding and prompt processing speed.",
        );

        let mut changed = false;
        card(ui, "Speculative Decoding", None, |ui| {
            kv_row(
                ui,
                "Spec Window (--spec)",
                "0 or 1 disables drafting. Qwen4 default: 8",
                |ui| {
                    changed |= ui
                        .add(egui::Slider::new(
                            &mut self.store.active_config.spec,
                            0..=16,
                        ))
                        .changed();
                },
            );
            kv_row(
                ui,
                "Drafter (--drafter)",
                "Qwen4: dmtp / dflash2 / mtp",
                |ui| {
                    let current = if self.store.active_config.drafter.is_empty() {
                        "default"
                    } else {
                        &self.store.active_config.drafter
                    };
                    egui::ComboBox::from_id_salt("drafter")
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            for opt in ["", "dmtp", "dflash2", "mtp"] {
                                let lbl = if opt.is_empty() { "default" } else { opt };
                                changed |= ui
                                    .selectable_value(
                                        &mut self.store.active_config.drafter,
                                        opt.to_string(),
                                        lbl,
                                    )
                                    .changed();
                            }
                        });
                },
            );
            kv_row(
                ui,
                "Suffix Draft (--suffix-draft)",
                "0 disables prompt lookup. Default: 3",
                |ui| {
                    changed |= ui
                        .add(egui::Slider::new(
                            &mut self.store.active_config.suffix_draft,
                            0..=16,
                        ))
                        .changed();
                },
            );
            kv_row(ui, "MTP Max T / Window", "Leave empty for default", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.mtp_max_t)
                            .hint_text("max-t")
                            .desired_width(90.0),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.mtp_window)
                            .hint_text("window (32768)")
                            .desired_width(110.0),
                    )
                    .changed();
            });
            kv_row(
                ui,
                "Relaxed Drafting",
                "Changes output (true or 0..1)",
                |ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(
                                &mut self.store.active_config.relaxed_drafting,
                            )
                            .desired_width(120.0),
                        )
                        .changed();
                },
            );
            kv_row(
                ui,
                "Route Tail Skip / Prior",
                "Lossy routing options for MoE models",
                |ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(
                                &mut self.store.active_config.route_tail_skip,
                            )
                            .hint_text("tail-skip")
                            .desired_width(100.0),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.store.active_config.route_prior)
                                .hint_text("prior")
                                .desired_width(100.0),
                        )
                        .changed();
                },
            );
        });

        card(ui, "Prompt Processing (Prefill)", None, |ui| {
            kv_row(
                ui,
                "Prefill (--prefill)",
                "auto, auto:8192, auto:16384, or token count",
                |ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.store.active_config.prefill)
                                .desired_width(160.0),
                        )
                        .changed();
                },
            );
            kv_row(ui, "Prefill CPU Share", "0.0 to 1.0 (default 0.6)", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.prefill_cpu_share)
                            .desired_width(120.0),
                    )
                    .changed();
            });
            kv_row(
                ui,
                "Short Read (--short-read)",
                "Default 64 (0 = off)",
                |ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.store.active_config.short_read)
                                .desired_width(120.0),
                        )
                        .changed();
                },
            );
            kv_row(ui, "No Prompt Skip", "DeepSeek only", |ui| {
                changed |= ui
                    .checkbox(
                        &mut self.store.active_config.no_prompt_skip,
                        "Disable prompt-skip",
                    )
                    .changed();
            });
        });

        if changed {
            self.dirty = true;
        }
    }

    pub(crate) fn ui_memory_cache(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            egui_phosphor::regular::DATABASE,
            "Memory, Expert Cache & Conversation Cache",
            "Control VRAM/RAM reserves, expert placement, and prompt/conversation caching.",
        );

        let mut changed = false;
        card(ui, "VRAM & RAM Reserve", None, |ui| {
            kv_row(
                ui,
                "VRAM Reserve (MiB)",
                "Empty = auto (Windows Qwen4: 700)",
                |ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(
                                &mut self.store.active_config.vram_reserve_mib,
                            )
                            .desired_width(140.0),
                        )
                        .changed();
                },
            );
            kv_row(
                ui,
                "RAM Reserve (MiB)",
                "Free RAM kept for OS (default 2048)",
                |ui| {
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut self.store.active_config.ram_reserve_mib)
                                .speed(128),
                        )
                        .changed();
                },
            );
            kv_row(
                ui,
                "Expert Cache (--expert-cache)",
                "auto or number of experts kept in VRAM",
                |ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.store.active_config.expert_cache)
                                .desired_width(140.0),
                        )
                        .changed();
                },
            );
            kv_row(ui, "Resident Experts / Mmap", "Flash-Next only", |ui| {
                changed |= ui
                    .checkbox(
                        &mut self.store.active_config.resident_experts,
                        "resident-experts",
                    )
                    .changed();
                changed |= ui
                    .checkbox(&mut self.store.active_config.mmap_experts, "mmap-experts")
                    .changed();
            });
            kv_row(
                ui,
                "Resident Budget (GiB)",
                "Max GiB of experts in RAM",
                |ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(
                                &mut self.store.active_config.resident_budget_gib,
                            )
                            .desired_width(120.0),
                        )
                        .changed();
                },
            );
            kv_row(
                ui,
                "PLE IO (--ple-io)",
                "Qwen4/DeepSeek/Hy4: direct or ram",
                |ui| {
                    let current = if self.store.active_config.ple_io.is_empty() {
                        "default"
                    } else {
                        &self.store.active_config.ple_io
                    };
                    egui::ComboBox::from_id_salt("ple_io")
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            for opt in ["", "direct", "ram"] {
                                let lbl = if opt.is_empty() { "default" } else { opt };
                                changed |= ui
                                    .selectable_value(
                                        &mut self.store.active_config.ple_io,
                                        opt.to_string(),
                                        lbl,
                                    )
                                    .changed();
                            }
                        });
                },
            );
            kv_row(ui, "PLE Row Cache / Inflight", "", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.ple_row_cache)
                            .hint_text("1048576")
                            .desired_width(100.0),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.ple_inflight)
                            .hint_text("256")
                            .desired_width(80.0),
                    )
                    .changed();
            });
        });

        card(ui, "Conversation & Prompt Cache", None, |ui| {
            kv_row(
                ui,
                "Prompt Cache Checkpoints",
                "Default: 6 (0 = off)",
                |ui| {
                    changed |= ui
                        .add(egui::Slider::new(
                            &mut self.store.active_config.prompt_cache,
                            0..=32,
                        ))
                        .changed();
                },
            );
            kv_row(ui, "Checkpoint Pool (MiB)", "Empty = 4096", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(
                            &mut self.store.active_config.checkpoint_pool_mib,
                        )
                        .desired_width(120.0),
                    )
                    .changed();
            });
            kv_row(ui, "Conv Cache RAM (MiB)", "0 = off", |ui| {
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut self.store.active_config.conversation_cache_mib)
                            .speed(256),
                    )
                    .changed();
            });
            kv_row(ui, "Conv Cache Slots / Eviction", "", |ui| {
                changed |= ui
                    .add(egui::DragValue::new(
                        &mut self.store.active_config.conversation_cache_slots,
                    ))
                    .changed();
                egui::ComboBox::from_id_salt("evict")
                    .selected_text(&self.store.active_config.conversation_cache_eviction)
                    .show_ui(ui, |ui| {
                        for opt in ["lru", "value"] {
                            changed |= ui
                                .selectable_value(
                                    &mut self.store.active_config.conversation_cache_eviction,
                                    opt.to_string(),
                                    opt,
                                )
                                .changed();
                        }
                    });
            });
            kv_row(ui, "Conv Cache Disk (MiB)", "0 = off", |ui| {
                changed |= ui
                    .add(
                        egui::DragValue::new(
                            &mut self.store.active_config.conversation_cache_disk_mib,
                        )
                        .speed(512),
                    )
                    .changed();
            });
            kv_row(ui, "Disk Cache Folder", "Leave empty for default", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(
                            &mut self.store.active_config.conversation_cache_dir,
                        )
                        .desired_width(300.0),
                    )
                    .changed();
            });
        });

        if changed {
            self.dirty = true;
        }
    }

    pub(crate) fn ui_server_api(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            egui_phosphor::regular::GLOBE,
            "Server, Network & Vision",
            "Configure LAN binding, API key, CORS, Vision encoder, and server behavior.",
        );

        let mut changed = false;
        card(ui, "Network & Security", None, |ui| {
            kv_row(
                ui,
                "Host (--host)",
                "0.0.0.0 for LAN, 127.0.0.1 for local only",
                |ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.store.active_config.host)
                                .desired_width(180.0),
                        )
                        .changed();
                },
            );
            kv_row(ui, "Port (--port)", "HTTP API port", |ui| {
                changed |= ui
                    .add(egui::DragValue::new(&mut self.store.active_config.port).range(1..=65535))
                    .changed();
            });
            kv_row(
                ui,
                "API Key (--api-key)",
                "Required when binding to 0.0.0.0",
                |ui| {
                    let show = self.show_api_key;
                    let edit = egui::TextEdit::singleline(&mut self.store.active_config.api_key)
                        .password(!show)
                        .desired_width(220.0);
                    changed |= ui.add(edit).changed();
                    ui.checkbox(&mut self.show_api_key, "Show");
                },
            );
            kv_row(
                ui,
                "API Key File (--api-key-file)",
                "Takes precedence over --api-key if set",
                |ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.store.active_config.api_key_file)
                                .desired_width(300.0),
                        )
                        .changed();
                },
            );
            kv_row(
                ui,
                "Dedicated Web UI (host / port)",
                "Separate web UI from API port",
                |ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.store.active_config.web_host)
                                .hint_text("127.0.0.1")
                                .desired_width(110.0),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.store.active_config.web_port)
                                .hint_text("port")
                                .desired_width(80.0),
                        )
                        .changed();
                },
            );
            kv_row(ui, "Allowed Hosts (CSV)", "e.g., * or mypc.local", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.allowed_hosts)
                            .desired_width(260.0),
                    )
                    .changed();
            });
            kv_row(
                ui,
                "CORS Origins (CSV)",
                "e.g., http://localhost:3000",
                |ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.store.active_config.cors_origins)
                                .desired_width(260.0),
                        )
                        .changed();
                },
            );
        });

        card(ui, "Server Behavior", None, |ui| {
            ui.horizontal_wrapped(|ui| {
                changed |= ui
                    .checkbox(&mut self.store.active_config.grammar, "Grammar / Tool JSON")
                    .changed();
                changed |= ui
                    .checkbox(&mut self.store.active_config.gbnf_grammar, "GBNF Grammar")
                    .changed();
                changed |= ui
                    .checkbox(&mut self.store.active_config.more_samplers, "More Samplers")
                    .changed();
                changed |= ui
                    .checkbox(
                        &mut self.store.active_config.fit_max_tokens,
                        "Fit Max Tokens",
                    )
                    .changed();
                changed |= ui
                    .checkbox(&mut self.store.active_config.lazy, "Lazy Load")
                    .changed();
                changed |= ui
                    .checkbox(
                        &mut self.store.active_config.open_browser,
                        "Auto-open Web UI",
                    )
                    .changed();
                changed |= ui
                    .checkbox(&mut self.store.active_config.debug, "Debug Logs")
                    .changed();
                changed |= ui
                    .checkbox(
                        &mut self.store.active_config.request_lines,
                        "Echo Request Lines",
                    )
                    .changed();
            });
            ui.add_space(6.0);
            kv_row(ui, "Script Filter", "", |ui| {
                egui::ComboBox::from_id_salt("script_filter")
                    .selected_text(&self.store.active_config.script_filter)
                    .show_ui(ui, |ui| {
                        for opt in ["off", "auto", "ban-cjk", "ban-latin"] {
                            changed |= ui
                                .selectable_value(
                                    &mut self.store.active_config.script_filter,
                                    opt.to_string(),
                                    opt,
                                )
                                .changed();
                        }
                    });
            });
            kv_row(ui, "Max Payload (MiB) / Stall (s)", "", |ui| {
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut self.store.active_config.max_payload_mib)
                            .suffix(" MiB"),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut self.store.active_config.stall_seconds)
                            .suffix(" s"),
                    )
                    .changed();
            });
            kv_row(ui, "Idle Unload (seconds)", "Empty = never unload", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.idle_unload)
                            .desired_width(120.0),
                    )
                    .changed();
            });
        });

        card(
            ui,
            "Vision (Images & Video)",
            Some("Image & video input — needs a model with a vision projector"),
            |ui| {
                kv_row(
                    ui,
                    "Mode (--vision)",
                    "off, dynamic (in-engine), cpu, or a GPU number (sidecar)",
                    |ui| {
                        egui::ComboBox::from_id_salt("vision")
                            .selected_text(&self.store.active_config.vision)
                            .show_ui(ui, |ui| {
                                for opt in ["off", "dynamic", "cpu", "0", "1"] {
                                    changed |= ui
                                        .selectable_value(
                                            &mut self.store.active_config.vision,
                                            opt.to_string(),
                                            opt,
                                        )
                                        .changed();
                                }
                            });
                        changed |= ui
                            .checkbox(&mut self.store.active_config.media_cache, "media-cache")
                            .changed();
                    },
                );
                kv_row(
                    ui,
                    "Vision Exe (--vision-exe)",
                    "Custom basalt-vision path for a cpu/GPU sidecar",
                    |ui| {
                        changed |= ui
                            .add(
                                egui::TextEdit::singleline(
                                    &mut self.store.active_config.vision_exe,
                                )
                                .desired_width(280.0),
                            )
                            .changed();
                    },
                );
                kv_row(ui, "Video Max Tokens", "64..262144 (default 8192)", |ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(
                                &mut self.store.active_config.video_max_tokens,
                            )
                            .desired_width(120.0),
                        )
                        .changed();
                });
                kv_row(
                    ui,
                    "Image URL Hosts (--image-url-host)",
                    "CSV, e.g. images.example.com — hosts allowed to fetch images from",
                    |ui| {
                        changed |= ui
                            .add(
                                egui::TextEdit::singleline(
                                    &mut self.store.active_config.image_url_hosts,
                                )
                                .desired_width(280.0),
                            )
                            .changed();
                    },
                );
                kv_row(
                    ui,
                    "Image Folders (--image-dir)",
                    "CSV local folders allowed as image input",
                    |ui| {
                        changed |= ui
                            .add(
                                egui::TextEdit::singleline(
                                    &mut self.store.active_config.image_dirs,
                                )
                                .desired_width(280.0),
                            )
                            .changed();
                    },
                );
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new(
                        "Tip: the Chat tab can attach images when Vision is enabled.",
                    )
                    .size(11.0)
                    .color(theme::TEXT_MUTED),
                );
            },
        );

        if changed {
            self.dirty = true;
        }
    }

    pub(crate) fn ui_sampling(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            egui_phosphor::regular::SLIDERS_HORIZONTAL,
            "Sampling & Thinking Defaults",
            "Defaults for requests that omit these fields. Empty = model defaults.",
        );

        let mut changed = false;
        card(ui, "Sampling", None, |ui| {
            kv_row(ui, "Temperature / Top P / Top K", "", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.temperature)
                            .hint_text("temp")
                            .desired_width(80.0),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.top_p)
                            .hint_text("top_p")
                            .desired_width(80.0),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.top_k)
                            .hint_text("top_k")
                            .desired_width(80.0),
                    )
                    .changed();
            });
            kv_row(ui, "Min P / Seed", "", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.min_p)
                            .hint_text("min_p")
                            .desired_width(80.0),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.seed)
                            .hint_text("seed")
                            .desired_width(100.0),
                    )
                    .changed();
            });
            kv_row(ui, "Rep / Pres / Freq Penalty", "", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(
                            &mut self.store.active_config.repetition_penalty,
                        )
                        .hint_text("rep")
                        .desired_width(80.0),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.presence_penalty)
                            .hint_text("pres")
                            .desired_width(80.0),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.frequency_penalty)
                            .hint_text("freq")
                            .desired_width(80.0),
                    )
                    .changed();
            });
            kv_row(ui, "Penalty Last N", "0..4096", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.penalty_last_n)
                            .desired_width(100.0),
                    )
                    .changed();
            });
        });

        card(ui, "Reasoning / Thinking", None, |ui| {
            kv_row(ui, "Reasoning Effort", "", |ui| {
                let current = if self.store.active_config.reasoning_effort.is_empty() {
                    "default"
                } else {
                    &self.store.active_config.reasoning_effort
                };
                egui::ComboBox::from_id_salt("reasoning_effort")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for opt in ["", "none", "low", "medium", "high", "xhigh", "max"] {
                            let lbl = if opt.is_empty() { "default" } else { opt };
                            changed |= ui
                                .selectable_value(
                                    &mut self.store.active_config.reasoning_effort,
                                    opt.to_string(),
                                    lbl,
                                )
                                .changed();
                        }
                    });
            });
            kv_row(ui, "Thinking Temperature", "", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(
                            &mut self.store.active_config.thinking_temperature,
                        )
                        .desired_width(120.0),
                    )
                    .changed();
            });
            kv_row(ui, "Reasoning Budget Tokens", "0 = unlimited", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(
                            &mut self.store.active_config.reasoning_budget_tokens,
                        )
                        .desired_width(120.0),
                    )
                    .changed();
            });
            kv_row(ui, "Thinking Loop Tokens", "Default 256 (0 = off)", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(
                            &mut self.store.active_config.thinking_loop_tokens,
                        )
                        .desired_width(120.0),
                    )
                    .changed();
            });
            kv_row(ui, "Answer Room", "auto or fixed token reserve", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.answer_room)
                            .desired_width(120.0),
                    )
                    .changed();
            });
        });

        if changed {
            self.dirty = true;
        }
    }

    pub(crate) fn ui_gpu_extra(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            egui_phosphor::regular::CPU,
            "Multi-GPU & Advanced Flags",
            "Configure multiple GPUs and append any arbitrary basalt CLI flags.",
        );

        let mut changed = false;
        card(ui, "GPU Configuration", None, |ui| {
            kv_row(ui, "GPU (--gpu)", "Empty = GPU 0. e.g., 0,1 or all", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.gpu)
                            .desired_width(160.0),
                    )
                    .changed();
            });
            kv_row(
                ui,
                "GPU Mode (--gpu-mode)",
                "Required when using 2+ GPUs",
                |ui| {
                    let current = if self.store.active_config.gpu_mode.is_empty() {
                        "default"
                    } else {
                        &self.store.active_config.gpu_mode
                    };
                    egui::ComboBox::from_id_salt("gpu_mode")
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            for opt in ["", "peer", "split", "pool", "tensor"] {
                                let lbl = if opt.is_empty() { "default" } else { opt };
                                changed |= ui
                                    .selectable_value(
                                        &mut self.store.active_config.gpu_mode,
                                        opt.to_string(),
                                        lbl,
                                    )
                                    .changed();
                            }
                        });
                },
            );
            kv_row(ui, "GPU Share (--gpu-share)", "e.g., 3,1", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.gpu_share)
                            .desired_width(140.0),
                    )
                    .changed();
            });
            kv_row(ui, "Peer Reserve (MiB)", "Default 600", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.store.active_config.peer_reserve_mib)
                            .desired_width(120.0),
                    )
                    .changed();
            });
        });

        card(
            ui,
            "Extra CLI Flags",
            Some("Pass any additional basalt serve flags separated by spaces"),
            |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::multiline(&mut self.store.active_config.extra_args)
                            .desired_width(f32::INFINITY)
                            .desired_rows(4)
                            .hint_text("--control-vector path.gguf --adapt-every 2 ..."),
                    )
                    .changed();
            },
        );

        if changed {
            self.dirty = true;
        }
    }
}

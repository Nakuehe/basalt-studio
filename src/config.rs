use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Host a local client should connect to when the engine is bound to `host`.
/// Wildcard bind addresses (`""`, `0.0.0.0`, `::`) map to loopback; every other
/// host (LAN IP, hostname) is used as-is so remote binds stay reachable.
pub fn probe_host(host: &str) -> String {
    let h = host.trim().trim_start_matches('[').trim_end_matches(']');
    match h {
        "" | "0.0.0.0" => "127.0.0.1".to_string(),
        "::" => "::1".to_string(),
        other => other.to_string(),
    }
}

/// `probe_host` formatted for a URL (IPv6 literals wrapped in brackets).
pub fn url_host(host: &str) -> String {
    let h = probe_host(host);
    if h.contains(':') && !h.starts_with('[') {
        format!("[{h}]")
    } else {
        h
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BasaltConfig {
    // Paths & Startup
    pub basalt_dir: String,
    pub model_path: String,
    pub alias: String,
    pub run_uv_sync: bool,

    // Server
    pub host: String,
    pub port: u16,
    pub api_key: String,
    pub api_key_file: String,
    pub web_host: String,
    pub web_port: String,
    pub allowed_hosts: String, // comma-separated
    pub cors_origins: String,  // comma-separated
    pub max_payload_mib: u32,
    pub max_queue: String,
    pub queue_timeout: String,
    pub fit_max_tokens: bool,
    pub lazy: bool,
    pub open_browser: bool,
    pub debug: bool,
    pub request_lines: bool,
    pub idle_unload: String,
    pub stall_seconds: u32,
    pub grammar: bool,
    pub gbnf_grammar: bool,
    pub more_samplers: bool,
    pub script_filter: String, // off, auto, ban-cjk, ban-latin

    // Model & GPUs
    pub gpu: String,      // "", "0", "0,1", "all"
    pub gpu_mode: String, // "", "peer", "split", "pool"
    pub gpu_share: String,
    pub peer_reserve_mib: String,

    // Context & KV cache
    pub max_context: u32,
    pub kv: String, // fp16, int8, nvfp4, k8v4, k8v5, fp8, f32
    pub kv_resident: u32,
    pub kv_pool: String, // "true", "full", or integer token count
    pub max_running: u32,
    pub rope_scaling: String, // "", "none", "linear", "yarn"
    pub rope_scale: String,
    pub rope_freq_base: String,
    pub rope_freq_scale: String,
    pub yarn_orig_ctx: String,
    pub yarn_ext_factor: String,
    pub yarn_attn_factor: String,
    pub yarn_beta_fast: String,
    pub yarn_beta_slow: String,

    // Drafting & Prompt Processing
    pub spec: u32,
    pub drafter: String, // "", "dmtp", "dflash2", "mtp"
    pub suffix_draft: u32,
    pub mtp_max_t: String,
    pub mtp_window: String,
    pub relaxed_drafting: String, // "", "true", or float
    pub route_tail_skip: String,
    pub route_prior: String,
    pub prefill: String, // "", "auto", "auto:8192", ..., or token count
    pub prefill_cpu_share: String,
    pub short_read: String,
    pub no_prompt_skip: bool,

    // Expert Cache & Memory
    pub vram_reserve_mib: String,
    pub ram_reserve_mib: u32,
    pub resident_experts: bool,
    pub resident_budget_gib: String,
    pub mmap_experts: bool,
    pub expert_cache: String, // "", "auto", or count
    pub ple_io: String,       // "", "direct", "ram"
    pub ple_row_cache: String,
    pub ple_inflight: String,
    pub adapt_every: String,
    pub adapt_swaps: String,
    pub adapt_decay: String,

    // Conversation Cache
    pub prompt_cache: u32,
    pub checkpoint_pool_mib: String,
    pub prompt_cache_every: String,
    pub prompt_cache_root: String,
    pub conversation_cache_mib: u32,
    pub conversation_cache_slots: u32,
    pub conversation_cache_min_free_mib: String,
    pub conversation_cache_min_tokens: String,
    pub conversation_cache_eviction: String, // "lru", "value"
    pub conversation_cache_disk_mib: u32,
    pub conversation_cache_disk_min_tokens: String,
    pub conversation_cache_dir: String,

    // Vision
    pub vision: String, // "off", "dynamic", "cpu", or GPU index
    pub vision_exe: String,
    pub media_cache: bool,
    pub video_max_tokens: String,
    pub image_url_hosts: String,
    pub image_dirs: String,

    // Sampling & Thinking defaults
    pub temperature: String,
    pub top_p: String,
    pub top_k: String,
    pub min_p: String,
    pub repetition_penalty: String,
    pub presence_penalty: String,
    pub frequency_penalty: String,
    pub penalty_last_n: String,
    pub seed: String,
    pub thinking_temperature: String,
    pub reasoning_effort: String, // "", "none", "low", "medium", "high", "xhigh", "max"
    pub reasoning_budget_tokens: String,
    pub thinking_loop_tokens: String,
    pub thinking_max_codeblocks: String,
    pub answer_room: String,

    // Raw extra CLI flags
    pub extra_args: String,
}

impl Default for BasaltConfig {
    fn default() -> Self {
        Self::default_generic()
    }
}

impl BasaltConfig {
    /// Clean, machine-agnostic default configuration
    pub fn default_generic() -> Self {
        Self {
            basalt_dir: String::new(),
            model_path: String::new(),
            alias: String::new(),
            run_uv_sync: false,

            host: "127.0.0.1".to_string(),
            port: 8080,
            api_key: String::new(),
            api_key_file: String::new(),
            web_host: "127.0.0.1".to_string(),
            web_port: String::new(),
            allowed_hosts: String::new(),
            cors_origins: String::new(),
            max_payload_mib: 256,
            max_queue: String::new(),
            queue_timeout: String::new(),
            fit_max_tokens: false,
            lazy: false,
            open_browser: false,
            debug: false,
            request_lines: false,
            idle_unload: String::new(),
            stall_seconds: 60,
            grammar: true,
            gbnf_grammar: false,
            more_samplers: false,
            script_filter: "off".to_string(),

            gpu: String::new(),
            gpu_mode: String::new(),
            gpu_share: String::new(),
            peer_reserve_mib: String::new(),

            max_context: 131_072,
            kv: "int8".to_string(),
            kv_resident: 0,
            kv_pool: String::new(),
            max_running: 1,
            rope_scaling: String::new(),
            rope_scale: String::new(),
            rope_freq_base: String::new(),
            rope_freq_scale: String::new(),
            yarn_orig_ctx: String::new(),
            yarn_ext_factor: String::new(),
            yarn_attn_factor: String::new(),
            yarn_beta_fast: String::new(),
            yarn_beta_slow: String::new(),

            spec: 8,
            drafter: String::new(),
            suffix_draft: 3,
            mtp_max_t: String::new(),
            mtp_window: String::new(),
            relaxed_drafting: String::new(),
            route_tail_skip: String::new(),
            route_prior: String::new(),
            prefill: String::new(),
            prefill_cpu_share: String::new(),
            short_read: String::new(),
            no_prompt_skip: false,

            vram_reserve_mib: String::new(),
            ram_reserve_mib: 2048,
            resident_experts: false,
            resident_budget_gib: String::new(),
            mmap_experts: false,
            expert_cache: String::new(),
            ple_io: String::new(),
            ple_row_cache: String::new(),
            ple_inflight: String::new(),
            adapt_every: String::new(),
            adapt_swaps: String::new(),
            adapt_decay: String::new(),

            prompt_cache: 6,
            checkpoint_pool_mib: String::new(),
            prompt_cache_every: String::new(),
            prompt_cache_root: String::new(),
            conversation_cache_mib: 0,
            conversation_cache_slots: 4,
            conversation_cache_min_free_mib: String::new(),
            conversation_cache_min_tokens: String::new(),
            conversation_cache_eviction: "lru".to_string(),
            conversation_cache_disk_mib: 0,
            conversation_cache_disk_min_tokens: String::new(),
            conversation_cache_dir: String::new(),

            vision: "off".to_string(),
            vision_exe: String::new(),
            media_cache: false,
            video_max_tokens: String::new(),
            image_url_hosts: String::new(),
            image_dirs: String::new(),

            temperature: String::new(),
            top_p: String::new(),
            top_k: String::new(),
            min_p: String::new(),
            repetition_penalty: String::new(),
            presence_penalty: String::new(),
            frequency_penalty: String::new(),
            penalty_last_n: String::new(),
            seed: String::new(),
            thinking_temperature: String::new(),
            reasoning_effort: String::new(),
            reasoning_budget_tokens: String::new(),
            thinking_loop_tokens: String::new(),
            thinking_max_codeblocks: String::new(),
            answer_room: String::new(),

            extra_args: String::new(),
        }
    }

    pub fn basalt_exe_path(&self) -> PathBuf {
        // the engine binary is basalt.exe on Windows, basalt elsewhere (CMake release layout: bin/)
        let name = if cfg!(windows) {
            "basalt.exe"
        } else {
            "basalt"
        };
        Path::new(self.basalt_dir.trim()).join("bin").join(name)
    }

    pub fn model_filename(&self) -> String {
        Path::new(self.model_path.trim())
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("No model selected")
            .to_string()
    }

    pub fn local_url(&self) -> String {
        format!("http://{}:{}", url_host(&self.host), self.port)
    }

    #[allow(dead_code)]
    pub fn health_url(&self) -> String {
        format!("http://{}:{}/health", url_host(&self.host), self.port)
    }

    /// The key the server will actually accept: first line of `api_key_file`
    /// (Basalt semantics), falling back to `api_key` when the file is
    /// unreadable or its first line is blank. Same precedence as `build_args`.
    pub fn effective_api_key(&self) -> String {
        if !self.api_key_file.trim().is_empty() {
            if let Ok(text) = fs::read_to_string(self.api_key_file.trim()) {
                let key = text.lines().next().unwrap_or("").trim();
                if !key.is_empty() {
                    return key.to_string();
                }
            }
        }
        self.api_key.trim().to_string()
    }

    fn push_opt_str(args: &mut Vec<String>, flag: &str, val: &str) {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            args.push(flag.to_string());
            args.push(trimmed.to_string());
        }
    }

    fn push_csv(args: &mut Vec<String>, flag: &str, val: &str) {
        for item in val.split(',') {
            let trimmed = item.trim();
            if !trimmed.is_empty() {
                args.push(flag.to_string());
                args.push(trimmed.to_string());
            }
        }
    }

    /// Build exact CLI argument list for `basalt.exe serve ...`
    pub fn build_args(&self) -> Vec<String> {
        let mut args = Vec::new();
        args.push("serve".to_string());
        args.push(self.model_path.trim().to_string());

        // Alias
        Self::push_opt_str(&mut args, "--alias", &self.alias);

        // Context & KV
        if !self.kv.trim().is_empty() {
            args.push("--kv".to_string());
            args.push(self.kv.trim().to_string());
        }
        args.push("--max-context".to_string());
        args.push(self.max_context.to_string());

        if self.kv_resident > 0 {
            args.push("--kv-resident".to_string());
            args.push(self.kv_resident.to_string());
        }
        Self::push_opt_str(&mut args, "--kv-pool", &self.kv_pool);
        if self.max_running > 1 {
            args.push("--max-running".to_string());
            args.push(self.max_running.to_string());
        }

        // RoPE / YaRN
        if !self.rope_scaling.trim().is_empty() && self.rope_scaling != "default" {
            Self::push_opt_str(&mut args, "--rope-scaling", &self.rope_scaling);
        }
        Self::push_opt_str(&mut args, "--rope-scale", &self.rope_scale);
        Self::push_opt_str(&mut args, "--rope-freq-base", &self.rope_freq_base);
        Self::push_opt_str(&mut args, "--rope-freq-scale", &self.rope_freq_scale);
        Self::push_opt_str(&mut args, "--yarn-orig-ctx", &self.yarn_orig_ctx);
        Self::push_opt_str(&mut args, "--yarn-ext-factor", &self.yarn_ext_factor);
        Self::push_opt_str(&mut args, "--yarn-attn-factor", &self.yarn_attn_factor);
        Self::push_opt_str(&mut args, "--yarn-beta-fast", &self.yarn_beta_fast);
        Self::push_opt_str(&mut args, "--yarn-beta-slow", &self.yarn_beta_slow);

        // Drafting & Prompt
        args.push("--spec".to_string());
        args.push(self.spec.to_string());
        Self::push_opt_str(&mut args, "--drafter", &self.drafter);
        if self.suffix_draft != 3 {
            args.push("--suffix-draft".to_string());
            args.push(self.suffix_draft.to_string());
        }
        Self::push_opt_str(&mut args, "--mtp-max-t", &self.mtp_max_t);
        Self::push_opt_str(&mut args, "--mtp-window", &self.mtp_window);
        Self::push_opt_str(&mut args, "--relaxed-drafting", &self.relaxed_drafting);
        Self::push_opt_str(&mut args, "--route-tail-skip", &self.route_tail_skip);
        Self::push_opt_str(&mut args, "--route-prior", &self.route_prior);
        Self::push_opt_str(&mut args, "--prefill", &self.prefill);
        Self::push_opt_str(&mut args, "--prefill-cpu-share", &self.prefill_cpu_share);
        Self::push_opt_str(&mut args, "--short-read", &self.short_read);
        if self.no_prompt_skip {
            args.push("--no-prompt-skip".to_string());
        }

        // Memory & Experts
        Self::push_opt_str(&mut args, "--vram-reserve-mib", &self.vram_reserve_mib);
        if self.ram_reserve_mib != 2048 {
            args.push("--ram-reserve-mib".to_string());
            args.push(self.ram_reserve_mib.to_string());
        }
        if self.resident_experts {
            args.push("--resident-experts".to_string());
        }
        Self::push_opt_str(
            &mut args,
            "--resident-budget-gib",
            &self.resident_budget_gib,
        );
        if self.mmap_experts {
            args.push("--mmap-experts".to_string());
        }
        Self::push_opt_str(&mut args, "--expert-cache", &self.expert_cache);
        Self::push_opt_str(&mut args, "--ple-io", &self.ple_io);
        Self::push_opt_str(&mut args, "--ple-row-cache", &self.ple_row_cache);
        Self::push_opt_str(&mut args, "--ple-inflight", &self.ple_inflight);
        Self::push_opt_str(&mut args, "--adapt-every", &self.adapt_every);
        Self::push_opt_str(&mut args, "--adapt-swaps", &self.adapt_swaps);
        Self::push_opt_str(&mut args, "--adapt-decay", &self.adapt_decay);

        // Conversation Cache
        if self.prompt_cache != 6 {
            args.push("--prompt-cache".to_string());
            args.push(self.prompt_cache.to_string());
        }
        Self::push_opt_str(
            &mut args,
            "--checkpoint-pool-mib",
            &self.checkpoint_pool_mib,
        );
        Self::push_opt_str(&mut args, "--prompt-cache-every", &self.prompt_cache_every);
        Self::push_opt_str(&mut args, "--prompt-cache-root", &self.prompt_cache_root);
        if self.conversation_cache_mib > 0 {
            args.push("--conversation-cache-mib".to_string());
            args.push(self.conversation_cache_mib.to_string());
            if self.conversation_cache_slots != 4 {
                args.push("--conversation-cache-slots".to_string());
                args.push(self.conversation_cache_slots.to_string());
            }
            if !self.conversation_cache_eviction.is_empty()
                && self.conversation_cache_eviction != "lru"
            {
                args.push("--conversation-cache-eviction".to_string());
                args.push(self.conversation_cache_eviction.clone());
            }
        }
        Self::push_opt_str(
            &mut args,
            "--conversation-cache-min-free-mib",
            &self.conversation_cache_min_free_mib,
        );
        Self::push_opt_str(
            &mut args,
            "--conversation-cache-min-tokens",
            &self.conversation_cache_min_tokens,
        );
        if self.conversation_cache_disk_mib > 0 {
            args.push("--conversation-cache-disk-mib".to_string());
            args.push(self.conversation_cache_disk_mib.to_string());
        }
        Self::push_opt_str(
            &mut args,
            "--conversation-cache-disk-min-tokens",
            &self.conversation_cache_disk_min_tokens,
        );
        Self::push_opt_str(
            &mut args,
            "--conversation-cache-dir",
            &self.conversation_cache_dir,
        );

        // GPUs
        Self::push_opt_str(&mut args, "--gpu", &self.gpu);
        Self::push_opt_str(&mut args, "--gpu-mode", &self.gpu_mode);
        Self::push_opt_str(&mut args, "--gpu-share", &self.gpu_share);
        Self::push_opt_str(&mut args, "--peer-reserve-mib", &self.peer_reserve_mib);

        // Vision
        if !self.vision.trim().is_empty() && self.vision.trim() != "off" {
            args.push("--vision".to_string());
            args.push(self.vision.trim().to_string());
            Self::push_opt_str(&mut args, "--vision-exe", &self.vision_exe);
            if self.media_cache {
                args.push("--media-cache".to_string());
            }
            Self::push_opt_str(&mut args, "--video-max-tokens", &self.video_max_tokens);
        }
        Self::push_csv(&mut args, "--image-url-host", &self.image_url_hosts);
        Self::push_csv(&mut args, "--image-dir", &self.image_dirs);

        // Server & API
        args.push("--host".to_string());
        args.push(self.host.trim().to_string());
        args.push("--port".to_string());
        args.push(self.port.to_string());

        if !self.api_key_file.trim().is_empty() {
            args.push("--api-key-file".to_string());
            args.push(self.api_key_file.trim().to_string());
        } else if !self.api_key.trim().is_empty() {
            args.push("--api-key".to_string());
            args.push(self.api_key.trim().to_string());
        }

        if !self.web_port.trim().is_empty() {
            Self::push_opt_str(&mut args, "--web-host", &self.web_host);
            Self::push_opt_str(&mut args, "--web-port", &self.web_port);
        }
        Self::push_csv(&mut args, "--allowed-host", &self.allowed_hosts);
        Self::push_csv(&mut args, "--cors-origin", &self.cors_origins);
        if self.max_payload_mib != 256 {
            args.push("--max-payload-mib".to_string());
            args.push(self.max_payload_mib.to_string());
        }
        Self::push_opt_str(&mut args, "--max-queue", &self.max_queue);
        Self::push_opt_str(&mut args, "--queue-timeout", &self.queue_timeout);
        if self.fit_max_tokens {
            args.push("--fit-max-tokens".to_string());
        }
        if self.lazy {
            args.push("--lazy".to_string());
        }
        if self.open_browser {
            args.push("--open".to_string());
        }
        if self.debug {
            args.push("--debug".to_string());
        }
        if self.request_lines {
            args.push("--request-lines".to_string());
        }
        Self::push_opt_str(&mut args, "--idle-unload", &self.idle_unload);
        if self.stall_seconds != 60 {
            args.push("--stall-seconds".to_string());
            args.push(self.stall_seconds.to_string());
        }
        if !self.grammar {
            args.push("--no-grammar".to_string());
        }
        if self.gbnf_grammar {
            args.push("--gbnf-grammar".to_string());
            args.push("on".to_string());
        }
        if self.more_samplers {
            args.push("--more-samplers".to_string());
            args.push("on".to_string());
        }
        if !self.script_filter.trim().is_empty() && self.script_filter.trim() != "off" {
            args.push("--script-filter".to_string());
            args.push(self.script_filter.trim().to_string());
        }

        // Sampling & Thinking
        Self::push_opt_str(&mut args, "--temperature", &self.temperature);
        Self::push_opt_str(&mut args, "--top-p", &self.top_p);
        Self::push_opt_str(&mut args, "--top-k", &self.top_k);
        Self::push_opt_str(&mut args, "--min-p", &self.min_p);
        Self::push_opt_str(&mut args, "--repetition-penalty", &self.repetition_penalty);
        Self::push_opt_str(&mut args, "--presence-penalty", &self.presence_penalty);
        Self::push_opt_str(&mut args, "--frequency-penalty", &self.frequency_penalty);
        Self::push_opt_str(&mut args, "--penalty-last-n", &self.penalty_last_n);
        Self::push_opt_str(&mut args, "--seed", &self.seed);
        Self::push_opt_str(
            &mut args,
            "--thinking-temperature",
            &self.thinking_temperature,
        );
        Self::push_opt_str(&mut args, "--reasoning-effort", &self.reasoning_effort);
        Self::push_opt_str(
            &mut args,
            "--reasoning-budget-tokens",
            &self.reasoning_budget_tokens,
        );
        Self::push_opt_str(
            &mut args,
            "--thinking-loop-tokens",
            &self.thinking_loop_tokens,
        );
        Self::push_opt_str(
            &mut args,
            "--thinking-max-codeblocks",
            &self.thinking_max_codeblocks,
        );
        Self::push_opt_str(&mut args, "--answer-room", &self.answer_room);

        // Extra raw CLI flags (supports simple quoted tokens)
        for token in split_cli_tokens(&self.extra_args) {
            args.push(token);
        }

        args
    }

    /// Human-readable command line for the UI, logs and copy button. Secret
    /// values are masked so a copied/logged preview never leaks the API key.
    pub fn build_command_preview(&self) -> String {
        let exe = self.basalt_exe_path();
        let mut parts = vec![quote_if_needed(&exe.to_string_lossy())];
        for arg in mask_secret_args(&self.build_args(), &self.api_key) {
            parts.push(quote_if_needed(&arg));
        }
        parts.join(" ")
    }

    pub fn export_bat(&self) -> String {
        let mut bat = String::new();
        bat.push_str("@echo off\r\nsetlocal DisableDelayedExpansion\r\n\r\n");
        bat.push_str(&format!(
            "set \"BASALT_DIR={}\"\r\n",
            bat_set_value(self.basalt_dir.trim())
        ));
        bat.push_str("set \"BASALT=%BASALT_DIR%\\bin\\basalt.exe\"\r\n");
        bat.push_str(&format!(
            "set \"MODEL={}\"\r\n",
            bat_set_value(self.model_path.trim())
        ));
        bat.push_str(&format!("set \"PORT={}\"\r\n", self.port));
        if !self.api_key.trim().is_empty() {
            bat.push_str(&format!(
                "set \"API_KEY={}\"\r\n",
                bat_set_value(self.api_key.trim())
            ));
        }
        bat.push_str("\r\ncd /d \"%BASALT_DIR%\"\r\n\r\n");
        if self.run_uv_sync {
            bat.push_str("echo Syncing Python environment...\r\n");
            bat.push_str("uv sync\r\n");
            bat.push_str("if errorlevel 1 (\r\n    echo uv sync failed.\r\n    pause\r\n    exit /b 1\r\n)\r\n\r\n");
        }
        bat.push_str("echo Starting Basalt on port %PORT%...\r\n");
        let args = self.build_args();
        let mut cmd_parts = vec!["\"%BASALT%\"".to_string()];
        for a in args {
            if a == self.model_path.trim() {
                cmd_parts.push("\"%MODEL%\"".to_string());
            } else if !self.api_key.trim().is_empty() && a == self.api_key.trim() {
                cmd_parts.push("\"%API_KEY%\"".to_string());
            } else {
                cmd_parts.push(quote_for_bat(&a));
            }
        }
        bat.push_str(&cmd_parts.join(" "));
        bat.push_str("\r\n\r\nif errorlevel 1 (\r\n    echo Basalt exited with an error.\r\n    pause\r\n)\r\n");
        bat
    }

    pub fn export_basalt_json(&self) -> String {
        let mut entry = serde_json::Map::new();
        entry.insert(
            "model".into(),
            serde_json::Value::String(self.model_path.trim().to_string()),
        );
        if !self.alias.trim().is_empty() {
            entry.insert(
                "alias".into(),
                serde_json::Value::String(self.alias.trim().to_string()),
            );
        }
        entry.insert("max-context".into(), serde_json::json!(self.max_context));
        if !self.kv.trim().is_empty() {
            entry.insert(
                "kv".into(),
                serde_json::Value::String(self.kv.trim().to_string()),
            );
        }
        entry.insert("spec".into(), serde_json::json!(self.spec));
        if self.kv_resident > 0 {
            entry.insert("kv-resident".into(), serde_json::json!(self.kv_resident));
        }
        if self.max_running > 1 {
            entry.insert("max-running".into(), serde_json::json!(self.max_running));
        }
        if !self.gpu.trim().is_empty() {
            entry.insert(
                "gpu".into(),
                serde_json::Value::String(self.gpu.trim().to_string()),
            );
        }
        if !self.gpu_mode.trim().is_empty() {
            entry.insert(
                "gpu-mode".into(),
                serde_json::Value::String(self.gpu_mode.trim().to_string()),
            );
        }
        if !self.vision.trim().is_empty() && self.vision.trim() != "off" {
            entry.insert(
                "vision".into(),
                serde_json::Value::String(self.vision.trim().to_string()),
            );
        }
        if !self.reasoning_effort.trim().is_empty() {
            entry.insert(
                "reasoning-effort".into(),
                serde_json::Value::String(self.reasoning_effort.trim().to_string()),
            );
        }

        let mut server = serde_json::Map::new();
        server.insert(
            "host".into(),
            serde_json::Value::String(self.host.trim().to_string()),
        );
        server.insert("port".into(), serde_json::json!(self.port));
        if self.debug {
            server.insert("debug".into(), serde_json::json!(true));
        }
        if self.lazy {
            server.insert("lazy".into(), serde_json::json!(true));
        }
        if self.open_browser {
            server.insert("open".into(), serde_json::json!(true));
        }

        let root = serde_json::json!({
            "version": 2,
            "models": [entry],
            "server": server
        });
        serde_json::to_string_pretty(&root).unwrap_or_default()
    }
}

/// Quote an argument for the readable command preview: whitespace, quotes or
/// any cmd.exe metacharacter force double quotes (with `\"` for inner quotes).
fn quote_if_needed(s: &str) -> String {
    let needs_quotes = s.is_empty()
        || s.chars().any(|c| {
            c.is_whitespace()
                || matches!(c, '"' | '&' | '|' | '<' | '>' | '^' | '(' | ')' | '%' | '!')
        });
    if needs_quotes {
        format!("\"{}\"", s.replace('"', "\\\""))
    } else {
        s.to_string()
    }
}

fn is_api_key_flag(flag: &str) -> bool {
    flag.eq_ignore_ascii_case("--api-key") || flag.eq_ignore_ascii_case("--api_key")
}

/// Replace API-key values in an argument list with `****`: both the configured
/// `api_key` wherever it appears and any `--api-key VALUE` / `--api-key=VALUE`
/// written into the extra args field.
fn mask_secret_args(args: &[String], api_key: &str) -> Vec<String> {
    let key = api_key.trim();
    let mut out = Vec::with_capacity(args.len());
    let mut mask_next = false;
    for arg in args {
        if mask_next {
            out.push("****".to_string());
            mask_next = false;
            continue;
        }
        if is_api_key_flag(arg) {
            mask_next = true;
            out.push(arg.clone());
            continue;
        }
        if let Some((flag, _)) = arg.split_once('=') {
            if is_api_key_flag(flag) {
                out.push(format!("{flag}=****"));
                continue;
            }
        }
        if !key.is_empty() && arg == key {
            out.push("****".to_string());
        } else {
            out.push(arg.clone());
        }
    }
    out
}

/// Escape one value for `set "NAME=value"` in a batch file: `%` is doubled so
/// cmd does not expand it, and `"` (impossible in Windows paths) is dropped so
/// it cannot terminate the quoted form. Callers run under
/// `setlocal DisableDelayedExpansion`, so `!` is literal.
fn bat_set_value(value: &str) -> String {
    value.replace('%', "%%").replace('"', "")
}

/// Quote one argument for use on a batch file's command line. `%` is doubled
/// (batch expansion still applies inside quotes); the CRT rules for
/// backslashes and quotes are applied so embedded spaces, `&`, `|`, `^`, `(`, `)`
/// and quotes reach the child process verbatim.
fn quote_for_bat(s: &str) -> String {
    crt_quote_token(&s.replace('%', "%%"))
}

/// Quote one argv token so [`split_cli_tokens`] reads it back verbatim, using
/// the Windows CRT rules (quotes only when needed; backslashes doubled before
/// an embedded quote or the closing quote).
fn crt_quote_token(s: &str) -> String {
    let needs_quotes = s.is_empty()
        || s.chars().any(|c| {
            c.is_whitespace()
                || matches!(
                    c,
                    '&' | '|' | '<' | '>' | '^' | '(' | ')' | '!' | ',' | ';' | '=' | '"' | '%'
                )
        });
    if !needs_quotes {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for c in s.chars() {
        match c {
            '\\' => {
                backslashes += 1;
                out.push('\\');
            }
            '"' => {
                // 2n+1 backslashes before a quote -> n backslashes + literal quote.
                out.extend(std::iter::repeat_n('\\', backslashes + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                backslashes = 0;
                out.push(c);
            }
        }
    }
    // Backslashes before the closing quote must be doubled (2n -> n literal).
    out.extend(std::iter::repeat_n('\\', backslashes));
    out.push('"');
    out
}

/// Drop `--api-key VALUE`, `--api-key=VALUE` and `--api_key ...` from raw extra
/// args, re-quoting what remains so the field still round-trips.
fn strip_secret_extra_args(extra_args: &str) -> String {
    let mut kept = Vec::new();
    let mut skip_next = false;
    for token in split_cli_tokens(extra_args) {
        if skip_next {
            skip_next = false;
            continue;
        }
        if is_api_key_flag(&token) {
            skip_next = true;
            continue;
        }
        if let Some((flag, _)) = token.split_once('=') {
            if is_api_key_flag(flag) {
                continue;
            }
        }
        kept.push(crt_quote_token(&token));
    }
    kept.join(" ")
}

/// Presets stripped of secrets, safe to write into a shareable library file:
/// API key, key-file path and inline `--api-key` extra flags are removed.
pub fn presets_without_secrets(profiles: &[SavedProfile]) -> Vec<SavedProfile> {
    profiles
        .iter()
        .map(|p| {
            let mut p = p.clone();
            p.config.api_key.clear();
            p.config.api_key_file.clear();
            p.config.extra_args = strip_secret_extra_args(&p.config.extra_args);
            p
        })
        .collect()
}

/// Split the extra-args field into argv using the Windows CRT rules: quotes
/// group text, `\"` is a literal quote, backslashes before a quote follow the
/// 2n/2n+1 rule, and an unterminated quote runs to the end of the input.
fn split_cli_tokens(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut in_quotes = false;
    let mut backslashes = 0usize;
    for c in input.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                current.extend(std::iter::repeat_n('\\', backslashes / 2));
                if backslashes % 2 == 1 {
                    current.push('"');
                } else {
                    in_quotes = !in_quotes;
                }
                backslashes = 0;
                in_token = true;
            }
            ' ' | '\t' | '\n' | '\r' if !in_quotes => {
                if backslashes > 0 {
                    current.extend(std::iter::repeat_n('\\', backslashes));
                    backslashes = 0;
                    in_token = true;
                }
                if in_token {
                    tokens.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            _ => {
                current.extend(std::iter::repeat_n('\\', backslashes));
                backslashes = 0;
                current.push(c);
                in_token = true;
            }
        }
    }
    if backslashes > 0 {
        current.extend(std::iter::repeat_n('\\', backslashes));
        in_token = true;
    }
    if in_token {
        tokens.push(current);
    }
    tokens
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedProfile {
    pub name: String,
    pub config: BasaltConfig,
    /// Stable identity used to target the right preset even when the list
    /// changes while a confirmation dialog is open. Assigned on load for old
    /// files that predate this field (`id == 0`).
    #[serde(default)]
    pub id: u64,
}

/// App-level behavior settings (independent of the engine config).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub auto_save: bool,
    pub confirm_stop: bool,
    pub log_limit: usize,
    pub ui_scale: f32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            auto_save: true,
            confirm_stop: true,
            log_limit: 4000,
            ui_scale: 1.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppStore {
    pub active_config: BasaltConfig,
    pub profiles: Vec<SavedProfile>,
    pub models_dir: String,
    pub settings: AppSettings,
}

impl Default for AppStore {
    fn default() -> Self {
        let base = BasaltConfig::default_generic();

        let mut balanced = base.clone();
        balanced.max_context = 262_144;
        balanced.kv = "int8".to_string();
        balanced.spec = 8;

        let mut max_ctx = base.clone();
        max_ctx.max_context = 1_048_576;
        max_ctx.kv = "int8".to_string();
        max_ctx.spec = 8;

        let mut ultra_low_vram = base.clone();
        ultra_low_vram.max_context = 1_048_576;
        ultra_low_vram.kv = "nvfp4".to_string();
        ultra_low_vram.spec = 8;

        Self {
            active_config: base.clone(),
            models_dir: String::new(),
            settings: AppSettings::default(),
            profiles: vec![
                SavedProfile {
                    id: 1,
                    name: "Fast (128K • int8)".to_string(),
                    config: base,
                },
                SavedProfile {
                    id: 2,
                    name: "Balanced (256K • int8)".to_string(),
                    config: balanced,
                },
                SavedProfile {
                    id: 3,
                    name: "Full Context (1M • int8)".to_string(),
                    config: max_ctx,
                },
                SavedProfile {
                    id: 4,
                    name: "Ultra Low VRAM (1M • nvfp4)".to_string(),
                    config: ultra_low_vram,
                },
            ],
        }
    }
}

/// First free backup path for a config file that failed to parse: `<name>.bak`
/// when free, otherwise a timestamped, never-overwriting `<name>.<stamp>-N.bak`.
fn unique_backup_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "config".to_string());
    let first = path.with_file_name(format!("{name}.bak"));
    if !first.exists() {
        return first;
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let mut n = 1u32;
    loop {
        let candidate = path.with_file_name(format!("{name}.{stamp}-{n}.bak"));
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}

const CONFIG_FILE_NAME: &str = "basalt_studio_config.json";

/// Directory for the config when the folder next to the executable is not
/// writable (e.g. Program Files): `%APPDATA%\Basalt Studio` on Windows,
/// `$XDG_CONFIG_HOME/basalt-studio` or `~/.config/basalt-studio` elsewhere.
fn user_config_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("APPDATA")
            .or_else(|| std::env::var_os("LOCALAPPDATA"))
            .map(PathBuf::from)
            .map(|d| d.join("Basalt Studio"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|d| d.join("basalt-studio"))
    }
}

/// Can a file be created in `dir`? Probes with a unique scratch file that is
/// removed right away. Used once at startup to choose the config location.
fn dir_is_writable(dir: &Path) -> bool {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let probe = dir.join(format!(
        ".basalt-studio-write-test-{}-{nanos}",
        std::process::id()
    ));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn resolve_config_path(exe_dir: Option<&Path>, fallback_dir: Option<&Path>) -> PathBuf {
    let writable = exe_dir.map(dir_is_writable).unwrap_or(false);
    resolve_config_path_with(exe_dir, fallback_dir, writable)
}

/// Pick the config file to use:
/// - a portable config beside the exe is authoritative while that folder is
///   writable (the historical location, kept for compatibility);
/// - if the folder is read-only, use the per-user directory, copying the
///   portable file there once so the first run does not lose its settings;
/// - if no config exists yet, prefer the exe folder when writable, else the
///   per-user directory;
/// - with no usable location at all, fall back to a relative file name.
fn resolve_config_path_with(
    exe_dir: Option<&Path>,
    fallback_dir: Option<&Path>,
    exe_writable: bool,
) -> PathBuf {
    let exe_cfg = exe_dir.map(|d| d.join(CONFIG_FILE_NAME));
    let fb_cfg = fallback_dir.map(|d| d.join(CONFIG_FILE_NAME));

    if let (Some(exe_cfg), Some(fb_cfg)) = (&exe_cfg, &fb_cfg) {
        if exe_cfg.is_file() {
            if exe_writable {
                return exe_cfg.clone();
            }
            if !fb_cfg.exists() {
                if let Some(parent) = fb_cfg.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::copy(exe_cfg, fb_cfg);
            }
            if fb_cfg.is_file() {
                return fb_cfg.clone();
            }
            return exe_cfg.clone();
        }
    }
    // A config already living in the per-user directory stays there even if
    // the exe folder later becomes writable (avoid splitting into two files).
    if let Some(fb) = &fb_cfg {
        if fb.is_file() {
            return fb.clone();
        }
    }
    if let Some(exe) = &exe_cfg {
        if exe_writable {
            return exe.clone();
        }
    }
    if let Some(fb) = &fb_cfg {
        return fb.clone();
    }
    exe_cfg.unwrap_or_else(|| PathBuf::from(CONFIG_FILE_NAME))
}

impl AppStore {
    /// Config file in use. Resolved once per process: a portable file beside
    /// the exe when that folder is writable, otherwise the per-user data
    /// directory (see [`resolve_config_path_with`]).
    pub fn config_path() -> PathBuf {
        static RESOLVED: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        RESOLVED
            .get_or_init(|| {
                let exe_dir = std::env::current_exe()
                    .ok()
                    .and_then(|exe| exe.parent().map(Path::to_path_buf));
                let fallback = user_config_dir();
                resolve_config_path(exe_dir.as_deref(), fallback.as_deref())
            })
            .clone()
    }

    /// Next unused preset id (max + 1).
    pub fn next_profile_id(&self) -> u64 {
        self.profiles.iter().map(|p| p.id).max().unwrap_or(0) + 1
    }

    /// Give every preset a unique, non-zero id. Old config files have no ids
    /// (serde default 0); imported libraries may carry colliding ids.
    pub fn normalize_profiles(&mut self) {
        let mut next = self.profiles.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        let mut seen = std::collections::HashSet::new();
        for p in &mut self.profiles {
            if p.id == 0 || !seen.insert(p.id) {
                p.id = next;
                next += 1;
                seen.insert(p.id);
            }
        }
    }

    /// Load the store, returning a user-facing warning when something went wrong.
    pub fn load() -> (Self, Option<String>) {
        Self::load_with_report(&Self::config_path())
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&Self::config_path())
    }

    /// Atomic save: write a .tmp beside the target, then rename into place.
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config");
        let tmp = path.with_file_name(format!("{}.tmp", name));
        fs::write(&tmp, json).map_err(|e| e.to_string())?;
        if let Err(e) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(e.to_string());
        }
        Ok(())
    }

    #[allow(dead_code)]
    pub fn load_from(path: &Path) -> Self {
        Self::load_with_report(path).0
    }

    /// Load the store without ever clobbering a file it could not understand.
    ///
    /// - missing file → defaults, saved (best effort) so the next launch has a file
    /// - valid file → parsed, preset ids normalized
    /// - unreadable / non-UTF-8 → defaults kept in memory only, file left untouched
    /// - corrupt JSON → file renamed to a unique backup (never overwriting an
    ///   older `.bak`), defaults kept in memory only; nothing is written until
    ///   the user (or auto-save) actually changes something
    pub fn load_with_report(path: &Path) -> (Self, Option<String>) {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let store = Self::default();
                let warning = store
                    .save_to(path)
                    .err()
                    .map(|err| format!("Could not create config {}: {err}", path.display()));
                return (store, warning);
            }
            Err(e) => {
                let store = Self::default();
                let warning = Some(format!(
                    "Could not read config {}: {e}. Using defaults in memory; the file was left untouched.",
                    path.display()
                ));
                return (store, warning);
            }
        };
        match serde_json::from_str::<AppStore>(&text) {
            Ok(mut store) => {
                store.normalize_profiles();
                (store, None)
            }
            Err(e) => {
                let store = Self::default();
                let backup = unique_backup_path(path);
                let warning = match fs::rename(path, &backup) {
                    Ok(()) => Some(format!(
                        "Config {} was invalid ({e}); backed up to {}. Using defaults in memory.",
                        path.display(),
                        backup.display()
                    )),
                    Err(rename_err) => Some(format!(
                        "Config {} is invalid ({e}) and could not be backed up ({rename_err}). The file was left untouched; using defaults in memory.",
                        path.display()
                    )),
                };
                (store, warning)
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct ModelFileInfo {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
}

pub fn scan_models_dir(dir: &str) -> Vec<ModelFileInfo> {
    let mut found = Vec::new();
    let root = Path::new(dir.trim());
    if !root.exists() {
        return found;
    }
    collect_basalt_files(root, 0, &mut found);
    found.sort_by_key(|a| a.name.to_lowercase());
    found
}

fn collect_basalt_files(dir: &Path, depth: u8, out: &mut Vec<ModelFileInfo>) {
    if depth > 3 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !name.starts_with('.') {
                collect_basalt_files(&path, depth + 1, out);
            }
        } else if path.extension().and_then(|e| e.to_str()) == Some("basalt") {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("unknown.basalt")
                .to_string();
            out.push(ModelFileInfo {
                name,
                path: path.to_string_lossy().to_string(),
                size_bytes: size,
            });
        }
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MiB", b / MIB)
    } else {
        format!("{} B", bytes)
    }
}

pub fn format_context_short(tokens: u32) -> String {
    if tokens >= 1_048_576 {
        format!("{}M", tokens / 1_048_576)
    } else if tokens >= 1024 && tokens.is_multiple_of(1024) {
        format!("{}K", tokens / 1024)
    } else {
        tokens.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_backs_up_corrupt_file_instead_of_wiping() {
        let dir = std::env::temp_dir().join("basalt_studio_test_t1");
        std::fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("store.json");
        std::fs::write(&bad, "{ truncated json").unwrap();
        let store = AppStore::load_from(&bad);
        assert!(!store.profiles.is_empty()); // defaults đã recover
        assert!(bad.with_file_name("store.json.bak").exists()); // bản gốc được giữ
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn save_load_roundtrip() {
        let dir = std::env::temp_dir().join("basalt_studio_test_t1b");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("store.json");
        let mut store = AppStore::default();
        store.active_config.port = 9090;
        store.save_to(&path).unwrap();
        assert_eq!(AppStore::load_from(&path).active_config.port, 9090);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn effective_api_key_reads_first_line_of_key_file() {
        let dir = std::env::temp_dir().join("basalt_studio_test_t2a");
        std::fs::create_dir_all(&dir).unwrap();
        let key_file = dir.join("key.txt");
        std::fs::write(&key_file, "secret-key\n\n").unwrap();
        let mut cfg = BasaltConfig::default_generic();
        cfg.api_key_file = key_file.to_string_lossy().to_string();
        cfg.api_key = "***".to_string();
        assert_eq!(cfg.effective_api_key(), "secret-key");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn effective_api_key_falls_back_when_key_file_unreadable() {
        let mut cfg = BasaltConfig::default_generic();
        cfg.api_key_file = "/nonexistent/basalt_studio_test_t2_key.txt".to_string();
        cfg.api_key = "***".to_string();
        assert_eq!(cfg.effective_api_key(), "***");
    }

    #[test]
    fn effective_api_key_empty_when_both_missing() {
        let cfg = BasaltConfig::default_generic();
        assert_eq!(cfg.effective_api_key(), "");
    }

    fn has_flag_value(args: &[String], flag: &str, value: &str) -> bool {
        args.windows(2).any(|w| w[0] == flag && w[1] == value)
    }

    #[test]
    fn build_args_keeps_core_flags_and_skips_defaults() {
        let args = BasaltConfig::default_generic().build_args();
        assert!(has_flag_value(&args, "--max-context", "131072"));
        assert!(has_flag_value(&args, "--kv", "int8"));
        assert!(has_flag_value(&args, "--spec", "8"));
        assert!(has_flag_value(&args, "--host", "127.0.0.1"));
        assert!(has_flag_value(&args, "--port", "8080"));
        for flag in [
            "--suffix-draft",
            "--prompt-cache",
            "--ram-reserve-mib",
            "--max-running",
            "--kv-resident",
            "--api-key",
        ] {
            assert!(
                !args.iter().any(|a| a == flag),
                "default args must not contain {flag}"
            );
        }
    }

    #[test]
    fn build_args_emits_non_default_values() {
        let mut cfg = BasaltConfig::default_generic();
        cfg.suffix_draft = 5;
        cfg.prompt_cache = 0;
        cfg.kv_pool = "300k".to_string();
        let args = cfg.build_args();
        assert!(has_flag_value(&args, "--suffix-draft", "5"));
        assert!(has_flag_value(&args, "--prompt-cache", "0"));
        assert!(has_flag_value(&args, "--kv-pool", "300k"));
    }

    #[test]
    fn split_cli_tokens_respects_quotes() {
        assert_eq!(
            split_cli_tokens("--x \"a b\" --y"),
            vec!["--x".to_string(), "a b".to_string(), "--y".to_string()]
        );
        // Unterminated quote: quote chars are stripped, last token kept verbatim.
        assert_eq!(
            split_cli_tokens("--x \"abc"),
            vec!["--x".to_string(), "abc".to_string()]
        );
    }

    fn test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("basalt-config-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn load_missing_file_creates_defaults() {
        let dir = test_dir("missing");
        let path = dir.join("store.json");
        let (store, warning) = AppStore::load_with_report(&path);
        assert!(warning.is_none(), "{warning:?}");
        assert!(path.exists(), "missing config should be created");
        assert_eq!(store.active_config.port, 8080);
        assert!(store.profiles.iter().all(|p| p.id != 0));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn load_missing_creates_parent_directories() {
        let dir = test_dir("nested-parent").join("nested").join("deeper");
        let path = dir.join("store.json");
        let (store, warning) = AppStore::load_with_report(&path);
        assert!(warning.is_none(), "{warning:?}");
        assert!(path.is_file(), "defaults should be saved at {path:?}");
        assert_eq!(
            AppStore::load_from(&path).active_config.port,
            store.active_config.port
        );
        fs::remove_dir_all(dir.parent().unwrap().parent().unwrap()).ok();
    }

    #[test]
    fn export_basalt_json_never_includes_the_api_key() {
        let mut cfg = BasaltConfig::default_generic();
        cfg.api_key = "sk-json-secret".into();
        cfg.api_key_file = "/tmp/key.txt".into();
        let json = cfg.export_basalt_json();
        assert!(!json.contains("sk-json-secret"));
        assert!(!json.contains("api-key"));
        assert!(!json.contains("api_key"));
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["version"], 2);
        assert_eq!(v["server"]["host"], "127.0.0.1");
        assert_eq!(v["models"][0]["max-context"], cfg.max_context);
    }

    #[test]
    fn load_non_utf8_leaves_file_untouched_and_warns() {
        let dir = test_dir("nonutf8");
        let path = dir.join("store.json");
        let garbage = [0xffu8, 0xfe, 0x00, 0x7b, 0x80];
        fs::write(&path, garbage).unwrap();
        let (store, warning) = AppStore::load_with_report(&path);
        assert!(warning.is_some(), "must surface a warning");
        assert!(!store.profiles.is_empty());
        assert_eq!(
            fs::read(&path).unwrap(),
            garbage,
            "unreadable config must never be overwritten or renamed"
        );
        assert!(!dir.join("store.json.bak").exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn double_corrupt_keeps_both_backups() {
        let dir = test_dir("double-bak");
        let path = dir.join("store.json");
        fs::write(&path, "first corrupt").unwrap();
        let (_, w1) = AppStore::load_with_report(&path);
        assert!(w1.is_some());
        assert!(!path.exists());
        fs::write(&path, "second corrupt").unwrap();
        let (_, w2) = AppStore::load_with_report(&path);
        assert!(w2.is_some());
        let backups: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.ends_with(".bak"))
            .collect();
        assert_eq!(
            backups.len(),
            2,
            "each corrupt file gets its own backup: {backups:?}"
        );
        assert_eq!(
            fs::read_to_string(dir.join("store.json.bak")).unwrap(),
            "first corrupt"
        );
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn old_profiles_without_ids_get_unique_nonzero_ids() {
        let dir = test_dir("old-ids");
        let path = dir.join("store.json");
        let mut value = serde_json::to_value(AppStore::default()).unwrap();
        for p in value["profiles"].as_array_mut().unwrap() {
            p.as_object_mut().unwrap().remove("id");
        }
        fs::write(&path, serde_json::to_string(&value).unwrap()).unwrap();
        let (store, warning) = AppStore::load_with_report(&path);
        assert!(warning.is_none());
        let ids: Vec<u64> = store.profiles.iter().map(|p| p.id).collect();
        assert!(ids.iter().all(|&id| id != 0));
        let unique: std::collections::HashSet<u64> = ids.iter().copied().collect();
        assert_eq!(unique.len(), ids.len(), "ids must be unique: {ids:?}");
        assert_eq!(store.next_profile_id(), ids.iter().max().unwrap() + 1);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn colliding_profile_ids_are_renumbered() {
        let mut store = AppStore::default();
        store.profiles.push(SavedProfile {
            id: 1,
            name: "Copy".into(),
            config: BasaltConfig::default_generic(),
        });
        store.normalize_profiles();
        let unique: std::collections::HashSet<u64> = store.profiles.iter().map(|p| p.id).collect();
        assert_eq!(unique.len(), store.profiles.len());
        assert!(store.profiles.iter().all(|p| p.id != 0));
    }

    #[test]
    fn probe_host_maps_wildcards_to_loopback() {
        assert_eq!(probe_host(""), "127.0.0.1");
        assert_eq!(probe_host("0.0.0.0"), "127.0.0.1");
        assert_eq!(probe_host("::"), "::1");
        assert_eq!(probe_host("[::]"), "::1");
        assert_eq!(probe_host(" 127.0.0.2 "), "127.0.0.2");
        assert_eq!(probe_host("192.168.1.20"), "192.168.1.20");
        assert_eq!(url_host("::"), "[::1]");
        assert_eq!(url_host("0.0.0.0"), "127.0.0.1");
        assert_eq!(url_host("192.168.1.20"), "192.168.1.20");
    }

    #[test]
    fn local_url_follows_configured_host() {
        let mut cfg = BasaltConfig::default_generic();
        cfg.port = 9123;
        cfg.host = "0.0.0.0".into();
        assert_eq!(cfg.local_url(), "http://127.0.0.1:9123");
        cfg.host = "192.168.1.20".into();
        assert_eq!(cfg.local_url(), "http://192.168.1.20:9123");
    }

    #[test]
    fn command_preview_masks_api_keys() {
        let mut cfg = BasaltConfig::default_generic();
        cfg.api_key = "sk-configured-secret".into();
        cfg.extra_args = "--foo --api-key sk-inline-secret --api-key=sk-eq-secret".into();
        let preview = cfg.build_command_preview();
        for secret in ["sk-configured-secret", "sk-inline-secret", "sk-eq-secret"] {
            assert!(
                !preview.contains(secret),
                "preview leaked {secret}: {preview}"
            );
        }
        assert!(
            preview.contains("--api-key ****"),
            "masked flag should stay readable: {preview}"
        );
        assert!(preview.contains("--api-key=****"), "{preview}");
        // The real command line is untouched (runner uses build_args directly).
        let args = cfg.build_args();
        assert!(has_flag_value(&args, "--api-key", "sk-configured-secret"));
        assert!(args.iter().any(|a| a == "sk-inline-secret"));
    }

    #[test]
    fn export_bat_quotes_metacharacters_and_percent() {
        let mut cfg = BasaltConfig::default_generic();
        cfg.basalt_dir = r"C:\Tools & Stuff\100% (x86)".into();
        cfg.model_path = r"D:\Models\deep & fast %v2%.basalt".into();
        cfg.api_key = "k&ey%1".into();
        cfg.extra_args = r#"--prompt "say \"hi\"" --flag a&b"#.into();
        let bat = cfg.export_bat();

        assert!(bat.contains("setlocal DisableDelayedExpansion"));
        assert!(
            bat.contains(r#"set "BASALT_DIR=C:\Tools & Stuff\100%% (x86)""#),
            "{bat}"
        );
        assert!(
            bat.contains(r#"set "MODEL=D:\Models\deep & fast %%v2%%.basalt""#),
            "{bat}"
        );
        assert!(bat.contains(r#"set "API_KEY=k&ey%%1""#), "{bat}");
        assert!(bat.contains(r#""%MODEL%""#), "{bat}");
        assert!(bat.contains(r#""%API_KEY%""#), "{bat}");
        assert!(bat.contains(r#""say \"hi\"""#), "{bat}");
        assert!(bat.contains(r#""a&b""#), "{bat}");
        // The raw `%v2%` must never reach the batch file unescaped.
        assert!(!bat.contains(" %v2%"));
    }

    #[test]
    fn bat_set_value_drops_quotes_and_doubles_percent() {
        assert_eq!(bat_set_value(r#"a"b%c"#), "ab%%c");
    }

    #[test]
    fn preset_export_strips_api_keys() {
        let mut cfg = BasaltConfig::default_generic();
        cfg.model_path = r"D:\Models\my model.basalt".into();
        cfg.api_key = "sk-preset-secret".into();
        cfg.api_key_file = r"C:\Users\me\key.txt".into();
        cfg.extra_args =
            r#"--foo --api-key sk-inline --api-key=sk-eq "a b" --api-key sk-tail --bar"#.into();
        let profiles = vec![SavedProfile {
            id: 7,
            name: "Mine".into(),
            config: cfg.clone(),
        }];

        let exported = presets_without_secrets(&profiles);
        let json = serde_json::to_string(&exported).unwrap();
        for secret in [
            "sk-preset-secret",
            "sk-inline",
            "sk-eq",
            "sk-tail",
            "key.txt",
        ] {
            assert!(!json.contains(secret), "export leaked {secret}: {json}");
        }
        assert_eq!(exported[0].config.api_key, "");
        assert_eq!(exported[0].config.api_key_file, "");
        assert_eq!(
            exported[0].config.extra_args, r#"--foo "a b" --bar"#,
            "other extra args must survive re-quoting"
        );
        assert_eq!(exported[0].id, 7);
        // The in-memory presets are untouched (only the clone was scrubbed).
        assert_eq!(profiles[0].config.api_key, "sk-preset-secret");
        assert_eq!(profiles[0].config.extra_args, cfg.extra_args);
    }

    #[test]
    fn cli_quote_roundtrips_through_split() {
        for token in [
            "plain",
            "with space",
            r#"say "hi""#,
            r"C:\Program Files\Basalt\",
            "a&b|c",
            "100%",
        ] {
            let joined = crt_quote_token(token);
            assert_eq!(
                split_cli_tokens(&joined),
                vec![token.to_string()],
                "round-trip failed for {token:?} (quoted as {joined:?})"
            );
        }
    }

    #[test]
    fn split_cli_tokens_handles_backslash_escaped_quotes() {
        assert_eq!(
            split_cli_tokens(r#"--prompt "say \"hi\"" --x"#),
            vec![
                "--prompt".to_string(),
                r#"say "hi""#.to_string(),
                "--x".to_string()
            ]
        );
        // A trailing backslash inside quotes and Windows paths survive intact.
        assert_eq!(
            split_cli_tokens(r#"--dir C:\Models\ --x "C:\My Dir\\""#),
            vec![
                "--dir".to_string(),
                r"C:\Models\".to_string(),
                "--x".to_string(),
                r"C:\My Dir\".to_string()
            ]
        );
        assert_eq!(
            split_cli_tokens(r#"--x \"quoted\""#),
            vec!["--x", r#""quoted""#]
        );
        assert!(split_cli_tokens("   ").is_empty());
        assert_eq!(split_cli_tokens(r#"--x """#), vec!["--x", ""]);
    }

    #[test]
    fn config_resolution_prefers_exe_dir_when_writable() {
        let exe_dir = test_dir("resolve-exe");
        let fb_dir = test_dir("resolve-user");
        assert_eq!(
            resolve_config_path_with(Some(&exe_dir), Some(&fb_dir), true),
            exe_dir.join(CONFIG_FILE_NAME)
        );
        // Real probe on a writable temp dir agrees.
        assert_eq!(
            resolve_config_path(Some(&exe_dir), Some(&fb_dir)),
            exe_dir.join(CONFIG_FILE_NAME)
        );
        // A config already in the user dir is not abandoned if the exe dir
        // later becomes writable.
        fs::write(fb_dir.join(CONFIG_FILE_NAME), "{}").unwrap();
        assert_eq!(
            resolve_config_path_with(Some(&exe_dir), Some(&fb_dir), true),
            fb_dir.join(CONFIG_FILE_NAME)
        );
        fs::remove_dir_all(&exe_dir).ok();
        fs::remove_dir_all(&fb_dir).ok();
    }

    #[test]
    fn config_resolution_migrates_portable_file_when_exe_dir_read_only() {
        let exe_dir = test_dir("resolve-ro-exe");
        let fb_parent = test_dir("resolve-ro-user");
        let fb_dir = fb_parent.join("Basalt Studio");
        let portable = exe_dir.join(CONFIG_FILE_NAME);
        fs::write(&portable, "{\"portable\":true}").unwrap();

        let chosen = resolve_config_path_with(Some(&exe_dir), Some(&fb_dir), false);
        assert_eq!(chosen, fb_dir.join(CONFIG_FILE_NAME));
        assert_eq!(
            fs::read_to_string(&chosen).unwrap(),
            "{\"portable\":true}",
            "existing portable settings must be copied to the user dir"
        );

        // Once the user dir has a config it is preferred over the read-only
        // portable file (so later saves are not shadowed by the old file).
        fs::write(&chosen, "{\"edited\":true}").unwrap();
        assert_eq!(
            resolve_config_path_with(Some(&exe_dir), Some(&fb_dir), false),
            chosen
        );
        assert_eq!(fs::read_to_string(&chosen).unwrap(), "{\"edited\":true}");

        // No fallback available: still read the portable file.
        assert_eq!(
            resolve_config_path_with(Some(&exe_dir), None, false),
            portable
        );
        assert_eq!(
            resolve_config_path_with(None, None, false),
            PathBuf::from(CONFIG_FILE_NAME)
        );

        fs::remove_dir_all(&exe_dir).ok();
        fs::remove_dir_all(&fb_parent).ok();
    }
}

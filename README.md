<p align="center">
  <img src="assets/logo_256.png" width="112" alt="Basalt Studio logo" />
</p>

<h1 align="center">Basalt Studio</h1>

<p align="center">
  A lightweight, native Rust desktop UI for configuring and launching the <a href="https://github.com/jesdga95/basalt">Basalt</a> LLM inference server on Windows.
</p>

## Features

- **Native & ultra-lightweight:** Built with Rust + `eframe`/`egui` (no Electron, no WebView2). Compiles to a single ~3.5 MB executable with low RAM usage.
- **LM Studio–inspired dark UI:** Clean sidebar navigation, live status pills, quick metric cards, and a live command-line preview bar.
- **Full engine & server configuration:**
  - **Dashboard:** Basalt folder & `.basalt` model picker, optional `uv sync` toggle, preflight checks, OpenAI base URL copy, `/health` status.
  - **Models:** Scan a models folder recursively for `.basalt` packs and set custom API aliases.
  - **Context & KV Cache:** Quick presets (`8K` to `1M`), `--max-context`, `--kv` (`int8`, `fp16`, `nvfp4`, `k8v4`, `k8v5`, `fp8`, `f32`), `--kv-resident`, `--kv-pool`, `--max-running`, RoPE/YaRN scaling.
  - **Drafting & Prefill:** `--spec`, `--drafter`, `--suffix-draft`, MTP options, `--relaxed-drafting`, lossy routing, `--prefill`.
  - **Memory & Experts:** `--vram-reserve-mib`, `--ram-reserve-mib`, `--expert-cache`, `--resident-experts`, `--mmap-experts`, `--ple-io`, prompt & conversation caching.
  - **Server & API:** `--host`, `--port`, `--api-key` / `--api-key-file`, dedicated Web UI port, allowed hosts, CORS, grammar/GBNF, script filter, Vision settings.
  - **Sampling & Thinking:** Default sampling parameters, reasoning effort, thinking temperature/budget/loop detection, answer room.
  - **GPUs & Advanced:** `--gpu`, `--gpu-mode`, `--gpu-share`, `--peer-reserve-mib`, plus an **Extra CLI Flags** box for any additional flags.
  - **Console Logs:** Live stdout/stderr streaming, keyword filtering, auto-scroll, copy/clear.
  - **Presets & Export:** Save/load named presets (stored locally in `basalt_studio_config.json`), export `.bat` launch scripts or `basalt_config.json` (v2).
- **Clean process management:** Launches `basalt.exe` without a popup console window and cleanly terminates the entire process tree on stop or exit.

## Building from Source (Windows)

Requirements:
- [Rust](https://rustup.rs/) (`x86_64-pc-windows-msvc`)
- Visual Studio 2022 Build Tools (C++ workload + Windows SDK for `link.exe` and `rc.exe`)

```powershell
cargo build --release
```

The standalone binary is generated at `target\release\basalt-studio.exe`.

## Usage

1. Launch `basalt-studio.exe`.
2. On the **Dashboard** tab, browse to your Basalt directory (containing `bin\basalt.exe`) and select your `.basalt` model file.
3. Adjust context size, KV format, server host/port, API key, or any other option.
4. Click **START SERVER**. OpenAI-compatible endpoints are served at `http://<host>:<port>/v1`.

All settings are saved locally in `basalt_studio_config.json` next to `basalt-studio.exe` (ignored by git).

## License

MIT — see [LICENSE](LICENSE).

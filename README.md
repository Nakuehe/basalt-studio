<p align="center">
  <img src="assets/logo_256.png" width="112" alt="Basalt Studio logo" />
</p>

<h1 align="center">Basalt Studio</h1>

<p align="center">
  A lightweight, native Rust desktop UI for configuring and launching the <a href="https://github.com/jesdga95/basalt">Basalt</a> LLM inference server on Windows and macOS — with a built-in streaming chat playground and live system monitor.
</p>

<p align="center">
  LM Studio–inspired layout, styled after the <a href="https://github.com/jesdga95/basalt-desktop">Basalt Desktop</a> console language (ember accents, confirm cards, folded thinking).
</p>

## Features

### Launch & configure
- Pick your Basalt folder and `.basalt` model, tweak any server setting from the sidebar tabs, start/stop the server with one click.
- **Preflight validation before launch** (like Basalt Desktop's "a switch checks the config first"): missing engine/model, invalid `kv-resident` / `max-context`, port-in-use detection, `0.0.0.0` without an API key, unbalanced quotes in extra flags.
- Live command-line preview of the exact `basalt serve ...` invocation; export to `.bat` or `basalt_config.json` (v2).
- Named presets: save / apply / rename / duplicate / delete (with confirmation) / import & export preset libraries.
- First-run onboarding banner, floating toasts, confirmation dialogs for destructive actions.

### Chat playground (new in 0.3)
- Streams against the local OpenAI-compatible endpoint (`/v1/chat/completions`, SSE) with live tok/s and token usage.
- **Folded thinking** (`reasoning_content`) in a collapsible "Thought process" block.
- Markdown-lite rendering: headings, bullets, quotes, inline `code` / `**bold**`, fenced code blocks with copy buttons.
- Edit & resend, regenerate, stop with Esc; Enter sends, Shift+Enter inserts a newline.
- Image attachments (base64 data URLs) when Vision is enabled; system prompt + temperature + max-tokens overrides; model picker fed by `/v1/models`; export the conversation as Markdown.

### System monitor (new in 0.3)
- Live GPU figures via `nvidia-smi` (name, VRAM used/total, utilization, temperature, power), CPU/RAM via sysinfo, per-drive free space — refreshed every ~2 s.
- Storage overview: engine binary path/size/modified date, scanned model totals, config file location.

### Console & process
- Timestamped, level-tagged logs (STD/INF/WRN/ERR) with text + level filters, auto-scroll, copy and `.log` export.
- Restart with automatic pending start (waits for the process to die and the port to free), uptime tracking, pulsing status pill in the header.
- Debounced auto-save or manual Ctrl+S; UI scale 0.8–1.6×; number-key shortcuts (1…9, 0) to jump between tabs.

## Building from Source

### Windows

Requirements:
- [Rust](https://rustup.rs/) (`x86_64-pc-windows-msvc`)
- Visual Studio 2022 Build Tools (C++ workload + Windows SDK for `link.exe` and `rc.exe`)

```powershell
cargo build --release
```

The standalone binary is generated at `target\release\basalt-studio.exe`.

### macOS (Apple Silicon or Intel)

Requirements:
- [Rust](https://rustup.rs/) — install with:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Build and run:

```bash
cargo build --release
./target/release/basalt-studio
```

Binaries you build yourself carry no quarantine attribute, so Gatekeeper runs them without extra steps. On macOS the app looks for the engine at `bin/basalt` (Basalt's CMake release layout) instead of `bin\basalt.exe`.

## Usage

1. Launch `basalt-studio.exe`.
2. On the **Dashboard** tab, browse to your Basalt directory (containing `bin\basalt.exe`) and select your `.basalt` model file.
3. Adjust context size, KV format, server host/port, API key, or any other option.
4. Click **START SERVER**. OpenAI-compatible endpoints are served at `http://<host>:<port>/v1`.
5. Open the **Chat** tab to talk to the running server — streaming replies, folded thinking, image attachments.
6. For image input, set **Server & API → Vision** mode (`dynamic` for in-engine encoding, `cpu` or a GPU number for a sidecar) and allow your image sources (`--image-url-host` / `--image-dir`).

All settings are saved locally in `basalt_studio_config.json` next to `basalt-studio.exe` when that folder is writable. If it is read-only (for example under `Program Files`), the file lives in `%APPDATA%\Basalt Studio\` on Windows (or `$XDG_CONFIG_HOME/basalt-studio/`, defaulting to `~/.config/basalt-studio/`, elsewhere); an existing portable file is copied there once so no settings are lost. The **Settings** tab always shows the file in use.

## Keyboard shortcuts

| Keys | Action |
|---|---|
| Ctrl+S | Save configuration |
| 1…9, 0 | Jump between sidebar tabs (no modifier; ignored while a text field has focus or a dialog is open) |
| Enter | Send chat message / confirm dialog |
| Shift+Enter | New line in the composer |
| Escape | Stop streaming / cancel dialog |

## License

MIT — see [LICENSE](LICENSE).

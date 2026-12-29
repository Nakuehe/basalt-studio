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
- **Preflight validation before launch**: missing engine/model, invalid `kv-resident` / `max-context`, web port conflicts, missing `api_key_file`, port-in-use detection, `0.0.0.0` without an API key, unbalanced quotes in extra flags.
- Live command-line preview of the `basalt serve ...` invocation with API keys masked as `****`; copy it safely or export to `.bat` / `basalt_config.json` (v2).
- Named presets: save / apply / rename (auto-focus + select-all) / duplicate / overwrite / delete with confirmation / import & export libraries. Exported preset libraries never contain API keys, key-file paths or inline `--api-key` flags.
- First-run onboarding banner, floating toasts that never block clicks, and modal confirmation dialogs with a full blocking backdrop (Enter confirms, Escape cancels).

### Chat playground
- Streams against the local OpenAI-compatible endpoint (`/v1/chat/completions`, SSE) with live tok/s and token usage.
- **Folded thinking** (`reasoning_content`) in a collapsible "Thought process" block.
- Markdown-lite rendering: headings, bullets, quotes, inline `code` / `**bold**`, fenced code blocks with copy buttons; parsed markdown is cached per line so long chats stay smooth.
- Edit & resend (restores attached images), regenerate, and Stop/Esc that cancels immediately — even while the model is still in prefill and no tokens have arrived.
- Image attachments (base64 data URLs) when Vision is enabled; system prompt, temperature and max-tokens overrides; model picker fed by `/v1/models` (reloaded when the engine restarts or the model file changes); export the conversation as Markdown.

### System monitor
- Live GPU figures via `nvidia-smi` (name, VRAM used/total, utilization, temperature, power; hangs are killed after 1.5 s), CPU/RAM via sysinfo, per-drive free space — refreshed every ~2 s.
- Storage overview: engine binary path/size/modified date, scanned model totals, config file location.

### Console & process
- Timestamped, level-tagged logs (STD/INF/WRN/ERR) with text + level filters, virtualized list, auto-scroll, copy and `.log` export.
- Restart waits for the old process to die and the port to free (15 s timeout); stopping kills the whole process tree on Windows and macOS/Linux.
- Debounced auto-save or manual Ctrl+S; UI scale 0.8–1.6×; background threads for the backdrop texture, hardware sampling and chat streams.

## Security notes
- API keys are masked in the command preview, the bottom command bar and Runner logs. The real key is only passed to the engine as a process argument and written to an explicitly exported `.bat` (which needs it to start the server — keep exported scripts private).
- Preset libraries are scrubbed on export; importing older libraries that still contain keys keeps working.
- Config files are written atomically; a corrupt config is backed up to a unique `.bak` name and never silently overwritten. Unreadable files are left untouched and reported.
- Chat history is kept in memory only (export to Markdown to keep it).

## Building from Source

### Windows

Requirements:
- [Rust](https://rustup.rs/) 1.95 or newer (`x86_64-pc-windows-msvc`)
- Visual Studio 2022 Build Tools (C++ workload + Windows SDK for `link.exe` and `rc.exe`)

```powershell
cargo build --release
```

The standalone binary is generated at `target\release\basalt-studio.exe`.

### macOS (Apple Silicon or Intel)

Requirements:
- [Rust](https://rustup.rs/) 1.95 or newer — install with:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Build and run:

```bash
cargo build --release
./target/release/basalt-studio
```

Binaries you build yourself carry no quarantine attribute, so Gatekeeper runs them without extra steps. On macOS the app looks for the engine at `bin/basalt` (Basalt's CMake release layout) instead of `bin\basalt.exe`.

### Checks

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

CI runs the same checks on Windows, Linux and macOS. Pushing a `v*` tag runs the Release workflow, which builds release binaries and publishes them (with SHA-256 checksums) to GitHub Releases.

## Usage

1. Launch `basalt-studio.exe` (or the macOS binary).
2. On the **Dashboard** tab, browse to your Basalt directory (containing `bin\basalt.exe` / `bin/basalt`) and select your `.basalt` model file.
3. Adjust context size, KV format, server host/port, API key, or any other option.
4. Click **START SERVER**. OpenAI-compatible endpoints are served at `http://<host>:<port>/v1`.
5. Open the **Chat** tab to talk to the running server — streaming replies, folded thinking, image attachments.
6. For image input, set **Server & API → Vision** mode (`dynamic` for in-engine encoding, `cpu` or a GPU number for a sidecar) and allow your image sources (`--image-url-host` / `--image-dir`).

Settings are saved in `basalt_studio_config.json` next to the executable when that folder is writable. If it is read-only (for example under `Program Files`), the file lives in `%APPDATA%\Basalt Studio\basalt_studio_config.json` on Windows, or `$XDG_CONFIG_HOME/basalt-studio/basalt_studio_config.json` (default `~/.config/basalt-studio/`) elsewhere; an existing portable file is copied there once on first run. The **Settings** tab always shows the exact file in use.

## Keyboard shortcuts

| Keys | Action |
|---|---|
| Ctrl+S (Cmd+S on macOS) | Save configuration |
| 1…9, 0 | Jump between sidebar tabs (no modifier; ignored while a text field has focus or a dialog is open) |
| Enter | Send chat message / confirm dialog |
| Shift+Enter | New line in the composer |
| Escape | Stop streaming / cancel dialog |

## License

MIT — see [LICENSE](LICENSE).

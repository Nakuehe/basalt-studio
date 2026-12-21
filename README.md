<p align="center">
  <img src="assets/logo_256.png" width="112" alt="Basalt Studio logo" />
</p>

<h1 align="center">Basalt Studio</h1>

<p align="center">
  A lightweight, native Rust desktop UI for configuring and launching the <a href="https://github.com/jesdga95/basalt">Basalt</a> LLM inference server on Windows and macOS.
</p>

## Features

A lightweight, native desktop app with an LM Studio–inspired interface — easy to use and easy to configure. Pick your Basalt folder and model, tweak any server setting from the sidebar tabs, and start or stop the server with one click.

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
5. For image input, set **Server & API → Vision** mode (`dynamic` for in-engine encoding, `cpu` or a GPU number for a sidecar) and allow your image sources (`--image-url-host` / `--image-dir`).

All settings are saved locally in `basalt_studio_config.json` next to `basalt-studio.exe` (ignored by git).

## License

MIT — see [LICENSE](LICENSE).

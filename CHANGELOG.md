# Changelog

All notable changes to Basalt Studio are documented here. Versions follow the
Git tags published on GitHub Releases.

## v0.5.0 — Reliability, security and framework upgrade

This release is a hardening pass over v0.4.4 with no new engine flags or
features. Existing configuration files and preset libraries load unchanged.

### Fixed — correctness and process lifecycle
- **Stale runner events**: every engine run now carries a `run_id`, and events
  from an old run can no longer overwrite the current server state after a
  stop/restart.
- **Process-tree shutdown**: stopping the server kills the whole child tree
  (`taskkill /T` on Windows, process groups with `SIGTERM` then `SIGKILL` on
  Unix), both on Stop and when the app is dropped. A slow monitor can no longer
  leave an orphaned engine holding the port.
- **Pending restart**: restart waits for the process to exit and the port to
  free, with a 15 s timeout that reports an error instead of hanging.
- **Health checks**: probes use the effective API key (`api_key_file` first
  line wins), require an HTTP 2xx status, follow wildcard bind hosts
  (`0.0.0.0` / `::`) via loopback, and cap the response body.
- **Port probing** checks both wildcard and loopback addresses on Windows.
- **Preflight validation**: fixes for web port equal to the API port,
  non-numeric web port, missing/empty `api_key_file`, and duplicated or
  misleading warnings; `uv sync` can now be interrupted by Stop.
- **Config durability**: corrupt files are backed up to unique names and never
  overwritten; unreadable/non-UTF-8 files are left untouched and reported as a
  warning instead of silently resetting.
- **Stable preset ids**: presets carry an `id`; delete confirmation targets the
  preset id rather than a list index captured when the dialog opened. Older
  files without ids are migrated on load, and collisions are renumbered.
- **Modals**: confirm dialogs now use a click-sensing full-window backdrop, so
  clicks on widgets behind the dialog no longer land through it; the dialog
  owns Enter/Escape while open.
- **Toasts**: the toast layer is passive and only exists while toasts show, so
  it never swallows clicks on header buttons or widgets beneath it.
- **Chat model state**: changing the model file or restarting the engine resets
  the `/v1/models` list, selection and auto-fetch state. A failed model fetch no
  longer retries every frame; a disconnected stream marks the reply as failed
  with an explanation instead of leaving an empty bubble.

### Fixed — chat, config and UX
- **Stop is immediate**: each chat stream owns a dedicated ureq agent; Stop
  shuts it down, interrupting a read blocked on the socket (including during a
  long prefill before any headers arrive) and closing the connection at once.
  Cancelled streams emit no `Done`/`Error` events.
- **Secret masking**: the command preview shown in the UI, copied to the
  clipboard and written to logs masks `--api-key` values as `****`.
- **Preset export**: exported preset libraries strip API keys, key-file paths
  and inline `--api-key` extra flags; importing old libraries still works.
- **Robust `.bat` export**: `%` is escaped, values are quoted for cmd.exe
  metacharacters (`&`, `|`, `^`, `(`, `)`, `!`), embedded quotes follow the
  Windows CRT rules, and delayed expansion is disabled explicitly.
- **Extra-args parsing** follows the Windows CRT quoting rules (`\"`,
  backslash runs, unterminated quotes) and matches the new quoting helpers.
- **Config location fallback**: if the folder next to the executable is
  read-only (e.g. `Program Files`), the config lives in
  `%APPDATA%\Basalt Studio\` on Windows or `$XDG_CONFIG_HOME/basalt-studio/`
  (default `~/.config/basalt-studio/`) elsewhere. An existing portable file is
  copied there once so settings are not lost; the Settings tab shows the file
  in use.
- **Chat UI**: Edit & resend is disabled while a reply streams and restores
  attached images to the composer; follow-scroll pauses while reading history
  and resumes at the bottom.
- **Preset rename** focuses and selects the whole name in one click.
- **Docs**: corrected the real shortcut set (bare `1…9, 0` jump tabs, Enter
  sends/confirms, Shift+Enter newline, Escape stops/cancels) in Settings and the
  README, and documented the config location.

### Changed — dependencies and toolchain
- Upgraded `egui`/`eframe` 0.29 → **0.38.1** (glow renderer kept: smaller
  binary, no wgpu backend), `egui-phosphor` 0.15, `rfd` 0.18, `ureq` 2 →
  **3.6.1** (without TLS features, matching the original build), `base64` 0.23,
  `sysinfo` 0.40, `open` 5.4.
- Minimum supported Rust version is now **1.95** (required by egui 0.38).
- Release profile keeps the default unwind strategy so a panic in a background
  worker (chat stream, health poller, hardware monitor) cannot abort the app.
- Clippy baseline cleaned; CI workflow runs fmt, clippy (`-D warnings`) and
  tests on Windows, Linux and macOS.

### Performance
- Chat messages are rendered in place instead of cloning every message each
  frame; parsed inline-markdown layout jobs are cached per line (bounded, and
  bypassed for the streaming tail).
- Console logs are virtualized with `ScrollArea::show_rows` and filter against a
  lowercase copy cached on each log entry.
- The 1600×1000 topographic backdrop is generated on a background thread; a
  flat placeholder is shown until it is ready.
- `nvidia-smi` queries have a 1.5 s timeout and are killed if they hang, so the
  hardware monitor keeps sampling.

### Build
- `build.rs` picks `rc.exe` deterministically: newest MSVC toolset across
  vswhere installations for the target architecture, otherwise the newest
  Windows SDK that ships it, before falling back to `PATH` / `windres`.

### Tests
- Test suite expanded from 44 to 59 tests covering runner event filtering,
  process stop/restart bookkeeping, preflight rules, config backup/migration,
  config path fallback, secret masking, batch quoting, CLI token round-trips,
  log filtering, model-list state, image restore, stream cancellation against a
  local stalled server, toast click-through and modal click blocking.

## v0.4.4 and earlier
- See the GitHub Releases page and git history for earlier versions.

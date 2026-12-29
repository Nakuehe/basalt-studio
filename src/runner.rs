//! Cross-platform Basalt engine process manager.
//!
//! Windows: basalt.exe with an optional hidden `uv sync` bootstrap.
//! macOS/Linux: bin/basalt from the CMake release layout.
//!
//! All state transitions are non-blocking: the UI polls a channel each frame.
//! v0.3 upgrades: preflight config validation, restart with pending start,
//! uptime tracking, timestamped + leveled log entries, Stopping state.
//! v0.5: per-run ids make stale events from a previous run harmless, stop kills
//! the whole process tree (process group on Unix), restarts time out instead of
//! hanging, and health probes go to the right host with the effective key.

use crate::config::{probe_host, url_host, BasaltConfig};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Time a stopped engine gets to exit after a graceful termination request
/// before it is force-killed.
const STOP_GRACE: Duration = Duration::from_millis(1500);
/// Hard deadline after which the UI is told the engine is taking too long to
/// stop. The monitor keeps trying; state is never faked to `Stopped`.
const STOP_FORCE_DEADLINE: Duration = Duration::from_secs(5);
/// How long a pending restart may wait for the old engine / port before failing.
const RESTART_TIMEOUT: Duration = Duration::from_secs(15);
const HEALTH_TIMEOUT: Duration = Duration::from_millis(450);
const HEALTH_POLL_INTERVAL: Duration = Duration::from_millis(1500);
const HEALTH_BODY_LIMIT: usize = 64 * 1024;
const MONITOR_TICK: Duration = Duration::from_millis(100);

// hides the console popup on Windows; no-op elsewhere so the app builds everywhere
#[cfg(windows)]
fn hide_window(cmd: &mut Command) {
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
fn hide_window(_cmd: &mut Command) {}

/// Spawn configuration for every child process we start: hidden console on
/// Windows, own process group on Unix so stop can kill the whole tree.
#[cfg(windows)]
fn configure_spawn(cmd: &mut Command) {
    hide_window(cmd);
}
#[cfg(not(windows))]
fn configure_spawn(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerState {
    Stopped,
    SyncingPython,
    Starting,
    Running,
    Stopping,
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Studio,
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone)]
pub enum LogEvent {
    Line { level: LogLevel, text: String },
    State(ServerState),
    Health { loaded: bool, raw: String },
    Pid(Option<u32>),
}

/// Channel envelope: every event is tagged with the run that produced it so a
/// late event from a previous (stopped) run can never overwrite the current one.
#[derive(Debug, Clone)]
struct RunEvent {
    run_id: u64,
    event: LogEvent,
}

fn send_run(tx: &Sender<RunEvent>, run_id: u64, event: LogEvent) {
    let _ = tx.send(RunEvent { run_id, event });
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub time: String,
    pub level: LogLevel,
    pub text: String,
    /// Lowercase copy of `text`, computed once when the line is recorded so
    /// the Console tab's text filter never lowercases the whole backlog per
    /// frame.
    pub lower: String,
}

pub struct PreflightIssue {
    pub fatal: bool,
    pub message: String,
}

fn now_hms() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

fn push_log(logs: &mut Vec<LogEntry>, level: LogLevel, text: impl Into<String>) {
    let text = text.into();
    logs.push(LogEntry {
        time: now_hms(),
        level,
        lower: text.to_lowercase(),
        text,
    });
}

fn classify(text: &str) -> LogLevel {
    if text.starts_with("[Basalt Studio]") || text.starts_with("> ") {
        return LogLevel::Studio;
    }
    let lower = text.to_ascii_lowercase();
    if lower.contains("error") || lower.contains("failed") || lower.contains("panic") {
        LogLevel::Error
    } else if lower.contains("warn") || lower.contains("warning") {
        LogLevel::Warn
    } else {
        LogLevel::Info
    }
}

/// Parse the /health body; an unparseable body means the server is NOT loaded.
fn health_loaded(body: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("loaded").and_then(|l| l.as_bool()))
        .unwrap_or(false)
}

/// True when the HTTP status line reports a 2xx response.
fn status_line_ok(head: &str) -> bool {
    let mut parts = head.lines().next().unwrap_or("").split_whitespace();
    let version = parts.next().unwrap_or("");
    let code = parts.next().unwrap_or("");
    version.starts_with("HTTP/") && code.len() == 3 && code.starts_with('2')
}

pub struct ProcessManager {
    child: Arc<Mutex<Option<Child>>>,
    /// Stop flag of the current run. A fresh flag is created for every `start`,
    /// so a stop request can never leak into the next run (the v0.4.x zombie
    /// health-poller bug).
    stop_flag: Arc<AtomicBool>,
    rx: Receiver<RunEvent>,
    tx: Sender<RunEvent>,
    /// Monotonic id of the current run; 0 before the first start.
    run_id: u64,
    pending_start: Option<(BasaltConfig, Instant)>,
    stop_requested_at: Option<Instant>,
    pub state: ServerState,
    pub health_loaded: bool,
    pub health_raw: String,
    pub pid: Option<u32>,
    pub started_at: Option<Instant>,
    pub ever_healthy: bool,
    pub log_limit: usize,
}

impl ProcessManager {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        Self {
            child: Arc::new(Mutex::new(None)),
            stop_flag: Arc::new(AtomicBool::new(false)),
            rx,
            tx,
            run_id: 0,
            pending_start: None,
            stop_requested_at: None,
            state: ServerState::Stopped,
            health_loaded: false,
            health_raw: String::new(),
            pid: None,
            started_at: None,
            ever_healthy: false,
            log_limit: 4000,
        }
    }

    /// Id of the current (or most recent) engine run. Changes on every `start`.
    pub fn current_run(&self) -> u64 {
        self.run_id
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self.state,
            ServerState::SyncingPython | ServerState::Starting | ServerState::Running
        )
    }

    /// Stopping is a distinct transient state so the UI can show progress.
    pub fn is_stopping(&self) -> bool {
        matches!(self.state, ServerState::Stopping)
    }

    pub fn uptime(&self) -> Option<Duration> {
        self.started_at.map(|t| t.elapsed())
    }

    /// Config-only checks, mirroring basalt-desktop's "a switch checks the config first".
    pub fn preflight(cfg: &BasaltConfig) -> Vec<PreflightIssue> {
        let mut out = Vec::new();
        let fatal = |m: String| PreflightIssue {
            fatal: true,
            message: m,
        };
        let warn = |m: String| PreflightIssue {
            fatal: false,
            message: m,
        };

        let dir = cfg.basalt_dir.trim();
        if dir.is_empty() {
            out.push(fatal("No Basalt directory selected.".into()));
            return out;
        }
        if !Path::new(dir).is_dir() {
            out.push(fatal(format!("Basalt directory does not exist: {dir}")));
            return out;
        }
        if !cfg.basalt_exe_path().exists() {
            out.push(fatal(format!(
                "Engine not found: {}",
                cfg.basalt_exe_path().display()
            )));
        }
        let model = cfg.model_path.trim();
        if model.is_empty() {
            out.push(fatal("No model selected.".into()));
        } else if !Path::new(model).exists() {
            out.push(fatal(format!("Model file not found: {model}")));
        }
        if cfg.kv_resident > 0 && cfg.kv_resident < 20_480 {
            out.push(warn(format!(
                "kv_resident {}: the 20,480 minimum applies to QSA models (Flash-Next/Qwen4); dense-stack models have no minimum — the engine validates at start.",
                cfg.kv_resident
            )));
        }
        if cfg.max_context < 2048 {
            out.push(fatal(format!(
                "max_context {} is below 2048.",
                cfg.max_context
            )));
        }
        if cfg.host.trim() == "0.0.0.0"
            && cfg.api_key.trim().is_empty()
            && cfg.api_key_file.trim().is_empty()
        {
            out.push(warn(
                "Binding to 0.0.0.0 without an API key exposes the server to the network.".into(),
            ));
        }
        let key_file = cfg.api_key_file.trim();
        if !key_file.is_empty() {
            if !Path::new(key_file).is_file() {
                out.push(fatal(format!("API key file not found: {key_file}")));
            } else {
                match std::fs::read_to_string(key_file) {
                    Ok(text) if !text.lines().next().unwrap_or("").trim().is_empty() => {
                        if !cfg.api_key.trim().is_empty() {
                            out.push(warn(
                                "Both an API key and an API key file are set; the key file wins and --api-key is ignored."
                                    .into(),
                            ));
                        }
                    }
                    Ok(_) => out.push(fatal(format!("API key file is empty: {key_file}"))),
                    Err(e) => out.push(fatal(format!(
                        "API key file cannot be read: {key_file} ({e})"
                    ))),
                }
            }
        }
        // Local image paths and data URLs need neither --image-url-host nor --image-dir
        // (those are for remote image sources), so vision alone is not a warning.
        let web_port = cfg.web_port.trim();
        if !web_port.is_empty() {
            match web_port.parse::<u16>() {
                Ok(0) | Err(_) => out.push(fatal(format!(
                    "Web UI port is not a valid port number (1-65535): {web_port}"
                ))),
                Ok(p) if p == cfg.port => out.push(fatal(format!(
                    "Web UI port ({p}) must differ from the API port ({}).",
                    cfg.port
                ))),
                Ok(p) => {
                    if !Self::port_available(&cfg.web_host, p) {
                        out.push(warn(format!("Web UI port {p} is already in use.")));
                    }
                }
            }
        }
        if cfg.extra_args.matches('"').count() % 2 == 1 {
            out.push(warn("Extra CLI flags contain an unbalanced quote.".into()));
        }
        out
    }

    /// True when `host:port` can be bound right now. Wildcard hosts (`0.0.0.0`,
    /// `::`) are probed on the wildcard address so a listener on any local
    /// interface is detected; an empty host means loopback; other hosts are
    /// probed exactly as the engine will bind them.
    pub fn port_available(host: &str, port: u16) -> bool {
        let h = host.trim().trim_start_matches('[').trim_end_matches(']');
        match h {
            // On Windows a wildcard bind can succeed while a specific address
            // is already taken, so probe loopback in addition to the wildcard.
            "" | "0.0.0.0" => {
                TcpListener::bind(("0.0.0.0", port)).is_ok()
                    && TcpListener::bind(("127.0.0.1", port)).is_ok()
            }
            "::" => {
                TcpListener::bind(("::", port)).is_ok() && TcpListener::bind(("::1", port)).is_ok()
            }
            other => TcpListener::bind((other, port)).is_ok(),
        }
    }

    pub fn start(&mut self, cfg: BasaltConfig, logs: &mut Vec<LogEntry>) {
        if self.is_busy() || self.is_stopping() {
            return;
        }

        // Preflight gate
        let mut fatal: Option<String> = None;
        for issue in Self::preflight(&cfg) {
            if issue.fatal {
                push_log(
                    logs,
                    LogLevel::Error,
                    format!("Preflight: {}", issue.message),
                );
                if fatal.is_none() {
                    fatal = Some(issue.message);
                }
            } else {
                push_log(
                    logs,
                    LogLevel::Warn,
                    format!("Preflight: {}", issue.message),
                );
            }
        }
        if fatal.is_none() && !Self::port_available(&cfg.host, cfg.port) {
            let msg = format!("Port {} is already in use by another program.", cfg.port);
            push_log(logs, LogLevel::Error, format!("Preflight: {msg}"));
            fatal = Some(msg);
        }
        if let Some(msg) = fatal {
            self.state = ServerState::Error(msg);
            return;
        }

        let basalt_exe = cfg.basalt_exe_path();
        self.run_id = self.run_id.wrapping_add(1);
        let run_id = self.run_id;
        self.stop_flag = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&self.stop_flag);
        self.pending_start = None;
        self.stop_requested_at = None;
        self.health_loaded = false;
        self.health_raw.clear();
        self.pid = None;
        self.started_at = None;
        self.ever_healthy = false;

        push_log(
            logs,
            LogLevel::Studio,
            format!("> Launching: {}", cfg.build_command_preview()),
        );

        let tx = self.tx.clone();
        let child_slot = Arc::clone(&self.child);
        let port = cfg.port;

        self.state = if cfg.run_uv_sync {
            ServerState::SyncingPython
        } else {
            ServerState::Starting
        };

        thread::spawn(move || run_engine(run_id, cfg, basalt_exe, port, tx, child_slot, stop_flag));
    }

    /// Stop, then start again once the process is fully down and the port is free.
    pub fn restart(&mut self, cfg: BasaltConfig, logs: &mut Vec<LogEntry>) {
        if !self.is_busy() && !self.is_stopping() {
            self.start(cfg, logs);
            return;
        }
        push_log(
            logs,
            LogLevel::Studio,
            "[Basalt Studio] Restart requested — stopping engine...",
        );
        self.pending_start = Some((cfg, Instant::now()));
        self.stop();
    }

    pub fn stop(&mut self) {
        if matches!(self.state, ServerState::Stopped) {
            return;
        }
        self.stop_flag.store(true, Ordering::SeqCst);
        self.health_loaded = false;
        let pid = self.pid.or_else(|| {
            self.child
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|c| c.id()))
        });
        if let Some(p) = pid {
            request_stop_tree(p);
            self.stop_requested_at = Some(Instant::now());
            self.state = ServerState::Stopping;
            self.pid = None;
        } else if matches!(self.state, ServerState::Error(_)) {
            // Nothing left to kill; recover to a clean Stopped state.
            self.state = ServerState::Stopped;
            self.started_at = None;
            self.stop_requested_at = None;
            self.pid = None;
        } else {
            // Still in `uv sync` or before the engine process exists: the runner
            // thread sees the flag and reports Stopped.
            self.stop_requested_at = Some(Instant::now());
            self.state = ServerState::Stopping;
            self.pid = None;
        }
    }

    pub fn poll_events(&mut self, logs: &mut Vec<LogEntry>) {
        while let Ok(ev) = self.rx.try_recv() {
            // A late event from a previous run must never overwrite the current one.
            if ev.run_id != self.run_id {
                continue;
            }
            let stop_pending = self.stop_flag.load(Ordering::SeqCst)
                || matches!(self.state, ServerState::Stopping);
            match ev.event {
                LogEvent::Line { level, text } => push_log(logs, level, text),
                LogEvent::State(ServerState::Running) => {
                    if stop_pending {
                        continue;
                    }
                    if self.started_at.is_none() {
                        self.started_at = Some(Instant::now());
                    }
                    self.state = ServerState::Running;
                }
                LogEvent::State(ServerState::Stopped) => {
                    self.state = ServerState::Stopped;
                    self.started_at = None;
                    self.health_loaded = false;
                    self.stop_requested_at = None;
                }
                LogEvent::State(other) => {
                    // Errors raised by the monitor (e.g. stop deadline) still
                    // matter while stopping; Starting/Syncing are stale then.
                    if !stop_pending || matches!(other, ServerState::Error(_)) {
                        self.state = other;
                    }
                }
                LogEvent::Health { loaded, raw } => {
                    if stop_pending {
                        continue;
                    }
                    self.health_loaded = loaded;
                    self.health_raw = raw;
                    if loaded && !self.ever_healthy {
                        self.ever_healthy = true;
                        push_log(
                            logs,
                            LogLevel::Studio,
                            "[Basalt Studio] Health check passed — server is ready.",
                        );
                    }
                }
                LogEvent::Pid(p) => {
                    if !stop_pending {
                        self.pid = p;
                    }
                }
            }
        }

        // Safety net: converge to Stopped only when no child process is alive.
        // Never fake Stopped while the engine is still running.
        if self.is_stopping() {
            let expired = self
                .stop_requested_at
                .map(|t| t.elapsed() > STOP_FORCE_DEADLINE + Duration::from_secs(2))
                .unwrap_or(false);
            if expired {
                if !self.child_alive() {
                    self.state = ServerState::Stopped;
                    self.started_at = None;
                    self.health_loaded = false;
                    self.stop_requested_at = None;
                    self.pid = None;
                } else if let Some(pid) = self.child_pid() {
                    // Last resort: keep force-killing; the monitor thread will
                    // report Stopped once the process is actually gone.
                    force_kill_tree(pid);
                }
            }
        }

        // Complete a pending restart once the engine is fully down and the port is free.
        let pending_action = if let Some((cfg, since)) = self.pending_start.as_ref() {
            let down = matches!(self.state, ServerState::Stopped | ServerState::Error(_));
            if down && Self::port_available(&cfg.host, cfg.port) {
                Some(true)
            } else if since.elapsed() > RESTART_TIMEOUT {
                Some(false)
            } else {
                None
            }
        } else {
            None
        };
        match pending_action {
            Some(true) => {
                if let Some((cfg, _)) = self.pending_start.take() {
                    self.stop_requested_at = None;
                    self.start(cfg, logs);
                }
            }
            Some(false) => {
                if let Some((cfg, _)) = self.pending_start.take() {
                    let host = if cfg.host.trim().is_empty() {
                        "127.0.0.1"
                    } else {
                        cfg.host.trim()
                    };
                    let msg = format!(
                        "Restart timed out after {}s: port {} on {} is still busy.",
                        RESTART_TIMEOUT.as_secs(),
                        cfg.port,
                        host
                    );
                    push_log(logs, LogLevel::Error, format!("[Basalt Studio] {msg}"));
                    self.state = ServerState::Error(msg);
                    self.stop_requested_at = None;
                }
            }
            None => {}
        }

        let limit = self.log_limit.max(500);
        if logs.len() > limit {
            let drain = logs.len() - (limit - 500).max(100);
            logs.drain(0..drain);
        }
    }

    fn child_pid(&self) -> Option<u32> {
        self.child
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|c| c.id()))
    }

    /// True while a child process handle exists and has not exited. Reaps the
    /// child (clearing the slot) when it has exited.
    fn child_alive(&self) -> bool {
        let Ok(mut guard) = self.child.lock() else {
            return false;
        };
        let Some(child) = guard.as_mut() else {
            return false;
        };
        match child.try_wait() {
            Ok(Some(_)) => {
                *guard = None;
                false
            }
            Ok(None) => true,
            Err(_) => {
                *guard = None;
                false
            }
        }
    }
}

impl Default for ProcessManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ProcessManager {
    fn drop(&mut self) {
        let pid = self.pid.take().or_else(|| self.child_pid());
        self.stop_flag.store(true, Ordering::SeqCst);
        let Some(pid) = pid else {
            return;
        };
        // Make sure the engine is really gone before the app exits; a
        // fire-and-forget kill here would leave `basalt` running as an orphan.
        force_kill_tree_blocking(pid);
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if !self.child_alive() {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

/// Thread body of a single engine run. Every event it emits is tagged with
/// `run_id`; the monitor loop decides between "exited on its own" and
/// "stopped because the user asked".
fn run_engine(
    run_id: u64,
    cfg: BasaltConfig,
    basalt_exe: PathBuf,
    port: u16,
    tx: Sender<RunEvent>,
    child_slot: Arc<Mutex<Option<Child>>>,
    stop_flag: Arc<AtomicBool>,
) {
    let send = |event: LogEvent| send_run(&tx, run_id, event);
    let work_dir = cfg.basalt_dir.trim().to_string();

    if cfg.run_uv_sync {
        send(LogEvent::State(ServerState::SyncingPython));
        send(LogEvent::Line {
            level: LogLevel::Studio,
            text: "[Basalt Studio] Syncing Python environment (uv sync)...".into(),
        });
        let mut uv_cmd = Command::new("uv");
        uv_cmd
            .arg("sync")
            .current_dir(&work_dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        configure_spawn(&mut uv_cmd);
        match uv_cmd.spawn() {
            Ok(mut uv_child) => {
                send(LogEvent::Pid(Some(uv_child.id())));
                if let Some(out) = uv_child.stdout.take() {
                    spawn_line_reader(out, tx.clone(), run_id);
                }
                if let Some(err) = uv_child.stderr.take() {
                    spawn_line_reader(err, tx.clone(), run_id);
                }
                loop {
                    match uv_child.try_wait() {
                        Ok(Some(status)) => {
                            if stop_flag.load(Ordering::SeqCst) {
                                send(LogEvent::State(ServerState::Stopped));
                                return;
                            }
                            if status.success() {
                                send(LogEvent::Line {
                                    level: LogLevel::Studio,
                                    text: "[Basalt Studio] uv sync completed.".into(),
                                });
                                break;
                            }
                            let msg = format!("uv sync failed ({status}).");
                            send(LogEvent::Line {
                                level: LogLevel::Error,
                                text: msg.clone(),
                            });
                            send(LogEvent::State(ServerState::Error(msg)));
                            return;
                        }
                        Ok(None) => {
                            if stop_flag.load(Ordering::SeqCst) {
                                // uv inherited its own process group, so the
                                // group kill reaches its children as well.
                                force_kill_tree_blocking(uv_child.id());
                                let _ = uv_child.wait();
                                send(LogEvent::State(ServerState::Stopped));
                                return;
                            }
                            thread::sleep(MONITOR_TICK);
                        }
                        Err(e) => {
                            if stop_flag.load(Ordering::SeqCst) {
                                send(LogEvent::State(ServerState::Stopped));
                                return;
                            }
                            let msg = format!("Failed while waiting for uv sync: {e}");
                            send(LogEvent::Line {
                                level: LogLevel::Error,
                                text: msg.clone(),
                            });
                            send(LogEvent::State(ServerState::Error(msg)));
                            return;
                        }
                    }
                }
            }
            Err(e) => {
                if stop_flag.load(Ordering::SeqCst) {
                    send(LogEvent::State(ServerState::Stopped));
                    return;
                }
                let msg = format!("Failed to run `uv`: {e}");
                send(LogEvent::Line {
                    level: LogLevel::Error,
                    text: msg.clone(),
                });
                send(LogEvent::State(ServerState::Error(msg)));
                return;
            }
        }
    }

    if stop_flag.load(Ordering::SeqCst) {
        send(LogEvent::State(ServerState::Stopped));
        return;
    }

    let args = cfg.build_args();
    send(LogEvent::State(ServerState::Starting));
    send(LogEvent::Line {
        level: LogLevel::Studio,
        text: format!("[Basalt Studio] Starting Basalt server on port {port}..."),
    });

    let mut basalt_cmd = Command::new(&basalt_exe);
    basalt_cmd
        .args(&args)
        .current_dir(&work_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_spawn(&mut basalt_cmd);

    let mut proc_child = match basalt_cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let msg = format!("Failed to launch basalt: {e}");
            send(LogEvent::Line {
                level: LogLevel::Error,
                text: msg.clone(),
            });
            send(LogEvent::State(ServerState::Error(msg)));
            return;
        }
    };

    let pid = proc_child.id();
    send(LogEvent::Pid(Some(pid)));

    if let Some(out) = proc_child.stdout.take() {
        spawn_line_reader(out, tx.clone(), run_id);
    }
    if let Some(err) = proc_child.stderr.take() {
        spawn_line_reader(err, tx.clone(), run_id);
    }

    {
        let mut guard = child_slot.lock().unwrap();
        *guard = Some(proc_child);
    }

    // Lightweight /health poller using raw TcpStream. The key is the effective
    // one the engine was launched with (api_key_file first line wins).
    let stop_health = Arc::clone(&stop_flag);
    let tx_health = tx.clone();
    let probe_host_cfg = cfg.host.clone();
    let api_key = cfg.effective_api_key();
    thread::spawn(move || {
        while !stop_health.load(Ordering::SeqCst) {
            if let Some(body) = http_get(&probe_host_cfg, port, "/health", &api_key) {
                let loaded = health_loaded(&body);
                send_run(&tx_health, run_id, LogEvent::Health { loaded, raw: body });
                if loaded {
                    send_run(&tx_health, run_id, LogEvent::State(ServerState::Running));
                }
            }
            let mut waited = Duration::ZERO;
            while waited < HEALTH_POLL_INTERVAL {
                if stop_health.load(Ordering::SeqCst) {
                    return;
                }
                thread::sleep(MONITOR_TICK);
                waited += MONITOR_TICK;
            }
        }
    });

    // Monitor the child: exit on its own, or kill the tree after a stop request.
    let mut kill_started: Option<Instant> = None;
    let mut last_force_kill: Option<Instant> = None;
    let mut deadline_reported = false;
    let exit: Result<Option<ExitStatus>, std::io::Error> = loop {
        if stop_flag.load(Ordering::SeqCst) {
            let start = *kill_started.get_or_insert_with(|| {
                request_stop_tree(pid);
                Instant::now()
            });
            let elapsed = start.elapsed();
            let force_due = elapsed >= STOP_GRACE
                && last_force_kill
                    .map(|t| t.elapsed() >= Duration::from_millis(500))
                    .unwrap_or(true);
            if force_due {
                last_force_kill = Some(Instant::now());
                force_kill_tree(pid);
            }
            if elapsed >= STOP_FORCE_DEADLINE && !deadline_reported {
                deadline_reported = true;
                let msg = format!(
                    "Engine did not exit within {}s of the stop request; still waiting.",
                    STOP_FORCE_DEADLINE.as_secs()
                );
                send(LogEvent::Line {
                    level: LogLevel::Error,
                    text: msg.clone(),
                });
                send(LogEvent::State(ServerState::Error(msg)));
            }
        }
        let status = {
            let mut guard = child_slot.lock().unwrap();
            match guard.as_mut() {
                Some(c) => c.try_wait(),
                None => break Ok(None),
            }
        };
        match status {
            Ok(Some(status)) => break Ok(Some(status)),
            Ok(None) => thread::sleep(MONITOR_TICK),
            Err(e) => break Err(e),
        }
    };

    // Decide "stopped by request" before flipping the flag for the health poller.
    let stop_requested = kill_started.is_some() || stop_flag.load(Ordering::SeqCst);
    stop_flag.store(true, Ordering::SeqCst);
    {
        let mut guard = child_slot.lock().unwrap();
        *guard = None;
    }
    send(LogEvent::Pid(None));
    match exit {
        Ok(Some(status)) => {
            if stop_requested {
                send(LogEvent::Line {
                    level: LogLevel::Studio,
                    text: "[Basalt Studio] Server stopped.".into(),
                });
                send(LogEvent::State(ServerState::Stopped));
            } else if status.success() {
                send(LogEvent::Line {
                    level: LogLevel::Studio,
                    text: "[Basalt Studio] Server stopped cleanly.".into(),
                });
                send(LogEvent::State(ServerState::Stopped));
            } else {
                let msg = format!("Basalt exited with code: {status}");
                send(LogEvent::Line {
                    level: LogLevel::Error,
                    text: msg.clone(),
                });
                send(LogEvent::State(ServerState::Error(msg)));
            }
        }
        Ok(None) => {
            // Child handle was reaped elsewhere (safety net); nothing left running.
            send(LogEvent::State(ServerState::Stopped));
        }
        Err(e) => {
            if stop_requested {
                send(LogEvent::State(ServerState::Stopped));
            } else {
                let msg = format!("Process error: {e}");
                send(LogEvent::Line {
                    level: LogLevel::Error,
                    text: msg.clone(),
                });
                send(LogEvent::State(ServerState::Error(msg)));
            }
        }
    }
}

fn spawn_line_reader<R: Read + Send + 'static>(reader: R, tx: Sender<RunEvent>, run_id: u64) {
    thread::spawn(move || {
        let buf = BufReader::new(reader);
        for line in buf.lines() {
            match line {
                Ok(text) => {
                    if !text.trim().is_empty() {
                        let level = classify(&text);
                        send_run(&tx, run_id, LogEvent::Line { level, text });
                    }
                }
                Err(_) => break,
            }
        }
    });
}

/// Graceful termination request: SIGTERM to the process group on Unix (children
/// are spawned with `process_group(0)`, so pgid == pid); taskkill on Windows.
fn request_stop_tree(pid: u32) {
    #[cfg(windows)]
    {
        force_kill_tree(pid);
    }
    #[cfg(not(windows))]
    {
        signal_process_group(pid, 15); // SIGTERM
    }
}

/// Force-kill a process tree without waiting for it (Windows: taskkill /T /F;
/// Unix: SIGKILL to the process group).
fn force_kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        hide_window(&mut cmd);
        let _ = cmd
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    #[cfg(not(windows))]
    {
        signal_process_group(pid, 9); // SIGKILL
    }
}

/// Blocking variant used from `Drop` and while aborting `uv sync`.
fn force_kill_tree_blocking(pid: u32) {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        hide_window(&mut cmd);
        let _ = cmd
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(windows))]
    {
        signal_process_group(pid, 9); // SIGKILL
    }
}

#[cfg(not(windows))]
fn signal_process_group(pid: u32, signal: i32) {
    // SAFETY: plain libc `kill(2)`; a negative pid targets the process group
    // created with `process_group(0)` at spawn time (pgid == pid).
    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    unsafe {
        let _ = kill(-(pid as i32), signal);
    }
}

fn http_get(host: &str, port: u16, path: &str, api_key: &str) -> Option<String> {
    let connect_host = probe_host(host);
    let addr = (connect_host.as_str(), port)
        .to_socket_addrs()
        .ok()?
        .next()?;
    let mut stream = TcpStream::connect_timeout(&addr, HEALTH_TIMEOUT).ok()?;
    let _ = stream.set_read_timeout(Some(HEALTH_TIMEOUT));
    let _ = stream.set_write_timeout(Some(HEALTH_TIMEOUT));
    let mut req = format!(
        "GET {} HTTP/1.1\r\nHost: {}:{}\r\nConnection: close\r\n",
        path,
        url_host(host),
        port
    );
    if !api_key.trim().is_empty() {
        req.push_str(&format!("Authorization: Bearer {}\r\n", api_key.trim()));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).ok()?;

    // Read headers + body with a hard size cap so a broken server cannot make
    // the poller allocate unbounded memory.
    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    let cap = HEALTH_BODY_LIMIT + 16 * 1024;
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&chunk[..n]);
                if raw.len() >= cap {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text.split_once("\r\n\r\n")?;
    if !status_line_ok(head) {
        return None;
    }
    let body = body.trim();
    if body.is_empty() {
        None
    } else {
        Some(body.chars().take(HEALTH_BODY_LIMIT).collect())
    }
}

/// Open a path with the platform's file manager (explorer/Finder/xdg-open).
pub fn open_in_file_manager(path: &str) {
    let p = Path::new(path);
    let target = if p.is_file() {
        p.parent()
            .map(|d| d.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string())
    } else {
        path.to_string()
    };
    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("explorer");
        hide_window(&mut cmd);
        let _ = cmd.arg(&target).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(&target).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(&target).spawn();
    }
}

/// Reveal a single file in the platform's file manager (explorer /select on Windows).
pub fn reveal_file(path: &str) {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("explorer");
        hide_window(&mut cmd);
        let _ = cmd.args(["/select,", path]).spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        open_in_file_manager(path);
    }
}

/// Open an http(s) URL in the default browser through the platform API
/// (`open` crate → ShellExecuteW / `open` / `xdg-open`). No shell is involved,
/// so a crafted host/port can never be interpreted as a command.
pub fn open_url(url: &str) {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return;
    }
    if let Err(e) = open::that_detached(url) {
        eprintln!("[basalt-studio] failed to open url: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // preflight returns early unless basalt_dir is an existing directory,
    // so each case needs a real temp dir to reach the checks it targets.
    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("basalt-preflight-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn issue_containing<'a>(
        issues: &'a [PreflightIssue],
        needle: &str,
    ) -> Option<&'a PreflightIssue> {
        issues.iter().find(|i| i.message.contains(needle))
    }

    #[test]
    fn kv_resident_below_20480_warns_not_fatal() {
        let dir = temp_dir("kv");
        let cfg = BasaltConfig {
            basalt_dir: dir.to_string_lossy().to_string(),
            kv_resident: 10_000,
            ..Default::default()
        };
        let issues = ProcessManager::preflight(&cfg);
        std::fs::remove_dir_all(&dir).ok();
        let issue = issue_containing(&issues, "kv_resident").expect("expected a kv_resident issue");
        assert!(
            !issue.fatal,
            "kv_resident below 20480 must warn, not block start"
        );
    }

    #[test]
    fn host_0000_without_key_warns() {
        let dir = temp_dir("host");
        let cfg = BasaltConfig {
            basalt_dir: dir.to_string_lossy().to_string(),
            host: "0.0.0.0".to_string(),
            ..Default::default()
        };
        let issues = ProcessManager::preflight(&cfg);
        std::fs::remove_dir_all(&dir).ok();
        let issue = issue_containing(&issues, "0.0.0.0").expect("expected a host issue");
        assert!(!issue.fatal);
    }

    #[test]
    fn unbalanced_quote_in_extra_args_warns() {
        let dir = temp_dir("quote");
        let cfg = BasaltConfig {
            basalt_dir: dir.to_string_lossy().to_string(),
            extra_args: "--x \"abc".to_string(),
            ..Default::default()
        };
        let issues = ProcessManager::preflight(&cfg);
        std::fs::remove_dir_all(&dir).ok();
        let issue = issue_containing(&issues, "unbalanced quote").expect("expected a quote issue");
        assert!(!issue.fatal);
    }

    #[test]
    fn empty_basalt_dir_is_fatal() {
        let cfg = BasaltConfig {
            basalt_dir: String::new(),
            ..Default::default()
        };
        let issues = ProcessManager::preflight(&cfg);
        assert!(
            issues.iter().any(|i| i.fatal),
            "empty basalt_dir must produce a fatal issue"
        );
    }

    #[test]
    fn web_port_equal_to_api_port_is_fatal() {
        let dir = temp_dir("webport");
        let cfg = BasaltConfig {
            basalt_dir: dir.to_string_lossy().to_string(),
            port: 8080,
            web_port: "8080".to_string(),
            ..Default::default()
        };
        let issues = ProcessManager::preflight(&cfg);
        std::fs::remove_dir_all(&dir).ok();
        let issue = issue_containing(&issues, "must differ").expect("expected web_port issue");
        assert!(issue.fatal);
    }

    #[test]
    fn web_port_non_numeric_is_fatal() {
        let dir = temp_dir("webport-bad");
        let cfg = BasaltConfig {
            basalt_dir: dir.to_string_lossy().to_string(),
            web_port: "abc".to_string(),
            ..Default::default()
        };
        let issues = ProcessManager::preflight(&cfg);
        std::fs::remove_dir_all(&dir).ok();
        let issue = issue_containing(&issues, "not a valid port").expect("expected web_port issue");
        assert!(issue.fatal);
    }

    #[test]
    fn vision_without_remote_image_sources_does_not_warn() {
        let dir = temp_dir("vision");
        let cfg = BasaltConfig {
            basalt_dir: dir.to_string_lossy().to_string(),
            vision: "qwen2-vl".to_string(),
            ..Default::default()
        };
        let issues = ProcessManager::preflight(&cfg);
        std::fs::remove_dir_all(&dir).ok();
        assert!(
            issue_containing(&issues, "Vision is enabled").is_none(),
            "local images and data URLs need no image source flags"
        );
    }

    #[test]
    fn missing_api_key_file_is_fatal() {
        let dir = temp_dir("keyfile");
        let cfg = BasaltConfig {
            basalt_dir: dir.to_string_lossy().to_string(),
            api_key_file: dir.join("nope.txt").to_string_lossy().to_string(),
            ..Default::default()
        };
        let issues = ProcessManager::preflight(&cfg);
        std::fs::remove_dir_all(&dir).ok();
        let issue = issue_containing(&issues, "API key file").expect("expected key file issue");
        assert!(issue.fatal);
    }

    #[test]
    fn health_loaded_true_when_body_reports_loaded() {
        assert!(health_loaded(r#"{"loaded": true}"#));
    }

    #[test]
    fn health_loaded_false_when_body_reports_not_loaded() {
        assert!(!health_loaded(r#"{"loaded": false}"#));
    }

    #[test]
    fn health_loaded_false_when_body_has_no_loaded_key() {
        assert!(!health_loaded(r#"{"error":"x"}"#));
    }

    #[test]
    fn health_loaded_false_when_body_is_not_json() {
        assert!(!health_loaded("not json"));
    }

    #[test]
    fn status_line_accepts_only_2xx() {
        assert!(status_line_ok("HTTP/1.1 200 OK\r\nContent-Length: 2"));
        assert!(status_line_ok("HTTP/1.0 204 No Content"));
        assert!(!status_line_ok("HTTP/1.1 404 Not Found"));
        assert!(!status_line_ok("HTTP/1.1 503 Service Unavailable"));
        assert!(!status_line_ok("garbage"));
        assert!(!status_line_ok(""));
    }

    #[test]
    fn port_available_detects_busy_port_on_wildcard_host() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(!ProcessManager::port_available("127.0.0.1", port));
        assert!(!ProcessManager::port_available("0.0.0.0", port));
        drop(listener);
        assert!(ProcessManager::port_available("127.0.0.1", port));
    }

    #[test]
    fn stale_events_from_previous_run_are_ignored() {
        let mut pm = ProcessManager::new();
        let mut logs = Vec::new();
        pm.run_id = 2;
        pm.state = ServerState::Starting;
        // Event from the stopped run #1 arrives late.
        send_run(&pm.tx, 1, LogEvent::State(ServerState::Running));
        send_run(
            &pm.tx,
            1,
            LogEvent::Health {
                loaded: true,
                raw: "{\"loaded\":true}".into(),
            },
        );
        send_run(
            &pm.tx,
            1,
            LogEvent::Line {
                level: LogLevel::Info,
                text: "old line".into(),
            },
        );
        pm.poll_events(&mut logs);
        assert_eq!(pm.state, ServerState::Starting);
        assert!(!pm.health_loaded);
        assert!(pm.started_at.is_none());
        assert!(logs.is_empty());

        // Event from the current run #2 is accepted.
        send_run(&pm.tx, 2, LogEvent::State(ServerState::Running));
        pm.poll_events(&mut logs);
        assert_eq!(pm.state, ServerState::Running);
        assert!(pm.started_at.is_some());
    }

    #[test]
    fn running_events_are_ignored_once_stop_was_requested() {
        let mut pm = ProcessManager::new();
        let mut logs = Vec::new();
        pm.run_id = 1;
        pm.state = ServerState::Stopping;
        pm.stop_flag.store(true, Ordering::SeqCst);
        send_run(&pm.tx, 1, LogEvent::State(ServerState::Running));
        send_run(
            &pm.tx,
            1,
            LogEvent::Health {
                loaded: true,
                raw: "{}".into(),
            },
        );
        pm.poll_events(&mut logs);
        assert_eq!(pm.state, ServerState::Stopping);
        assert!(!pm.health_loaded);

        send_run(&pm.tx, 1, LogEvent::State(ServerState::Stopped));
        pm.poll_events(&mut logs);
        assert_eq!(pm.state, ServerState::Stopped);
    }

    #[test]
    fn stopping_never_becomes_stopped_while_no_monitor_reported() {
        let mut pm = ProcessManager::new();
        let mut logs = Vec::new();
        pm.run_id = 1;
        pm.state = ServerState::Stopping;
        pm.stop_requested_at = Some(Instant::now() - Duration::from_secs(30));
        // No child handle in the slot (reaped or never spawned) -> safe to settle.
        pm.poll_events(&mut logs);
        assert_eq!(pm.state, ServerState::Stopped);
        assert!(pm.stop_requested_at.is_none());
    }

    #[test]
    fn pending_restart_times_out_when_port_stays_busy() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut pm = ProcessManager::new();
        let mut logs = Vec::new();
        pm.state = ServerState::Stopped;
        let cfg = BasaltConfig {
            host: "127.0.0.1".to_string(),
            port,
            ..Default::default()
        };
        pm.pending_start = Some((cfg, Instant::now() - Duration::from_secs(60)));
        pm.poll_events(&mut logs);
        drop(listener);
        assert!(pm.pending_start.is_none());
        match &pm.state {
            ServerState::Error(msg) => assert!(msg.contains("Restart timed out"), "{msg}"),
            other => panic!("expected Error, got {other:?}"),
        }
    }

    #[test]
    fn open_url_rejects_non_http_schemes() {
        // Must be a no-op and must not panic / spawn anything.
        open_url("file:///etc/passwd");
        open_url("cmd /c calc");
    }
}

//! Cross-platform Basalt engine process manager.
//!
//! Windows: basalt.exe with an optional hidden `uv sync` bootstrap.
//! macOS/Linux: bin/basalt from the CMake release layout.
//!
//! All state transitions are non-blocking: the UI polls a channel each frame.
//! v0.3 upgrades: preflight config validation, restart with pending start,
//! uptime tracking, timestamped + leveled log entries, Stopping state.

use crate::config::BasaltConfig;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

// hides the console popup on Windows; no-op elsewhere so the app builds everywhere
#[cfg(windows)]
fn hide_window(cmd: &mut Command) {
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
fn hide_window(_cmd: &mut Command) {}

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

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub time: String,
    pub level: LogLevel,
    pub text: String,
}

pub struct PreflightIssue {
    pub fatal: bool,
    pub message: String,
}

fn now_hms() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

fn push_log(logs: &mut Vec<LogEntry>, level: LogLevel, text: impl Into<String>) {
    logs.push(LogEntry {
        time: now_hms(),
        level,
        text: text.into(),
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

pub struct ProcessManager {
    child: Arc<Mutex<Option<Child>>>,
    stop_flag: Arc<AtomicBool>,
    rx: Receiver<LogEvent>,
    tx: Sender<LogEvent>,
    pending_start: Option<BasaltConfig>,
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
        if !cfg.api_key_file.trim().is_empty() && !Path::new(cfg.api_key_file.trim()).exists() {
            out.push(warn(format!(
                "API key file does not exist: {}",
                cfg.api_key_file.trim()
            )));
        }
        let vision_on = !cfg.vision.trim().is_empty() && cfg.vision.trim() != "off";
        if vision_on && cfg.image_url_hosts.trim().is_empty() && cfg.image_dirs.trim().is_empty() {
            out.push(warn(
                "Vision is enabled but no image sources (--image-url-host / --image-dir) are set."
                    .into(),
            ));
        }
        if cfg.extra_args.matches('"').count() % 2 == 1 {
            out.push(warn("Extra CLI flags contain an unbalanced quote.".into()));
        }
        out
    }

    pub fn port_available(port: u16) -> bool {
        TcpListener::bind(("127.0.0.1", port)).is_ok()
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
        if fatal.is_none() && !Self::port_available(cfg.port) {
            let msg = format!("Port {} is already in use by another program.", cfg.port);
            push_log(logs, LogLevel::Error, format!("Preflight: {msg}"));
            fatal = Some(msg);
        }
        if let Some(msg) = fatal {
            self.state = ServerState::Error(msg);
            return;
        }

        let basalt_exe = cfg.basalt_exe_path();

        self.stop_flag.store(false, Ordering::SeqCst);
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
        let stop_flag = Arc::clone(&self.stop_flag);
        let port = cfg.port;
        let api_key = cfg.api_key.clone();

        self.state = if cfg.run_uv_sync {
            ServerState::SyncingPython
        } else {
            ServerState::Starting
        };

        thread::spawn(move || {
            let work_dir = cfg.basalt_dir.trim().to_string();

            if cfg.run_uv_sync {
                let _ = tx.send(LogEvent::State(ServerState::SyncingPython));
                let _ = tx.send(LogEvent::Line {
                    level: LogLevel::Studio,
                    text: "[Basalt Studio] Syncing Python environment (uv sync)...".into(),
                });
                let mut uv_cmd = Command::new("uv");
                uv_cmd
                    .arg("sync")
                    .current_dir(&work_dir)
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped());
                hide_window(&mut uv_cmd);
                match uv_cmd.spawn() {
                    Ok(mut uv_child) => {
                        let _ = tx.send(LogEvent::Pid(Some(uv_child.id())));
                        if let Some(out) = uv_child.stdout.take() {
                            spawn_line_reader(out, tx.clone());
                        }
                        if let Some(err) = uv_child.stderr.take() {
                            spawn_line_reader(err, tx.clone());
                        }
                        match uv_child.wait() {
                            Ok(status) if status.success() => {
                                let _ = tx.send(LogEvent::Line {
                                    level: LogLevel::Studio,
                                    text: "[Basalt Studio] uv sync completed.".into(),
                                });
                            }
                            Ok(status) => {
                                if stop_flag.load(Ordering::SeqCst) {
                                    let _ = tx.send(LogEvent::State(ServerState::Stopped));
                                    return;
                                }
                                let msg = format!("uv sync failed ({}).", status);
                                let _ = tx.send(LogEvent::Line {
                                    level: LogLevel::Error,
                                    text: msg.clone(),
                                });
                                let _ = tx.send(LogEvent::State(ServerState::Error(msg)));
                                return;
                            }
                            Err(e) => {
                                if stop_flag.load(Ordering::SeqCst) {
                                    let _ = tx.send(LogEvent::State(ServerState::Stopped));
                                    return;
                                }
                                let msg = format!("Failed while waiting for uv sync: {}", e);
                                let _ = tx.send(LogEvent::Line {
                                    level: LogLevel::Error,
                                    text: msg.clone(),
                                });
                                let _ = tx.send(LogEvent::State(ServerState::Error(msg)));
                                return;
                            }
                        }
                    }
                    Err(e) => {
                        let msg = format!("Failed to run `uv`: {}", e);
                        let _ = tx.send(LogEvent::Line {
                            level: LogLevel::Error,
                            text: msg.clone(),
                        });
                        let _ = tx.send(LogEvent::State(ServerState::Error(msg)));
                        return;
                    }
                }
            }

            if stop_flag.load(Ordering::SeqCst) {
                let _ = tx.send(LogEvent::State(ServerState::Stopped));
                return;
            }

            let args = cfg.build_args();
            let _ = tx.send(LogEvent::State(ServerState::Starting));
            let _ = tx.send(LogEvent::Line {
                level: LogLevel::Studio,
                text: format!("[Basalt Studio] Starting Basalt server on port {}...", port),
            });

            let mut basalt_cmd = Command::new(&basalt_exe);
            basalt_cmd
                .args(&args)
                .current_dir(&work_dir)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            hide_window(&mut basalt_cmd);

            let mut proc_child = match basalt_cmd.spawn() {
                Ok(c) => c,
                Err(e) => {
                    let msg = format!("Failed to launch basalt: {}", e);
                    let _ = tx.send(LogEvent::Line {
                        level: LogLevel::Error,
                        text: msg.clone(),
                    });
                    let _ = tx.send(LogEvent::State(ServerState::Error(msg)));
                    return;
                }
            };

            let pid = proc_child.id();
            let _ = tx.send(LogEvent::Pid(Some(pid)));

            if let Some(out) = proc_child.stdout.take() {
                spawn_line_reader(out, tx.clone());
            }
            if let Some(err) = proc_child.stderr.take() {
                spawn_line_reader(err, tx.clone());
            }

            {
                let mut guard = child_slot.lock().unwrap();
                *guard = Some(proc_child);
            }

            // Lightweight /health poller using raw TcpStream
            let stop_health = Arc::clone(&stop_flag);
            let tx_health = tx.clone();
            thread::spawn(move || {
                while !stop_health.load(Ordering::SeqCst) {
                    if let Some(body) = http_get(port, "/health", &api_key) {
                        let loaded = health_loaded(&body);
                        let _ = tx_health.send(LogEvent::Health { loaded, raw: body });
                        if loaded {
                            let _ = tx_health.send(LogEvent::State(ServerState::Running));
                        }
                    }
                    thread::sleep(Duration::from_millis(1500));
                }
            });

            loop {
                if stop_flag.load(Ordering::SeqCst) {
                    kill_pid_tree(pid);
                    break;
                }
                let status = {
                    let mut guard = child_slot.lock().unwrap();
                    if let Some(ref mut c) = *guard {
                        c.try_wait()
                    } else {
                        break;
                    }
                };
                match status {
                    Ok(Some(exit)) => {
                        {
                            let mut guard = child_slot.lock().unwrap();
                            *guard = None;
                        }
                        stop_flag.store(true, Ordering::SeqCst);
                        let _ = tx.send(LogEvent::Pid(None));
                        if exit.success() {
                            let _ = tx.send(LogEvent::Line {
                                level: LogLevel::Studio,
                                text: "[Basalt Studio] Server stopped cleanly.".into(),
                            });
                            let _ = tx.send(LogEvent::State(ServerState::Stopped));
                        } else {
                            let msg = format!("Basalt exited with code: {}", exit);
                            let _ = tx.send(LogEvent::Line {
                                level: LogLevel::Error,
                                text: msg.clone(),
                            });
                            let _ = tx.send(LogEvent::State(ServerState::Error(msg)));
                        }
                        return;
                    }
                    Ok(None) => thread::sleep(Duration::from_millis(200)),
                    Err(e) => {
                        {
                            let mut guard = child_slot.lock().unwrap();
                            *guard = None;
                        }
                        stop_flag.store(true, Ordering::SeqCst);
                        let _ = tx.send(LogEvent::Pid(None));
                        let msg = format!("Process error: {}", e);
                        let _ = tx.send(LogEvent::Line {
                            level: LogLevel::Error,
                            text: msg.clone(),
                        });
                        let _ = tx.send(LogEvent::State(ServerState::Error(msg)));
                        return;
                    }
                }
            }

            {
                let mut guard = child_slot.lock().unwrap();
                *guard = None;
            }
            let _ = tx.send(LogEvent::Pid(None));
            let _ = tx.send(LogEvent::Line {
                level: LogLevel::Studio,
                text: "[Basalt Studio] Server stopped.".into(),
            });
            let _ = tx.send(LogEvent::State(ServerState::Stopped));
        });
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
        self.pending_start = Some(cfg);
        self.stop();
    }

    pub fn stop(&mut self) {
        if matches!(self.state, ServerState::Stopped) {
            return;
        }
        self.stop_flag.store(true, Ordering::SeqCst);
        self.health_loaded = false;
        if matches!(self.state, ServerState::Error(_)) {
            // Nothing healthy to kill; recover to Stopped.
            self.state = ServerState::Stopped;
            self.started_at = None;
            self.pid = None;
            return;
        }
        self.stop_requested_at = Some(Instant::now());
        self.state = ServerState::Stopping;
        let pid = self.pid.or_else(|| {
            let guard = self.child.lock().unwrap();
            guard.as_ref().map(|c| c.id())
        });
        if let Some(p) = pid {
            kill_pid_tree(p);
        }
        self.pid = None;
    }

    pub fn poll_events(&mut self, logs: &mut Vec<LogEntry>) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                LogEvent::Line { level, text } => push_log(logs, level, text),
                LogEvent::State(s) => {
                    match s {
                        ServerState::Running => {
                            if self.started_at.is_none() {
                                self.started_at = Some(Instant::now());
                            }
                        }
                        ServerState::Stopped => {
                            self.started_at = None;
                            self.health_loaded = false;
                            self.stop_requested_at = None;
                        }
                        _ => {}
                    }
                    self.state = s;
                }
                LogEvent::Health { loaded, raw } => {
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
                LogEvent::Pid(p) => self.pid = p,
            }
        }

        // Safety net: never get stuck in Stopping if no monitor thread reports back
        if self.is_stopping()
            && self
                .stop_requested_at
                .map(|t| t.elapsed() > Duration::from_secs(3))
                .unwrap_or(true)
        {
            self.state = ServerState::Stopped;
            self.started_at = None;
            self.stop_requested_at = None;
        }

        // Complete a pending restart once the engine is fully down and the port is free
        if let Some(cfg) = self.pending_start.take() {
            let down = matches!(self.state, ServerState::Stopped | ServerState::Error(_));
            if down && Self::port_available(cfg.port) {
                self.stop_requested_at = None;
                self.start(cfg, logs);
            } else {
                self.pending_start = Some(cfg);
            }
        }

        let limit = self.log_limit.max(500);
        if logs.len() > limit {
            let drain = logs.len() - (limit - 500).max(100);
            logs.drain(0..drain);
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
        if self.is_busy() || self.pid.is_some() {
            self.stop();
        }
    }
}

fn spawn_line_reader<R: Read + Send + 'static>(reader: R, tx: Sender<LogEvent>) {
    thread::spawn(move || {
        let buf = BufReader::new(reader);
        for line in buf.lines() {
            match line {
                Ok(text) => {
                    if !text.trim().is_empty() {
                        let level = classify(&text);
                        let _ = tx.send(LogEvent::Line { level, text });
                    }
                }
                Err(_) => break,
            }
        }
    });
}

#[cfg(windows)]
fn kill_pid_tree(pid: u32) {
    let mut cmd = Command::new("taskkill");
    hide_window(&mut cmd);
    // Fire-and-forget: .status() blocks the UI thread while taskkill walks the
    // process tree; the monitor thread + Stopping safety net converge the state.
    let _ = cmd
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

// shortcut: SIGTERM to the direct child only; Windows taskkill takes the whole tree
#[cfg(not(windows))]
fn kill_pid_tree(pid: u32) {
    let _ = Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn http_get(port: u16, path: &str, api_key: &str) -> Option<String> {
    let addr = format!("127.0.0.1:{}", port)
        .to_socket_addrs()
        .ok()?
        .next()?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(450)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(450)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(450)));
    let mut req = format!(
        "GET {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n",
        path, port
    );
    if !api_key.is_empty() {
        req.push_str(&format!("Authorization: Bearer {}\r\n", api_key.trim()));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).ok()?;
    let mut buf = String::new();
    stream.read_to_string(&mut buf).ok()?;
    let pos = buf.find("\r\n\r\n")?;
    let body = buf[pos + 4..].trim().to_string();
    if body.is_empty() {
        None
    } else {
        Some(body)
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

/// Open a URL in the default browser.
pub fn open_url(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("cmd");
        hide_window(&mut cmd);
        let _ = cmd.args(["/C", "start", "", url]).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // preflight returns early unless basalt_dir is an existing directory,
    // so each case needs a real temp dir to reach the checks it targets.
    fn temp_dir(name: &str) -> std::path::PathBuf {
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
}

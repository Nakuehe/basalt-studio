use crate::config::BasaltConfig;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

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
    Error(String),
}

#[derive(Debug, Clone)]
pub enum LogEvent {
    Line { is_err: bool, text: String },
    State(ServerState),
    Health { loaded: bool, raw: String },
    Pid(Option<u32>),
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub is_err: bool,
    pub text: String,
}

pub struct ProcessManager {
    child: Arc<Mutex<Option<Child>>>,
    stop_flag: Arc<AtomicBool>,
    rx: Receiver<LogEvent>,
    tx: Sender<LogEvent>,
    pub state: ServerState,
    pub health_loaded: bool,
    pub health_raw: String,
    pub pid: Option<u32>,
}

impl ProcessManager {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        Self {
            child: Arc::new(Mutex::new(None)),
            stop_flag: Arc::new(AtomicBool::new(false)),
            rx,
            tx,
            state: ServerState::Stopped,
            health_loaded: false,
            health_raw: String::new(),
            pid: None,
        }
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self.state,
            ServerState::SyncingPython | ServerState::Starting | ServerState::Running
        )
    }

    pub fn start(&mut self, cfg: BasaltConfig, logs: &mut Vec<LogEntry>) {
        if self.is_busy() {
            return;
        }

        let basalt_exe = cfg.basalt_exe_path();
        if !basalt_exe.exists() {
            let msg = format!("Executable not found: {}", basalt_exe.display());
            logs.push(LogEntry { is_err: true, text: msg.clone() });
            self.state = ServerState::Error(msg);
            return;
        }
        if !Path::new(cfg.model_path.trim()).exists() {
            let msg = format!("Model file not found: {}", cfg.model_path.trim());
            logs.push(LogEntry { is_err: true, text: msg.clone() });
            self.state = ServerState::Error(msg);
            return;
        }

        self.stop_flag.store(false, Ordering::SeqCst);
        self.health_loaded = false;
        self.health_raw.clear();
        self.pid = None;

        logs.push(LogEntry {
            is_err: false,
            text: format!("> Launching: {}", cfg.build_command_preview()),
        });

        let tx = self.tx.clone();
        let child_slot = Arc::clone(&self.child);
        let stop_flag = Arc::clone(&self.stop_flag);
        let port = cfg.port;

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
                    is_err: false,
                    text: "[Basalt Studio] Syncing Python environment (uv sync)...".into(),
                });
                let mut uv_cmd = Command::new("uv");
                uv_cmd
                    .arg("sync")
                    .current_dir(&work_dir)
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped());
                hide_window(&mut uv_cmd);
                let uv_res = uv_cmd.spawn();

                match uv_res {
                    Ok(mut uv_child) => {
                        if let Some(out) = uv_child.stdout.take() {
                            spawn_line_reader(out, tx.clone(), false);
                        }
                        if let Some(err) = uv_child.stderr.take() {
                            spawn_line_reader(err, tx.clone(), true);
                        }
                        match uv_child.wait() {
                            Ok(status) if status.success() => {
                                let _ = tx.send(LogEvent::Line {
                                    is_err: false,
                                    text: "[Basalt Studio] uv sync completed.".into(),
                                });
                            }
                            Ok(status) => {
                                let msg = format!("uv sync failed ({}).", status);
                                let _ = tx.send(LogEvent::Line { is_err: true, text: msg.clone() });
                                let _ = tx.send(LogEvent::State(ServerState::Error(msg)));
                                return;
                            }
                            Err(e) => {
                                let msg = format!("Failed while waiting for uv sync: {}", e);
                                let _ = tx.send(LogEvent::Line { is_err: true, text: msg.clone() });
                                let _ = tx.send(LogEvent::State(ServerState::Error(msg)));
                                return;
                            }
                        }
                    }
                    Err(e) => {
                        let msg = format!("Failed to run `uv`: {}", e);
                        let _ = tx.send(LogEvent::Line { is_err: true, text: msg.clone() });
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
                is_err: false,
                text: format!("[Basalt Studio] Starting Basalt server on port {}...", port),
            });

            let mut basalt_cmd = Command::new(&basalt_exe);
            basalt_cmd
                .args(&args)
                .current_dir(&work_dir)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            hide_window(&mut basalt_cmd);
            let spawn_res = basalt_cmd.spawn();

            let mut proc_child = match spawn_res {
                Ok(c) => c,
                Err(e) => {
                    let msg = format!("Failed to launch basalt.exe: {}", e);
                    let _ = tx.send(LogEvent::Line { is_err: true, text: msg.clone() });
                    let _ = tx.send(LogEvent::State(ServerState::Error(msg)));
                    return;
                }
            };

            let pid = proc_child.id();
            let _ = tx.send(LogEvent::Pid(Some(pid)));

            if let Some(out) = proc_child.stdout.take() {
                spawn_line_reader(out, tx.clone(), false);
            }
            if let Some(err) = proc_child.stderr.take() {
                spawn_line_reader(err, tx.clone(), true);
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
                    if let Some(body) = http_get(port, "/health", "") {
                        let loaded = body.contains("\"loaded\": true")
                            || body.contains("\"loaded\":true");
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
                                is_err: false,
                                text: "[Basalt Studio] Server stopped cleanly.".into(),
                            });
                            let _ = tx.send(LogEvent::State(ServerState::Stopped));
                        } else {
                            let msg = format!("Basalt exited with code: {}", exit);
                            let _ = tx.send(LogEvent::Line { is_err: true, text: msg.clone() });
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
                        let _ = tx.send(LogEvent::Line { is_err: true, text: msg.clone() });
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
                is_err: false,
                text: "[Basalt Studio] Server stopped.".into(),
            });
            let _ = tx.send(LogEvent::State(ServerState::Stopped));
        });
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        self.health_loaded = false;
        let pid = self.pid.or_else(|| {
            let guard = self.child.lock().unwrap();
            guard.as_ref().map(|c| c.id())
        });
        if let Some(p) = pid {
            kill_pid_tree(p);
        }
        self.pid = None;
        self.state = ServerState::Stopped;
    }

    pub fn poll_events(&mut self, logs: &mut Vec<LogEntry>) -> bool {
        let mut updated = false;
        while let Ok(ev) = self.rx.try_recv() {
            updated = true;
            match ev {
                LogEvent::Line { is_err, text } => {
                    logs.push(LogEntry { is_err, text });
                    if logs.len() > 4000 {
                        let drain = logs.len() - 3500;
                        logs.drain(0..drain);
                    }
                }
                LogEvent::State(s) => {
                    self.state = s;
                }
                LogEvent::Health { loaded, raw } => {
                    self.health_loaded = loaded;
                    self.health_raw = raw;
                }
                LogEvent::Pid(p) => {
                    self.pid = p;
                }
            }
        }
        updated
    }
}

impl Drop for ProcessManager {
    fn drop(&mut self) {
        if self.is_busy() || self.pid.is_some() {
            self.stop();
        }
    }
}

fn spawn_line_reader<R: Read + Send + 'static>(reader: R, tx: Sender<LogEvent>, is_err: bool) {
    thread::spawn(move || {
        let buf = BufReader::new(reader);
        for line in buf.lines() {
            match line {
                Ok(text) => {
                    if !text.trim().is_empty() {
                        let _ = tx.send(LogEvent::Line { is_err, text });
                    }
                }
                Err(_) => break,
            }
        }
    });
}

#[cfg(windows)]
fn kill_pid_tree(pid: u32) {
    let _ = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .creation_flags(0x0800_0000)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

// shortcut: SIGTERM to the direct child only; Windows taskkill takes the whole tree
#[cfg(not(windows))]
fn kill_pid_tree(pid: u32) {
    let _ = Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn http_get(port: u16, path: &str, api_key: &str) -> Option<String> {
    let addr = format!("127.0.0.1:{}", port).to_socket_addrs().ok()?.next()?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(450)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(450)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(450)));
    let mut req = format!(
        "GET {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n",
        path, port
    );
    if !api_key.is_empty() {
        req.push_str(&format!("Authorization: Bearer ***\r\n"));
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

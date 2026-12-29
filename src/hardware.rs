//! Live hardware monitor: CPU/RAM/disks via sysinfo, NVIDIA GPUs via nvidia-smi.
//! Mirrors basalt-desktop's Settings "live GPU, RAM and CPU figures".

use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::{Disks, System, MINIMUM_CPU_UPDATE_INTERVAL};

/// Upper bound on one `nvidia-smi` query. The monitor thread runs this every
/// ~2 s; a wedged driver query must not freeze the whole sampler (or the
/// System tab behind it).
const NVIDIA_QUERY_TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Default)]
pub struct GpuInfo {
    pub index: u32,
    pub name: String,
    pub mem_used_mib: f64,
    pub mem_total_mib: f64,
    pub util_pct: f64,
    pub temp_c: f64,
    pub power_w: f64,
}

#[derive(Debug, Clone)]
pub struct DiskInfo {
    pub mount: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct HwSnapshot {
    pub cpu_pct: f32,
    pub cpu_cores: usize,
    pub ram_used: u64,
    pub ram_total: u64,
    pub gpus: Vec<GpuInfo>,
    pub gpu_error: Option<String>,
    pub disks: Vec<DiskInfo>,
}

pub struct HardwareMonitor {
    rx: Receiver<HwSnapshot>,
    pub latest: Option<HwSnapshot>,
}

impl HardwareMonitor {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        thread::spawn(move || {
            let Ok(mut sys) = System::new_all() else {
                // sysinfo could not initialize; keep the UI alive with empty snapshots
                loop {
                    if tx.send(HwSnapshot::default()).is_err() {
                        return; // UI gone
                    }
                    thread::sleep(Duration::from_secs(5));
                }
            };
            let mut tick: u32 = 0;
            let mut disk_list: Vec<DiskInfo> = Vec::new();
            let mut gpu_error: Option<String> = None;
            loop {
                // CPU usage needs two samples separated by the minimum interval
                sys.refresh_cpu_usage();
                thread::sleep(MINIMUM_CPU_UPDATE_INTERVAL.max(Duration::from_millis(200)));
                sys.refresh_cpu_usage();
                sys.refresh_memory();

                if tick.is_multiple_of(5) {
                    if let Ok(disks) = Disks::new_with_refreshed_list() {
                        disk_list = disks
                            .iter()
                            .map(|d| DiskInfo {
                                mount: d.mount_point().to_string_lossy().to_string(),
                                total_bytes: d.total_space(),
                                free_bytes: d.available_space(),
                            })
                            .collect();
                    }
                }

                let (gpus, err) = query_nvidia_gpus();
                if gpus.is_empty() {
                    if err.is_some() {
                        gpu_error = err;
                    }
                } else {
                    gpu_error = None;
                }

                let snap = HwSnapshot {
                    cpu_pct: sys.global_cpu_usage(),
                    cpu_cores: sys.cpus().len(),
                    ram_used: sys.used_memory(),
                    ram_total: sys.total_memory(),
                    gpus,
                    gpu_error: gpu_error.clone(),
                    disks: disk_list.clone(),
                };
                if tx.send(snap).is_err() {
                    break; // UI gone
                }
                tick = tick.wrapping_add(1);
                thread::sleep(Duration::from_secs(2));
            }
        });
        Self { rx, latest: None }
    }

    pub fn poll(&mut self) {
        while let Ok(snap) = self.rx.try_recv() {
            self.latest = Some(snap);
        }
    }
}

fn query_nvidia_gpus() -> (Vec<GpuInfo>, Option<String>) {
    let mut cmd = Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=index,name,memory.used,memory.total,utilization.gpu,temperature.gpu,power.draw",
        "--format=csv,noheader,nounits",
    ])
    .stdout(Stdio::piped())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = match cmd.stdout(Stdio::piped()).stderr(Stdio::null()).spawn() {
        Ok(child) => child,
        Err(_) => {
            return (
                Vec::new(),
                Some("nvidia-smi not found - NVIDIA driver not installed?".into()),
            )
        }
    };
    // Poll instead of blocking forever: a stuck driver call is killed at the
    // deadline so the 2-second sampling loop keeps running.
    let deadline = Instant::now() + NVIDIA_QUERY_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return (
                    Vec::new(),
                    Some(format!(
                        "nvidia-smi timed out after {} ms",
                        NVIDIA_QUERY_TIMEOUT.as_millis()
                    )),
                );
            }
            Ok(None) => thread::sleep(Duration::from_millis(25)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return (Vec::new(), Some(format!("nvidia-smi failed: {e}")));
            }
        }
    };
    let out = match child.wait_with_output() {
        Ok(o) if status.success() && o.status.success() => o,
        Ok(_) => return (Vec::new(), Some("nvidia-smi returned an error".into())),
        Err(e) => return (Vec::new(), Some(format!("nvidia-smi output failed: {e}"))),
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut gpus = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
        if parts.len() < 7 {
            continue;
        }
        let num = |s: &str| s.parse::<f64>().unwrap_or(0.0);
        gpus.push(GpuInfo {
            index: parts[0].parse().unwrap_or(0),
            name: parts[1].to_string(),
            mem_used_mib: num(parts[2]),
            mem_total_mib: num(parts[3]),
            util_pct: num(parts[4]),
            temp_c: num(parts[5]),
            power_w: num(parts[6]),
        });
    }
    (gpus, None)
}

/// One-shot engine binary metadata for the System / Storage view.
pub struct EngineFileInfo {
    pub path: String,
    pub exists: bool,
    pub size_bytes: u64,
    pub modified: Option<String>,
}

pub fn engine_file_info(exe: &std::path::Path) -> EngineFileInfo {
    let meta = std::fs::metadata(exe).ok();
    let modified = meta.as_ref().and_then(|m| m.modified().ok()).map(|t| {
        let dt: chrono::DateTime<chrono::Local> = t.into();
        dt.format("%Y-%m-%d %H:%M").to_string()
    });
    EngineFileInfo {
        path: exe.to_string_lossy().to_string(),
        exists: meta.is_some(),
        size_bytes: meta.map(|m| m.len()).unwrap_or(0),
        modified,
    }
}

/// Uptime helper shared by header and system view.
pub fn format_uptime(d: Duration) -> String {
    let secs = d.as_secs();
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{}h {:02}m {:02}s", h, m, s)
    } else if m > 0 {
        format!("{}m {:02}s", m, s)
    } else {
        format!("{}s", s)
    }
}

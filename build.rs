use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Sort key for MSVC toolset / Windows SDK version directory names
/// (`14.44.35207` -> `[14, 44, 35207]`), so `14.10` sorts above `14.9`.
fn version_key(name: &str) -> Vec<u64> {
    name.split('.')
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect()
}

/// Sub-directories of `dir` ordered newest version first. Non-numeric names
/// sort after numeric versions; ties break on the full path for determinism.
fn version_dirs(dir: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect(),
        Err(_) => return Vec::new(),
    };
    dirs.sort_by(|a, b| {
        let key = |p: &Path| {
            p.file_name()
                .map(|n| version_key(&n.to_string_lossy()))
                .unwrap_or_default()
        };
        key(b).cmp(&key(a)).then_with(|| a.cmp(b))
    });
    dirs
}

/// Resource compiler bin directory name for the architecture being built.
fn target_arch() -> &'static str {
    match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86_64") => "x64",
        Ok("x86") => "x86",
        Ok("aarch64") => "arm64",
        _ => "x64",
    }
}

/// Newest `rc.exe` shipped with one Visual Studio installation's MSVC tools.
fn msvc_rc_from_install(install: &Path, arch: &str) -> Option<(Vec<u64>, PathBuf)> {
    let msvc = install.join("VC").join("Tools").join("MSVC");
    for ver_dir in version_dirs(&msvc) {
        let version = ver_dir
            .file_name()
            .map(|name| version_key(&name.to_string_lossy()))
            .unwrap_or_default();
        for host in ["Hostx64", "Hostx86"] {
            let rc = ver_dir.join("bin").join(host).join(arch).join("rc.exe");
            if rc.is_file() {
                return Some((version, rc));
            }
        }
    }
    None
}

/// Newest `rc.exe` in the Windows 10/11 SDK bin folder for the target arch
/// (falling back to the x64 tool when the SDK has no matching arch folder).
fn sdk_rc(arch: &str) -> Option<PathBuf> {
    for root in [
        r"C:\Program Files (x86)\Windows Kits\10\bin",
        r"C:\Program Files\Windows Kits\10\bin",
    ] {
        for ver_dir in version_dirs(Path::new(root)) {
            for candidate_arch in [arch, "x64"] {
                let rc = ver_dir.join(candidate_arch).join("rc.exe");
                if rc.is_file() {
                    return Some(rc);
                }
            }
        }
    }
    None
}

/// Locate `rc.exe` deterministically: the newest MSVC toolset across every
/// Visual Studio installation reported by vswhere, otherwise the newest
/// Windows SDK that carries the tool for the target architecture.
fn find_rc_exe() -> Option<PathBuf> {
    let arch = target_arch();
    let vswhere =
        PathBuf::from(r"C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe");
    if vswhere.is_file() {
        if let Ok(out) = Command::new(&vswhere)
            .args(["-products", "*", "-property", "installationPath"])
            .output()
        {
            let mut best: Option<(Vec<u64>, PathBuf)> = None;
            for install in String::from_utf8_lossy(&out.stdout).lines() {
                let install = install.trim();
                if install.is_empty() {
                    continue;
                }
                let Some((version, rc)) = msvc_rc_from_install(Path::new(install), arch) else {
                    continue;
                };
                let better = match &best {
                    None => true,
                    Some((best_ver, best_rc)) => {
                        version > *best_ver || (version == *best_ver && rc < *best_rc)
                    }
                };
                if better {
                    best = Some((version, rc));
                }
            }
            if let Some((_, rc)) = best {
                return Some(rc);
            }
        }
    }
    sdk_rc(arch)
}

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/app.ico");

    if env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() != "windows" {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let res_path = out_dir.join("basalt_app.res");

    // rc.exe on a Windows host; mingw's windres when cross-compiling (name varies by triplet)
    let rc_args = vec![
        "/nologo".to_string(),
        format!("/fo{}", res_path.display()),
        "assets/app.rc".to_string(),
    ];
    let windres_args = vec![
        "-i".to_string(),
        "assets/app.rc".into(),
        "-O".into(),
        "coff".into(),
        "-o".into(),
        res_path.display().to_string(),
    ];
    let mut candidates: Vec<(String, Vec<String>)> = Vec::new();
    // Prefer the located MSVC/SDK resource compiler over whatever rc.exe an
    // unrelated PATH entry might point to, then windres for mingw targets.
    if let Some(rc) = find_rc_exe() {
        candidates.push((rc.to_string_lossy().to_string(), rc_args.clone()));
    }
    candidates.push(("rc.exe".to_string(), rc_args));
    candidates.push(("windres".to_string(), windres_args.clone()));
    candidates.push((
        "x86_64-w64-mingw32-windres".to_string(),
        windres_args.clone(),
    ));
    candidates.push(("i686-w64-mingw32-windres".to_string(), windres_args));
    let ok = candidates.iter().any(|(tool, args)| {
        Command::new(tool)
            .args(args)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    });

    if ok && res_path.exists() {
        println!("cargo:rustc-link-arg-bins={}", res_path.display());
    } else {
        println!("cargo:warning=Could not invoke rc.exe/windres to embed the Windows exe icon");
    }
}

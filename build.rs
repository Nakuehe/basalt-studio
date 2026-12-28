use std::env;
use std::path::PathBuf;
use std::process::Command;

/// Locate rc.exe: MSVC toolset via vswhere, then the Windows SDK bins.
fn find_rc_exe() -> Option<PathBuf> {
    let vswhere =
        PathBuf::from(r"C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe");
    if vswhere.exists() {
        if let Ok(out) = Command::new(&vswhere)
            .args(["-latest", "-products", "*", "-property", "installationPath"])
            .output()
        {
            let inst = String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .unwrap_or_default()
                .trim()
                .to_string();
            if !inst.is_empty() {
                let msvc = PathBuf::from(&inst).join("VC").join("Tools").join("MSVC");
                if let Ok(entries) = std::fs::read_dir(&msvc) {
                    for e in entries.flatten() {
                        for host in ["Hostx64", "Hostx86"] {
                            let rc = e.path().join("bin").join(host).join("x64").join("rc.exe");
                            if rc.exists() {
                                return Some(rc);
                            }
                        }
                    }
                }
            }
        }
    }
    for root in [
        r"C:\Program Files (x86)\Windows Kits\10\bin",
        r"C:\Program Files\Windows Kits\10\bin",
    ] {
        if let Ok(entries) = std::fs::read_dir(root) {
            for e in entries.flatten() {
                let rc = e.path().join("x64").join("rc.exe");
                if rc.exists() {
                    return Some(rc);
                }
            }
        }
    }
    None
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
    let windres_args = vec![
        "-i".to_string(),
        "assets/app.rc".into(),
        "-O".into(),
        "coff".into(),
        "-o".into(),
        res_path.display().to_string(),
    ];
    let mut candidates: Vec<(String, Vec<String>)> = vec![
        (
            "rc.exe".to_string(),
            vec![
                "/nologo".into(),
                format!("/fo{}", res_path.display()),
                "assets/app.rc".into(),
            ],
        ),
        ("windres".to_string(), windres_args.clone()),
        (
            "x86_64-w64-mingw32-windres".to_string(),
            windres_args.clone(),
        ),
        ("i686-w64-mingw32-windres".to_string(), windres_args),
    ];
    // rc.exe is rarely on PATH: locate it through vswhere / the Windows SDK
    if let Some(rc) = find_rc_exe() {
        candidates.insert(
            1,
            (
                rc.to_string_lossy().to_string(),
                vec![
                    "/nologo".into(),
                    format!("/fo{}", res_path.display()),
                    "assets/app.rc".into(),
                ],
            ),
        );
    }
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

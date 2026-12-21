use std::env;
use std::path::PathBuf;
use std::process::Command;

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
    let candidates: Vec<(&str, Vec<String>)> = vec![
        ("rc.exe", vec!["/nologo".into(), format!("/fo{}", res_path.display()), "assets/app.rc".into()]),
        ("windres", windres_args.clone()),
        ("x86_64-w64-mingw32-windres", windres_args.clone()),
        ("i686-w64-mingw32-windres", windres_args),
    ];
    let ok = candidates
        .iter()
        .any(|(tool, args)| Command::new(tool).args(args).status().map(|s| s.success()).unwrap_or(false));

    if ok && res_path.exists() {
        println!("cargo:rustc-link-arg-bins={}", res_path.display());
    } else {
        println!("cargo:warning=Could not invoke rc.exe/windres to embed the Windows exe icon");
    }
}

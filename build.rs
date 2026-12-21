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

    let rc = if let Ok(status) = Command::new("rc.exe")
        .args(["/nologo", &format!("/fo{}", res_path.display()), "assets/app.rc"])
        .status()
    {
        status.success()
    } else {
        false
    };

    if rc && res_path.exists() {
        println!("cargo:rustc-link-arg-bins={}", res_path.display());
    } else {
        println!("cargo:warning=Could not invoke rc.exe to embed Windows exe icon");
    }
}

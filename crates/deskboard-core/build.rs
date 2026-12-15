use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target = env::var("TARGET").unwrap_or_default();
    if !target.ends_with("windows-msvc") {
        return;
    }
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    // Embed the application manifest (common-controls v6, Win10/11 support).
    let manifest = manifest_dir.join("app.manifest");
    if manifest.exists() {
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            manifest.display()
        );
        println!("cargo:rerun-if-changed=app.manifest");
    }
    // Compile Win32 resources (app icon + VS_VERSION_INFO) with rc.exe.
    let workspace_root = manifest_dir.join("..").join("..");
    let rc = workspace_root.join("build").join("deskboard.rc");
    println!("cargo:rerun-if-changed={}", rc.display());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let res = out_dir.join("deskboard.res");
    let status = Command::new("rc.exe")
        .args([
            "/nologo",
            "/fo",
            &res.to_string_lossy(),
            &rc.to_string_lossy(),
        ])
        .current_dir(&workspace_root)
        .status();
    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg-bins={}", res.display());
        }
        other => {
            println!("cargo:warning=rc.exe resource compile skipped: {other:?}");
        }
    }
}

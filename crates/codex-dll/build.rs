//! Windows builds: compiles `codex.rc` (the version information) with MinGW's
//! windres and links it into the DLL. Other targets: nothing to do.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=codex.rc");
    println!("cargo:rerun-if-env-changed=WINDRES");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let mut parts: Vec<&str> = version.split(['.', '-']).take(3).collect();
    parts.resize(3, "0");
    let commas = format!("{},0", parts.join(","));
    let windres = std::env::var("WINDRES").unwrap_or_else(|_| "x86_64-w64-mingw32-windres".into());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("codex-res.o");
    let status = Command::new(&windres)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["--input-format=rc", "--output-format=coff", "-c", "65001"])
        .arg(format!("-DCODEX_VERSION=\\\"{version}\\\""))
        .arg(format!("-DCODEX_VERSION_COMMAS={commas}"))
        .args(["-i", "codex.rc", "-o"])
        .arg(&out)
        .status()
        .unwrap_or_else(|e| {
            panic!("{windres} could not run ({e}); install MinGW's binutils or set WINDRES")
        });
    assert!(status.success(), "{windres} failed on codex.rc");
    println!("cargo:rustc-link-arg-cdylib={}", out.display());
}

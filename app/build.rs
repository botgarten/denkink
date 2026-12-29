//! What Windows wants to know about the app before it starts: its icon, its version, and that it knows large screens and long
//! paths. Nothing for other systems.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=windows/denkink.rc");
    println!("cargo::rerun-if-changed=windows/denkink.manifest");
    println!("cargo::rerun-if-changed=windows/denkink.ico");
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") != "windows" {
        return;
    }
    let [a, b, c] = ["MAJOR", "MINOR", "PATCH"].map(|p| var(&format!("CARGO_PKG_VERSION_{p}")));
    let out = Path::new(&var("OUT_DIR")).join("denkink.res");
    let words = [
        format!("-DNUMBERS={a},{b},{c},0"),
        format!("-DVERSION=\\\"{a}.{b}.{c}\\\""),
    ];
    let msvc = var("CARGO_CFG_TARGET_ENV") == "msvc";
    let made = if msvc {
        with_rc(&words, &out)
    } else {
        with_windres(&words, &out)
    };
    match made {
        true => println!("cargo::rustc-link-arg-bins={}", out.display()),
        false => println!(
            "cargo::warning=without its icon: neither windres nor rc.exe was found, or it has failed"
        ),
    }
}

fn with_windres(words: &[String], out: &Path) -> bool {
    ["x86_64-w64-mingw32-windres", "windres"]
        .iter()
        .any(|program| {
            let mut c = Command::new(program);
            c.args(words)
                .args(["-O", "coff", "-i", "windows/denkink.rc", "-o"])
                .arg(out);
            c.status().is_ok_and(|s| s.success())
        })
}

/// It belongs to the Windows SDK, and the one of the newest is taken.
fn with_rc(words: &[String], out: &Path) -> bool {
    let kits = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut all: Vec<_> = std::fs::read_dir(kits)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join(r"x64\rc.exe"))
        .collect();
    all.retain(|p| p.exists());
    all.sort();
    let program = all.pop().unwrap_or_else(|| "rc.exe".into());
    let words = words
        .iter()
        .map(|w| w.replace("-D", "/d").replace("\\\"", "\""));
    let mut c = Command::new(program);
    c.arg("/nologo")
        .args(words)
        .arg("/fo")
        .arg(out)
        .arg("windows/denkink.rc");
    c.status().is_ok_and(|s| s.success())
}

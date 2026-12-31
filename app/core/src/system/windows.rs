//! Windows.

use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, STILL_ACTIVE};
use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows::Win32::Security::Authentication::Identity::{GetUserNameExW, NameDisplay};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::core::PWSTR;

fn folder(name: &str, below: &str) -> Option<PathBuf> {
    let set = std::env::var_os(name).map(PathBuf::from);
    set.filter(|p| p.is_absolute())
        .or_else(|| Some(super::home()?.join(below)))
}

pub fn support() -> Option<PathBuf> {
    folder("APPDATA", "AppData\\Roaming")
}

/// What belongs to this computer only.
pub fn log_folder() -> Option<PathBuf> {
    folder("LOCALAPPDATA", "AppData\\Local")
}

pub fn full_name() -> Option<String> {
    let mut all = [0u16; 256];
    let mut n = all.len() as u32;
    // SAFETY: it writes at most `n` letters and says how many there are.
    let found = unsafe { GetUserNameExW(NameDisplay, Some(PWSTR(all.as_mut_ptr())), &mut n) };
    let full = found.then(|| String::from_utf16_lossy(&all[..(n as usize).min(all.len())]));
    // An account of this computer only has no other name often.
    full.filter(|f| !f.trim().is_empty())
        .or_else(|| std::env::var("USERNAME").ok())
}

pub fn language() -> Option<String> {
    let (mut count, mut n) = (0, 0);
    // SAFETY: without room it says how much it needs, and then it gets that.
    let all = unsafe {
        GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut n).ok()?;
        let mut all = vec![0u16; n as usize];
        let to = PWSTR(all.as_mut_ptr());
        GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, Some(to), &mut n).ok()?;
        all
    };
    let first = String::from_utf16_lossy(all.split(|c| *c == 0).next()?);
    (!first.is_empty()).then_some(first)
}

pub fn memory() -> Option<u64> {
    let mut m = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: the struct says how large it is.
    unsafe { GlobalMemoryStatusEx(&mut m) }.ok()?;
    Some(m.ullTotalPhys)
}

pub fn is_there(pid: u32) -> bool {
    // SAFETY: the handle is closed again, and only asked for one number before.
    unsafe {
        match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(p) => {
                let mut code = 0;
                let known = GetExitCodeProcess(p, &mut code).is_ok();
                let _ = CloseHandle(p);
                !known || code == STILL_ACTIVE.0 as u32
            }
            Err(e) => e.code() != ERROR_INVALID_PARAMETER.to_hresult(),
        }
    }
}

fn root() -> PathBuf {
    folder("SystemRoot", "")
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| "C:\\Windows".into())
}

pub fn folders() -> Vec<PathBuf> {
    let root = root();
    let all = [
        root.join("System32"),
        root.clone(),
        root.join("System32\\WindowsPowerShell\\v1.0"),
    ];
    all.into()
}

pub fn more_folders() -> Vec<PathBuf> {
    let of = |name: &str, below: &str| Some(PathBuf::from(std::env::var_os(name)?).join(below));
    let all = [
        of("APPDATA", "npm"),
        of("LOCALAPPDATA", "Programs\\claude"),
        of("LOCALAPPDATA", "Microsoft\\WinGet\\Links"),
        of("LOCALAPPDATA", "Volta\\bin"),
        of("LOCALAPPDATA", "pnpm"),
        of("USERPROFILE", "scoop\\shims"),
        of("ProgramData", "chocolatey\\bin"),
        of("ProgramFiles", "nodejs"),
        // Claude Code needs its shell.
        of("ProgramFiles", "Git\\cmd"),
    ];
    all.into_iter().flatten().collect()
}

/// The app of Claude has a Claude Code of its own, in a folder for each version. From the Microsoft Store, its folders are
/// somewhere else.
pub fn last_folders() -> Vec<PathBuf> {
    let below = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let store = below("LOCALAPPDATA").and_then(|p| std::fs::read_dir(p.join("Packages")).ok());
    let store = store.into_iter().flatten().flatten().map(|e| e.path());
    let store = store.filter(|p| {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with("Claude_") || name.contains(".Claude_")
    });
    let store = store.map(|p| p.join("LocalCache\\Roaming"));
    let all = below("APPDATA").into_iter().chain(store);
    all.flat_map(|p| versions(&p.join("Claude\\claude-code")))
        .collect()
}

/// The folders with a `claude.exe`, the newest version first. It can be one folder further down.
fn versions(folder: &Path) -> Vec<PathBuf> {
    let inside = |p: &Path| {
        let all = std::fs::read_dir(p).into_iter().flatten().flatten();
        all.map(|e| e.path()).filter(|p| p.is_dir())
    };
    let number = |p: &PathBuf| -> Option<Vec<u64>> {
        let name = p.file_name()?.to_str()?;
        name.split('.').map(|n| n.parse().ok()).collect()
    };
    let mut all: Vec<_> = inside(folder)
        .filter_map(|p| Some((number(&p)?, p)))
        .collect();
    all.sort();
    let all = all.into_iter().rev().map(|(_, p)| p);
    all.flat_map(|p| {
        std::iter::once(p.clone())
            .chain(inside(&p))
            .collect::<Vec<_>>()
    })
    .filter(|p| p.join("claude.exe").is_file())
    .collect()
}

pub fn is_program(p: &Path) -> bool {
    let ending = p.extension().map(|e| e.to_string_lossy().to_lowercase());
    p.is_file() && matches!(ending.as_deref(), Some("exe" | "cmd" | "bat" | "com"))
}

pub fn names_of(program: &str) -> Vec<String> {
    ["exe", "cmd"].map(|e| format!("{program}.{e}")).into()
}

/// What `npm` has installed is called by a small script. A script cannot be given every text, such as one of several
/// lines, so what it stands for is called instead: a program, or something for Node.
fn behind(script: &Path) -> Option<(PathBuf, Option<PathBuf>)> {
    let text = std::fs::read_to_string(script).ok()?;
    let folder = script.parent()?;
    let own = |part: &str| {
        let part = part
            .strip_prefix("%dp0%\\")
            .or_else(|| part.strip_prefix("%~dp0\\"))?;
        Some(folder.join(part)).filter(|p| p.is_file())
    };
    // The one that is meant stands in the last line, before what is passed on.
    let line = text.lines().rfind(|l| l.contains("%*"))?;
    let last = line.split('"').filter_map(own).next_back()?;
    let ending = last.extension().map(|e| e.to_string_lossy().to_lowercase());
    match ending.as_deref() {
        Some("exe") => Some((last, None)),
        Some("js" | "cjs" | "mjs") | None => {
            let beside = Some(folder.join("node.exe")).filter(|p| p.is_file());
            let path = std::env::var_os("PATH").unwrap_or_default();
            let all: Vec<_> = std::env::split_paths(&path).chain(more_folders()).collect();
            let node = beside.or_else(|| {
                all.into_iter()
                    .map(|f| f.join("node.exe"))
                    .find(|p| p.is_file())
            });
            Some((node?, Some(last)))
        }
        _ => None,
    }
}

pub fn command(program: &Path) -> Command {
    let script = program
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd"));
    let mut c = match script.then(|| behind(program)).flatten() {
        Some((program, first)) => {
            let mut c = Command::new(program);
            c.args(first);
            c
        }
        None => Command::new(program),
    };
    c.creation_flags(CREATE_NO_WINDOW.0);
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_claude_of_the_app_is_found() {
        let dir = std::env::temp_dir().join(format!("denkink-claude-{}", std::process::id()));
        for (p, whole) in [
            ("2.1.9", true),
            ("2.1.40\\a1b2", true),
            ("2.1.50", false),
            ("spare", true),
        ] {
            std::fs::create_dir_all(dir.join(p)).unwrap();
            if whole {
                std::fs::write(dir.join(p).join("claude.exe"), "").unwrap();
            }
        }
        assert_eq!(
            versions(&dir),
            ["2.1.40\\a1b2", "2.1.9"].map(|p| dir.join(p))
        );
        assert!(versions(&dir.join("nowhere")).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_script_of_npm_is_not_called_itself() {
        let dir = std::env::temp_dir().join(format!("denkink-npm-{}", std::process::id()));
        let inside = dir.join("node_modules\\a\\bin");
        std::fs::create_dir_all(&inside).unwrap();
        let script = dir.join("a.cmd");
        for (file, line) in [
            ("a.exe", r#""%dp0%\node_modules\a\bin\a.exe"   %*"#),
            (
                "a.js",
                r#"endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & "%_prog%"  "%dp0%\node_modules\a\bin\a.js" %*"#,
            ),
        ] {
            std::fs::write(inside.join(file), "").unwrap();
            std::fs::write(dir.join("node.exe"), "").unwrap();
            std::fs::write(&script, format!("@ECHO off\r\nGOTO start\r\n{line}\r\n")).unwrap();
            let (program, first) = behind(&script).unwrap();
            let found = first.unwrap_or_else(|| program.clone());
            assert!(found.ends_with(file), "{found:?}");
            assert!(program.extension().is_some_and(|e| e == "exe"));
        }
        std::fs::write(&script, "@echo off\r\ncall other.cmd %*\r\n").unwrap();
        assert!(behind(&script).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

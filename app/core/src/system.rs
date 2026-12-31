//! What the computer around the app is like: where things belong, what the person is called and reads, and which programs
//! there are. The rest of the core asks here and does not know on which system it runs.

use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as own;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as own;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
use mac as own;
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod other;
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
use other as own;

/// The folder of the person.
pub fn home() -> Option<PathBuf> {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    let home = std::env::var_os(name).map(PathBuf::from);
    home.filter(|p| !p.as_os_str().is_empty())
}

/// Where the system keeps the files of apps. That of Denkink is in there.
pub fn support() -> Option<PathBuf> {
    own::support()
}

/// Where messages go if nobody sees them.
pub fn log_folder() -> Option<PathBuf> {
    own::log_folder()
}

/// The first name of the account. Empty: nobody knows it.
pub fn name() -> String {
    let all = own::full_name().unwrap_or_default();
    all.split_whitespace().next().unwrap_or("").into()
}

/// What the person reads best, as in `de-DE`.
pub fn language() -> Option<String> {
    own::language()
}

/// Of the computer, in bytes.
pub fn memory() -> u64 {
    own::memory().filter(|m| *m > 0).unwrap_or(8 << 30)
}

/// Whether there is such a process. If in doubt, there is.
pub fn is_there(pid: u32) -> bool {
    own::is_there(pid)
}

/// Where programs of the system are, whatever the list of the person says.
pub fn folders() -> Vec<PathBuf> {
    own::folders()
}

/// Where else those are that people install, below their own folder and beside it.
pub fn more_folders() -> Vec<PathBuf> {
    own::more_folders()
}

/// Where something brings a program for itself. That is better than none.
pub fn last_folders() -> Vec<PathBuf> {
    #[cfg(windows)]
    return own::last_folders();
    #[cfg(not(windows))]
    Vec::new()
}

pub fn is_program(p: &Path) -> bool {
    own::is_program(p)
}

/// How the files of a program can be called, the best one first.
pub fn names_of(program: &str) -> Vec<String> {
    own::names_of(program)
}

/// Starts a program that is there, whatever kind of file it is. No window appears for it.
pub fn command(program: &Path) -> Command {
    own::command(program)
}

/// The program that loads files from the internet. Every one of these systems brings it.
pub fn curl() -> PathBuf {
    let all = folders().into_iter().map(|f| f.join("curl"));
    let mut all = all
        .flat_map(|p| names_of(&p.to_string_lossy()))
        .map(PathBuf::from);
    let path = || {
        std::env::split_paths(&std::env::var_os("PATH")?)
            .map(|f| f.join("curl"))
            .find(|p| is_program(p))
    };
    all.find(|p| is_program(p))
        .or_else(path)
        .unwrap_or_else(|| "curl".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_computer_is_known() {
        assert!(home().is_some_and(|h| h.is_absolute()));
        assert!(support().is_some_and(|h| h.is_absolute()));
        assert!(log_folder().is_some_and(|h| h.is_absolute()));
        assert!(memory() > 256 << 20 && memory() < 1 << 50, "{}", memory());
        assert!(!name().contains(char::is_whitespace));
        assert!(is_there(std::process::id()));
        // A number that no process has.
        assert!(!is_there(0x7fff_fff0));
        if let Some(l) = language() {
            assert!(
                (2..=20).contains(&l.len()) && !l.contains(['_', '.']),
                "{l}"
            );
        }
    }

    #[test]
    fn programs_are_found_and_run() {
        let me = std::env::current_exe().unwrap();
        assert!(is_program(&me) && !is_program(me.parent().unwrap()));
        let out = command(&me).arg("--list").output().unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("programs_are_found_and_run"));
    }

    #[test]
    fn a_process_that_has_ended_is_not_there() {
        let mut child = command(&std::env::current_exe().unwrap());
        let mut child = child
            .arg("--list")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        child.wait().unwrap();
        drop(child);
        assert!(!is_there(pid));
    }
}

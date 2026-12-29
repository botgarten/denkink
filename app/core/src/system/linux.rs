//! Linux, by the rules of freedesktop.org: https://specifications.freedesktop.org/basedir-spec/latest

use super::home;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A folder that a variable names, or else one below that of the person. What is not absolute does not count.
fn folder(name: &str, below: &str) -> Option<PathBuf> {
    let set = std::env::var_os(name).map(PathBuf::from);
    set.filter(|p| p.is_absolute())
        .or_else(|| Some(home()?.join(below)))
}

pub fn support() -> Option<PathBuf> {
    folder("XDG_DATA_HOME", ".local/share")
}

pub fn log_folder() -> Option<PathBuf> {
    folder("XDG_STATE_HOME", ".local/state")
}

/// From the list of accounts, where the full name stands before the first comma.
pub fn full_name() -> Option<String> {
    let mut buffer = vec![0; 16_384];
    let mut one = std::mem::MaybeUninit::<libc::passwd>::uninit();
    let mut found = std::ptr::null_mut();
    // SAFETY: as in getpwuid_r(3). What it finds points into the buffer, which lives until the text is copied.
    let name = unsafe {
        let (id, size) = (libc::getuid(), buffer.len());
        let done = libc::getpwuid_r(id, one.as_mut_ptr(), buffer.as_mut_ptr(), size, &mut found);
        let there = done == 0 && !found.is_null();
        there.then(|| {
            let read = |at: *const libc::c_char| match at.is_null() {
                true => String::new(),
                false => std::ffi::CStr::from_ptr(at).to_string_lossy().into_owned(),
            };
            (read((*found).pw_gecos), read((*found).pw_name))
        })
    };
    let (full, short) = name?;
    let full = full.split(',').next().unwrap_or("").trim().to_string();
    Some(if full.is_empty() { short } else { full })
}

/// The variables count in this order, and the first language of a list is the best one.
pub fn language() -> Option<String> {
    let set = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
    let one = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|n| set(n));
    let one = one.filter(|l| !matches!(l.split('.').next(), Some("C" | "POSIX")))?;
    // Whoever has no language has no list of languages either.
    let list =
        set("LANGUAGE").and_then(|l| Some(l.split(':').find(|l| !l.is_empty())?.to_string()));
    let l = list.unwrap_or(one);
    Some(l.split(['.', '@']).next()?.replace('_', "-"))
}

pub fn memory() -> Option<u64> {
    // SAFETY: both only ask for a number.
    let (pages, size) = unsafe {
        (
            libc::sysconf(libc::_SC_PHYS_PAGES),
            libc::sysconf(libc::_SC_PAGESIZE),
        )
    };
    u64::try_from(pages)
        .ok()?
        .checked_mul(u64::try_from(size).ok()?)
}

pub fn is_there(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    // SAFETY: signal 0 is never sent, it only says whether it could be.
    let sent = unsafe { libc::kill(pid, 0) } == 0;
    sent || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
}

pub fn folders() -> Vec<PathBuf> {
    ["/usr/bin", "/bin", "/usr/sbin", "/sbin"]
        .map(PathBuf::from)
        .into()
}

pub fn more_folders() -> Vec<PathBuf> {
    [
        "/usr/local/bin",
        "/home/linuxbrew/.linuxbrew/bin",
        "/snap/bin",
    ]
    .map(PathBuf::from)
    .into()
}

pub fn is_program(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    p.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

pub fn names_of(program: &str) -> Vec<String> {
    vec![program.into()]
}

pub fn command(program: &Path) -> Command {
    Command::new(program)
}

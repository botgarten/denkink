//! macOS.

use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn support() -> Option<PathBuf> {
    Some(super::home()?.join("Library/Application Support"))
}

pub fn log_folder() -> Option<PathBuf> {
    Some(super::home()?.join("Library/Logs"))
}

/// The letters are copied while the string is there.
unsafe fn text(s: &AnyObject) -> Option<String> {
    // SAFETY: `s` is an NSString, as in NSString.h.
    unsafe {
        let at: *const std::ffi::c_char = msg_send![s, UTF8String];
        (!at.is_null()).then(|| std::ffi::CStr::from_ptr(at).to_string_lossy().into_owned())
    }
}

pub fn full_name() -> Option<String> {
    #[link(name = "Foundation", kind = "framework")]
    unsafe extern "C" {
        fn NSFullUserName() -> *mut AnyObject;
    }
    // SAFETY: as in NSPathUtilities.h, it gives a string that belongs to nobody. `retain` keeps it as long as
    // its bytes are read.
    unsafe { text(&*Retained::retain(NSFullUserName())?) }
}

pub fn language() -> Option<String> {
    // SAFETY: as in NSLocale.h and NSArray.h.
    unsafe {
        let all: Retained<AnyObject> = msg_send![class!(NSLocale), preferredLanguages];
        let first: Option<Retained<AnyObject>> = msg_send![&all, firstObject];
        text(&*first?)
    }
}

pub fn memory() -> Option<u64> {
    // SAFETY: as in NSProcessInfo.h.
    unsafe {
        let info: Retained<AnyObject> = msg_send![class!(NSProcessInfo), processInfo];
        Some(msg_send![&info, physicalMemory])
    }
}

pub fn is_there(pid: u32) -> bool {
    let mut c = Command::new("/bin/kill");
    c.args(["-0", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    c.status().map_or(true, |s| s.success())
}

pub fn folders() -> Vec<PathBuf> {
    ["/usr/bin", "/bin", "/usr/sbin", "/sbin"]
        .map(PathBuf::from)
        .into()
}

pub fn more_folders() -> Vec<PathBuf> {
    ["/opt/homebrew/bin", "/usr/local/bin"]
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

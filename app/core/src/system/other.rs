//! A phone, whose app says all this itself.

use std::path::{Path, PathBuf};
use std::process::Command;

pub fn support() -> Option<PathBuf> {
    super::home()
}

pub fn log_folder() -> Option<PathBuf> {
    super::home()
}

pub fn full_name() -> Option<String> {
    None
}

pub fn language() -> Option<String> {
    None
}

pub fn memory() -> Option<u64> {
    None
}

pub fn is_there(_: u32) -> bool {
    true
}

pub fn folders() -> Vec<PathBuf> {
    Vec::new()
}

pub fn more_folders() -> Vec<PathBuf> {
    Vec::new()
}

pub fn is_program(p: &Path) -> bool {
    p.is_file()
}

pub fn names_of(program: &str) -> Vec<String> {
    vec![program.into()]
}

pub fn command(program: &Path) -> Command {
    Command::new(program)
}

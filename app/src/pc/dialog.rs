//! Asks for files on a Linux without a desktop portal, where Rune has no dialog: with a small program that most desktops
//! bring along.

use crate::Link;
use denkink_core::system;
use rune::FileDialogOptions;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

#[derive(Clone, Copy, PartialEq)]
pub enum Way {
    Open,
    Several,
    Save,
}

pub type Then = fn(&Link, Vec<PathBuf>);

static ANSWERS: Mutex<Vec<(Then, Vec<PathBuf>)>> = Mutex::new(Vec::new());

/// What was chosen since the window has looked last.
pub fn answers() -> Vec<(Then, Vec<PathBuf>)> {
    std::mem::take(&mut ANSWERS.lock().unwrap_or_else(PoisonError::into_inner))
}

const PROGRAMS: [(&str, fn(Way, &FileDialogOptions) -> Vec<OsString>); 3] = [
    ("zenity", like_zenity),
    ("qarma", like_zenity),
    ("kdialog", like_kdialog),
];

fn start(o: &FileDialogOptions) -> OsString {
    let folder = o
        .directory
        .clone()
        .or_else(system::home)
        .unwrap_or_default();
    // With a slash at the end it is a folder to look into.
    folder.join(o.file_name.as_deref().unwrap_or("")).into()
}

fn endings(all: &[String]) -> String {
    all.iter()
        .map(|e| format!("*.{e}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn like_zenity(way: Way, o: &FileDialogOptions) -> Vec<OsString> {
    let mut path = OsString::from("--filename=");
    path.push(start(o));
    let mut all: Vec<OsString> = vec!["--file-selection".into(), path];
    match way {
        Way::Open => {}
        Way::Several => all.extend(["--multiple".into(), "--separator=\n".into()]),
        Way::Save => all.extend(["--save".into(), "--confirm-overwrite".into()]),
    }
    all.extend(
        o.filters
            .iter()
            .map(|(name, e)| format!("--file-filter={name} | {}", endings(e)).into()),
    );
    all
}

fn like_kdialog(way: Way, o: &FileDialogOptions) -> Vec<OsString> {
    let filters: Vec<String> = o
        .filters
        .iter()
        .map(|(name, e)| format!("{name} ({})", endings(e)))
        .collect();
    let several = (way == Way::Several).then_some(["--multiple", "--separate-output"]);
    let mut all: Vec<OsString> = several.into_iter().flatten().map(Into::into).collect();
    let what = if way == Way::Save {
        "--getsavefilename"
    } else {
        "--getopenfilename"
    };
    all.extend([what.into(), start(o), filters.join("\n").into()]);
    all
}

/// Whoever saves without an ending means the first one.
fn whole(mut path: PathBuf, way: Way, o: &FileDialogOptions) -> PathBuf {
    if let (Way::Save, None, Some(e)) = (
        way,
        path.extension(),
        o.filters.first().and_then(|f| f.1.first()),
    ) {
        path.set_extension(e);
    }
    path
}

/// False: there is no such program here.
pub fn choose(way: Way, o: &FileDialogOptions, then: Then) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let folders: Vec<PathBuf> = std::env::split_paths(&path).collect();
    let mut found = PROGRAMS
        .iter()
        .flat_map(|p| folders.iter().map(move |f| (f.join(p.0), p.1)));
    let Some((program, words)) = found.find(|(p, _)| system::is_program(p)) else {
        return false;
    };
    let (words, o) = (words(way, o), o.clone());
    std::thread::spawn(move || {
        use std::os::unix::ffi::OsStringExt as _;
        let said = match system::command(&program).args(words).output() {
            Ok(said) => said.stdout,
            Err(e) => return eprintln!("no dialog: {e}"),
        };
        let lines = said.split(|b| *b == b'\n').filter(|l| !l.is_empty());
        let all: Vec<PathBuf> = lines
            .map(|l| whole(OsString::from_vec(l.to_vec()).into(), way, &o))
            .collect();
        if !all.is_empty() {
            ANSWERS
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((then, all));
            super::wake();
        }
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialogs_are_asked_for_the_same_way() {
        let o = FileDialogOptions {
            directory: Some("/a b".into()),
            file_name: Some("x.png".into()),
            ..Default::default()
        };
        let o = o.filter("Images", &["png", "jpg"]);
        let all = like_zenity(Way::Save, &o);
        assert!(all.contains(&"--filename=/a b/x.png".into()) && all.contains(&"--save".into()));
        assert!(all.contains(&"--file-filter=Images | *.png *.jpg".into()));
        let all = like_kdialog(Way::Several, &o);
        assert_eq!(
            all,
            [
                "--multiple",
                "--separate-output",
                "--getopenfilename",
                "/a b/x.png",
                "Images (*.png *.jpg)"
            ]
        );
        let whole = |p: &str, way| whole(p.into(), way, &o);
        assert_eq!(whole("/a/b", Way::Save), PathBuf::from("/a/b.png"));
        assert_eq!(whole("/a/b.jpg", Way::Save), PathBuf::from("/a/b.jpg"));
        assert_eq!(whole("/a/b", Way::Open), PathBuf::from("/a/b"));
    }
}

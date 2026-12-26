//! Clears up what Claude Code keeps of an agent. Those that are started with it here keep nothing. But opencode starts
//! Claude Code as well if the person uses a model from there, and then a session stays in the history of the person,
//! one for each agent.
//!
//! Each agent has a folder of its own, whose name nobody else uses, and Claude Code keeps sessions by the folder they
//! began in. So it is known exactly which ones are ours, and nothing else is touched.

use std::path::{Path, PathBuf};
use std::time::Duration;

const NAME: &str = "denkink-crew-";
/// So long after its end somebody may still write down the last words.
const LATE: Duration = Duration::from_secs(3);

/// The folder of an agent.
pub fn folder(number: u64) -> PathBuf {
    std::env::temp_dir().join(format!("{NAME}{}-{number}", std::process::id()))
}

/// Where Claude Code keeps sessions. None in tests: what the person has is not touched there.
fn kept() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let set = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from);
    let own = || Some(PathBuf::from(std::env::var_os("HOME")?).join(".claude"));
    Some(set.or_else(own)?.join("projects"))
}

/// How it names the place for the sessions of a folder.
fn name_of(folder: &Path) -> String {
    let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
    folder.to_string_lossy().chars().map(plain).collect()
}

/// The real path, because that is what it goes by. The folder does not have to be there any more.
fn real(folder: &Path) -> Option<PathBuf> {
    Some(
        folder
            .parent()?
            .canonicalize()
            .ok()?
            .join(folder.file_name()?),
    )
}

/// The process that an agent belonged to, if this is the name of such a folder.
fn owner(name: &str) -> Option<u32> {
    let (pid, number) = name.strip_prefix(NAME)?.split_once('-')?;
    let whole = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    (whole(pid) && whole(number)).then(|| pid.parse().ok())?
}

/// Whether there is such a process. If in doubt, there is.
fn is_there(pid: u32) -> bool {
    let mut c = std::process::Command::new("/bin/kill");
    c.args(["-0", &pid.to_string()]);
    c.stdout(std::process::Stdio::null());
    c.stderr(std::process::Stdio::null());
    c.status().map_or(true, |s| s.success())
}

fn forget_in(kept: &Path, folder: &Path) {
    let Some(name) = real(folder).as_deref().map(name_of) else {
        return;
    };
    // Whatever was given here: only one of ours.
    if name.contains(NAME) {
        let _ = std::fs::remove_dir_all(kept.join(name));
    }
}

/// An agent has gone, and this was its folder.
pub fn forget(folder: PathBuf) {
    let Some(kept) = kept() else { return };
    forget_in(&kept, &folder);
    std::thread::spawn(move || {
        std::thread::sleep(LATE);
        forget_in(&kept, &folder);
    });
}

/// What is left of agents whose Denkink is not there any more, because it did not come to an end by itself.
fn sweep_in(kept: Option<&Path>, temp: &Path, is_there: impl Fn(u32) -> bool) {
    let names = |dir: &Path| -> Vec<String> {
        let all = std::fs::read_dir(dir).into_iter().flatten().flatten();
        all.filter_map(|e| e.file_name().into_string().ok())
            .collect()
    };
    let gone = |name: &str| owner(name).is_some_and(|pid| !is_there(pid));
    for name in names(temp).iter().filter(|n| gone(n)) {
        let _ = std::fs::remove_dir_all(temp.join(name));
    }
    let (Some(kept), Ok(temp)) = (kept, temp.canonicalize()) else {
        return;
    };
    let before = name_of(&temp) + "-";
    for name in names(kept) {
        if name.strip_prefix(&before).is_some_and(gone) {
            let _ = std::fs::remove_dir_all(kept.join(name));
        }
    }
}

/// The same, while everything else goes on. To be called when Denkink starts.
pub fn sweep() {
    if let Some(kept) = kept() {
        std::thread::spawn(move || sweep_in(Some(&kept), &std::env::temp_dir(), is_there));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_left_of_agents_is_cleared_up() {
        let all = std::env::temp_dir().join(format!("denkink-traces-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&all);
        let (temp, kept) = (all.join("T"), all.join("projects"));
        let make = |dir: &Path, name: &str| {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            std::fs::write(dir.join(name).join("a.jsonl"), "{}").unwrap();
        };
        std::fs::create_dir_all(&temp).unwrap();
        let of = |name: &str| name_of(&real(&temp.join(name)).unwrap());
        // Of one whose Denkink is gone, of one that is still there, and what is not ours.
        for name in [
            "denkink-crew-7-1",
            "denkink-crew-7-12",
            "denkink-crew-8-1",
            "denkink-crew-7",
            "denkink-crew-7-1-notes",
            "denkink-crew-x-1",
            "other",
        ] {
            make(&temp, name);
            make(&kept, &of(name));
        }
        make(&kept, "-Users-somebody-denkink-crew-7-1");
        let left = |dir: &Path| {
            let all = std::fs::read_dir(dir).unwrap().flatten();
            let mut all: Vec<_> = all.map(|e| e.file_name().into_string().unwrap()).collect();
            all.sort();
            all
        };
        sweep_in(Some(&kept), &temp, |pid| pid == 8);
        let mut stay = vec![
            "denkink-crew-7",
            "denkink-crew-7-1-notes",
            "denkink-crew-8-1",
            "denkink-crew-x-1",
            "other",
        ];
        assert_eq!(left(&temp), stay);
        let names = |stay: &[&str]| {
            let mut all: Vec<_> = stay.iter().map(|n| of(n)).collect();
            all.push("-Users-somebody-denkink-crew-7-1".into());
            all.sort();
            all
        };
        assert_eq!(left(&kept), names(&stay));
        // The one that is still there goes. Its own folder may be gone before.
        std::fs::remove_dir_all(temp.join("denkink-crew-8-1")).unwrap();
        forget_in(&kept, &temp.join("denkink-crew-8-1"));
        forget_in(&kept, &temp.join("other"));
        stay.remove(2);
        assert_eq!(left(&kept), names(&stay));
        std::fs::remove_dir_all(&all).unwrap();
    }

    #[test]
    fn a_name_is_that_of_claude_code() {
        let folder = Path::new("/private/var/folders/61/pk_x.y/T/denkink-crew-82938-7");
        let name = "-private-var-folders-61-pk-x-y-T-denkink-crew-82938-7";
        assert_eq!(name_of(folder), name);
        assert!(is_there(std::process::id()));
    }
}

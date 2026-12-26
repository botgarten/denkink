//! Where drawings are, and saving them without being asked.
//!
//! A new drawing gets a file in the app's own folder at once. Whatever is drawn is saved about a
//! second later, or when another app comes to the front, on another thread. Before a drawing changes for the first time on a day, a copy of it
//! goes to the folder Backups.

use crate::doc::Doc;
use crate::file;
use crate::kept::{Beside, Kept, State};
use backend_capsule::Drawn;
use bench_core::{camera::Camera, deep::Place};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// What a drawing without a file is called.
pub const TITLE: &str = "Denkink";

/// A drawing in a folder.
pub struct Item {
    pub path: PathBuf,
    pub changed: SystemTime,
}

pub fn title_of(path: &Path) -> String {
    path.file_stem()
        .map_or(TITLE.into(), |n| n.to_string_lossy().into())
}

pub const EXTENSION: &str = "strokes";
const QUIET: Duration = Duration::from_secs(1);
/// Copies of each drawing, one per day on which it changed.
const COPIES: usize = 10;
const BACKUPS: &str = "Backups";

pub struct Picture {
    pub strokes: Vec<Drawn>,
    pub at: Place,
    pub cam: Camera,
    pub doc: Doc,
    /// If it is shared: what everybody has seen of it, if that fits to it now, and how late it is.
    pub shared: Option<State>,
    pub time: u32,
}

impl Picture {
    fn save(&mut self, path: &Path, beside: Option<&Beside>) -> anyhow::Result<()> {
        let b = file::encode(&self.strokes, &self.at, self.cam, &self.doc);
        file::write(path, &b)?;
        if let Some(Err(e)) = beside.map(|a| a.save(&b, self.shared.take(), self.time)) {
            // The drawing is there, and that counts.
            eprintln!("what others have seen of it is not saved: {e:#}");
        }
        Ok(())
    }
}

/// "2026-12-22", in UTC.
pub fn date(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    // Years that begin in March, in eras of 400 years, so that leap days come last.
    let z = secs / 86_400 + 719_468;
    let (era, day) = (z / 146_097, z % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let m = (5 * day + 2) / 153;
    let month = if m < 10 { m + 3 } else { m - 9 };
    let year = era * 400 + year + u64::from(month <= 2);
    format!("{year}-{month:02}-{:02}", day - (153 * m + 2) / 5 + 1)
}

/// Copies the file as it is now, unless there is a copy of this day.
fn back_up(folder: &Path, path: &Path, now: SystemTime) -> anyhow::Result<()> {
    if !path.exists() {
        return Ok(());
    }
    // Drawings in different folders can have the same name.
    let place = path.to_string_lossy().bytes().fold(0x811c_9dc5, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let start = format!("{name} {place:08x} ");
    let copy = folder.join(format!("{start}{}.{EXTENSION}", date(now)));
    if copy.exists() {
        return Ok(());
    }
    file::write(&copy, &std::fs::read(path)?)?;
    let mut copies: Vec<PathBuf> = std::fs::read_dir(folder)?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with(&start))
        })
        .collect();
    copies.sort();
    for old in copies.iter().rev().skip(COPIES) {
        std::fs::remove_file(old)?;
    }
    Ok(())
}

/// A copy that fails must not keep the drawing from being saved.
fn try_back_up(folder: &Path, path: &Path) {
    if let Err(e) = back_up(folder, path, SystemTime::now()) {
        eprintln!("no copy of {}: {e:#}", path.display());
    }
}

/// The app's folder in `support`. The app was called Strokes once: what is in the folder of that time
/// comes along.
fn moved(support: &Path) -> PathBuf {
    let (old, new) = (support.join("Strokes"), support.join("Denkink"));
    if old.is_dir()
        && !new.exists()
        && let Err(e) = std::fs::rename(&old, &new)
    {
        // Better the old name than no drawings.
        eprintln!("{} keeps its name: {e}", old.display());
        return old;
    }
    new
}

/// Drawings that were saved outside of the app's own folder.
fn elsewhere(folder: &Path) -> Vec<PathBuf> {
    let text = std::fs::read_to_string(folder.join("recent")).unwrap_or_default();
    text.lines().map(PathBuf::from).collect()
}

/// All drawings, the latest first.
pub fn all(folder: &Path) -> Vec<Item> {
    let own = std::fs::read_dir(folder).into_iter().flatten();
    let own = own.filter_map(|e| Some(e.ok()?.path()));
    let own = own.filter(|p| p.extension().is_some_and(|e| e == EXTENSION));
    let mut all: Vec<Item> = own
        .chain(elsewhere(folder))
        .filter_map(|path| {
            let changed = std::fs::metadata(&path).ok()?.modified().ok()?;
            Some(Item { path, changed })
        })
        .collect();
    all.sort_by(|a, b| a.path.cmp(&b.path));
    all.dedup_by(|a, b| a.path == b.path);
    all.sort_by_key(|i| std::cmp::Reverse(i.changed));
    all
}

type Saved = (anyhow::Result<()>, Duration);

pub struct Store {
    folder: PathBuf,
    /// The file of the current drawing.
    pub path: PathBuf,
    changed: Option<Instant>,
    /// Large drawings are saved less often: saving takes at most a tenth of the time.
    pause: Duration,
    last: Option<Instant>,
    jobs: Sender<(PathBuf, Option<Beside>, Picture)>,
    /// If the current drawing is shared for good.
    pub kept: Option<Kept>,
    done: Receiver<Saved>,
    /// Pictures that are still on their way into a file.
    saving: u32,
    /// Why a save did not work that somebody has waited for.
    failed: Option<anyhow::Error>,
    /// What the file `last` says, as far as this app wrote it.
    remembered: Option<PathBuf>,
}

impl Store {
    pub fn new(folder: PathBuf) -> Self {
        let (jobs, todo) = channel::<(PathBuf, Option<Beside>, Picture)>();
        let (tell, done) = channel();
        let backups = folder.join(BACKUPS);
        std::thread::spawn(move || {
            for (path, beside, mut picture) in todo {
                try_back_up(&backups, &path);
                let start = Instant::now();
                let result = picture.save(&path, beside.as_ref());
                if tell.send((result, start.elapsed())).is_err() {
                    return;
                }
            }
        });
        let mut s = Self {
            path: PathBuf::new(),
            folder,
            changed: None,
            pause: QUIET,
            last: None,
            jobs,
            kept: None,
            done,
            saving: 0,
            failed: None,
            remembered: None,
        };
        s.path = s.unused();
        s
    }

    /// In the home folder, where the system keeps the files of apps.
    pub fn default_folder() -> Option<PathBuf> {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        Some(moved(&home.join("Library/Application Support")))
    }

    /// The drawing of the last time.
    pub fn last(&self) -> Option<PathBuf> {
        let text = std::fs::read_to_string(self.folder.join("last")).ok()?;
        let path = PathBuf::from(text);
        // The folder may have got another name since, see `moved`.
        let here = self.folder.join(path.file_name()?);
        [path, here].into_iter().find(|p| p.exists())
    }

    /// A name for a new drawing.
    pub fn unused(&self) -> PathBuf {
        let name = |i: u32| self.folder.join(format!("Drawing {i}.{EXTENSION}"));
        (1..).map(name).find(|p| !p.exists()).expect("a free name")
    }

    /// A file that is not there yet, called `title` if that can be.
    pub fn unused_like(&self, title: &str) -> PathBuf {
        let name: String = (title.chars())
            .map(|c| {
                if matches!(c, '/' | ':' | '\\') || c.is_control() {
                    '-'
                } else {
                    c
                }
            })
            .take(60)
            .collect();
        // A file whose name begins with a dot is not seen.
        let name = name.trim().trim_start_matches('.').trim();
        if name.is_empty() {
            return self.unused();
        }
        let file = |name: String| self.folder.join(format!("{name}.{EXTENSION}"));
        let more = (2..).map(|i| file(format!("{name} {i}")));
        let mut all = std::iter::once(file(name.into())).chain(more);
        all.find(|p| !p.exists()).expect("a free name")
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    fn elsewhere(&self) -> Vec<PathBuf> {
        elsewhere(&self.folder)
    }

    pub fn all(&self) -> Vec<Item> {
        all(&self.folder)
    }

    /// Gives a drawing another name in the same folder. Never takes the file of another one.
    pub fn rename(&mut self, path: &Path, name: &str) -> anyhow::Result<()> {
        let name = name.trim().replace(['/', ':'], "-");
        anyhow::ensure!(
            !name.is_empty() && !name.starts_with('.'),
            "this is no name"
        );
        let to = path.with_file_name(format!("{name}.{EXTENSION}"));
        if to == path {
            return Ok(());
        }
        anyhow::ensure!(!to.exists(), "there is a drawing with this name already");
        // What is on its way must not come back under the old name.
        self.settle();
        std::fs::rename(path, &to)?;
        let mut all = self.elsewhere();
        if let Some(p) = all.iter_mut().find(|p| *p == path) {
            p.clone_from(&to);
            let text: Vec<_> = all.iter().map(|p| p.to_string_lossy()).collect();
            file::write(&self.folder.join("recent"), text.join("\n").as_bytes())?;
        }
        if let Some(k) = self.kept.as_mut().filter(|_| self.path == path) {
            k.follow(&to)?;
        } else {
            crate::kept::moved(&self.folder, path, Some(&to))?;
        }
        if self.path == path {
            self.path = to;
            self.remember()?;
        }
        Ok(())
    }

    /// Waits for what is on its way into a file.
    pub fn settle(&mut self) {
        for _ in 0..std::mem::take(&mut self.saving) {
            if let Ok((Err(e), _)) = self.done.recv_timeout(Duration::from_secs(20)) {
                self.fail(e);
            }
        }
    }

    /// It is tried again, and `finished` tells about it.
    fn fail(&mut self, e: anyhow::Error) {
        self.failed = Some(e);
        self.changed.get_or_insert_with(Instant::now);
    }

    /// The app's own files have no name that a person gave them.
    pub fn is_named(&self) -> bool {
        self.path.parent() != Some(&self.folder)
    }

    pub fn use_file(&mut self, path: PathBuf) {
        self.kept = None;
        self.path = path;
        self.changed = None;
    }

    pub fn remember(&mut self) -> anyhow::Result<()> {
        let text = self.path.to_string_lossy();
        file::write(&self.folder.join("last"), text.as_bytes())?;
        if self.is_named() {
            // Drawings elsewhere are found again, too.
            let mut all = self.elsewhere();
            all.retain(|p| *p != self.path);
            all.insert(0, self.path.clone());
            all.truncate(200);
            let text: Vec<_> = all.iter().map(|p| p.to_string_lossy()).collect();
            file::write(&self.folder.join("recent"), text.join("\n").as_bytes())?;
        }
        self.remembered = Some(self.path.clone());
        Ok(())
    }

    /// Returns how long to wait before `due` is worth asking.
    pub fn note_change(&mut self) -> Duration {
        self.changed = Some(Instant::now());
        self.pause + Duration::from_millis(20)
    }

    pub fn has_changes(&self) -> bool {
        self.changed.is_some()
    }

    pub fn due(&self) -> bool {
        let quiet = self.changed.is_some_and(|t| t.elapsed() >= QUIET);
        quiet && self.saving == 0 && self.last.is_none_or(|t| t.elapsed() >= self.pause)
    }

    /// Makes a drawing of its own of this one, called like the one that is open and `more`.
    pub fn save_beside(&mut self, p: Picture, more: &str) -> PathBuf {
        let path = self.unused_like(&format!("{}, {more}", title_of(&self.path)));
        self.saving += u32::from(self.jobs.send((path.clone(), None, p)).is_ok());
        path
    }

    /// Saves on the other thread.
    pub fn save(&mut self, p: Picture) {
        self.changed = None;
        // Now, because nobody may ask for the result before the app ends. A file that does not get
        // written is not opened the next time.
        if self.remembered.as_ref() != Some(&self.path)
            && let Err(e) = self.remember()
        {
            eprintln!("the drawing will not be opened again: {e:#}");
        }
        self.saving += u32::from(
            self.jobs
                .send((self.path.clone(), self.beside(), p))
                .is_ok(),
        );
    }

    fn beside(&self) -> Option<Beside> {
        self.kept.as_ref().map(Kept::beside)
    }

    /// Saves before returning, after whatever is still on its way.
    pub fn save_now(&mut self, mut p: Picture) -> anyhow::Result<()> {
        self.settle();
        try_back_up(&self.folder.join(BACKUPS), &self.path);
        // Whatever went wrong before, only this one counts, and it is told by itself.
        self.failed = None;
        self.changed.get_or_insert_with(Instant::now);
        p.save(&self.path, self.beside().as_ref())?;
        self.changed = None;
        self.remember()
    }

    /// What became of the last save, once.
    pub fn finished(&mut self) -> Option<anyhow::Result<()>> {
        if let Some(e) = self.failed.take() {
            return Some(Err(e));
        }
        let (result, time) = self.done.try_recv().ok()?;
        self.saving = self.saving.saturating_sub(1);
        self.last = Some(Instant::now());
        self.pause = QUIET.max(time * 10);
        if result.is_err() {
            // Tried again with the next change, or when the app ends.
            self.changed.get_or_insert_with(Instant::now);
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_drawing_never_takes_an_old_ones_file() {
        let dir = std::env::temp_dir().join(format!("denkink-store-{}", std::process::id()));
        let picture = || Picture {
            strokes: Vec::new(),
            at: Place::root(),
            cam: Camera {
                center: [0.0; 2],
                zoom: 1.0,
            },
            doc: Doc::default(),
            shared: None,
            time: 0,
        };
        let mut s = Store::new(dir.clone());
        assert_eq!(s.last(), None);
        let first = s.path.clone();
        s.note_change();
        assert!(s.has_changes() && !s.due() && !s.is_named());
        s.save(picture());
        s.save_now(picture()).unwrap();
        assert_eq!(s.last(), Some(first.clone()));
        let s = Store::new(dir.clone());
        assert_ne!(s.path, first);
        assert_eq!(s.last(), Some(first));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn drawings_from_before_the_app_was_renamed_come_along() {
        let dir = std::env::temp_dir().join(format!("denkink-moved-{}", std::process::id()));
        let (old, new) = (dir.join("Strokes"), dir.join("Denkink"));
        assert_eq!(moved(&dir), new);
        std::fs::create_dir_all(old.join(BACKUPS)).unwrap();
        let drawing = old.join("Plan.strokes");
        std::fs::write(&drawing, b"x").unwrap();
        std::fs::write(old.join("last"), drawing.to_string_lossy().as_bytes()).unwrap();
        assert_eq!(moved(&dir), new);
        assert!(!old.exists() && new.join(BACKUPS).is_dir());
        let s = Store::new(new.clone());
        assert_eq!(s.last(), Some(new.join("Plan.strokes")));
        assert_eq!(s.all().len(), 1);
        // A second folder of that name does not replace what is there.
        std::fs::create_dir_all(&old).unwrap();
        assert_eq!(moved(&dir), new);
        assert!(old.exists() && new.join("Plan.strokes").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_last_of_several_saves_stays() {
        let dir = std::env::temp_dir().join(format!("denkink-saves-{}", std::process::id()));
        let picture = |x: f64| Picture {
            strokes: Vec::new(),
            at: Place::root(),
            cam: Camera {
                center: [x, 0.0],
                zoom: 1.0,
            },
            doc: Doc::default(),
            shared: None,
            time: 0,
        };
        let mut s = Store::new(dir.clone());
        let seen = |s: &Store| file::read(&s.path).unwrap().cam.center[0];
        for round in 0..20 {
            let x = f64::from(round) * 10.0;
            s.note_change();
            s.save(picture(x));
            assert_eq!(s.remembered.as_ref(), Some(&s.path));
            s.note_change();
            s.save(picture(x + 1.0));
            assert!(!s.due() && !s.has_changes());
            s.save_now(picture(x + 2.0)).unwrap();
            assert_eq!(seen(&s), x + 2.0);
            assert!(s.finished().is_none());
        }
        // Both are reported, one after the other.
        s.save(picture(1.0));
        s.save(picture(2.0));
        let start = Instant::now();
        let mut reports = 0;
        while reports < 2 && start.elapsed() < Duration::from_secs(10) {
            reports += u32::from(s.finished().is_some_and(|r| r.is_ok()));
        }
        assert_eq!((reports, seen(&s)), (2, 2.0));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_save_that_failed_is_not_forgotten() {
        let dir = std::env::temp_dir().join(format!("denkink-failed-{}", std::process::id()));
        let picture = || Picture {
            strokes: Vec::new(),
            at: Place::root(),
            cam: Camera {
                center: [0.0; 2],
                zoom: 1.0,
            },
            doc: Doc::default(),
            shared: None,
            time: 0,
        };
        let mut s = Store::new(dir.join("own"));
        // No folder can be made where a file is.
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("gone"), b"x").unwrap();
        s.use_file(dir.join("gone/Plan.strokes"));
        s.note_change();
        s.save(picture());
        assert!(!s.has_changes());
        // Somebody has to wait for it, and does not want to know what became of it.
        s.settle();
        assert!(s.has_changes());
        assert!(s.finished().is_some_and(|r| r.is_err()) && s.finished().is_none());
        // Neither does the next try hide it.
        s.changed = None;
        assert!(s.save_now(picture()).is_err() && s.has_changes());
        std::fs::remove_file(dir.join("gone")).unwrap();
        s.save_now(picture()).unwrap();
        assert!(!s.has_changes() && s.finished().is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn drawings_are_listed_and_get_other_names() {
        let dir = std::env::temp_dir().join(format!("denkink-list-{}", std::process::id()));
        let (own, other) = (dir.join("own"), dir.join("other"));
        let mut s = Store::new(own.clone());
        let picture = || Picture {
            strokes: Vec::new(),
            at: Place::root(),
            cam: Camera {
                center: [0.0; 2],
                zoom: 1.0,
            },
            doc: Doc::default(),
            shared: None,
            time: 0,
        };
        s.save_now(picture()).unwrap();
        s.use_file(other.join("Plan.strokes"));
        s.save_now(picture()).unwrap();
        let names = |s: &Store| {
            let all = s.all().into_iter();
            let mut all: Vec<_> = all.map(|i| title_of(&i.path)).collect();
            all.sort();
            all
        };
        assert_eq!(names(&s), ["Drawing 1", "Plan"]);
        // The open one and another one.
        let plan = s.path.clone();
        s.rename(&plan, "Garten: neu").unwrap();
        assert_eq!(s.path, other.join("Garten- neu.strokes"));
        assert_eq!(s.last(), Some(s.path.clone()));
        s.rename(&own.join("Drawing 1.strokes"), "Haus").unwrap();
        assert_eq!(names(&s), ["Garten- neu", "Haus"]);
        assert!(s.rename(&own.join("Haus.strokes"), " ").is_err());
        std::fs::write(own.join("Hof.strokes"), b"x").unwrap();
        assert!(s.rename(&own.join("Haus.strokes"), "Hof").is_err());
        assert_eq!(std::fs::read(own.join("Hof.strokes")).unwrap(), b"x");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn dates_are_right() {
        let day = |d: u64| date(UNIX_EPOCH + Duration::from_secs(d * 86_400 + 86_399));
        assert_eq!(day(0), "1970-01-01");
        assert_eq!(day(11_016), "2000-02-29");
        assert_eq!(day(20_514), "2026-03-02");
        assert_eq!(day(20_818), "2026-12-31");
        assert_eq!(day(20_819), "2027-01-01");
    }

    #[test]
    fn one_copy_a_day_of_what_was_there_before() {
        let dir = std::env::temp_dir().join(format!("denkink-copies-{}", std::process::id()));
        let backups = dir.join(BACKUPS);
        let (a, b) = (dir.join("a/Plan.strokes"), dir.join("b/Plan.strokes"));
        let day = |d: u64| UNIX_EPOCH + Duration::from_secs((20_000 + d) * 86_400);
        // Nothing to copy yet.
        back_up(&backups, &a, day(0)).unwrap();
        assert!(!backups.exists());
        file::write(&b, b"other").unwrap();
        back_up(&backups, &b, day(0)).unwrap();
        for d in 0..15 {
            file::write(&a, format!("morning {d}").as_bytes()).unwrap();
            back_up(&backups, &a, day(d)).unwrap();
            file::write(&a, b"noon").unwrap();
            back_up(&backups, &a, day(d)).unwrap();
        }
        let mut texts: Vec<String> = std::fs::read_dir(&backups)
            .unwrap()
            .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
            .collect();
        texts.sort();
        let mut wanted: Vec<String> = (5..15).map(|d| format!("morning {d}")).collect();
        wanted.push("other".into());
        wanted.sort();
        assert_eq!(texts, wanted);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

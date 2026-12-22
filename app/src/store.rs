//! Where drawings are, and saving them without being asked.
//!
//! A new drawing gets a file in the app's own folder at once. Whatever is drawn is saved about a
//! second later, or when another app comes to the front, on another thread. Before a drawing changes for the first time on a day, a copy of it
//! goes to the folder Backups.

use crate::file;
use backend_capsule::Drawn;
use bench_core::{camera::Camera, deep::Place};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const EXTENSION: &str = "strokes";
const QUIET: Duration = Duration::from_secs(1);
/// Copies of each drawing, one per day on which it changed.
const COPIES: usize = 10;
const BACKUPS: &str = "Backups";

pub struct Picture {
    pub strokes: Vec<Drawn>,
    pub at: Place,
    pub cam: Camera,
}

impl Picture {
    fn save(&self, path: &Path) -> anyhow::Result<()> {
        file::write(path, &file::encode(&self.strokes, &self.at, self.cam))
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

type Saved = (anyhow::Result<()>, Duration);

pub struct Store {
    folder: PathBuf,
    /// The file of the current drawing.
    pub path: PathBuf,
    changed: Option<Instant>,
    /// Large drawings are saved less often: saving takes at most a tenth of the time.
    pause: Duration,
    last: Option<Instant>,
    jobs: Sender<(PathBuf, Picture)>,
    done: Receiver<Saved>,
    /// Pictures that are still on their way into a file.
    saving: u32,
    /// What the file `last` says, as far as this app wrote it.
    remembered: Option<PathBuf>,
}

impl Store {
    pub fn new(folder: PathBuf) -> Self {
        let (jobs, todo) = channel::<(PathBuf, Picture)>();
        let (tell, done) = channel();
        let backups = folder.join(BACKUPS);
        std::thread::spawn(move || {
            for (path, picture) in todo {
                try_back_up(&backups, &path);
                let start = Instant::now();
                let result = picture.save(&path);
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
            done,
            saving: 0,
            remembered: None,
        };
        s.path = s.unused();
        s
    }

    /// In the home folder, where the system keeps the files of apps.
    pub fn default_folder() -> Option<PathBuf> {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        Some(home.join("Library/Application Support/Strokes"))
    }

    /// The drawing of the last time.
    pub fn last(&self) -> Option<PathBuf> {
        let text = std::fs::read_to_string(self.folder.join("last")).ok()?;
        Some(PathBuf::from(text)).filter(|p| p.exists())
    }

    /// A name for a new drawing.
    pub fn unused(&self) -> PathBuf {
        let name = |i: u32| self.folder.join(format!("Drawing {i}.{EXTENSION}"));
        (1..).map(name).find(|p| !p.exists()).expect("a free name")
    }

    /// The app's own files have no name that a person gave them.
    pub fn is_named(&self) -> bool {
        self.path.parent() != Some(&self.folder)
    }

    pub fn use_file(&mut self, path: PathBuf) {
        self.path = path;
        self.changed = None;
    }

    pub fn remember(&mut self) -> anyhow::Result<()> {
        let text = self.path.to_string_lossy();
        file::write(&self.folder.join("last"), text.as_bytes())?;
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
        self.saving += u32::from(self.jobs.send((self.path.clone(), p)).is_ok());
    }

    /// Saves before returning, after whatever is still on its way.
    pub fn save_now(&mut self, p: &Picture) -> anyhow::Result<()> {
        for _ in 0..std::mem::take(&mut self.saving) {
            let _ = self.done.recv_timeout(Duration::from_secs(20));
        }
        try_back_up(&self.folder.join(BACKUPS), &self.path);
        p.save(&self.path)?;
        self.changed = None;
        self.remember()
    }

    /// What became of the last save, once.
    pub fn finished(&mut self) -> Option<anyhow::Result<()>> {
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
        let dir = std::env::temp_dir().join(format!("strokes-store-{}", std::process::id()));
        let picture = || Picture {
            strokes: Vec::new(),
            at: Place::root(),
            cam: Camera {
                center: [0.0; 2],
                zoom: 1.0,
            },
        };
        let mut s = Store::new(dir.clone());
        assert_eq!(s.last(), None);
        let first = s.path.clone();
        s.note_change();
        assert!(s.has_changes() && !s.due() && !s.is_named());
        s.save(picture());
        s.save_now(&picture()).unwrap();
        assert_eq!(s.last(), Some(first.clone()));
        let s = Store::new(dir.clone());
        assert_ne!(s.path, first);
        assert_eq!(s.last(), Some(first));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_last_of_several_saves_stays() {
        let dir = std::env::temp_dir().join(format!("strokes-saves-{}", std::process::id()));
        let picture = |x: f64| Picture {
            strokes: Vec::new(),
            at: Place::root(),
            cam: Camera {
                center: [x, 0.0],
                zoom: 1.0,
            },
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
            s.save_now(&picture(x + 2.0)).unwrap();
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
        let dir = std::env::temp_dir().join(format!("strokes-copies-{}", std::process::id()));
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

//! Where drawings are, and saving them without being asked.
//!
//! A new drawing gets a file in the app's own folder at once. Whatever is drawn is saved about a
//! second later, on another thread.

use crate::file;
use backend_capsule::Drawn;
use bench_core::{camera::Camera, deep::Place};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

pub const EXTENSION: &str = "strokes";
const QUIET: Duration = Duration::from_secs(1);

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
    saving: bool,
}

impl Store {
    pub fn new(folder: PathBuf) -> Self {
        let (jobs, todo) = channel::<(PathBuf, Picture)>();
        let (tell, done) = channel();
        std::thread::spawn(move || {
            for (path, picture) in todo {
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
            saving: false,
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

    pub fn remember(&self) -> anyhow::Result<()> {
        let text = self.path.to_string_lossy();
        file::write(&self.folder.join("last"), text.as_bytes())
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
        quiet && !self.saving && self.last.is_none_or(|t| t.elapsed() >= self.pause)
    }

    /// Saves on the other thread.
    pub fn save(&mut self, p: Picture) {
        self.changed = None;
        self.saving = self.jobs.send((self.path.clone(), p)).is_ok();
    }

    /// Saves before returning, after whatever is still on its way.
    pub fn save_now(&mut self, p: &Picture) -> anyhow::Result<()> {
        if self.saving {
            let _ = self.done.recv_timeout(Duration::from_secs(20));
            self.saving = false;
        }
        p.save(&self.path)?;
        self.changed = None;
        self.remember()
    }

    /// What became of the last save, once.
    pub fn finished(&mut self) -> Option<anyhow::Result<()>> {
        let (result, time) = self.done.try_recv().ok()?;
        self.saving = false;
        self.last = Some(Instant::now());
        self.pause = QUIET.max(time * 10);
        if result.is_err() {
            // Tried again with the next change, or when the app ends.
            self.changed.get_or_insert_with(Instant::now);
        }
        Some(result.and_then(|()| self.remember()))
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
}

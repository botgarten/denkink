//! What the app remembers for itself: how the pens were left and the color of the paper.

use crate::file;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

/// A pen, the marker or the letters: which width, and the color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pen {
    pub width: usize,
    pub color: [u8; 4],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub dark: bool,
    pub pens: [Pen; 3],
    pub marker: bool,
    /// The line gets thinner when the trackpad or a pen is pressed less.
    pub pressure: bool,
    pub eraser: usize,
    /// The eraser takes only what it touches, not whole strokes.
    pub parts: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let pen = |width, color| Pen { width, color };
        Self {
            dark: false,
            pens: [
                pen(2, crate::cursor::COLORS[0]),
                pen(2, crate::cursor::MARKERS[0]),
                pen(2, crate::cursor::COLORS[0]),
            ],
            marker: false,
            pressure: false,
            eraser: 1,
            parts: false,
        }
    }
}

impl Settings {
    pub fn text(&self) -> String {
        let pens = self.pens.map(|p| {
            let c = p.color;
            format!("{} {} {} {} {}", p.width, c[0], c[1], c[2], c[3])
        });
        format!(
            "dark {}\npen {}\nmarker {}\nletters {}\nuse-marker {}\npressure {}\neraser {}\nparts {}\n",
            u8::from(self.dark),
            pens[0],
            pens[1],
            pens[2],
            u8::from(self.marker),
            u8::from(self.pressure),
            self.eraser,
            u8::from(self.parts)
        )
    }

    /// What cannot be read stays as it is by default.
    pub fn parse(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            let mut words = line.split(' ');
            let name = words.next().unwrap_or("");
            let v: Vec<usize> = words.filter_map(|w| w.parse().ok()).collect();
            let on = v.first() == Some(&1);
            let pen = |p: &mut Pen| {
                if let [w, r, g, b, a] = v[..] {
                    p.width = w.min(5);
                    p.color = [r, g, b, a].map(|v| v.min(255) as u8);
                }
            };
            match name {
                "dark" => s.dark = on,
                "pen" => pen(&mut s.pens[0]),
                "marker" => pen(&mut s.pens[1]),
                "letters" => pen(&mut s.pens[2]),
                "use-marker" => s.marker = on,
                "pressure" => s.pressure = on,
                "eraser" => s.eraser = v.first().copied().unwrap_or(1).min(2),
                "parts" => s.parts = on,
                _ => {}
            }
        }
        s
    }

    fn path(folder: &Path) -> PathBuf {
        folder.join("settings")
    }

    pub fn load(folder: &Path) -> Self {
        let text = std::fs::read_to_string(Self::path(folder));
        text.map_or_else(|_| Self::default(), |t| Self::parse(&t))
    }

    pub fn save(&self, folder: &Path) -> anyhow::Result<()> {
        self.save_as(Self::ticket(), folder)
    }

    /// Saves on another thread. Of several that overlap, the last one stays.
    pub fn save_soon(self, folder: PathBuf) {
        let ticket = Self::ticket();
        std::thread::spawn(move || {
            if let Err(e) = self.save_as(ticket, &folder) {
                eprintln!("could not save the settings: {e:#}");
            }
        });
    }

    fn ticket() -> u64 {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }

    fn save_as(&self, ticket: u64, folder: &Path) -> anyhow::Result<()> {
        static NEWEST: Mutex<u64> = Mutex::new(0);
        let mut newest = NEWEST.lock().unwrap_or_else(PoisonError::into_inner);
        if ticket > *newest {
            file::write(&Self::path(folder), self.text().as_bytes())?;
            *newest = ticket;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_of_many_changes_stays() {
        let folder = std::env::temp_dir().join(format!("strokes-settings-{}", std::process::id()));
        let mut s = Settings::default();
        for i in 0..40 {
            s.eraser = i % 3;
            s.dark = !s.dark;
            s.save_soon(folder.clone());
        }
        s.save(&folder).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(Settings::load(&folder), s);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn settings_survive_the_file() {
        let mut s = Settings::default();
        assert_eq!(Settings::parse(&s.text()), s);
        (s.dark, s.marker, s.eraser, s.parts) = (true, true, 2, true);
        s.pens[1] = Pen {
            width: 4,
            color: [1, 2, 3, 99],
        };
        assert_eq!(Settings::parse(&s.text()), s);
        assert_eq!(
            Settings::parse("pen 9 999\nnonsense\ndark x\n"),
            Settings::default()
        );
    }
}

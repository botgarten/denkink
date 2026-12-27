//! What the app remembers for itself: how the pens were left and the color of the paper.

use crate::cursor::{COLORS, OLD_COLORS};
use crate::file;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

/// What agents are started with. Each of them is only offered if it is there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By {
    #[default]
    Claude,
    OpenCode,
}

impl By {
    pub const ALL: [Self; 2] = [Self::Claude, Self::OpenCode];

    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::OpenCode => "opencode",
        }
    }

    pub fn program(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::OpenCode => "opencode",
        }
    }
}

/// What the brush draws with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Nib {
    #[default]
    Pen,
    Marker,
    /// A pen with light around its line.
    Glow,
}

impl Nib {
    pub const ALL: [Self; 3] = [Self::Pen, Self::Marker, Self::Glow];

    /// Which one of `Settings::pens` it uses. The letters lie between them.
    pub fn pen(self) -> usize {
        match self {
            Self::Pen => 0,
            Self::Marker => MARKER,
            Self::Glow => 3,
        }
    }
}

/// The number of the marker's pen, and that of the letters.
pub const MARKER: usize = 1;
pub const LETTERS: usize = 2;
/// That of the cards. Only its color is used.
pub const CARDS: usize = 4;

/// A pen, the marker or the letters: which width, and the color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pen {
    pub width: usize,
    pub color: [u8; 4],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub dark: bool,
    pub pens: [Pen; 5],
    pub nib: Nib,
    /// The line gets thinner when the trackpad or a pen is pressed less.
    pub pressure: bool,
    pub eraser: usize,
    /// The eraser takes only what it touches, not whole strokes.
    pub parts: bool,
    /// Arrows get gaps in their line.
    pub dashed: bool,
    /// Agents load images without asking, and go on talking with each other without waiting for the person.
    pub auto: bool,
    pub talk: bool,
    /// Agents that are called from now on think longer, with a larger model.
    pub thorough: bool,
    /// With what they are started, if it is there.
    pub by: By,
    /// The view flies and warps to places, also if the system wants as little as possible to move.
    pub fly: bool,
    /// Who draws here: a number that nobody else has. Things that are made here know it. 0: not chosen yet.
    pub me: u64,
}

impl Default for Settings {
    fn default() -> Self {
        let pen = |width, color| Pen { width, color };
        Self {
            dark: false,
            pens: [
                pen(2, COLORS[0]),
                pen(2, crate::cursor::MARKERS[0]),
                pen(2, COLORS[0]),
                pen(2, crate::cursor::GLOWS[0]),
                pen(2, COLORS[4]),
            ],
            nib: Nib::Pen,
            pressure: false,
            eraser: 1,
            parts: false,
            dashed: false,
            auto: true,
            talk: true,
            thorough: false,
            by: By::Claude,
            fly: true,
            me: 0,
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
            "palette 2\ndark {}\npen {}\nmarker {}\nletters {}\nglow {}\ncards {}\nuse-marker {}\npressure {}\neraser {}\nparts {}\ndashed {}\nagents-auto {}\nagents-talk {}\nagents-thorough {}\nagents-by {}\nfly {}\nme {}\n",
            u8::from(self.dark),
            pens[0],
            pens[1],
            pens[2],
            pens[3],
            pens[4],
            self.nib as u8,
            u8::from(self.pressure),
            self.eraser,
            u8::from(self.parts),
            u8::from(self.dashed),
            u8::from(self.auto),
            u8::from(self.talk),
            u8::from(self.thorough),
            self.by as u8,
            u8::from(self.fly),
            self.me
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
                "glow" => pen(&mut s.pens[3]),
                "cards" => pen(&mut s.pens[CARDS]),
                "use-marker" => {
                    let i = v.first().copied().unwrap_or(0);
                    s.nib = Nib::ALL.get(i).copied().unwrap_or_default();
                }
                "pressure" => s.pressure = on,
                "eraser" => s.eraser = v.first().copied().unwrap_or(1).min(2),
                "parts" => s.parts = on,
                "dashed" => s.dashed = on,
                "agents-auto" => s.auto = on,
                "agents-talk" => s.talk = on,
                "agents-thorough" => s.thorough = on,
                "agents-by" => {
                    let i = v.first().copied().unwrap_or(0);
                    s.by = By::ALL.get(i).copied().unwrap_or_default();
                }
                "fly" => s.fly = on,
                "me" => s.me = v.first().map_or(0, |v| *v as u64),
                _ => {}
            }
        }
        if !text.lines().any(|l| l == "palette 2") {
            // The pens keep their places among the colors, which are others now.
            for i in [0, LETTERS] {
                let old = OLD_COLORS.iter().position(|c| *c == s.pens[i].color);
                s.pens[i].color = old.map_or(s.pens[i].color, |k| COLORS[k]);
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

    /// Chooses who this is, if that was not done yet. It is random, so nobody has to be asked.
    pub fn introduce(&mut self) {
        use std::hash::{BuildHasher, RandomState};
        while self.me == 0 {
            self.me = RandomState::new().hash_one(std::time::SystemTime::now());
        }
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
        let folder = std::env::temp_dir().join(format!("denkink-settings-{}", std::process::id()));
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
        for nib in Nib::ALL {
            s.nib = nib;
            assert_eq!(Settings::parse(&s.text()), s);
        }
        (s.dark, s.eraser, s.parts) = (true, 2, true);
        (s.auto, s.talk, s.thorough, s.fly) = (false, false, true, false);
        s.by = By::OpenCode;
        s.introduce();
        assert_ne!(s.me, 0);
        // One of the old colors, taken from an old drawing.
        s.pens[0].color = OLD_COLORS[1];
        s.pens[3].color = [9, 8, 7, 255];
        s.pens[1] = Pen {
            width: 4,
            color: [1, 2, 3, 99],
        };
        assert_eq!(Settings::parse(&s.text()), s);
        assert_eq!(
            Settings::parse("pen 9 999\nnonsense\ndark x\n"),
            Settings::default()
        );
        // Written before there were these colors.
        let s = Settings::parse("pen 3 24 24 32 255\nletters 1 9 8 7 255\n");
        assert_eq!((s.pens[0].width, s.pens[0].color), (3, COLORS[0]));
        assert_eq!(s.pens[LETTERS].color, [9, 8, 7, 255]);
    }
}

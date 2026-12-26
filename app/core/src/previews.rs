//! Keeps the small pictures of all drawings as files, so that the overview has not to read every drawing again each time
//! the app was started. They can be deleted at any time.

use crate::picture::{Small, encode};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Beside the drawings.
const FOLDER: &str = "Previews";
/// To be counted up if drawings look different, so that nobody sees the old ones.
const LOOK: u32 = 1;

#[derive(Clone, Debug)]
pub struct Previews(PathBuf);

/// What a file was like when its picture was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    changed: u128,
    pub len: u64,
}

impl State {
    pub fn of(path: &Path) -> Option<Self> {
        let m = std::fs::metadata(path).ok()?;
        let changed = m.modified().ok()?;
        let changed = changed.duration_since(SystemTime::UNIX_EPOCH).ok()?;
        Some(Self {
            changed: changed.as_nanos(),
            len: m.len(),
        })
    }
}

/// The same for the same path in every version of the app (FNV-1a).
fn name_of(path: &Path) -> String {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for b in path.as_os_str().as_encoded_bytes() {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

impl Previews {
    /// `folder`: that of the drawings.
    pub fn new(folder: &Path) -> Self {
        Self(folder.join(FOLDER))
    }

    fn start(path: &Path, dark: bool) -> String {
        let paper = if dark { "dark" } else { "white" };
        format!("{}-{paper}-", name_of(path))
    }

    fn file(path: &Path, dark: bool, s: State) -> String {
        let start = Self::start(path, dark);
        format!("{start}{LOOK}-{:x}-{:x}.png", s.changed, s.len)
    }

    fn all(&self) -> impl Iterator<Item = (PathBuf, String)> {
        let all = std::fs::read_dir(&self.0).into_iter().flatten().flatten();
        all.filter_map(|e| Some((e.path(), e.file_name().into_string().ok()?)))
    }

    /// The picture of a drawing, and whether it still looks like that.
    pub fn find(&self, path: &Path, dark: bool) -> Option<(Small, bool)> {
        let read = |p: &Path| decode(&std::fs::read(p).ok()?);
        let now = State::of(path).map(|s| self.0.join(Self::file(path, dark, s)));
        if let Some(small) = now.and_then(|p| read(&p)) {
            return Some((small, true));
        }
        let start = Self::start(path, dark);
        let mut old = self.all().filter(|(_, n)| n.starts_with(&start));
        old.find_map(|(p, _)| read(&p)).map(|small| (small, false))
    }

    /// `state`: from before the drawing was read.
    pub fn keep(&self, path: &Path, dark: bool, state: State, small: &Small) {
        let (name, start) = (Self::file(path, dark, state), Self::start(path, dark));
        let write = || -> anyhow::Result<()> {
            std::fs::create_dir_all(&self.0)?;
            let png = encode(&small.1, small.0, 1.0)?;
            Ok(std::fs::write(self.0.join(&name), png)?)
        };
        if let Err(e) = write() {
            eprintln!("a preview was not kept: {e:#}");
        }
        for (p, n) in self.all() {
            if n.starts_with(&start) && n != name {
                let _ = std::fs::remove_file(p);
            }
        }
    }

    /// Forgets the pictures of drawings that are not there any more, or have another name.
    pub fn tidy(&self, there: &[PathBuf]) {
        let names: std::collections::HashSet<String> = there.iter().map(|p| name_of(p)).collect();
        for (p, n) in self.all() {
            let ours = n.ends_with(".png") && n.split('-').count() == 5;
            if ours && !names.contains(n.split('-').next().unwrap_or("")) {
                let _ = std::fs::remove_file(p);
            }
        }
    }
}

/// None if it is damaged. Then it is made anew.
fn decode(file: &[u8]) -> Option<Small> {
    let mut r = png::Decoder::new(std::io::Cursor::new(file))
        .read_info()
        .ok()?;
    let mut px = vec![0; r.output_buffer_size()?];
    let info = r.next_frame(&mut px).ok()?;
    px.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => px,
        png::ColorType::Rgb => {
            let all = px.as_chunks::<3>().0.iter();
            all.flat_map(|p| [p[0], p[1], p[2], 255]).collect()
        }
        _ => return None,
    };
    let size = [info.width, info.height];
    (rgba.len() == size[0] as usize * size[1] as usize * 4).then_some((size, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preview_belongs_to_a_drawing_as_it_was() {
        let folder = std::env::temp_dir().join(format!("denkink-previews-{}", std::process::id()));
        std::fs::remove_dir_all(&folder).ok();
        std::fs::create_dir_all(&folder).unwrap();
        let (a, b) = (folder.join("a.strokes"), folder.join("b.strokes"));
        for p in [&a, &b] {
            std::fs::write(p, "one").unwrap();
        }
        let kept = Previews::new(&folder);
        let count = || kept.all().count();
        let small = |v: u8| -> Small { ([2, 1], vec![v, 1, 2, 255, 3, v, 4, 255]) };
        let state = |p: &Path| State::of(p).unwrap();
        assert!(kept.find(&a, false).is_none());
        kept.keep(&a, false, state(&a), &small(7));
        kept.keep(&a, true, state(&a), &small(8));
        kept.keep(&b, false, state(&b), &small(9));
        assert!(kept.find(&a, false) == Some((small(7), true)));
        assert!(kept.find(&a, true) == Some((small(8), true)));
        assert!(kept.find(&b, true).is_none());
        // Changed: the old one is there, and goes once there is a new one. The one on dark paper stays.
        std::fs::write(&a, "another").unwrap();
        assert!(kept.find(&a, false) == Some((small(7), false)));
        kept.keep(&a, false, state(&a), &small(10));
        assert!(kept.find(&a, false) == Some((small(10), true)) && count() == 3);
        // A damaged one is none.
        let file = kept.0.join(Previews::file(&b, false, state(&b)));
        let png = std::fs::read(&file).unwrap();
        for bad in [&png[..png.len() / 2], b"", b"no picture"] {
            std::fs::write(&file, bad).unwrap();
            assert!(kept.find(&b, false).is_none());
        }
        // Of drawings that are gone nothing is left. What is not from here stays.
        std::fs::write(kept.0.join("holiday-photo.png"), "x").unwrap();
        kept.tidy(&[b.clone()]);
        assert!(kept.find(&a, false).is_none() && kept.find(&a, true).is_none());
        assert_eq!(count(), 2);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

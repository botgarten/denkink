//! All drawings with a small picture of each, as every window that shows them has to know them.

use crate::picture::{Gpu, Job, Look, Seen};
use crate::previews::Previews;
use crate::store::Item;
use rune::Pixels;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Default)]
pub struct Gallery {
    pub items: Vec<Item>,
    /// The picture of a file as it was at a time, on white and on dark paper. None: it could not be
    /// made.
    pictures: [HashMap<PathBuf, (SystemTime, Option<Pixels>)>; 2],
    dark: bool,
    /// The paper has changed while they are seen: the old pictures stay until the new ones are there.
    pub changing: bool,
    pub current: PathBuf,
    /// Those that others have, too.
    pub shared: HashSet<PathBuf>,
}

impl Gallery {
    /// Takes over what there is. Returns the files that need a new picture.
    pub fn set(&mut self, items: Vec<Item>, current: PathBuf, dark: bool) -> Vec<PathBuf> {
        let old = |i: &&Item| {
            let made = self.pictures[usize::from(dark)].get(&i.path);
            made.is_none_or(|p| p.0 != i.changed)
        };
        let missing = items.iter().filter(old).map(|i| i.path.clone()).collect();
        (self.items, self.current, self.dark) = (items, current, dark);
        missing
    }

    pub fn picture(&self, path: &Path) -> Option<&Pixels> {
        let on = |dark: bool| self.pictures[usize::from(dark)].get(path);
        let old = || on(!self.dark).filter(|_| self.changing);
        on(self.dark).or_else(old)?.1.as_ref()
    }

    /// The same, as what somebody has to do for them. `folder`: that of the drawings.
    pub fn list(
        &mut self,
        items: Vec<Item>,
        current: PathBuf,
        dark: bool,
        folder: &Path,
        gpu: &Gpu,
    ) -> Vec<Job> {
        let kept = Previews::new(folder);
        let there = items.iter().map(|i| i.path.clone()).collect();
        let look = |path| {
            Job::Look(Look {
                path,
                dark,
                gpu: gpu.clone(),
                kept: kept.clone(),
            })
        };
        let mut jobs: Vec<Job> = self
            .set(items, current, dark)
            .into_iter()
            .map(look)
            .collect();
        jobs.push(Job::Tidy(kept, there));
        jobs
    }

    pub fn put(&mut self, seen: Seen) {
        let Some(item) = self.items.iter().find(|i| i.path == seen.path) else {
            return;
        };
        let px = seen.small;
        let px = px.map(|([w, h], rgba)| Pixels::from_rgba(w, h, rgba));
        let all = &mut self.pictures[usize::from(seen.dark)];
        if !seen.old {
            all.insert(seen.path, (item.changed, px));
        } else {
            // What was seen since the app was started is newer.
            all.entry(seen.path).or_insert((SystemTime::UNIX_EPOCH, px));
        }
    }
}

/// "Today", "Yesterday" or the day.
pub fn when(t: SystemTime) -> String {
    let now = SystemTime::now();
    let days = |t: SystemTime| {
        t.duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
            / 86_400
    };
    match days(now).saturating_sub(days(t)) {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        n @ 2..=6 => format!("{n} days ago"),
        _ => crate::store::date(t),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both papers have pictures of their own, and one that comes late does not take the other's place.
    #[test]
    fn at_night_the_pictures_are_dark() {
        let (path, changed) = (PathBuf::from("/a.strokes"), SystemTime::now());
        let items = || {
            vec![Item {
                path: path.clone(),
                changed,
            }]
        };
        let mut g = Gallery::default();
        let shown = |g: &Gallery| g.picture(&path).is_some();
        assert_eq!(g.set(items(), path.clone(), false), [path.clone()]);
        assert_eq!(g.set(items(), path.clone(), true), [path.clone()]);
        let seen = |dark, px, old| Seen {
            path: path.clone(),
            dark,
            small: Some(([1, 1], px)),
            old,
        };
        // One from before the last change is shown until there is a new one, and does not count as that.
        g.put(seen(false, vec![9, 9, 9, 255], true));
        assert!(g.set(items(), path.clone(), false) == [path.clone()] && shown(&g));
        g.set(items(), path.clone(), true);
        g.put(seen(false, vec![255; 4], false));
        assert!(!shown(&g));
        // Only if it was seen before.
        g.changing = true;
        assert!(shown(&g));
        g.changing = false;
        g.put(seen(true, vec![17, 19, 28, 255], false));
        assert!(shown(&g));
        for dark in [false, true] {
            assert!(g.set(items(), path.clone(), dark).is_empty() && shown(&g));
        }
    }
}

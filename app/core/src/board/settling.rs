//! Very many strokes that are let go. To make them anew takes longer than a frame, so that is done beside the frames. Until
//! they are ready, everything is as if they were still in the hand, and they are seen where they were let go.

use super::*;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;

/// Fewer strokes than that are there at once.
pub(super) const MANY: usize = 1200;
/// So many get ready at a time, and for so long in one frame.
const SOME: usize = 500;
const TIME: Duration = Duration::from_micros(1500);

pub(super) struct Settling {
    /// When it was let go.
    at: Instant,
    coming: Coming,
    /// So many of them are ready to be drawn.
    ready: usize,
    /// What they were, if that was looked up already.
    before: Vec<Drawn>,
}

/// What strokes will be. None at all: that has failed.
#[derive(Clone)]
pub(super) struct Coming {
    keys: Arc<Vec<u64>>,
    made: Arc<OnceLock<Vec<Drawn>>>,
}

impl Coming {
    fn begin(keys: Vec<u64>, work: impl FnOnce() -> Vec<Drawn> + Send + 'static) -> Self {
        let made = Arc::new(OnceLock::new());
        let to = made.clone();
        std::thread::spawn(move || {
            let all = catch_unwind(AssertUnwindSafe(work)).unwrap_or_default();
            to.set(all).ok();
        });
        Self {
            keys: Arc::new(keys),
            made,
        }
    }

    fn all(&self) -> Option<&Vec<Drawn>> {
        Some(self.made.wait()).filter(|m| m.len() == self.keys.len())
    }

    /// Puts them into a drawing that is saved before they have come.
    pub fn put_into(&self, strokes: &mut Vec<Drawn>) {
        let Some(new) = self.all() else { return };
        let old: HashSet<u64> = self.keys.iter().copied().collect();
        strokes.retain(|d| !old.contains(&d.key));
        strokes.extend(new.iter().cloned());
        strokes.sort_by_key(|d| d.key);
    }
}

impl Board {
    /// What is let go now is made beside the frames. False: it is nothing of that kind, or so little that it is there at once.
    pub(super) fn begin_settling(&mut self, at: Instant, r: &mut TileRenderer) -> bool {
        if self.settling.is_some() {
            return false;
        }
        let mut before = Vec::new();
        let coming = if self.bends_apart() {
            let Some((keys, work)) = self.bent_beside(r).filter(|w| w.0.len() >= self.many) else {
                return false;
            };
            Coming::begin(keys, work)
        } else if self.select.holds() && self.select.keys.len() >= self.many {
            let Some(m) = self.select.moving() else {
                return false;
            };
            let moving = r.moving(&self.select.keys, &m);
            let plain =
                |d: &Drawn| d.stroke().extra().image.is_none() && d.stroke().extra().fill.is_none();
            if !moving.strokes().all(plain) {
                return false;
            }
            before.extend(moving.strokes().cloned());
            let keys = keys_of(&before);
            let depth = r.place().depth;
            Coming::begin(keys, move || bending::moved(moving, depth))
        } else {
            return false;
        };
        self.settling = Some(Settling {
            at,
            coming,
            ready: 0,
            before,
        });
        self.landing = true;
        true
    }

    /// Goes on with that for a part of a frame. True: it is not done yet.
    pub(super) fn settles(&mut self, r: &mut TileRenderer) -> bool {
        let Some(s) = &mut self.settling else {
            return false;
        };
        let Some(all) = s.coming.made.get() else {
            return true;
        };
        // Then it is made as usual.
        if all.len() != s.coming.keys.len() || s.ready >= all.len() {
            return false;
        }
        let start = Instant::now();
        while s.ready < all.len() && start.elapsed() < TIME {
            let to = (s.ready + SOME).min(all.len());
            if r.make_ready(&all[s.ready..to]).is_err() {
                s.ready = all.len();
                break;
            }
            s.ready = to;
        }
        true
    }

    /// Now it has to be there, ready or not.
    pub(super) fn end_settling(&mut self, r: &mut TileRenderer) -> Option<anyhow::Result<()>> {
        let at = self.settling.as_ref()?.at;
        let done = self.release(at, r);
        self.settling = None;
        Some(done)
    }

    /// The strokes that were made beside the frames, if they are for so many.
    pub(super) fn settled(&mut self, count: usize) -> Option<Vec<Drawn>> {
        let s = self.settling.take()?;
        self.landing = false;
        s.coming.all().filter(|a| a.len() == count)?;
        // Whoever saves may have it, too.
        let made = Arc::try_unwrap(s.coming.made);
        made.map_or_else(|m| m.get().cloned(), OnceLock::into_inner)
    }

    /// Strokes that were moved, as they were. Before `settled`.
    pub(super) fn moved_from(&mut self) -> Vec<Drawn> {
        let s = self.settling.as_mut();
        s.map(|s| std::mem::take(&mut s.before)).unwrap_or_default()
    }

    /// For what is saved.
    pub(super) fn coming(&self) -> Option<Coming> {
        self.settling.as_ref().map(|s| s.coming.clone())
    }
}

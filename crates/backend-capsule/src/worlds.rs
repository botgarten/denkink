//! The worlds of a document, see `bench_core::deep`: which strokes each one shows.
//!
//! A stroke belongs to the world it was drawn in. Other worlds get copies of it, once they are
//! entered: they follow a list of everything that changed. All ids are those of the renderer.
//!
//! A changed stroke is a new one with a new id. What stays is its key: the first id it had. Keys are
//! also the draw order, in every world.

use crate::lod::{Item, LodRenderer};
use crate::tiles::Drawn;
use bench_core::{
    Stroke,
    cull::Grid,
    deep::{Map, Place, derive},
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub(crate) struct World {
    pub place: Place,
    grid: Grid,
    /// Strokes in here, ascending. Their position is their index in the grid.
    ids: Vec<u32>,
    /// Their keys.
    keys: Vec<u32>,
    /// The largest key so far.
    top: u32,
    /// Some key is smaller than the one before it.
    mixed: bool,
    /// What stands for a stroke of another world.
    copies: HashMap<u32, Vec<u32>>,
    /// Changes that are in here already.
    seen: usize,
    /// Some of them, that the tiles of this world do not show yet.
    untold: News,
}

impl World {
    fn new(place: Place, strokes: &[Stroke], first: u32, seen: usize) -> Self {
        Self {
            place,
            grid: Grid::new(strokes),
            ids: (first..first + strokes.len() as u32).collect(),
            keys: (first..first + strokes.len() as u32).collect(),
            top: first + (strokes.len() as u32).saturating_sub(1),
            mixed: false,
            copies: HashMap::new(),
            seen,
            untold: News::default(),
        }
    }

    fn index(&self, id: u32) -> Option<u32> {
        // In a document without depth, every stroke is at its own index.
        if self.ids.get(id as usize) == Some(&id) {
            return Some(id);
        }
        self.ids.binary_search(&id).ok().map(|i| i as u32)
    }

    pub fn bbox(&self, id: u32) -> [f32; 4] {
        self.grid
            .bbox(self.index(id).expect("a stroke of this world"))
    }

    /// Adds a stroke, which must be the newest one, or moves it. True if it is above all others.
    pub fn insert(&mut self, id: u32, key: u32, b: [f32; 4]) -> bool {
        let i = self.index(id).unwrap_or_else(|| {
            self.ids.push(id);
            self.keys.push(key);
            self.ids.len() as u32 - 1
        });
        self.grid.insert(i, b);
        let above = key >= self.top;
        self.mixed |= !above;
        self.top = self.top.max(key);
        above
    }

    /// The strokes that show a stroke in here: itself or its copies.
    pub fn parts(&self, source: u32) -> impl Iterator<Item = u32> {
        let copies = self.copies.get(&source).into_iter().flatten().copied();
        copies.chain([source]).filter(|&i| self.shows(i))
    }

    /// False for a stroke that was removed.
    pub fn shows(&self, id: u32) -> bool {
        self.index(id).is_some_and(|i| self.grid.has(i))
    }

    pub fn remove_all(&mut self, ids: &[u32]) {
        let at: Vec<u32> = ids.iter().filter_map(|&i| self.index(i)).collect();
        self.grid.remove_all(&at);
    }

    /// Strokes whose box touches `view`, in draw order.
    pub fn query(&mut self, view: &[f64; 4], out: &mut Vec<u32>) {
        self.grid.query(view, out);
        if self.mixed {
            out.sort_by_key(|&i| (self.keys[i as usize], i));
        }
        out.iter_mut().for_each(|i| *i = self.ids[*i as usize]);
    }

    /// Strokes near the middle of a world that `map` leads to.
    fn near(&mut self, map: &Map, reach: f64) -> Vec<u32> {
        let mut ids = Vec::new();
        self.query(&map.back([-reach, -reach, reach, reach]), &mut ids);
        ids
    }
}

#[derive(Clone, Copy)]
struct Change {
    stroke: u32,
    added: bool,
}

/// The stroke, and what to copy: itself or its copy in the world above.
type Found = (u32, u32, Map);
/// What became of an item in a world that is expected.
type Prepared = HashMap<u32, (Arc<Item>, (Vec<Stroke>, bool))>;

/// Threads that prepare a world while frames are drawn.
const AHEAD_THREADS: usize = 4;

struct Ahead {
    place: Place,
    work: std::thread::JoinHandle<Prepared>,
}

/// Does `f` for all, in their order.
fn in_threads<T: Sync, R: Default + Send>(
    all: &[T],
    threads: usize,
    f: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let mut made: Vec<R> = Vec::new();
    made.resize_with(all.len(), Default::default);
    // Starting a thread costs as much as some dozen strokes.
    let share = all.len().div_ceil(threads).max(200);
    let work = |all: &[T], made: &mut [R]| {
        for (one, made) in all.iter().zip(made) {
            *made = f(one);
        }
    };
    if all.len() <= share {
        work(all, &mut made);
        return made;
    }
    let work = &work;
    std::thread::scope(|scope| {
        for (all, made) in all.chunks(share).zip(made.chunks_mut(share)) {
            scope.spawn(move || work(all, made));
        }
    });
    made
}

pub(crate) struct Worlds {
    /// A world that is being prepared.
    ahead: Option<Ahead>,
    all: Vec<World>,
    at: HashMap<Place, usize>,
    pub here: usize,
    changes: Vec<Change>,
    /// For every id: the stroke it shows, itself or the one it is a copy of, and that one's world.
    source: Vec<(u32, u32)>,
    /// Strokes that were removed. Their own world may not have heard of it yet.
    removed: HashSet<u32>,
    /// Keys of the strokes that have another id than their key, and the other way round.
    keys: HashMap<u32, u32>,
    current: HashMap<u32, u32>,
}

/// What changed in a world.
#[derive(Default)]
pub(crate) struct News {
    /// New strokes above all others.
    pub added: Vec<u32>,
    /// Where something is gone or has come between others.
    pub changed: Vec<[f32; 4]>,
}

impl News {
    fn add(&mut self, id: u32, b: [f32; 4], above: bool) {
        if above {
            self.added.push(id);
        } else {
            self.changed.push(b);
        }
    }

    fn extend(&mut self, more: Self) {
        self.added.extend(more.added);
        self.changed.extend(more.changed);
    }
}

impl Worlds {
    pub fn new(strokes: &[Stroke]) -> Self {
        let root = World::new(Place::root(), strokes, 0, 0);
        Self {
            at: HashMap::from([(root.place.clone(), 0)]),
            all: vec![root],
            here: 0,
            changes: Vec::new(),
            source: (0..strokes.len() as u32).map(|i| (i, 0)).collect(),
            removed: HashSet::new(),
            keys: HashMap::new(),
            current: HashMap::new(),
            ahead: None,
        }
    }

    pub fn here(&self) -> &World {
        &self.all[self.here]
    }

    pub fn here_mut(&mut self) -> &mut World {
        &mut self.all[self.here]
    }

    /// Whether a stroke was drawn in the current world.
    pub fn is_own(&self, id: u32) -> bool {
        self.source[id as usize] == (id, self.here as u32)
    }

    /// Adds a stroke that was drawn in the current world.
    pub fn add(&mut self, id: u32, b: [f32; 4]) {
        debug_assert_eq!(id as usize, self.source.len());
        self.source.push((id, self.here as u32));
        self.here_mut().insert(id, id, b);
        self.note(id, true);
    }

    /// What stays the same when a stroke is changed.
    pub fn key(&self, id: u32) -> u32 {
        let source = self.source[id as usize].0;
        self.keys.get(&source).copied().unwrap_or(source)
    }

    /// The stroke that has this key now, or None if it is deleted.
    pub fn id(&self, key: u32) -> Option<u32> {
        let id = self.current.get(&key).copied().unwrap_or(key);
        Some(id).filter(|i| !self.removed.contains(i))
    }

    /// The world a stroke was drawn in, by its number.
    pub fn home(&self, id: u32) -> usize {
        self.source[id as usize].1 as usize
    }

    pub fn place(&self, world: usize) -> &Place {
        &self.all[world].place
    }

    /// All strokes that are not copies, in draw order.
    pub fn document(&self) -> Vec<u32> {
        let own = self.source.iter().zip(0..).filter(|((s, _), i)| s == i);
        let mut ids: Vec<u32> = own
            .map(|(_, i)| i)
            .filter(|i| !self.removed.contains(i))
            .collect();
        if !self.keys.is_empty() {
            ids.sort_by_key(|&i| self.key(i));
        }
        ids
    }

    /// The worlds that strokes belong to, ready to get them. Everything that has to be copied for
    /// that has its ids afterwards.
    pub fn homes(&mut self, new: &[Drawn], lod: &mut LodRenderer) -> Vec<usize> {
        let mut homes = Vec::with_capacity(new.len());
        for d in new {
            let w = match self.at.get(&d.place) {
                Some(&w) => w,
                None => self.make(&d.place, lod),
            };
            // Before the strokes get their ids: copies that come now have smaller ones.
            if w != self.here {
                self.follow(w, lod);
            }
            homes.push(w);
        }
        homes
    }

    /// Takes strokes away and adds others, which can have the same keys. Returns what that changes
    /// here.
    pub fn replace(
        &mut self,
        old: &[u32],
        new: &[Drawn],
        lod: &mut LodRenderer,
    ) -> anyhow::Result<News> {
        let mut news = News {
            added: Vec::new(),
            changed: self.remove(old),
        };
        let homes = self.homes(new, lod);
        let ids = lod.add_all(new.iter().map(|d| d.stroke().clone()).collect())?;
        for ((d, w), id) in new.iter().zip(homes).zip(ids) {
            debug_assert_eq!(id as usize, self.source.len());
            self.source.push((id, w as u32));
            self.keys.insert(id, d.key);
            self.current.insert(d.key, id);
            let b = d.bbox();
            let above = self.all[w].insert(id, d.key, b);
            if w == self.here {
                news.add(id, b, above);
            } else {
                self.all[w].untold.add(id, b, above);
            }
            self.changes.push(Change {
                stroke: id,
                added: true,
            });
        }
        news.extend(self.update(self.here, lod));
        Ok(news)
    }

    /// Hides strokes in this world, only until `show` or `replace`. Returns what is hidden and
    /// where it was.
    pub fn hide(&mut self, sources: &[u32]) -> Vec<(u32, [f32; 4])> {
        let here = self.here();
        let ids = sources.iter().flat_map(|&s| here.parts(s));
        let mut hidden: Vec<_> = ids.map(|i| (i, here.bbox(i))).collect();
        hidden.sort_by_key(|&(i, _)| (self.key(i), i));
        let ids: Vec<u32> = hidden.iter().map(|h| h.0).collect();
        self.here_mut().remove_all(&ids);
        hidden
    }

    pub fn show(&mut self, hidden: &[(u32, [f32; 4])]) {
        for &(id, b) in hidden {
            let key = self.key(id);
            self.here_mut().insert(id, key, b);
        }
    }

    /// Removes the strokes that these ids show, from this world and all others. Returns where they
    /// were in this one.
    pub fn remove(&mut self, ids: &[u32]) -> Vec<[f32; 4]> {
        let sources: HashSet<u32> = ids.iter().map(|&i| self.source[i as usize].0).collect();
        let sources: Vec<u32> = sources.into_iter().collect();
        let boxes = self.take(self.here, &sources);
        for source in sources {
            self.removed.insert(source);
            self.note(source, false);
        }
        boxes
    }

    /// A stroke of this world has moved.
    pub fn moved(&mut self, id: u32, b: [f32; 4]) {
        let key = self.key(id);
        self.here_mut().insert(id, key, b);
        self.removed.remove(&id);
        self.note(id, false);
        self.note(id, true);
    }

    fn note(&mut self, stroke: u32, added: bool) {
        // Nobody else has to know as long as there is only one world.
        if self.all.len() > 1 {
            // The current world is always up to date, so it has only missed what it did itself.
            self.changes.push(Change { stroke, added });
            let seen = self.changes.len();
            self.here_mut().seen = seen;
        }
    }

    /// Hides strokes or their copies in a world. All at once: that goes through the grid only once.
    fn take(&mut self, world: usize, sources: &[u32]) -> Vec<[f32; 4]> {
        let w = &mut self.all[world];
        // Those of a selection are hidden already.
        let ids: Vec<u32> = sources.iter().flat_map(|&s| w.parts(s)).collect();
        let boxes = ids.iter().map(|&i| w.bbox(i)).collect();
        w.remove_all(&ids);
        for s in sources {
            w.copies.remove(s);
        }
        boxes
    }

    fn home_depth(&self, id: u32) -> i32 {
        self.all[self.source[id as usize].1 as usize].place.depth
    }

    /// Goes to a world, which is made if it does not exist, and brings it up to date.
    pub fn enter(&mut self, place: &Place, lod: &mut LodRenderer) -> News {
        self.here = match self.at.get(place) {
            Some(&w) => w,
            None => self.make(place, lod),
        };
        self.update(self.here, lod)
    }

    /// The world above, if it exists or there is one above it. Coarser strokes come from there.
    fn above(&mut self, place: &Place, lod: &mut LodRenderer) -> Option<usize> {
        let top = self.all.iter().map(|w| w.place.depth).min()?;
        if place.depth <= top {
            return None;
        }
        let above = place.above();
        let w = match self.at.get(&above) {
            Some(&w) => w,
            None => self.make(&above, lod),
        };
        Some(w)
    }

    /// What a new world gets, bottom first.
    fn sources(&mut self, place: &Place, lod: &mut LodRenderer) -> Vec<Found> {
        let above = self.above(place, lod);
        if let Some(w) = above {
            self.follow(w, lod);
        }
        let reach = place.reach();
        let mut found: Vec<Found> = Vec::new();
        if let Some(w) = above {
            let map = self.all[w].place.to(place);
            for id in self.all[w].near(&map, reach) {
                if self.home_depth(id) < place.depth {
                    found.push((self.source[id as usize].0, id, map));
                }
            }
        }
        for w in 0..self.all.len() {
            let from = &mut self.all[w];
            if (0..=1).contains(&(from.place.depth - place.depth)) {
                let map = from.place.to(place);
                let own = from.near(&map, reach);
                let own = own.into_iter().filter(|&i| self.source[i as usize].0 == i);
                found.extend(own.map(|i| (i, i, map)));
            }
        }
        // Copies of one stroke stay in their order.
        found.sort_by_key(|f| (self.key(f.0), f.1));
        found
    }

    /// Call it when the view will probably be in this world soon. Most of the work for a new one is
    /// then done on other threads before it is entered. Returns what is new in the current one.
    pub fn expect(&mut self, place: &Place, lod: &mut LodRenderer) -> News {
        if self.at.contains_key(place) {
            return News::default();
        }
        if let Some(a) = &self.ahead
            && (a.place == *place || !a.work.is_finished())
        {
            return News::default();
        }
        let found = self.sources(place, lod);
        let items: Vec<_> = found
            .iter()
            .map(|&(_, id, map)| (id, map, lod.items[id as usize].clone()))
            .collect();
        let reach = place.reach();
        let work = std::thread::spawn(move || {
            // The other cores are left to the window and the curves.
            let made = in_threads(&items, AHEAD_THREADS, |(_, map, item)| {
                derive(&item.stroke, map, reach)
            });
            let made = items.into_iter().zip(made);
            made.map(|((id, _, item), made)| (id, (item, made)))
                .collect()
        });
        self.ahead = Some(Ahead {
            place: place.clone(),
            work,
        });
        // It is the world above, which has been brought up to date.
        std::mem::take(&mut self.all[self.here].untold)
    }

    fn make(&mut self, place: &Place, lod: &mut LodRenderer) -> usize {
        let found = self.sources(place, lod);
        let reach = place.reach();
        let ahead = self.ahead.take_if(|a| a.place == *place);
        // Even if it is not done yet, it has a head start.
        let ahead: Prepared = ahead.and_then(|a| a.work.join().ok()).unwrap_or_default();
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        let made = in_threads(&found, threads, |(_, id, map)| {
            let item = &lod.items[*id as usize];
            match ahead.get(id) {
                Some((of, made)) if Arc::ptr_eq(of, item) => made.clone(),
                _ => derive(&item.stroke, map, reach),
            }
        });
        let mut parts: Vec<(u32, Stroke)> = Vec::new();
        for ((source, ..), (made, covers)) in found.into_iter().zip(made) {
            if covers {
                parts.clear();
            }
            parts.extend(made.into_iter().map(|s| (source, s)));
        }
        let w = self.all.len();
        self.all
            .push(World::new(place.clone(), &[], 0, self.changes.len()));
        self.at.insert(place.clone(), w);
        self.put(w, parts, lod);
        w
    }

    /// Adds copies to what a world shows.
    fn put(&mut self, w: usize, parts: Vec<(u32, Stroke)>, lod: &mut LodRenderer) -> News {
        let mut news = News::default();
        if parts.is_empty() {
            return news;
        }
        let (sources, items): (Vec<u32>, Vec<Item>) =
            parts.into_iter().map(|(i, s)| (i, Item::new(s))).unzip();
        let boxes: Vec<_> = items.iter().map(|i| i.bbox).collect();
        for ((id, source), b) in lod.add_items(items).zip(sources).zip(boxes) {
            debug_assert_eq!(id as usize, self.source.len());
            self.source.push((source, self.source[source as usize].1));
            let key = self.key(source);
            let world = &mut self.all[w];
            news.add(id, b, world.insert(id, key, b));
            world.copies.entry(source).or_default().push(id);
        }
        news
    }

    /// Brings a world up to date, for copying from it only.
    fn follow(&mut self, w: usize, lod: &mut LodRenderer) {
        let news = self.update(w, lod);
        // Its tiles learn of these changes once it is entered.
        self.all[w].untold = news;
    }

    fn update(&mut self, w: usize, lod: &mut LodRenderer) -> News {
        let mut news = std::mem::take(&mut self.all[w].untold);
        let from = self.all[w].seen;
        if from == self.changes.len() {
            return news;
        }
        let place = self.all[w].place.clone();
        let above = self.above(&place, lod);
        if let Some(a) = above {
            self.follow(a, lod);
        }
        let mut gone = Vec::new();
        for k in from..self.changes.len() {
            let Change { stroke, added } = self.changes[k];
            if !added {
                gone.push(stroke);
                continue;
            }
            // Before a stroke that has moved is added again.
            if !gone.is_empty() {
                news.changed.extend(self.take(w, &gone));
                gone.clear();
            }
            let home = self.source[stroke as usize].1 as usize;
            if home == w {
                continue;
            }
            let deeper = self.all[home].place.depth - place.depth;
            let (from, ids) = match (deeper, above) {
                (0..=1, _) => (home, vec![stroke]),
                (..0, Some(a)) if a == home => (a, vec![stroke]),
                (..0, Some(a)) => (
                    a,
                    self.all[a].copies.get(&stroke).cloned().unwrap_or_default(),
                ),
                _ => continue,
            };
            let map = self.all[from].place.to(&place);
            let mut parts = Vec::new();
            for id in ids {
                let (made, _) = derive(&lod.items[id as usize].stroke, &map, place.reach());
                parts.extend(made.into_iter().map(|s| (stroke, s)));
            }
            news.extend(self.put(w, parts, lod));
        }
        news.changed.extend(self.take(w, &gone));
        self.all[w].seen = self.changes.len();
        news
    }

    /// From a world to the current one.
    pub fn to_here(&self, w: usize) -> Map {
        self.all[w].place.to(&self.here().place)
    }

    pub fn len(&self) -> usize {
        self.all.len()
    }
}

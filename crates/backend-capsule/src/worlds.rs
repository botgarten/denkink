//! The worlds of a document, see `bench_core::deep`: which strokes each one shows.
//!
//! A stroke belongs to the world it was drawn in. Other worlds get copies of it, once they are
//! entered: they follow a list of everything that changed. All ids are those of the renderer, and
//! a stroke that came later has a larger one, in every world.

use crate::lod::{Item, LodRenderer};
use bench_core::{
    Stroke,
    cull::Grid,
    deep::{Map, Place, derive},
};
use std::collections::{HashMap, HashSet};

pub(crate) struct World {
    pub place: Place,
    grid: Grid,
    /// Strokes in here, ascending. Their position is their index in the grid.
    ids: Vec<u32>,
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

    /// Adds a stroke, which must be the newest one, or moves it.
    pub fn insert(&mut self, id: u32, b: [f32; 4]) {
        let i = self.index(id).unwrap_or_else(|| {
            self.ids.push(id);
            self.ids.len() as u32 - 1
        });
        self.grid.insert(i, b);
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

pub(crate) struct Worlds {
    all: Vec<World>,
    at: HashMap<Place, usize>,
    pub here: usize,
    changes: Vec<Change>,
    /// For every id: the stroke it shows, itself or the one it is a copy of, and that one's world.
    source: Vec<(u32, u32)>,
    /// Strokes that were removed. Their own world may not have heard of it yet.
    removed: HashSet<u32>,
}

/// What entering a world changed in it.
#[derive(Default)]
pub(crate) struct News {
    pub added: Vec<u32>,
    pub removed: Vec<[f32; 4]>,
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
        self.here_mut().insert(id, b);
        self.note(id, true);
    }

    /// All strokes that are not copies and where they were drawn, in draw order. `picked_up` are
    /// those of a selection, which are in no world at the moment.
    pub fn document<'a>(&'a self, picked_up: &'a [u32]) -> impl Iterator<Item = (u32, &'a Place)> {
        let own = self.source.iter().zip(0..).filter(|((s, _), i)| s == i);
        own.filter(|(_, i)| !self.removed.contains(i) || picked_up.binary_search(i).is_ok())
            .map(|(&(_, w), i)| (i, &self.all[w as usize].place))
    }

    /// Adds a stroke to the world it belongs to, on top, and what is visible of it to this one.
    pub fn add_to(
        &mut self,
        place: &Place,
        stroke: Stroke,
        lod: &mut LodRenderer,
    ) -> anyhow::Result<(u32, News)> {
        let w = self.at[place];
        // Before the stroke gets its id: what is new there is below it.
        self.follow(w, lod);
        let b = bench_core::cull::bbox(&stroke);
        let id = lod.add(stroke)?;
        debug_assert_eq!(id as usize, self.source.len());
        if w == self.here {
            self.add(id, b);
            let news = News {
                added: vec![id],
                removed: Vec::new(),
            };
            return Ok((id, news));
        }
        self.source.push((id, w as u32));
        self.all[w].insert(id, b);
        self.changes.push(Change {
            stroke: id,
            added: true,
        });
        self.all[w].seen = self.changes.len();
        self.all[w].untold.added.push(id);
        Ok((id, self.update(self.here, lod)))
    }

    /// Removes the strokes that these ids show, from this world and all others. Returns where they
    /// were in this one.
    pub fn remove(&mut self, ids: &[u32]) -> Vec<[f32; 4]> {
        let sources: HashSet<u32> = ids.iter().map(|&i| self.source[i as usize].0).collect();
        let mut boxes = Vec::new();
        for source in sources {
            boxes.extend(self.take(self.here, source));
            self.removed.insert(source);
            self.note(source, false);
        }
        boxes
    }

    /// A stroke of this world has moved.
    pub fn moved(&mut self, id: u32, b: [f32; 4]) {
        self.here_mut().insert(id, b);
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

    /// Hides a stroke or its copies in a world.
    fn take(&mut self, world: usize, source: u32) -> Vec<[f32; 4]> {
        let w = &mut self.all[world];
        let mut ids = w.copies.remove(&source).unwrap_or_default();
        if w.index(source).is_some() {
            ids.push(source);
        }
        let boxes = ids.iter().map(|&i| w.bbox(i)).collect();
        w.remove_all(&ids);
        boxes
    }

    /// Where the stroke that this id shows was drawn.
    pub fn home(&self, id: u32) -> &Place {
        &self.all[self.source[id as usize].1 as usize].place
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

    fn make(&mut self, place: &Place, lod: &mut LodRenderer) -> usize {
        let above = self.above(place, lod);
        if let Some(w) = above {
            self.follow(w, lod);
        }
        let reach = place.reach();
        // The stroke, and what to copy: itself or its copy in the world above.
        let mut found: Vec<(u32, u32, Map)> = Vec::new();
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
        found.sort_by_key(|f| (f.0, f.1));
        let mut made: Vec<(Vec<Stroke>, bool)> = Vec::new();
        made.resize_with(found.len(), Default::default);
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        // Starting a thread costs as much as some dozen strokes.
        let share = found.len().div_ceil(threads).max(200);
        std::thread::scope(|scope| {
            for (found, made) in found.chunks(share).zip(made.chunks_mut(share)) {
                let items = &lod.items;
                let work = move || {
                    for ((_, id, map), made) in found.iter().zip(made) {
                        *made = derive(&items[*id as usize].stroke, map, reach);
                    }
                };
                if found.len() < share || threads == 1 {
                    work();
                } else {
                    scope.spawn(work);
                }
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

    /// Adds copies on top of what a world shows.
    fn put(&mut self, w: usize, parts: Vec<(u32, Stroke)>, lod: &mut LodRenderer) -> Vec<u32> {
        if parts.is_empty() {
            return Vec::new();
        }
        let (sources, items): (Vec<u32>, Vec<Item>) =
            parts.into_iter().map(|(i, s)| (i, Item::new(s))).unzip();
        let boxes: Vec<_> = items.iter().map(|i| i.bbox).collect();
        let ids: Vec<u32> = lod.add_items(items).collect();
        for ((&id, source), b) in ids.iter().zip(sources).zip(boxes) {
            debug_assert_eq!(id as usize, self.source.len());
            self.source.push((source, self.source[source as usize].1));
            let world = &mut self.all[w];
            world.insert(id, b);
            world.copies.entry(source).or_default().push(id);
        }
        ids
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
        for k in from..self.changes.len() {
            let Change { stroke, added } = self.changes[k];
            if !added {
                news.removed.extend(self.take(w, stroke));
                continue;
            }
            let home = self.source[stroke as usize].1 as usize;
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
            news.added.extend(self.put(w, parts, lod));
        }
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

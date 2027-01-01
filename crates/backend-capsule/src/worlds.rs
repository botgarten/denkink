//! The worlds of a document, see `bench_core::deep`: which strokes each one shows.
//!
//! A stroke belongs to the world it was drawn in. Other worlds get copies of it, once they are
//! entered: they follow a list of everything that changed. All ids are those of the renderer.
//!
//! A changed stroke is a new one with a new id. What stays is its key. Keys are also the draw order, in
//! every world: the rank of the layer in the upper byte, below it a place that grows with every stroke,
//! and in the lowest bits a number for the pieces that a stroke was cut into.

use crate::lod::{Item, LodRenderer};
use crate::tiles::Drawn;
use bench_core::{
    Stroke,
    cull::Grid,
    deep::{Map, Place, derive},
    fast::{self, Bits},
};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// The first place that a stroke gets on its own. Those before it are for what is put behind.
const MIDDLE: u64 = 1 << 32;
const RANK: u32 = 56;
const PIECES: u32 = 20;

fn plain(id: u32) -> u64 {
    (MIDDLE + u64::from(id)) << PIECES
}

pub(crate) struct World {
    pub place: Place,
    grid: Grid,
    /// Strokes in here, ascending. Their position is their index in the grid.
    ids: Vec<u32>,
    /// Their keys.
    keys: Vec<u64>,
    /// The largest key so far.
    top: u64,
    /// Some key is smaller than the one before it.
    mixed: bool,
    /// What stands for a stroke of another world.
    copies: fast::Map<u32, Vec<u32>>,
    /// The copies of strokes that are gone. They can come back, as with an undo or a layer.
    spare: fast::Map<u32, Vec<u32>>,
    /// The stroke that nothing below can be seen through. What is below it has no copies in here.
    cover: Option<u32>,
    /// It is gone or somewhere else now, so they are missing. Or nobody has looked at this world yet.
    uncovered: bool,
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
            keys: (first..first + strokes.len() as u32).map(plain).collect(),
            top: plain(first + (strokes.len() as u32).saturating_sub(1)),
            mixed: false,
            copies: fast::Map::default(),
            spare: fast::Map::default(),
            cover: None,
            uncovered: false,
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
    pub fn insert(&mut self, id: u32, key: u64, b: [f32; 4]) -> bool {
        self.insert_as(id, key, b, true)
    }

    /// `seen`: somebody looks at this world.
    fn insert_as(&mut self, id: u32, key: u64, b: [f32; 4], seen: bool) -> bool {
        let i = self.index(id).unwrap_or_else(|| {
            self.ids.push(id);
            self.keys.push(key);
            self.ids.len() as u32 - 1
        });
        self.keys[i as usize] = key;
        match seen {
            true => self.grid.insert(i, b),
            false => self.grid.insert_later(i, b),
        }
        let above = key >= self.top;
        self.mixed |= !above;
        self.top = self.top.max(key);
        above
    }

    /// A place for a stroke that is not shown yet. It must be the newest one.
    fn reserve(&mut self, id: u32, key: u64) {
        self.ids.push(id);
        self.keys.push(key);
        self.grid.reserve();
    }

    /// Whether the next stroke in this layer is above all others.
    pub fn is_top(&self, id: u32, rank: u8) -> bool {
        Worlds::front(id, rank) >= self.top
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
type Prepared = fast::Map<u32, (Arc<Item>, (Vec<Stroke>, bool))>;

/// Threads that prepare a world while frames are drawn.
const AHEAD_THREADS: usize = 4;
/// Starting threads takes a part of this, so whatever is done by then needs no others.
const ALONE: Duration = Duration::from_millis(1);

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
    let next = AtomicUsize::new(0);
    // One stroke can take as long as thousands of others, so each thread takes the next one when it is done.
    let one = || {
        let i = next.fetch_add(1, Ordering::Relaxed);
        Some((i, f(all.get(i)?)))
    };
    let start = Instant::now();
    while start.elapsed() < ALONE {
        let Some((i, r)) = one() else { return made };
        made[i] = r;
    }
    std::thread::scope(|scope| {
        let left = all.len().saturating_sub(next.load(Ordering::Relaxed));
        let others = threads.saturating_sub(1).min(left);
        let work = || std::iter::from_fn(one).collect::<Vec<_>>();
        let others: Vec<_> = (0..others).map(|_| scope.spawn(work)).collect();
        for (i, r) in work() {
            made[i] = r;
        }
        for done in others {
            for (i, r) in done.join().expect("a thread that derives strokes") {
                made[i] = r;
            }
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
    removed: Bits,
    /// Those that were drawn and not copied, whether they are still there or not.
    drawn: Bits,
    /// What the current world will show of those that come from others, and the way from there.
    copies: fast::Map<u32, (Map, Vec<Stroke>)>,
    /// So often one was removed.
    removals: usize,
    /// Some of those that were removed. Their images can be freed.
    unused: Vec<u32>,
    /// Strokes that are not what they were when others got their copies.
    altered: fast::Set<u32>,
    /// Keys of the strokes that have another id than their key, and the other way round.
    keys: fast::Map<u32, u64>,
    current: fast::Map<u64, u32>,
    /// The next place behind everything.
    behind: u64,
    /// How many pieces were cut off strokes, by the place of the stroke.
    pieces: HashMap<u64, u64>,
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
            removed: Bits::default(),
            drawn: (0..strokes.len() as u32).fold(Bits::default(), |mut all, i| {
                all.insert(i);
                all
            }),
            copies: fast::Map::default(),
            removals: 0,
            unused: Vec::new(),
            altered: fast::Set::default(),
            keys: fast::Map::default(),
            current: fast::Map::default(),
            behind: MIDDLE - 1,
            pieces: HashMap::new(),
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

    /// Adds a stroke that was drawn in the current world, on top of its layer. True if it is above all
    /// others here.
    pub fn add(&mut self, id: u32, b: [f32; 4], rank: u8) -> bool {
        debug_assert_eq!(id as usize, self.source.len());
        self.source.push((id, self.here as u32));
        self.drawn.insert(id);
        let key = Self::front(id, rank);
        if rank > 0 {
            self.keys.insert(id, key);
            self.current.insert(key, id);
        }
        let above = self.here_mut().insert(id, key, b);
        self.note(id, true);
        above
    }

    /// The key of a new stroke on top of a layer.
    pub fn front(id: u32, rank: u8) -> u64 {
        u64::from(rank) << RANK | plain(id)
    }

    /// Keys behind everything else in a layer, in ascending order.
    pub fn back(&mut self, count: usize, rank: u8) -> impl Iterator<Item = u64> + use<> {
        self.behind -= count as u64;
        let first = self.behind + 1;
        (first..first + count as u64).map(move |v| u64::from(rank) << RANK | v << PIECES)
    }

    /// Keys for pieces of a stroke, right above it.
    pub fn cut(&mut self, key: u64, count: usize) -> impl Iterator<Item = u64> + use<> {
        let stroke = key >> PIECES << PIECES;
        let used = self.pieces.entry(stroke << 8).or_default();
        // It can be between two others itself, if it came from somebody else.
        let first = (*used).max(key - stroke) + 1;
        let mut keys = Vec::with_capacity(count);
        // More than fit would only lose their order.
        for k in (stroke + first..).filter(|k| !self.current.contains_key(k)) {
            if keys.len() == count {
                break;
            }
            keys.push(k);
        }
        *used = keys.last().map_or(*used, |k| k - stroke);
        keys.into_iter()
    }

    /// What stays the same when a stroke is changed.
    pub fn key(&self, id: u32) -> u64 {
        let source = self.source[id as usize].0;
        let own = self.keys.get(&source).copied();
        own.unwrap_or(plain(source))
    }

    /// The stroke that has this key now, or None if it is deleted.
    pub fn id(&self, key: u64) -> Option<u32> {
        let id = match self.current.get(&key) {
            Some(&id) => id,
            None => {
                if key & ((1 << PIECES) - 1) != 0 {
                    return None;
                }
                let id = u32::try_from((key >> PIECES).checked_sub(MIDDLE)?).ok()?;
                let there = self.source.get(id as usize).is_some_and(|s| s.0 == id);
                if !there || self.keys.contains_key(&id) {
                    return None;
                }
                id
            }
        };
        Some(id).filter(|i| !self.removed.has(*i))
    }

    /// Frees the images of deleted strokes, and what is inside of them, if nobody can bring them back.
    pub fn drop_images(&mut self, lod: &mut LodRenderer) {
        let has = |lod: &LodRenderer, id: u32| {
            let e = lod.items[id as usize].stroke.extra();
            e.image.is_some() || e.fill.is_some()
        };
        // Most strokes have none, so they are only looked at once.
        let mut unused = std::mem::take(&mut self.unused);
        unused.retain(|&id| self.removed.has(id) && has(lod, id));
        unused.sort_unstable();
        unused.dedup();
        self.unused.clone_from(&unused);
        for id in unused {
            if !lod.drop_image(id) {
                continue;
            }
            for w in &mut self.all {
                // Where the news of its end have not arrived yet, they do before anything is shown.
                let late = w.copies.get(&id).cloned();
                for copy in w.spare.remove(&id).into_iter().chain(late).flatten() {
                    lod.drop_image(copy);
                }
            }
        }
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
        let ids = self.drawn.iter().filter(|i| !self.removed.has(*i));
        if self.keys.is_empty() {
            return ids.collect();
        }
        let mut ids: Vec<(u64, u32)> = ids.map(|i| (self.key(i), i)).collect();
        ids.sort();
        ids.into_iter().map(|i| i.1).collect()
    }

    /// The worlds that strokes belong to. Nothing else happens there until somebody looks: what has changed comes with
    /// `update`.
    pub fn homes(&mut self, new: &[Drawn]) -> Vec<usize> {
        let mut homes: Vec<usize> = Vec::with_capacity(new.len());
        for (i, d) in new.iter().enumerate() {
            // Most come after one of the same world.
            let w = match i.checked_sub(1).filter(|&k| new[k].place == d.place) {
                Some(k) => homes[k],
                None => self.at.get(&d.place).copied().unwrap_or_else(|| {
                    let w = self.all.len();
                    let mut new = World::new(d.place.clone(), &[], 0, self.changes.len());
                    new.uncovered = true;
                    self.all.push(new);
                    self.at.insert(d.place.clone(), w);
                    w
                }),
            };
            homes.push(w);
        }
        homes
    }

    /// Does most of the work for strokes that `replace` will get soon. Until then they are like some that were deleted and
    /// can come back.
    pub fn make_ready(&mut self, new: &[Drawn], lod: &mut LodRenderer) -> anyhow::Result<()> {
        let homes = self.homes(new);
        let ids = lod.add_drawn(new.iter().map(|d| d.item.clone()).collect())?;
        // The same as in `update`, for what it takes from where the strokes are.
        let here = self.here().place.clone();
        let mut maps: fast::Map<u64, Option<Map>> = fast::Map::default();
        let mut way = |w: usize| {
            let from = &self.all[w].place;
            let near = w != self.here && (0..=1).contains(&(from.depth - here.depth));
            *maps
                .entry(w as u64)
                .or_insert_with(|| near.then(|| from.to(&here)))
        };
        let found = ids.clone().zip(&homes);
        let found: Vec<(u32, Map)> = found.filter_map(|(i, &w)| Some((i, way(w)?))).collect();
        let (items, reach) = (&lod.items, here.reach());
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        let made = in_threads(&found, threads, |(id, map)| {
            derive(&items[*id as usize].stroke, map, reach).0
        });
        let made = found.into_iter().zip(made);
        self.copies
            .extend(made.map(|((id, map), made)| (id, (map, made))));
        for ((id, d), w) in ids.zip(new).zip(homes) {
            debug_assert_eq!(id as usize, self.source.len());
            self.source.push((id, w as u32));
            self.drawn.insert(id);
            self.removed.insert(id);
            // What comes after them has larger ids, and a world has them in their order.
            self.all[w].reserve(id, d.key);
        }
        Ok(())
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
        let homes = self.homes(new);
        // One that was here before is still ready to be drawn.
        let mut back = Bits::default();
        let old: Vec<Option<u32>> = new
            .iter()
            .zip(&homes)
            .map(|(d, &w)| {
                // Keys at the end of a layer are those of the next new strokes. One that took such
                // a key without becoming new would share it with a stroke that comes later.
                let place = (d.key >> PIECES) & ((1 << (RANK - PIECES)) - 1);
                if place >= MIDDLE + lod.items.len() as u64 {
                    return None;
                }
                let id = lod.number_of(&d.item)?;
                let same = self.source[id as usize] == (id, w as u32);
                (same && self.removed.has(id) && back.insert(id)).then_some(id)
            })
            .collect();
        let fresh = new.iter().zip(&old).filter(|(_, id)| id.is_none());
        let mut ids = lod.add_drawn(fresh.map(|(d, _)| d.item.clone()).collect())?;
        for ((d, w), old) in new.iter().zip(homes).zip(old) {
            let id = match old {
                Some(id) => {
                    self.removed.remove(id);
                    let before = self.key(id);
                    if self.current.get(&before) == Some(&id) {
                        self.current.remove(&before);
                    }
                    id
                }
                None => {
                    let id = ids.next().expect("one for each");
                    debug_assert_eq!(id as usize, self.source.len());
                    self.source.push((id, w as u32));
                    self.drawn.insert(id);
                    id
                }
            };
            self.keys.insert(id, d.key);
            self.current.insert(d.key, id);
            let b = d.bbox();
            let above = self.all[w].insert_as(id, d.key, b, w == self.here);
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
        self.copies.clear();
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

    /// So many strokes were removed until now.
    pub fn removals(&self) -> usize {
        self.removals
    }

    /// Of which stroke something hidden is a copy, or that itself. None: it was removed.
    pub fn hidden_source(&self, id: u32) -> Option<u32> {
        let source = self.source[id as usize].0;
        (!self.removed.has(source)).then_some(source)
    }

    /// The same, without those that were deleted or changed in the meantime. Returns where the others are.
    pub fn show_again(&mut self, hidden: &[(u32, [f32; 4])]) -> Vec<[f32; 4]> {
        let there = |h: &&(u32, [f32; 4])| {
            let gone = self.removed.has(self.source[h.0 as usize].0);
            !gone && !self.here().shows(h.0)
        };
        let back: Vec<_> = hidden.iter().filter(there).copied().collect();
        self.show(&back);
        back.into_iter().map(|h| h.1).collect()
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
        let sources: fast::Set<u32> = ids.iter().map(|&i| self.source[i as usize].0).collect();
        let sources: Vec<u32> = sources.into_iter().collect();
        let boxes = self.take(self.here, &sources);
        for source in sources {
            self.removals += 1;
            if self.removed.insert(source) {
                self.unused.push(source);
            }
            self.note(source, false);
        }
        boxes
    }

    /// A stroke of this world has moved.
    pub fn moved(&mut self, id: u32, b: [f32; 4]) {
        let key = self.key(id);
        self.here_mut().insert(id, key, b);
        self.altered.insert(id);
        self.removed.remove(id);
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
        w.uncovered |= w.cover.is_some_and(|c| sources.contains(&c));
        for s in sources {
            if let Some(c) = w.copies.remove(s) {
                w.spare.insert(*s, c);
            }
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
                // It may not have heard yet that some are gone.
                let there = |i: &u32| self.source[*i as usize].0 == *i && !self.removed.has(*i);
                let own = own.into_iter().filter(there);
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
        /// So many changes are soon made up for.
        const LATE: usize = 400;
        let late = |w: &World| self.changes.len() - w.seen > LATE;
        let whole = |w: &usize| !self.all[*w].uncovered && !late(&self.all[*w]);
        if self.at.get(place).is_some_and(whole) {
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
        let ahead = self.prepared(place);
        let made = Self::derived(place, &found, &ahead, lod);
        let w = self.all.len();
        self.all
            .push(World::new(place.clone(), &[], 0, self.changes.len()));
        self.at.insert(place.clone(), w);
        self.put_seen(w, &found, made, lod);
        w
    }

    /// What was prepared for a world, see `expect`.
    fn prepared(&mut self, place: &Place) -> Prepared {
        let ahead = self.ahead.take_if(|a| a.place == *place);
        // Even if it is not done yet, it has a head start.
        ahead.and_then(|a| a.work.join().ok()).unwrap_or_default()
    }

    /// What a world shows of strokes, and whether each covers all below it.
    fn derived(
        place: &Place,
        found: &[Found],
        ahead: &Prepared,
        lod: &LodRenderer,
    ) -> Vec<(Vec<Stroke>, bool)> {
        let reach = place.reach();
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        let items = &lod.items;
        in_threads(found, threads, |(_, id, map)| {
            let item = &items[*id as usize];
            match ahead.get(id) {
                Some((of, made)) if Arc::ptr_eq(of, item) => made.clone(),
                _ => derive(&item.stroke, map, reach),
            }
        })
    }

    /// Adds copies of strokes, bottom first, without those that are covered.
    fn put_seen(
        &mut self,
        w: usize,
        found: &[Found],
        made: Vec<(Vec<Stroke>, bool)>,
        lod: &mut LodRenderer,
    ) -> News {
        let mut parts: Vec<(u32, Stroke)> = Vec::new();
        for ((source, ..), (made, covers)) in found.iter().zip(made) {
            if covers {
                parts.clear();
                self.all[w].cover = Some(*source);
            }
            parts.extend(made.into_iter().map(|s| (*source, s)));
        }
        self.put(w, parts, lod)
    }

    /// Adds what was covered by a stroke that is not there any more.
    fn uncover(&mut self, w: usize, ahead: &Prepared, lod: &mut LodRenderer) -> News {
        if !std::mem::take(&mut self.all[w].uncovered) {
            return News::default();
        }
        self.all[w].cover = None;
        let place = self.all[w].place.clone();
        let mut found = self.sources(&place, lod);
        let there = &self.all[w].copies;
        found.retain(|f| self.source[f.0 as usize].1 as usize != w && !there.contains_key(&f.0));
        let made = Self::derived(&place, &found, ahead, lod);
        self.put_seen(w, &found, made, lod)
    }

    /// Adds copies to what a world shows.
    fn put(&mut self, w: usize, parts: Vec<(u32, Stroke)>, lod: &mut LodRenderer) -> News {
        let mut news = News::default();
        if parts.is_empty() {
            return news;
        }
        let (sources, items): (Vec<u32>, Vec<Arc<Item>>) = parts
            .into_iter()
            .map(|(i, s)| (i, Arc::new(Item::new(s))))
            .unzip();
        let boxes: Vec<_> = items.iter().map(|i| i.bbox).collect();
        let seen = w == self.here;
        for ((id, source), b) in lod.add_items(items).zip(sources).zip(boxes) {
            debug_assert_eq!(id as usize, self.source.len());
            self.source.push((source, self.source[source as usize].1));
            let key = self.key(source);
            let world = &mut self.all[w];
            news.add(id, b, world.insert_as(id, key, b, seen));
            world.copies.entry(source).or_default().push(id);
        }
        news
    }

    /// Adds copies of strokes, or of their copies in the world above.
    fn copy(
        &mut self,
        w: usize,
        found: Vec<Found>,
        ahead: &Prepared,
        lod: &mut LodRenderer,
    ) -> News {
        let reach = self.all[w].place.reach();
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        let (items, ready) = (&lod.items, &self.copies);
        let made = in_threads(&found, threads, |(_, id, map)| {
            let item = &items[*id as usize];
            match (ready.get(id), ahead.get(id)) {
                (Some((from, made)), _) if from == map && w == self.here => made.clone(),
                (_, Some((of, made))) if Arc::ptr_eq(of, item) => made.0.clone(),
                _ => derive(&item.stroke, map, reach).0,
            }
        });
        let parts = found.iter().zip(made);
        let parts = parts.flat_map(|(f, made)| made.into_iter().map(|s| (f.0, s)));
        self.put(w, parts.collect(), lod)
    }

    /// Brings a world up to date, for copying from it only.
    fn follow(&mut self, w: usize, lod: &mut LodRenderer) {
        let news = self.update(w, lod);
        // Its tiles learn of these changes once it is entered.
        self.all[w].untold = news;
    }

    pub fn update(&mut self, w: usize, lod: &mut LodRenderer) -> News {
        let mut news = std::mem::take(&mut self.all[w].untold);
        let from = self.all[w].seen;
        if from == self.changes.len() && !self.all[w].uncovered {
            return news;
        }
        let place = self.all[w].place.clone();
        let ahead = self.prepared(&place);
        let above = self.above(&place, lod);
        if let Some(a) = above {
            self.follow(a, lod);
        }
        // Only how it ends counts, and not what came and went in between.
        let (mut gone, mut added) = (Vec::new(), Vec::new());
        let (mut ends, mut went) = (Bits::default(), Bits::default());
        for c in self.changes[from..].iter().rev() {
            let home = self.source[c.stroke as usize].1 as usize;
            let is_there = !self.removed.has(c.stroke);
            let last = ends.insert(c.stroke);
            if c.added {
                if last && is_there && home != w {
                    added.push(c.stroke);
                }
            } else if went.insert(c.stroke) && (home != w || !is_there) {
                // One that belongs here was put back itself, should it have come back since.
                gone.push(c.stroke);
            }
        }
        // Before a stroke that has moved is added again.
        news.changed.extend(self.take(w, &gone));
        // All at once: thousands of small uploads would take many frames.
        let mut found: Vec<Found> = Vec::new();
        let mut maps: fast::Map<u64, Map> = fast::Map::default();
        for stroke in added.into_iter().rev() {
            let home = self.source[stroke as usize].1 as usize;
            if !self.altered.contains(&stroke)
                && let Some(ids) = self.all[w].spare.remove(&stroke)
            {
                let key = self.key(stroke);
                for &id in &ids {
                    let b = lod.items[id as usize].bbox;
                    news.add(id, b, self.all[w].insert(id, key, b));
                }
                self.all[w].copies.insert(stroke, ids);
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
            let to = || self.all[from].place.to(&place);
            let map = *maps.entry(from as u64).or_insert_with(to);
            found.extend(ids.into_iter().map(|id| (stroke, id, map)));
        }
        news.extend(self.copy(w, found, &ahead, lod));
        self.all[w].seen = self.changes.len();
        news.extend(self.uncover(w, &ahead, lod));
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

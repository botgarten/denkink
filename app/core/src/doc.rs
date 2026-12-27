//! What a drawing has besides its strokes: who worked on it, layers, places to come back to, and the paper.

use backend_capsule::Pattern;
use bench_core::{Id, camera::Camera, deep::Place};

/// Somebody who has put something into the drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Participant {
    /// Another one for everybody, see `Settings::me`. 0: not known, as in older files.
    pub number: u64,
    /// How many ids they have given. It never goes back, also not with an undo.
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// Strokes know their layer by it.
    pub id: Id,
    pub name: String,
    pub visible: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub id: Id,
    pub name: String,
    pub at: Place,
    pub cam: Camera,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Doc {
    /// Bottom first. Never empty.
    pub layers: Vec<Layer>,
    /// The layer that is drawn on.
    pub active: Id,
    pub marks: Vec<Mark>,
    pub pattern: Pattern,
    /// Ids point into this list, so it only grows. Never empty.
    pub people: Vec<Participant>,
    /// Which of them is the one at this computer.
    pub me: u16,
}

/// The rank of a layer has to fit a byte.
pub const MOST_LAYERS: usize = 200;

impl Default for Doc {
    fn default() -> Self {
        Self {
            layers: vec![Layer {
                id: Id::NONE,
                name: "Layer 1".into(),
                visible: true,
            }],
            active: Id::NONE,
            marks: Vec::new(),
            pattern: Pattern::None,
            people: vec![Participant::default()],
            me: 0,
        }
    }
}

impl Doc {
    /// The next thing that is made at this computer.
    pub fn new_id(&mut self) -> Id {
        self.id_of(self.me)
    }

    /// The next thing that `who` makes, wherever they are.
    pub fn id_of(&mut self, who: u16) -> Id {
        let own = &mut self.people[usize::from(who)];
        own.count += 1;
        Id { who, n: own.count }
    }

    /// The place of somebody else in the list of all who worked on the drawing.
    pub fn seat(&mut self, number: u64) -> u16 {
        let at = self.people.iter().position(|p| p.number == number);
        let at = at.unwrap_or_else(|| {
            self.people.push(Participant { number, count: 0 });
            self.people.len() - 1
        });
        at as u16
    }

    /// `number` works on the drawing from here on. What nobody is known for was theirs.
    pub fn sit_down(&mut self, number: u64) {
        let at = |n: u64| self.people.iter().position(|p| p.number == n);
        let at = at(number).or_else(|| at(0)).unwrap_or_else(|| {
            self.people.push(Participant::default());
            self.people.len() - 1
        });
        self.people[at].number = number;
        self.me = at as u16;
    }

    /// Where a layer is among the others.
    pub fn rank(&self, id: Id) -> u8 {
        let at = self.layers.iter().position(|l| l.id == id);
        at.unwrap_or(0) as u8
    }

    pub fn is_visible(&self, id: Id) -> bool {
        self.layers
            .iter()
            .find(|l| l.id == id)
            .is_none_or(|l| l.visible)
    }

    /// The visible layer that is closest to the active one, rather above it than below.
    pub fn nearest_visible(&self) -> Option<Id> {
        let active = usize::from(self.rank(self.active));
        let shown = self.layers.iter().enumerate().filter(|(_, l)| l.visible);
        let nearest = shown.min_by_key(|(i, _)| (i.abs_diff(active), *i < active));
        nearest.map(|(_, l)| l.id)
    }

    pub fn layer(&mut self, id: Id) -> Option<&mut Layer> {
        self.layers.iter_mut().find(|l| l.id == id)
    }

    /// Adds a layer above the active one and draws on it.
    pub fn add_layer(&mut self) {
        if self.layers.len() >= MOST_LAYERS {
            return;
        }
        let id = self.new_id();
        let number = (1..).find(|n| {
            let name = format!("Layer {n}");
            self.layers.iter().all(|l| l.name != name)
        });
        let layer = Layer {
            id,
            name: format!("Layer {}", number.unwrap_or(1)),
            visible: true,
        };
        let above = usize::from(self.rank(self.active)) + 1;
        self.layers.insert(above, layer);
        self.active = id;
    }

    /// Up or down by one.
    pub fn move_layer(&mut self, id: Id, up: bool) {
        let at = usize::from(self.rank(id));
        let to = if up { at + 1 } else { at.wrapping_sub(1) };
        if to < self.layers.len() {
            self.layers.swap(at, to);
        }
    }

    pub fn remove_layer(&mut self, id: Id) {
        if self.layers.len() > 1 {
            let Some(at) = self.layers.iter().position(|l| l.id == id) else {
                return;
            };
            self.layers.remove(at);
            if self.active == id {
                self.active = self.layers[at.saturating_sub(1)].id;
            }
        }
    }

    /// The place after or before this one, round and round. Without one, the first or the last.
    pub fn mark_beside(&self, from: Option<usize>, next: bool) -> Option<usize> {
        let n = self.marks.len();
        let to = match (from.filter(|&m| m < n), next) {
            _ if n == 0 => return None,
            (Some(m), true) => (m + 1) % n,
            (Some(m), false) => (m + n - 1) % n,
            (None, true) => 0,
            (None, false) => n - 1,
        };
        Some(to)
    }

    /// Up or down by one. The first one is the uppermost.
    pub fn move_mark(&mut self, i: usize, up: bool) {
        let to = if up { i.wrapping_sub(1) } else { i + 1 };
        if i < self.marks.len() && to < self.marks.len() {
            self.marks.swap(i, to);
        }
    }

    /// What comes back with an undo or a redo that leads from `from` to `to`. Names and what is hidden stay as
    /// they are now. What goes is for `without`.
    pub fn back_to(&mut self, from: &Self, to: &Self) {
        let any = usize::MAX;
        bring_back(&mut self.marks, &from.marks, &to.marks, any, |m| m.id);
        let layers = (&from.layers, &to.layers);
        bring_back(&mut self.layers, layers.0, layers.1, MOST_LAYERS, |l| l.id);
        let gone = |m: &Mark| from.marks.iter().any(|f| f.id == m.id);
        let stays = |m: &Mark| to.marks.iter().any(|t| t.id == m.id);
        self.marks.retain(|m| stays(m) || !gone(m));
    }

    /// The same for layers that go. Those that hold something stay.
    pub fn without(&mut self, from: &Self, to: &Self, holds: impl Fn(Id) -> bool) {
        for l in &from.layers {
            if to.layers.iter().all(|t| t.id != l.id) && !holds(l.id) {
                self.remove_layer(l.id);
            }
        }
    }

    pub fn new_mark_name(&self) -> String {
        let free = |n: &u32| {
            let name = format!("Place {n}");
            self.marks.iter().all(|m| m.name != name)
        };
        format!("Place {}", (1..).find(free).unwrap_or(1))
    }
}

/// Leads a list of layers or places from `from` to `to`, whatever others have done to it in between: what
/// is missing comes back to its place, and the order too, unless somebody has changed that.
/// `most`: how many there may be.
fn bring_back<T: Clone>(
    now: &mut Vec<T>,
    from: &[T],
    to: &[T],
    most: usize,
    id: impl Fn(&T) -> Id,
) {
    let ids = |all: &[T]| all.iter().map(&id).collect::<Vec<Id>>();
    let (is, was, will) = (ids(now), ids(from), ids(to));
    let common = |all: &[Id]| {
        let all = all.iter().copied();
        let all = all.filter(|i| [&is, &was, &will].iter().all(|l| l.contains(i)));
        all.collect::<Vec<Id>>()
    };
    let (old, new) = (common(&was), common(&will));
    if common(&is) == old && old != new {
        let all = now.clone();
        let find = |i: &Id| all.iter().find(|t| id(t) == *i).cloned();
        let mut next = new.iter().filter_map(find);
        for t in now.iter_mut().filter(|t| old.contains(&id(t))) {
            if let Some(n) = next.next() {
                *t = n;
            }
        }
    }
    for (i, t) in to.iter().enumerate() {
        if was.contains(&will[i]) || is.contains(&will[i]) || now.len() >= most {
            continue;
        }
        let below = will[..i].iter().rev();
        let at = below.filter_map(|b| now.iter().position(|t| id(t) == *b));
        let at = at.map(|a| a + 1).next().unwrap_or(0);
        now.insert(at, t.clone());
    }
}

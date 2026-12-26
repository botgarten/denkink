//! The edge of the table. The person moves the table by its name and makes it larger or smaller at its corners and
//! sides. What lies on it goes along, as on a real one, unless the option key says that only the table is meant.

use super::*;
use crate::board::keys_of;
use crate::change::{Moved, Step};
use crate::input::Also;
use crate::select::Done;

/// Points of the window.
type Rect = [f32; 4];

/// Where the hand takes the table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grip {
    /// All of it.
    Move,
    /// For x and y: its first side (-1), its last one (1) or none (0).
    Pull([i8; 2]),
}

/// The table in the hand.
pub(super) struct Grasp {
    grip: Grip,
    /// On the canvas.
    from: P,
    to: P,
    /// It has left the place of the press.
    moved: bool,
    /// What was chosen before, if what lies on the table goes along.
    along: Option<Vec<u64>>,
}

/// The name of the table, above its upper left corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub area: Rect,
    pub name: String,
}

const TAB: f32 = 24.0;
const LETTER: f32 = 5.8;
/// Half of what takes a press at a corner, and at the middle of a side: along it and across.
const CORNER: f32 = 11.0;
const SIDE: [f32; 2] = [24.0, 8.0];
/// Next to any part of the edge.
const EDGE: f32 = 5.0;
/// A table that is seen smaller than this can only be moved.
const TINY: f32 = 110.0;
/// So small it can be made, in points as they were when it was opened.
const SMALLEST: P = [280.0, 190.0];
/// Less than this is no move, as with what is chosen.
const TAP: f64 = 3.0;

/// The handles of a table that is seen there.
pub fn handles([x, y, w, h]: Rect) -> Vec<(Grip, Rect)> {
    if w < TINY || h < TINY {
        return Vec::new();
    }
    let ways = [-1i8, 0, 1];
    let all = ways.into_iter().flat_map(|b| ways.map(|a| [a, b]));
    let one = |way: [i8; 2]| {
        let [a, b] = way.map(|v| (f32::from(v) + 1.0) / 2.0);
        let half = match way {
            [0, _] => SIDE,
            [_, 0] => [SIDE[1], SIDE[0]],
            _ => [CORNER; 2],
        };
        let at = [x + w * a - half[0], y + h * b - half[1]];
        (
            Grip::Pull(way),
            [at[0], at[1], 2.0 * half[0], 2.0 * half[1]],
        )
    };
    all.filter(|w| *w != [0, 0]).map(one).collect()
}

fn holds([x, y, w, h]: Rect, [a, b]: [f32; 2]) -> bool {
    a >= x && a <= x + w && b >= y && b <= y + h
}

/// What of the edge is at a point, on all of its length.
fn side_at([x, y, w, h]: Rect, [a, b]: [f32; 2]) -> Option<Grip> {
    let near = |v: f32, from: f32, long: f32| match () {
        () if (v - from).abs() <= EDGE => Some(-1),
        () if (v - from - long).abs() <= EDGE => Some(1),
        () if v > from && v < from + long => Some(0),
        () => None,
    };
    let way = [near(a, x, w)?, near(b, y, h)?];
    (way != [0, 0]).then_some(Grip::Pull(way))
}

impl Table {
    /// Where it is while the hand has it.
    /// Where it lies, and whether it is in the hand.
    pub(in crate::board) fn top(&self, here: &Place) -> (Edges, bool) {
        (self.shown(here), self.held.is_some())
    }

    fn shown(&self, here: &Place) -> Edges {
        let Some(h) = self.held.as_ref().filter(|h| h.moved) else {
            return self.area;
        };
        let by = here.to(&self.place).scale;
        self.pulled(h.grip, [0, 1].map(|i| (h.to[i] - h.from[i]) * by))
    }

    fn pulled(&self, grip: Grip, by: P) -> Edges {
        let mut a = self.area;
        for i in 0..2 {
            let least = (SMALLEST[i] * self.first).min(a[i + 2] - a[i]);
            match grip {
                Grip::Move => (a[i], a[i + 2]) = (a[i] + by[i], a[i + 2] + by[i]),
                Grip::Pull(way) if way[i] < 0 => a[i] = (a[i] + by[i]).min(a[i + 2] - least),
                Grip::Pull(way) if way[i] > 0 => a[i + 2] = (a[i + 2] + by[i]).max(a[i] + least),
                Grip::Pull(_) => {}
            }
        }
        a
    }

    pub(in crate::board) fn has(&self, who: u16) -> bool {
        self.seats.values().any(|s| s.who == who)
    }

    /// Who sits there, as they have come.
    pub(super) fn names(&self) -> Vec<String> {
        let mut all: Vec<(u16, &String)> = self.seats.iter().map(|s| (s.1.who, s.0)).collect();
        all.sort_unstable();
        all.into_iter().map(|a| a.1.clone()).collect()
    }
}

impl Board {
    /// The person has the table in the hand.
    pub fn holds_table(&self) -> bool {
        self.table.as_ref().is_some_and(|t| t.held.is_some())
    }

    /// Where the table is on the screen, in points.
    pub fn table_on_screen(&self, r: &TileRenderer) -> Option<Rect> {
        let Some(t) = &self.table else {
            let (place, area) = self.table_top()?;
            // Whoever has it may be moving it.
            let area = self.others.top.as_ref().map_or(area, |t| &t.at);
            return Some(self.on_screen(area, place, r));
        };
        Some(self.on_screen(&t.shown(r.place()), &t.place, r))
    }

    /// Where a box is on the screen, in points.
    pub(in crate::board) fn on_screen(&self, b: &Edges, place: &Place, r: &TileRenderer) -> Rect {
        let map = place.to(r.place());
        let px = |p: P| {
            let p = map.at(p);
            [0, 1].map(|i| {
                let v = (p[i] - self.cam.center[i]) * self.cam.zoom + self.size[i] / 2.0;
                // Far outside it makes no difference how far.
                ((v / self.scale).clamp(-1e5, 1e5) * 2.0).round() as f32 / 2.0
            })
        };
        let ([x, y], [right, bottom]) = (px([b[0], b[1]]), px([b[2], b[3]]));
        [x, y, right - x, bottom - y]
    }

    /// Where its name is. It stays in the window as long as the table is seen.
    pub fn table_tab(&self, r: &TileRenderer) -> Option<Tab> {
        let [x, y, w, h] = self.table_on_screen(r)?;
        let window = self.size.map(|v| (v / self.scale) as f32);
        let seen = x < window[0] && y < window[1] && x + w > 0.0 && y + h > 0.0;
        if !seen {
            return None;
        }
        let names = self.table_names();
        let mut name = if names.is_empty() {
            "Table, no agent here yet".into()
        } else {
            format!("Table with {}", names.join(", "))
        };
        if let Some(v) = &self.visit {
            name += &format!(" · from {}", v.name());
        }
        // With the dots that show that it can be taken there.
        let long = name.chars().count() as f32 * LETTER + 34.0;
        let wide = long.min(w - 20.0).max(40.0);
        let left = (x + 10.0).max(16.0).min(x + w - wide).max(x - wide + 40.0);
        let top = (y - TAB - 4.0).max(8.0).min(y + h);
        Some(Tab {
            area: [left, top, wide, TAB],
            name,
        })
    }

    /// Where the pointer could take the table.
    pub(in crate::board) fn grip_here(&self, r: &TileRenderer) -> Option<Grip> {
        // The finger that draws on the trackpad has no pointer to aim with.
        if self.pad || self.table.is_none() {
            return None;
        }
        let area = self.table_on_screen(r)?;
        let p = self.pointer.map(|v| (v / self.scale) as f32);
        if self.table_tab(r).is_some_and(|t| holds(t.area, p)) {
            return Some(Grip::Move);
        }
        let all = handles(area);
        let of = |corner: bool| {
            let is = |g: &Grip| matches!(g, Grip::Pull([a, b]) if (*a != 0 && *b != 0) == corner);
            let mut own = all.iter().filter(move |h| is(&h.0) && holds(h.1, p));
            own.next().map(|h| h.0)
        };
        // Those that take hold of things find the edge everywhere. Others can begin a line there.
        let takes = matches!(self.look.tool, Tool::Select | Tool::Hand) && !all.is_empty();
        let side = || side_at(area, p).filter(|_| takes);
        of(true).or_else(|| of(false)).or_else(side)
    }

    /// The strokes that go where the table goes: everything on it that is not locked. What is larger than the table
    /// lies around it, and an arrow that also holds on to something else is only pulled along.
    fn go_with_table(&self, r: &mut TileRenderer) -> Vec<u64> {
        let Some(t) = &self.table else {
            return Vec::new();
        };
        let sides = [0, 1].map(|i| t.area[i + 2] - t.area[i]);
        let mut all = self.everything(r);
        all.retain(|o| {
            let fits = (0..2).all(|i| o.around[i + 2] - o.around[i] <= sides[i]);
            fits && !o.locked()
        });
        let things = all.iter().filter(|o| o.arrow().is_none());
        let groups = groups_of(things.flat_map(|o| &o.strokes));
        let goes = |g: Id| g.is_none() || groups.contains(&g);
        all.retain(|o| o.arrow().is_none_or(|a| goes(a.from) && goes(a.to)));
        let strokes = all.iter().flat_map(|o| &o.strokes);
        strokes.map(|d| d.key).collect()
    }

    pub(in crate::board) fn take_table(&mut self, grip: Grip, r: &mut TileRenderer) {
        self.select.cancel(r);
        let from = self.world(self.pointer);
        let mut along = None;
        if grip == Grip::Move && self.select.also != Also::Remove {
            let keys = self.go_with_table(r);
            if !keys.is_empty() {
                along = Some(std::mem::take(&mut self.select.keys));
                self.select.set(keys, r);
                self.select.hold(from);
                self.find_along(r);
            }
        }
        r.overlay(None);
        if let Some(t) = &mut self.table {
            t.held = Some(Grasp {
                grip,
                from,
                to: from,
                moved: false,
                along,
            });
        }
    }

    /// The pointer has moved.
    pub(in crate::board) fn pull_table(&mut self) {
        let (to, pt) = (self.world(self.pointer), self.pt());
        if let Some(h) = self.table.as_mut().and_then(|t| t.held.as_mut()) {
            h.to = to;
            h.moved |= (to[0] - h.from[0]).hypot(to[1] - h.from[1]) > TAP * pt;
        }
    }

    /// `keep`: it stays where it is now, with all that has come along. That is one step.
    pub(in crate::board) fn let_go_table(
        &mut self,
        keep: bool,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        let Some(t) = &mut self.table else {
            return Ok(());
        };
        let to = t.shown(r.place());
        let from = t.area;
        let Some(h) = t.held.take() else {
            return Ok(());
        };
        let me = self.doc.me;
        let before = self.history.of(me, 0).len();
        if h.along.is_some() {
            if !keep {
                self.select.cancel(r);
            } else if let Done::Move(m) = self.select.finish_hold() {
                self.edit(r, Some(0.0), |r, old| r.moved(&keys_of(old), &m))?;
            }
        }
        if keep && from != to {
            let moved = Moved {
                areas: [from, to],
                along: h.along.is_some(),
            };
            // One step with what has come along.
            let own = self.history.of(me, 0).len() > before;
            if let Some(mut step) = own.then(|| self.history.pop(me, 0)).flatten() {
                step.table = Some(moved);
                self.history.push(me, 0, step);
            } else {
                let step = Step {
                    table: Some(moved),
                    ..Step::default()
                };
                self.note(step, r);
            }
            self.put_table(moved, 1);
        }
        r.overlay(None);
        if let Some(chosen) = h.along {
            self.select.set(chosen, r);
        }
        Ok(())
    }

    /// Puts the table where it was before (0) or after (1) it was moved. False if it is not there any more.
    pub(in crate::board) fn put_table(&mut self, m: Moved, to: usize) -> bool {
        let (from, to) = (m.areas[1 - to], m.areas[to]);
        let Some(t) = self.table.as_mut().filter(|t| t.area == from) else {
            return false;
        };
        t.area = to;
        if m.along {
            let go = Motion {
                pivot: from[..2].try_into().expect("two"),
                rotation: 0.0,
                scale: 1.0,
                shift: [to[0] - from[0], to[1] - from[1]],
            };
            t.seats.values_mut().for_each(|s| s.watch.go_along(&go));
            let place = t.place.clone();
            self.others.go_along(&go, from, &place);
        }
        true
    }

    /// How far what lies on the table has gone with it so far, in points of the window.
    pub(super) fn gone_along(&self) -> [f32; 2] {
        let m = self.holds_table().then(|| self.select.moving()).flatten();
        let by = m.map_or([0.0; 2], |m| m.shift);
        by.map(|v| (v * self.cam.zoom / self.scale) as f32)
    }
}

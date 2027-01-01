//! Uniform grid over stroke bounding boxes.

use crate::{Stroke, fast::Bits};

const CELL: f64 = 128.0;
/// Overlaps nothing.
const EMPTY: [f32; 4] = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];

/// Bounding box `[x0, y0, x1, y1]` including half the stroke width, and the light around it.
pub fn bbox(s: &Stroke) -> [f32; 4] {
    bbox_part(s, 0, s.points.len() - 1)
}

/// The same for the part between control points `from` and `to`.
pub fn bbox_part(s: &Stroke, from: usize, to: usize) -> [f32; 4] {
    let mut b = EMPTY;
    let mut add = |x: f32, y: f32| {
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    };
    let last = s.points.len() - 1;
    for i in from..=to {
        let [x, y] = s.points[i];
        add(x, y);
        if let Some(h) = s.handles.get(i) {
            add(x + h[0], y + h[1]);
            add(x + h[2], y + h[3]);
        } else if s.curve {
            // A curve swings out beyond its points, but stays within the handles of its Beziers.
            let (p, n) = (s.points[i.saturating_sub(1)], s.points[(i + 1).min(last)]);
            let (dx, dy) = ((n[0] - p[0]) / 6.0, (n[1] - p[1]) / 6.0);
            add(x - dx, y - dy);
            add(x + dx, y + dy);
        }
    }
    let r = s.width / 2.0 * s.spread();
    [b[0] - r, b[1] - r, b[2] + r, b[3] + r]
}

fn overlaps(b: &[f32; 4], v: &[f64; 4]) -> bool {
    f64::from(b[0]) <= v[2]
        && f64::from(b[2]) >= v[0]
        && f64::from(b[1]) <= v[3]
        && f64::from(b[3]) >= v[1]
}

/// Cells along each side. If something lies far out, they are larger instead of more: otherwise a
/// single stroke could ask for more memory than there is.
const MOST: usize = 256;

pub struct Grid {
    boxes: Vec<[f32; 4]>,
    origin: [f64; 2],
    cell: [f64; 2],
    cols: usize,
    rows: usize,
    cells: Vec<Vec<u32>>,
    /// Those that would be in very many cells, such as letters that are seen from far inside. They are looked at every time.
    large: Vec<u32>,
    /// Scratch for `query`, all zero in between.
    found: Vec<u64>,
    /// Those that were not removed.
    there: Bits,
    /// So many were there when the cells were made.
    made_for: usize,
    /// Nobody has asked since something changed, so the cells are made anew once somebody does.
    stale: bool,
}

/// With fewer strokes it is not worth it to make other cells.
const FEW: usize = 256;
/// A stroke in more cells than that is a large one.
const LARGE: usize = 24;

impl Grid {
    pub fn new(strokes: &[Stroke]) -> Self {
        Self::of(strokes.iter().map(bbox).collect())
    }

    fn of(boxes: Vec<[f32; 4]>) -> Self {
        let mut there = Bits::default();
        let mut b = [0f32, 0.0, 1.0, 1.0];
        for (i, x) in (0..).zip(&boxes).filter(|(_, x)| **x != EMPTY) {
            there.insert(i);
            b = [
                b[0].min(x[0]),
                b[1].min(x[1]),
                b[2].max(x[2]),
                b[3].max(x[3]),
            ];
        }
        let origin = [f64::from(b[0]), f64::from(b[1])];
        let size = [0, 1].map(|i| f64::from(b[i + 2]) - origin[i]);
        let cell = size.map(|v| (v / (MOST - 1) as f64).max(CELL));
        let [cols, rows] = [0, 1].map(|i| (size[i] / cell[i]) as usize + 1);
        let mut g = Self {
            found: vec![0; boxes.len().div_ceil(64)],
            cells: vec![Vec::new(); cols * rows],
            large: Vec::new(),
            boxes,
            origin,
            cell,
            cols,
            rows,
            made_for: there.len(),
            stale: false,
            there,
        };
        let all: Vec<u32> = g.there.iter().collect();
        all.into_iter().for_each(|i| g.enter(i));
        g
    }

    /// Puts a stroke into its cells.
    fn enter(&mut self, i: u32) {
        let (x0, y0, x1, y1) = self.span(&self.boxes[i as usize].map(f64::from));
        if (x1 + 1 - x0) * (y1 + 1 - y0) > LARGE {
            self.large.push(i);
            return;
        }
        for y in y0..=y1 {
            for x in x0..=x1 {
                self.cells[y * self.cols + x].push(i);
            }
        }
    }

    fn span(&self, b: &[f64; 4]) -> (usize, usize, usize, usize) {
        let cell = |v: f64, i: usize, n: usize| {
            (((v - self.origin[i]) / self.cell[i]).max(0.0) as usize).min(n - 1)
        };
        (
            cell(b[0], 0, self.cols),
            cell(b[1], 1, self.rows),
            cell(b[2], 0, self.cols),
            cell(b[3], 1, self.rows),
        )
    }

    pub fn bbox(&self, i: u32) -> [f32; 4] {
        self.boxes[i as usize]
    }

    /// The next free index belongs to a stroke that comes later, with `insert`.
    pub fn reserve(&mut self) {
        self.boxes.push(EMPTY);
        self.found.resize(self.boxes.len().div_ceil(64), 0);
    }

    /// Adds stroke `i`, or moves it. A new stroke must get the next free index.
    pub fn insert(&mut self, i: u32, b: [f32; 4]) {
        if i as usize == self.boxes.len() {
            self.boxes.push(b);
            self.found.resize(self.boxes.len().div_ceil(64), 0);
        } else {
            self.remove(i);
            self.boxes[i as usize] = b;
        }
        if b == EMPTY {
            return;
        }
        self.there.insert(i);
        if self.stale {
            return;
        }
        if self.there.len() > FEW.max(self.made_for * 2) {
            // What was there when the cells were made says little of where the strokes are now: a new drawing was empty then,
            // and had a single one.
            *self = Self::of(std::mem::take(&mut self.boxes));
            return;
        }
        self.enter(i);
    }

    /// Like `insert` for very many where nobody looks: they are put into their cells all at once, with the next `query`.
    pub fn insert_later(&mut self, i: u32, b: [f32; 4]) {
        self.stale = true;
        self.insert(i, b);
    }

    /// Hides stroke `i` from queries. Its index stays taken.
    pub fn remove(&mut self, i: u32) {
        let b = std::mem::replace(&mut self.boxes[i as usize], EMPTY);
        if b == EMPTY {
            return;
        }
        self.there.remove(i);
        if self.stale {
            return;
        }
        let (x0, y0, x1, y1) = self.span(&b.map(f64::from));
        if (x1 + 1 - x0) * (y1 + 1 - y0) > LARGE {
            self.large.retain(|&j| j != i);
            return;
        }
        for y in y0..=y1 {
            for x in x0..=x1 {
                self.cells[y * self.cols + x].retain(|&j| j != i);
            }
        }
    }

    /// False for a stroke that was removed.
    pub fn has(&self, i: u32) -> bool {
        self.boxes[i as usize] != EMPTY
    }

    /// Like `remove`, but goes through each cell only once.
    pub fn remove_all(&mut self, ids: &[u32]) {
        let (mut cells, mut large) = (Bits::default(), false);
        for &i in ids {
            let b = std::mem::replace(&mut self.boxes[i as usize], EMPTY);
            if b == EMPTY {
                continue;
            }
            self.there.remove(i);
            if self.stale {
                continue;
            }
            let (x0, y0, x1, y1) = self.span(&b.map(f64::from));
            if (x1 + 1 - x0) * (y1 + 1 - y0) > LARGE {
                large = true;
                continue;
            }
            for y in y0..=y1 {
                for x in x0..=x1 {
                    cells.insert((y * self.cols + x) as u32);
                }
            }
        }
        let there = &self.there;
        if large {
            self.large.retain(|&j| there.has(j));
        }
        for c in cells.iter() {
            self.cells[c as usize].retain(|&j| there.has(j));
        }
    }

    /// Fills `out` with the indices whose bounding box touches `view`, in draw order.
    pub fn query(&mut self, view: &[f64; 4], out: &mut Vec<u32>) {
        out.clear();
        if self.stale {
            *self = Self::of(std::mem::take(&mut self.boxes));
        }
        let (x0, y0, x1, y1) = self.span(view);
        // Looking at every box in order is faster than collecting and sorting many of them.
        if (x1 + 1 - x0) * (y1 + 1 - y0) * 5 > self.cols * self.rows {
            let seen = |i: &u32| overlaps(&self.boxes[*i as usize], view);
            out.extend(self.there.iter().filter(seen));
            return;
        }
        // One bit per stroke removes duplicates and sorts at the same time.
        for y in y0..=y1 {
            for &i in self.cells[y * self.cols + x0..=y * self.cols + x1]
                .iter()
                .flatten()
            {
                self.found[i as usize / 64] |= 1 << (i % 64);
            }
        }
        for &i in &self.large {
            self.found[i as usize / 64] |= 1 << (i % 64);
        }
        for (word, bits) in (0..).zip(&mut self.found) {
            let mut b = std::mem::take(bits);
            while b != 0 {
                let i = word * 64 + b.trailing_zeros();
                b &= b - 1;
                if overlaps(&self.boxes[i as usize], view) {
                    out.push(i);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Id;

    /// Whatever comes and goes, the same is found as if every box was looked at.
    #[test]
    fn what_is_found_is_what_is_there() {
        let mut g = Grid::new(&[]);
        let mut all: Vec<[f32; 4]> = Vec::new();
        let mut n = 1u64;
        let mut next = |below: u64| {
            n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            ((n >> 33) % below) as f32
        };
        for round in 0..4000 {
            let (x, y) = (next(9000) - 3000.0, next(7000) - 1000.0);
            let size = if next(20) == 0.0 { 6000.0 } else { 40.0 };
            let b = [x, y, x + next(900) / 900.0 * size, y + next(900) / 900.0 * size];
            let i = next(all.len() as u64 + 1) as usize;
            match next(5) as u32 {
                0 if i < all.len() => {
                    g.remove(i as u32);
                    all[i] = EMPTY;
                }
                1 if i < all.len() && round % 3 == 0 => {
                    g.insert_later(i as u32, b);
                    all[i] = b;
                }
                1 if i < all.len() => {
                    g.insert(i as u32, b);
                    all[i] = b;
                }
                2 if round % 50 == 0 => {
                    let some: Vec<u32> = (0..all.len() as u32).filter(|i| i % 3 == 0).collect();
                    g.remove_all(&some);
                    some.iter().for_each(|&i| all[i as usize] = EMPTY);
                }
                _ => {
                    g.insert(all.len() as u32, b);
                    all.push(b);
                }
            }
            if round % 7 == 0 {
                let (x, y) = (next(9000) - 3000.0, next(7000) - 1000.0);
                let size = [100.0, 800.0, 20_000.0][next(3) as usize];
                let view = [x, y, x + size, y + size].map(f64::from);
                let mut found = Vec::new();
                g.query(&view, &mut found);
                let right = (0..all.len() as u32).filter(|&i| overlaps(&all[i as usize], &view));
                assert!(found.iter().copied().eq(right), "after {round}");
            }
        }
    }

    #[test]
    fn a_stroke_far_out_costs_no_memory() {
        let mut all = crate::workload::generate(200, 7, false);
        let far = |v: f32| Stroke {
            points: vec![[v, -v], [v * 1.01, -v]],
            ..all[0].clone()
        };
        all.extend([far(1e9), far(-3e12)]);
        let mut g = Grid::new(&all);
        assert!(g.cells.len() <= MOST * MOST);
        let mut out = Vec::new();
        g.query(&[0.9e9, -1.1e9, 1.1e9, -0.9e9], &mut out);
        assert_eq!(out, [200]);
        g.query(&[0.0, 0.0, 2560.0, 1600.0], &mut out);
        assert!(!out.is_empty() && !out.contains(&200) && !out.contains(&201));
    }

    #[test]
    fn box_holds_the_whole_curve() {
        // Points far apart with sharp turns, as from a fast hand.
        let at = |i: i32| [(i * 37 % 11) as f32 * 90.0, (i * 53 % 13) as f32 * 70.0];
        let s = Stroke {
            points: (0..40).map(at).collect(),
            width: 4.0,
            color: [0, 0, 0, 255],
            pressure: Vec::new(),
            curve: true,
            handles: Vec::new(),
            id: Id::NONE,
            extra: None,
        };
        let hull = bbox(&Stroke {
            curve: false,
            ..s.clone()
        });
        let mut beyond = false;
        crate::curve::flatten(&s, 1e-3, |p, _| {
            let v = [p[0] - 2.0, p[1] - 2.0, p[0] + 2.0, p[1] + 2.0];
            let within = |b: &[f32; 4]| {
                (0..2).all(|k| v[k] >= f64::from(b[k]) - 1e-3)
                    && (2..4).all(|k| v[k] <= f64::from(b[k]) + 1e-3)
            };
            assert!(within(&bbox(&s)));
            beyond |= !within(&hull);
        });
        assert!(
            beyond,
            "the test needs a curve that leaves the hull of its points"
        );
    }
    use crate::{camera::*, workload::generate};

    #[test]
    fn insert_and_remove() {
        let s = generate(200, 42, false);
        let mut g = Grid::new(&s[..100]);
        (100..200).for_each(|i| g.insert(i, bbox(&s[i as usize])));
        (0..20).for_each(|i| g.remove(i));
        g.remove_all(&(20..50).collect::<Vec<_>>());
        g.insert(7, bbox(&s[60]));
        let (mut all, view) = (Vec::new(), [0.0, 0.0, 900.0, 900.0]);
        g.query(&view, &mut all);
        let at = |i: u32| if i == 7 { 60 } else { i as usize };
        let brute: Vec<u32> = (0..200)
            .filter(|&i| (i == 7 || i >= 50) && overlaps(&bbox(&s[at(i)]), &view))
            .collect();
        assert_eq!(all, brute);
    }

    #[test]
    fn grid_equals_brute_force() {
        let s = generate(3_000, 42, false);
        let mut g = Grid::new(&s);
        let cams = Cameras::new(2560, 1600);
        let mut out = Vec::new();
        for sc in [Scenario::Pan, Scenario::Zoom] {
            for f in (0..sc.frames()).step_by(37) {
                let v = cams.at(sc, f).view(2560, 1600);
                g.query(&v, &mut out);
                let brute: Vec<u32> = (0..s.len() as u32)
                    .filter(|&i| overlaps(&bbox(&s[i as usize]), &v))
                    .collect();
                assert_eq!(out, brute, "{} frame {f}", sc.name());
            }
        }
    }
}

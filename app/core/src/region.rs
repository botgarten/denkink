//! What lines go around at a place, whoever drew them and in how many strokes: as if one poured color there. Small
//! openings between the end of a line and the next one count as closed.

use std::collections::VecDeque;

type P = [f64; 2];

/// Something that holds the color back.
pub struct Wall {
    pub points: Vec<P>,
    /// Half its width.
    pub half: f64,
}

pub struct Region {
    /// Around it, from the middle of one line to the next. Closed, without the first point at the end.
    pub outline: Vec<P>,
    /// The walls that it touches, the longest part first.
    pub walls: Vec<usize>,
    pub size: f64,
}

/// Openings are looked for up to these sizes, in points.
const GAPS: [f64; 6] = [0.0, 6.0, 12.0, 24.0, 48.0, 90.0];
/// But not larger than this part of the side of what they lead into.
const OPEN: f64 = 0.3;
/// An opening counts if what is behind it is smaller than this part of the rest.
const MUCH: f64 = 0.75;
/// Cells along the longer side: to find it, and then to draw it.
const COARSE: f64 = 640.0;
const FINE: f64 = 900.0;
/// So much of what is seen is looked at, one after the other.
const NEARER: [f64; 3] = [0.2, 0.6, 2.0];
/// What is smaller than so many points along a side is nothing that somebody means.
const LEAST: f64 = 5.0;

fn far(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn onto(p: P, a: P, b: P) -> P {
    let way = [b[0] - a[0], b[1] - a[1]];
    let long = way[0] * way[0] + way[1] * way[1];
    let t = ((p[0] - a[0]) * way[0] + (p[1] - a[1]) * way[1]) / long.max(f64::MIN_POSITIVE);
    let t = t.clamp(0.0, 1.0);
    [a[0] + way[0] * t, a[1] + way[1] * t]
}

/// From the ends of lines to whatever is nearest, how far that is and which wall ends there.
fn bridges(walls: &[Wall], most: f64) -> Vec<([P; 2], f64, usize)> {
    let mut out = Vec::new();
    let boxes: Vec<[f64; 4]> = walls.iter().map(|w| frame(&w.points)).collect();
    for (i, w) in walls.iter().enumerate() {
        let n = w.points.len();
        if n < 2 {
            continue;
        }
        for last in [false, true] {
            let end = if last { w.points[n - 1] } else { w.points[0] };
            let mut best: Option<(f64, P)> = None;
            let mut see = |q: P, half: f64| {
                let d = far(end, q) - half;
                if d < most && best.is_none_or(|b| d < b.0) {
                    best = Some((d, q));
                }
            };
            for (k, other) in walls.iter().enumerate() {
                let b = boxes[k];
                let room = most + other.half;
                if (0..2).any(|c| end[c] < b[c] - room || end[c] > b[c + 2] + room) {
                    continue;
                }
                if k != i {
                    for s in other.points.windows(2) {
                        see(onto(end, s[0], s[1]), other.half);
                    }
                    continue;
                }
                // Its own line is always near its end. What counts is where it comes back.
                let mut way = 0.0;
                let at = |j: usize| w.points[if last { n - 1 - j } else { j }];
                for j in 1..n {
                    let (a, b) = (at(j - 1), at(j));
                    let q = onto(end, a, b);
                    if way + far(a, q) > 3.0 * far(end, q) + 4.0 * w.half {
                        see(q, w.half);
                    }
                    way += far(a, b);
                }
            }
            if let Some((d, q)) = best.filter(|b| b.0 > -w.half) {
                out.push(([end, q], d.max(0.0), i));
            }
        }
    }
    out
}

fn frame(p: &[P]) -> [f64; 4] {
    let edge = |k: usize, f: fn(f64, f64) -> f64, from: f64| p.iter().map(|p| p[k]).fold(from, f);
    [
        edge(0, f64::min, f64::MAX),
        edge(1, f64::min, f64::MAX),
        edge(0, f64::max, f64::MIN),
        edge(1, f64::max, f64::MIN),
    ]
}

/// Cells over a part of the canvas. 0: free, otherwise the wall there and one more.
struct Grid {
    from: P,
    cell: f64,
    w: usize,
    h: usize,
    cells: Vec<u32>,
}

impl Grid {
    fn new(f: [f64; 4], along: f64) -> Self {
        let size = [f[2] - f[0], f[3] - f[1]];
        let cell = size[0].max(size[1]) / along;
        let [w, h] = size.map(|v| (v / cell).ceil().max(3.0) as usize);
        Self {
            from: [f[0], f[1]],
            cell,
            w,
            h,
            cells: vec![0; w * h],
        }
    }

    fn at(&self, p: P) -> Option<usize> {
        let [x, y] = [0, 1].map(|k| ((p[k] - self.from[k]) / self.cell).floor());
        let inside = x >= 0.0 && y >= 0.0 && x < self.w as f64 && y < self.h as f64;
        inside.then(|| y as usize * self.w + x as usize)
    }

    /// Nothing gets through a line, however thin it is.
    fn line(&mut self, [a, b]: [P; 2], half: f64, mark: u32) {
        let r = half.max(self.cell * 0.75);
        let low = [0, 1].map(|k| (a[k].min(b[k]) - r - self.from[k]) / self.cell);
        let high = [0, 1].map(|k| (a[k].max(b[k]) + r - self.from[k]) / self.cell);
        let clip = |v: f64, n: usize| v.floor().clamp(0.0, n as f64) as usize;
        let rows = clip(low[1], self.h)..clip(high[1] + 1.0, self.h);
        let upright = b[1] - a[1];
        for y in rows {
            let middle = self.from[1] + (y as f64 + 0.5) * self.cell;
            // Only where the line is at about this height.
            let (mut from, mut to) = (low[0], high[0]);
            if upright.abs() > 1e-9 * self.cell {
                let part = |y: f64| ((y - a[1]) / upright).clamp(0.0, 1.0);
                let x = [middle - r, middle + r].map(|y| a[0] + (b[0] - a[0]) * part(y));
                from = from.max((x[0].min(x[1]) - r - self.from[0]) / self.cell);
                to = to.min((x[0].max(x[1]) + r - self.from[0]) / self.cell);
            }
            for x in clip(from, self.w)..clip(to + 1.0, self.w) {
                let p = [self.from[0] + (x as f64 + 0.5) * self.cell, middle];
                let cell = &mut self.cells[y * self.w + x];
                // A bridge is only where nothing else is.
                if (*cell == 0 || mark != u32::MAX) && far(p, onto(p, a, b)) <= r {
                    *cell = mark;
                }
            }
        }
    }

    fn beside(&self, i: usize) -> [Option<usize>; 4] {
        let (x, y) = (i % self.w, i / self.w);
        [
            (x > 0).then(|| i - 1),
            (x + 1 < self.w).then(|| i + 1),
            (y > 0).then(|| i - self.w),
            (y + 1 < self.h).then(|| i + self.w),
        ]
    }

    /// All free cells that can be reached. None if that leads out of the grid.
    fn pour(&self, from: usize) -> Option<Vec<bool>> {
        if self.cells[from] != 0 {
            return None;
        }
        let mut wet = vec![false; self.cells.len()];
        wet[from] = true;
        let mut next = vec![from];
        while let Some(i) = next.pop() {
            for k in self.beside(i) {
                let k = k?;
                if self.cells[k] == 0 && !wet[k] {
                    wet[k] = true;
                    next.push(k);
                }
            }
        }
        Some(wet)
    }

    /// All free cells that can be reached, also those at the edge.
    fn reached(&self, from: usize) -> Vec<bool> {
        self.spread(from, |i| self.cells[i] == 0)
    }

    fn spread(&self, from: usize, free: impl Fn(usize) -> bool) -> Vec<bool> {
        let mut wet = vec![false; self.cells.len()];
        wet[from] = true;
        let mut next = vec![from];
        while let Some(i) = next.pop() {
            for k in self.beside(i).into_iter().flatten() {
                if !wet[k] && free(k) {
                    wet[k] = true;
                    next.push(k);
                }
            }
        }
        wet
    }

    /// Of several wet parts the largest.
    fn largest(&self, wet: &[bool]) -> Vec<bool> {
        let mut left = wet.to_vec();
        let mut best = (0, Vec::new());
        while let Some(i) = left.iter().position(|w| *w) {
            let part = self.spread(i, |k| left[k]);
            let count = part.iter().filter(|w| **w).count();
            left.iter_mut().zip(&part).for_each(|(l, p)| *l &= !p);
            if count > best.0 {
                best = (count, part);
            }
        }
        best.1
    }

    /// Goes on to the middle of the lines around, and says which ones those are.
    fn soak(&self, wet: &mut [bool], walls: &[Wall]) -> Vec<usize> {
        let mut touched = vec![0usize; walls.len()];
        let mut edge: VecDeque<(usize, f64)> = VecDeque::new();
        let dry = |wet: &[bool], i: usize| self.beside(i).into_iter().flatten().any(|k| !wet[k]);
        edge.extend(
            (0..wet.len())
                .filter(|&i| wet[i] && dry(wet, i))
                .map(|i| (i, 0.0)),
        );
        while let Some((i, gone)) = edge.pop_front() {
            for k in self.beside(i).into_iter().flatten() {
                let Some(wall) = (self.cells[k] as usize).checked_sub(1) else {
                    continue;
                };
                if wet[k] {
                    continue;
                }
                let half = walls.get(wall).map_or(0.0, |w| w.half);
                if gone == 0.0
                    && let Some(t) = touched.get_mut(wall)
                {
                    *t += 1;
                }
                if gone < (half / self.cell).max(0.75) {
                    wet[k] = true;
                    edge.push_back((k, gone + 1.0));
                }
            }
        }
        let mut all: Vec<usize> = (0..walls.len()).filter(|&i| touched[i] > 0).collect();
        all.sort_by_key(|&i| std::cmp::Reverse(touched[i]));
        all
    }

    /// Along the outer edge of what is wet.
    fn outline(&self, wet: &[bool]) -> Vec<P> {
        let is = |x: i64, y: i64| {
            let inside = x >= 0 && y >= 0 && x < self.w as i64 && y < self.h as i64;
            inside && wet[y as usize * self.w + x as usize]
        };
        let Some(first) = wet.iter().position(|w| *w) else {
            return Vec::new();
        };
        // The first one in reading order: above and left of it is nothing. What is wet stays on the right.
        let start = ((first % self.w) as i64, (first / self.w) as i64);
        let (mut at, mut way) = (start, (1i64, 0i64));
        let mut out = Vec::new();
        loop {
            out.push([at.0, at.1].map(|v| v as f64));
            at = (at.0 + way.0, at.1 + way.1);
            // The cells ahead, to the left and to the right.
            let ahead = |side: i64| {
                let (dx, dy) = way;
                let x = at.0 + (dx - 1) / 2 + if dx == 0 { (-dy * side - 1) / 2 } else { 0 };
                let y = at.1 + (dy - 1) / 2 + if dy == 0 { (dx * side - 1) / 2 } else { 0 };
                is(x, y)
            };
            let (left, right) = (ahead(-1), ahead(1));
            way = match (left, right) {
                (_, false) => (-way.1, way.0),
                (true, true) => (way.1, -way.0),
                (false, true) => way,
            };
            if (at, way) == (start, (1, 0)) || out.len() > 8 * wet.len() {
                break;
            }
        }
        let place = |p: &P| [0, 1].map(|k| self.from[k] + p[k] * self.cell);
        out.iter().map(place).collect()
    }
}

/// As few points as say about the same.
fn simple(ring: &[P], near: f64) -> Vec<P> {
    fn part(p: &[P], near: f64, out: &mut Vec<P>) {
        let (a, b) = (p[0], p[p.len() - 1]);
        let away = |i: &usize| far(p[*i], onto(p[*i], a, b));
        let worst = (1..p.len() - 1).max_by(|i, k| away(i).total_cmp(&away(k)));
        match worst.filter(|i| away(i) > near) {
            Some(i) => {
                part(&p[..=i], near, out);
                part(&p[i..], near, out);
            }
            None => out.push(a),
        }
    }
    if ring.len() < 4 {
        return ring.to_vec();
    }
    // Where stairs were is a slope.
    let n = ring.len();
    let mean = |i: usize| [0, 1].map(|k| (ring[i][k] + ring[(i + 1) % n][k]) / 2.0);
    let ring: Vec<P> = (0..n).map(mean).collect();
    let across = (0..n).max_by(|&i, &k| far(ring[0], ring[i]).total_cmp(&far(ring[0], ring[k])));
    let across = across.unwrap_or(0).max(1);
    let mut out = Vec::new();
    part(&ring[..=across], near, &mut out);
    let mut back = ring[across..].to_vec();
    back.push(ring[0]);
    part(&back, near, &mut out);
    out
}

pub fn size(ring: &[P]) -> f64 {
    let next = ring.iter().cycle().skip(1);
    let all = ring.iter().zip(next);
    (all.map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>() / 2.0).abs()
}

fn poured(
    walls: &[Wall],
    over: &[([P; 2], f64, usize)],
    at: P,
    window: [f64; 4],
    along: f64,
) -> Option<Region> {
    let g = grid(walls, over, window, along);
    let mut wet = g.pour(g.at(at)?)?;
    let walls = g.soak(&mut wet, walls);
    let outline = simple(&g.outline(&wet), g.cell * 0.8);
    let size = size(&outline);
    (outline.len() > 2).then_some(Region {
        outline,
        walls,
        size,
    })
}

fn grid(walls: &[Wall], over: &[([P; 2], f64, usize)], window: [f64; 4], along: f64) -> Grid {
    let mut g = Grid::new(window, along);
    for (i, w) in walls.iter().enumerate() {
        for s in w.points.windows(2) {
            g.line([s[0], s[1]], w.half, i as u32 + 1);
        }
    }
    for (line, ..) in over {
        g.line(*line, 0.0, u32::MAX);
    }
    g
}

/// `view`: what is seen. `pt`: a point of the screen.
pub fn find(walls: &[Wall], at: P, view: [f64; 4], pt: f64) -> Option<Region> {
    let all = bridges(walls, GAPS[GAPS.len() - 1] * pt);
    // Near the place first, where one cell is small.
    NEARER.iter().find_map(|part| {
        let half = [0, 1].map(|k| (view[k + 2] - view[k]) / 2.0 * part);
        let window = [
            at[0] - half[0],
            at[1] - half[1],
            at[0] + half[0],
            at[1] + half[1],
        ];
        find_in(walls, &all, at, window, pt)
    })
}

fn find_in(
    walls: &[Wall],
    all: &[([P; 2], f64, usize)],
    at: P,
    window: [f64; 4],
    pt: f64,
) -> Option<Region> {
    let mut best: Option<(Region, f64)> = None;
    let mut before = usize::MAX;
    for gap in GAPS {
        let over: Vec<_> = all.iter().filter(|b| b.1 <= gap * pt).copied().collect();
        if over.len() == before {
            continue;
        }
        before = over.len();
        let Some(new) = poured(walls, &over, at, window, COARSE) else {
            continue;
        };
        let side = new.size.sqrt();
        let open = over.iter().map(|b| b.1).fold(0.0, f64::max);
        if side < LEAST * pt || open > OPEN * side {
            continue;
        }
        if best.as_ref().is_none_or(|(b, _)| new.size < MUCH * b.size) {
            best = Some((new, gap));
        }
    }
    let (found, gap) = best?;
    // Once more, as fine as it is large.
    let b = frame(&found.outline);
    let room = (b[2] - b[0]).max(b[3] - b[1]) * 0.08;
    let near = [b[0] - room, b[1] - room, b[2] + room, b[3] + room];
    let over: Vec<_> = all.iter().filter(|b| b.1 <= gap * pt).copied().collect();
    let fine = poured(walls, &over, at, near, FINE);
    Some(fine.unwrap_or(found))
}

/// What some lines go around together, wherever that is: a house with its roof.
pub fn figure(walls: &[Wall]) -> Option<Region> {
    let b = walls.iter().map(|w| frame(&w.points));
    let b = b.reduce(|a, b| {
        [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]
    })?;
    let long = (b[2] - b[0]).max(b[3] - b[1]);
    if !long.is_finite() || long <= 0.0 {
        return None;
    }
    let half = walls.iter().map(|w| w.half).fold(0.0, f64::max);
    let room = long * 0.05 + half * 2.0;
    let window = [b[0] - room, b[1] - room, b[2] + room, b[3] + room];
    let all = bridges(walls, long * 0.3);
    for part in [0.0, 0.02, 0.05, 0.1, 0.2, 0.3] {
        let over: Vec<_> = all.iter().filter(|b| b.1 <= part * long).copied().collect();
        let g = grid(walls, &over, window, COARSE);
        let out = g.reached(0);
        let mut wet: Vec<bool> = (0..out.len()).map(|i| g.cells[i] == 0 && !out[i]).collect();
        let much = wet.iter().filter(|w| **w).count() as f64 * g.cell * g.cell;
        let open = over.iter().map(|b| b.1).fold(0.0, f64::max);
        if much < long * long * 0.02 || open > OPEN * much.sqrt() {
            continue;
        }
        let walls = g.soak(&mut wet, walls);
        let outline = simple(&g.outline(&g.largest(&wet)), g.cell * 0.8);
        let size = size(&outline);
        return (outline.len() > 2).then_some(Region {
            outline,
            walls,
            size,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: [f64; 4] = [-500.0, -400.0, 500.0, 400.0];

    fn wall(points: &[P]) -> Wall {
        Wall {
            points: points.to_vec(),
            half: 1.0,
        }
    }

    fn arc(m: P, r: f64, from: f64, to: f64) -> Wall {
        let at = |i: i32| {
            let a = (from + (to - from) * f64::from(i) / 60.0).to_radians();
            [m[0] + r * a.cos(), m[1] + r * a.sin()]
        };
        wall(&(0..=60).map(at).collect::<Vec<_>>())
    }

    fn about(r: &Region, size: f64) {
        assert!((r.size / size - 1.0).abs() < 0.03, "{} {size}", r.size);
    }

    #[test]
    fn four_lines_are_a_box() {
        // The lines go a little too far, or not quite far enough.
        let walls = [
            wall(&[[-104.0, -50.0], [97.0, -50.0]]),
            wall(&[[100.0, -55.0], [100.0, 46.0]]),
            wall(&[[104.0, 50.0], [-95.0, 50.0]]),
            wall(&[[-100.0, 53.0], [-100.0, -44.0]]),
        ];
        let r = find(&walls, [10.0, 5.0], VIEW, 1.0).unwrap();
        about(&r, 200.0 * 100.0);
        assert_eq!(r.walls.len(), 4);
        for p in &r.outline {
            let off = (p[0].abs() - 100.0).abs().min((p[1].abs() - 50.0).abs());
            assert!(off < 1.6, "{p:?}");
        }
        assert!(find(&walls, [200.0, 5.0], VIEW, 1.0).is_none());
        // On a line is nowhere.
        assert!(find(&walls, [100.0, 5.0], VIEW, 1.0).is_none());
    }

    /// A ring with an opening in a large box: the ring is meant, not everything around it.
    #[test]
    fn a_small_opening_does_not_let_the_color_out() {
        let large = [
            [-300.0, -300.0],
            [300.0, -300.0],
            [300.0, 300.0],
            [-300.0, 300.0],
            [-300.0, -300.0],
        ];
        let full = std::f64::consts::PI * 80.0 * 80.0;
        for open in [0.0, 4.0, 15.0, 28.0] {
            let walls = [wall(&large), arc([0.0; 2], 80.0, open, 360.0)];
            let r = find(&walls, [0.0; 2], VIEW, 1.0).unwrap();
            about(&r, full);
            assert_eq!(r.walls[0], 1, "{open}");
            // Beside it, everything else is.
            let r = find(&walls, [200.0, 200.0], VIEW, 1.0).unwrap();
            about(&r, 360_000.0);
        }
        // Half a ring is none.
        let walls = [wall(&large), arc([0.0; 2], 80.0, 0.0, 180.0)];
        about(&find(&walls, [0.0, 10.0], VIEW, 1.0).unwrap(), 360_000.0);
    }

    #[test]
    fn two_shapes_share_a_part() {
        let walls = [
            arc([-40.0, 0.0], 80.0, 0.0, 360.0),
            arc([40.0, 0.0], 80.0, 0.0, 360.0),
        ];
        let part = |p| find(&walls, p, VIEW, 1.0).unwrap().size;
        let (left, both, right) = (part([-80.0, 0.0]), part([0.0; 2]), part([80.0, 0.0]));
        assert!((left / right - 1.0).abs() < 0.02);
        let one = std::f64::consts::PI * 80.0 * 80.0;
        assert!(((left + both) / one - 1.0).abs() < 0.03, "{left} {both}");
    }

    #[test]
    fn a_house_has_a_roof() {
        let walls = [
            wall(&[[0.0, 0.0], [0.0, 100.0], [100.0, 100.0], [100.0, 4.0]]),
            wall(&[[0.0, 0.0], [97.0, 0.0]]),
            wall(&[[-3.0, 0.0], [50.0, -60.0], [103.0, 0.0]]),
            wall(&[[200.0, 20.0], [220.0, 40.0]]),
        ];
        about(&figure(&walls).unwrap(), 10_000.0 + 3_100.0);
        assert!(figure(&walls[2..]).is_none());
    }
}

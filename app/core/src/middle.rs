//! Letters of any font as strokes of a pen: the middle of the lines that a glyph is made of.
//!
//! The glyph is painted on a grid and thinned until only its middle is left, which is a net of lines. Spurs that only lead
//! into a corner are taken away, corners get their point back, and ends reach as far as they did. Lines that go on
//! straight where they meet others are one stroke.

type P = [f64; 2];

/// Cells for the height of a letter.
const FINE: f64 = 256.0;
/// Curves are as near to the line as this, in heights of a letter.
const NEAR: f64 = 0.0032;
/// Larger ones would take too long, and no letter is.
const MOST_CELLS: usize = 4_000_000;

/// Points of a line, and how the curve comes to each one and leaves it, as `Stroke::handles` has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way {
    pub points: Vec<P>,
    pub handles: Vec<[f64; 4]>,
    /// How thick it is, in heights of a letter.
    pub thick: f64,
}

/// As it comes from the grid.
#[derive(Clone, Debug, Default)]
struct Raw {
    points: Vec<P>,
    /// Of a dot, if that is not as thick as the lines.
    own: Option<f64>,
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: P, b: P, t: f64) -> P {
    [a[0] + b[0] * t, a[1] + b[1] * t]
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn len(a: P) -> f64 {
    a[0].hypot(a[1])
}

fn unit(a: P) -> P {
    let l = len(a).max(1e-12);
    [a[0] / l, a[1] / l]
}

fn back(a: P) -> P {
    [-a[0], -a[1]]
}

fn long(way: &[P]) -> f64 {
    way.windows(2).map(|w| len(sub(w[1], w[0]))).sum()
}

// --- The grid ---

struct Grid {
    w: usize,
    h: usize,
    on: Vec<bool>,
}

impl Grid {
    fn at(&self, i: usize) -> P {
        [(i % self.w) as f64 + 0.5, (i / self.w) as f64 + 0.5]
    }
}

/// The least and the largest cell of a glyph. None: there is nothing of it, or too much.
fn reach(rings: &[Vec<P>]) -> Option<(P, usize, usize)> {
    let all = || rings.iter().flatten();
    all().next()?;
    let edge = |i: usize, f: fn(f64, f64) -> f64| all().map(|p| p[i] * FINE).reduce(f);
    let (low, high) = (
        [edge(0, f64::min)?, edge(1, f64::min)?],
        [edge(0, f64::max)?, edge(1, f64::max)?],
    );
    let from = low.map(|v| v.floor() - 3.0);
    let size = [0, 1].map(|i| high[i] - from[i] + 5.0);
    (size.iter().all(|v| v.is_finite()) && size[0] * size[1] < MOST_CELLS as f64)
        .then(|| (from, size[0] as usize, size[1] as usize))
}

fn paint(rings: &[Vec<P>], from: P, w: usize, h: usize) -> Grid {
    let mut on = vec![false; w * h];
    let mut hits: Vec<(f64, i32)> = Vec::new();
    let cell = |p: P| [0, 1].map(|i| p[i] * FINE - from[i]);
    for y in 1..h - 1 {
        let middle = y as f64 + 0.5;
        hits.clear();
        for r in rings {
            for (a, b) in r.iter().zip(r.iter().cycle().skip(1)) {
                let (a, b) = (cell(*a), cell(*b));
                if (a[1] > middle) != (b[1] > middle) {
                    let x = a[0] + (b[0] - a[0]) * (middle - a[1]) / (b[1] - a[1]);
                    hits.push((x, if b[1] > a[1] { 1 } else { -1 }));
                }
            }
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut turns, mut left) = (0, 0.0);
        for &(x, turn) in &hits {
            if turns == 0 {
                left = x;
            }
            turns += turn;
            if turns == 0 {
                let a = (left + 0.5).floor().max(1.0) as usize;
                let b = (x + 0.5).floor().min(w as f64 - 1.0) as usize;
                if a < b {
                    on[y * w + a..y * w + b].fill(true);
                }
            }
        }
    }
    Grid { w, h, on }
}

/// How far each cell is from the nearest empty one. After Felzenszwalb and Huttenlocher, rows and columns on their own.
fn distance(g: &Grid) -> Vec<f32> {
    const FAR: f64 = 1e12;
    let mut all: Vec<f64> = g.on.iter().map(|o| if *o { FAR } else { 0.0 }).collect();
    let (mut low, mut from, mut out) = (Vec::new(), Vec::new(), Vec::new());
    let mut pass = |f: &mut [f64]| {
        low.clear();
        from.clear();
        out.clear();
        low.push(0usize);
        from.push(-FAR);
        for q in 1..f.len() {
            loop {
                let p = low[low.len() - 1];
                let s = f[q] + (q * q) as f64 - f[p] - (p * p) as f64;
                let s = s / (2.0 * (q as f64 - p as f64));
                if s <= from[from.len() - 1] && low.len() > 1 {
                    low.pop();
                    from.pop();
                } else {
                    low.push(q);
                    from.push(s);
                    break;
                }
            }
        }
        let mut k = 0;
        for q in 0..f.len() {
            while k + 1 < low.len() && from[k + 1] < q as f64 {
                k += 1;
            }
            out.push((q as f64 - low[k] as f64).powi(2) + f[low[k]]);
        }
        f.copy_from_slice(&out);
    };
    let mut column = vec![0.0; g.h];
    for x in 0..g.w {
        for (y, v) in column.iter_mut().enumerate() {
            *v = all[y * g.w + x];
        }
        pass(&mut column);
        for (y, v) in column.iter().enumerate() {
            all[y * g.w + x] = *v;
        }
    }
    all.chunks_mut(g.w).for_each(pass);
    all.iter()
        .map(|v| (v.sqrt() - 0.5).max(0.0) as f32)
        .collect()
}

/// After Guo and Hall.
fn thin(g: &mut Grid) {
    let w = g.w as isize;
    let round = [-w, -w + 1, 1, w + 1, w, w - 1, -1, -w - 1];
    let mut alive: Vec<usize> = (0..g.on.len()).filter(|i| g.on[*i]).collect();
    let mut gone = Vec::new();
    loop {
        let before = alive.len();
        for step in 0..2 {
            gone.clear();
            for &i in &alive {
                let [n, ne, e, se, s, sw, we, nw] = round.map(|d| g.on[i.wrapping_add_signed(d)]);
                let parts = [
                    !n && (ne || e),
                    !e && (se || s),
                    !s && (sw || we),
                    !we && (nw || n),
                ];
                let pairs = |p: [bool; 4]| p.into_iter().filter(|v| *v).count();
                let count = pairs([nw || n, ne || e, se || s, sw || we]).min(pairs([
                    n || ne,
                    e || se,
                    s || sw,
                    we || nw,
                ]));
                let keeps = if step == 0 {
                    (s || sw || !nw) && we
                } else {
                    (n || ne || !se) && e
                };
                if pairs(parts) == 1 && (2..=3).contains(&count) && !keeps {
                    gone.push(i);
                }
            }
            gone.iter().for_each(|i| g.on[*i] = false);
            alive.retain(|i| g.on[*i]);
        }
        if alive.len() == before {
            return;
        }
    }
}

/// Small pieces that are two or three dots beside each other and only touch. They are taken out, or a line would
/// become of them, and in Arabic that is another letter.
fn touching_dots(g: &mut Grid, far: &[f32]) -> Vec<(P, f64)> {
    let w = g.w;
    let mut seen = vec![false; g.on.len()];
    let mut out = Vec::new();
    for i in 0..g.on.len() {
        if !g.on[i] || seen[i] {
            continue;
        }
        let (mut todo, mut own) = (vec![i], Vec::new());
        seen[i] = true;
        while let Some(k) = todo.pop() {
            own.push(k);
            for j in [k - 1, k + 1, k - w, k + w] {
                if g.on[j] && !seen[j] {
                    seen[j] = true;
                    todo.push(j);
                }
            }
        }
        let most = own.iter().map(|k| far[*k]).fold(0.0, f32::max);
        if most < 3.0 || own.len() as f32 > most * most * 14.0 {
            continue;
        }
        let mut high: Vec<usize> = own
            .iter()
            .copied()
            .filter(|k| far[*k] > most * 0.8)
            .collect();
        high.sort_by(|a, b| far[*b].total_cmp(&far[*a]));
        let mut tops: Vec<(P, f64)> = Vec::new();
        for k in high {
            let p = g.at(k);
            if tops
                .iter()
                .all(|t| len(sub(t.0, p)) > f64::from(most) * 1.7)
            {
                tops.push((p, f64::from(far[k])));
            }
        }
        // Between them it has to be thinner, or it is a line.
        let waist = tops.windows(2).all(|t| {
            let m = add(t[0].0, sub(t[1].0, t[0].0), 0.5);
            let neck = f64::from(far[m[1] as usize * w + m[0] as usize]);
            // Too near to each other, or nothing between them: a small hook.
            let apart = len(sub(t[0].0, t[1].0)) > f64::from(most) * 2.0;
            apart && neck > 0.9 && neck < t[0].1 * 0.72
        });
        // Squares have a little more than a circle, and a small hook has much more.
        let round: f64 = tops.iter().map(|t| t.1 * t.1 * 4.6).sum();
        if tops.len() > 1 && waist && (own.len() as f64) < round {
            own.iter().for_each(|k| g.on[*k] = false);
            out.extend(tops.into_iter().map(|t| (t.0, t.1 * 0.85)));
        }
    }
    out
}

// --- The net ---

#[derive(Clone, Debug)]
struct Node {
    at: P,
    /// How far it is from there to the edge of the glyph.
    r: f64,
}

#[derive(Clone, Debug)]
struct Edge {
    ends: [usize; 2],
    way: Vec<P>,
    r: Vec<f64>,
    gone: bool,
}

impl Edge {
    /// Does something with its way as seen from one of its ends.
    fn from<T>(&mut self, end: usize, f: impl FnOnce(&mut Vec<P>) -> T) -> T {
        if end == 1 {
            self.way.reverse();
        }
        let out = f(&mut self.way);
        if end == 1 {
            self.way.reverse();
        }
        out
    }
}

fn net(g: &Grid, far: &[f32]) -> (Vec<Node>, Vec<Edge>) {
    const NONE: usize = usize::MAX;
    let w = g.w as isize;
    let sides = [-w, 1, w, -1, -w + 1, w + 1, w - 1, -w - 1];
    let ring = [-w, -w + 1, 1, w + 1, w, w - 1, -1, -w - 1];
    let on = |i: usize, d: isize| g.on[i.wrapping_add_signed(d)];
    let near = |i: usize| {
        let all = sides.iter().map(move |d| i.wrapping_add_signed(*d));
        all.filter(|j| g.on[*j])
    };
    let r = |i: usize| f64::from(far[i]);
    // Where lines end or meet. The cells around one of those are empty and full in turns more often.
    let is_node = |i: usize| {
        let n = near(i).count();
        let turns = (0..8).filter(|k| !on(i, ring[*k]) && on(i, ring[(k + 1) % 8]));
        n <= 1 || n >= 4 || turns.count() >= 3
    };
    let all: Vec<usize> = (0..g.on.len()).filter(|i| g.on[*i]).collect();
    let mut of = vec![NONE; g.on.len()];
    let mut nodes: Vec<Node> = Vec::new();
    for &i in &all {
        if of[i] != NONE || !is_node(i) {
            continue;
        }
        let (mut todo, mut own) = (vec![i], Vec::new());
        of[i] = nodes.len();
        while let Some(k) = todo.pop() {
            own.push(k);
            for j in near(k) {
                if of[j] == NONE && is_node(j) {
                    of[j] = nodes.len();
                    todo.push(j);
                }
            }
        }
        let part = 1.0 / own.len() as f64;
        nodes.push(Node {
            at: own.iter().fold([0.0; 2], |a, k| add(a, g.at(*k), part)),
            r: own.iter().map(|k| r(*k)).fold(0.0, f64::max),
        });
    }
    let mut seen = vec![false; g.on.len()];
    let mut edges = Vec::new();
    for &i in all.iter().filter(|i| of[**i] != NONE) {
        for first in near(i).collect::<Vec<_>>() {
            if of[first] != NONE || seen[first] {
                continue;
            }
            let start = of[i];
            let (mut way, mut rs) = (vec![nodes[start].at], vec![nodes[start].r]);
            let (mut before, mut now) = (i, first);
            let end = loop {
                seen[now] = true;
                way.push(g.at(now));
                rs.push(r(now));
                // Not at once back to where it came from.
                let ends = |j: &usize| {
                    of[*j] != NONE && *j != before && !(of[*j] == start && way.len() < 4)
                };
                if let Some(j) = near(now).find(ends) {
                    break of[j];
                }
                match near(now).find(|j| !seen[*j] && of[*j] == NONE) {
                    Some(j) => (before, now) = (now, j),
                    None => {
                        let other = near(now).find(|j| of[*j] != NONE && *j != before);
                        // Beside a line that is there already, which it only touches.
                        break match other {
                            Some(j) => of[j],
                            // A ring comes back to where it began.
                            None if len(sub(g.at(now), nodes[start].at)) < 2.0 * nodes[start].r => {
                                start
                            }
                            None => {
                                nodes.push(Node {
                                    at: g.at(now),
                                    r: r(now),
                                });
                                nodes.len() - 1
                            }
                        };
                    }
                }
            };
            way.push(nodes[end].at);
            rs.push(nodes[end].r);
            edges.push(Edge {
                ends: [start, end],
                way,
                r: rs,
                gone: false,
            });
        }
    }
    // Rings, where nothing ends and nothing meets.
    for &i in &all {
        if of[i] != NONE || seen[i] {
            continue;
        }
        let id = nodes.len();
        nodes.push(Node {
            at: g.at(i),
            r: r(i),
        });
        let (mut way, mut rs, mut now) = (vec![g.at(i)], vec![r(i)], i);
        seen[i] = true;
        while let Some(j) = near(now).find(|j| !seen[*j]) {
            seen[j] = true;
            way.push(g.at(j));
            rs.push(r(j));
            now = j;
        }
        way.push(g.at(i));
        rs.push(r(i));
        edges.push(Edge {
            ends: [id, id],
            way,
            r: rs,
            gone: false,
        });
    }
    (nodes, edges)
}

fn degrees(nodes: usize, edges: &[Edge]) -> Vec<usize> {
    let mut all = vec![0; nodes];
    for e in edges.iter().filter(|e| !e.gone) {
        e.ends.iter().for_each(|n| all[*n] += 1);
    }
    all
}

/// For each place the first one that it hangs together with.
fn pieces(nodes: usize, edges: &[Edge]) -> Vec<usize> {
    let mut all: Vec<usize> = (0..nodes).collect();
    loop {
        let before = all.clone();
        for e in edges {
            let [a, b] = e.ends;
            let least = all[a].min(all[b]);
            (all[a], all[b]) = (least, least);
        }
        if all == before {
            return all;
        }
    }
}

/// Takes away lines that only lead into a corner.
/// `half`: how far it is from the middle of most lines to their edge.
fn prune(nodes: &[Node], edges: &mut [Edge], half: f64) {
    for _ in 0..3 {
        let count = degrees(nodes.len(), edges);
        let mut any = false;
        for e in edges.iter_mut().filter(|e| !e.gone) {
            let [a, b] = e.ends;
            let (end, on) = match (count[a], count[b]) {
                (1, _) => (a, b),
                (_, 1) => (b, a),
                _ => continue,
            };
            if count[on] < 2 {
                continue;
            }
            // From the middle of a round end to its corner it is 1.41 of this far.
            // Where lines cross it is more than beside.
            let r = nodes[on].r.min(half * 1.15);
            let corner = len(sub(nodes[end].at, nodes[on].at)) < r * 1.5 + 0.5;
            // A short bar across a line has an end of its own beyond that line.
            let bar =
                nodes[end].r > half * 0.6 && long(&e.way) + nodes[end].r > nodes[on].r + half * 0.5;
            // A slanted end has one corner that is further away. The other one is gone by now.
            let slant = count[on] == 2
                && nodes[end].r < nodes[on].r * 0.5
                && len(sub(nodes[end].at, nodes[on].at)) < r * 2.1 + 0.5;
            if slant
                || !bar && (corner && nodes[end].r < nodes[on].r * 0.75 || long(&e.way) < r * 1.05)
            {
                e.gone = true;
                any = true;
            }
        }
        if !any {
            return;
        }
    }
}

/// How far it is from the middle of most of it to the edge.
fn usual(edges: &[Edge]) -> Option<f64> {
    let mut all: Vec<f64> = edges.iter().flat_map(|e| e.r.iter().copied()).collect();
    all.sort_by(f64::total_cmp);
    all.get(all.len() / 2).copied()
}

/// Places that are nearer to each other than the lines are thick become one.
fn join(nodes: &mut [Node], edges: &mut Vec<Edge>) {
    fn root(same: &[usize], mut i: usize) -> usize {
        while same[i] != i {
            i = same[i];
        }
        i
    }
    let count = degrees(nodes.len(), edges);
    let mut same: Vec<usize> = (0..nodes.len()).collect();
    for e in edges.iter_mut().filter(|e| !e.gone) {
        let [a, b] = e.ends;
        let meet = a != b && count[a] > 2 && count[b] > 2;
        if meet && long(&e.way) < 1.3 * nodes[a].r.max(nodes[b].r) {
            let (a, b) = (root(&same, a), root(&same, b));
            if a != b {
                same[b] = a;
                e.gone = true;
            }
        }
    }
    let mut sum = vec![([0.0; 2], 0.0, 0.0f64); nodes.len()];
    for (i, n) in nodes.iter().enumerate().filter(|n| count[n.0] > 0) {
        let s = &mut sum[root(&same, i)];
        *s = (add(s.0, n.at, 1.0), s.1 + 1.0, s.2.max(n.r));
    }
    for (n, s) in nodes.iter_mut().zip(sum).filter(|n| n.1.1 > 0.0) {
        *n = Node {
            at: s.0.map(|v| v / s.1),
            r: s.2,
        };
    }
    for e in edges.iter_mut() {
        e.ends = e.ends.map(|i| root(&same, i));
    }
    edges.retain(|e| !e.gone);
}

/// Without the steps of the grid.
fn smooth(way: &mut [P], closed: bool) {
    let n = way.len();
    if n < 5 {
        return;
    }
    let mean = |a: P, b: P, c: P| [0, 1].map(|k| (a[k] + 2.0 * b[k] + c[k]) / 4.0);
    for _ in 0..10 {
        let old = way.to_vec();
        for i in 1..n - 1 {
            way[i] = mean(old[i - 1], old[i], old[i + 1]);
        }
        if closed {
            way[0] = mean(old[n - 2], old[0], old[1]);
            way[n - 1] = way[0];
        }
    }
}

/// Goes on beyond the first point as the line bends over the next `reach`.
fn lead(way: &[P], reach: f64) -> impl Fn(f64) -> P + use<> {
    let (mut s, mut on) = (0.0, way.len() - 1);
    for i in 1..way.len() {
        s += len(sub(way[i], way[i - 1]));
        if s >= reach {
            on = i;
            break;
        }
    }
    let (start, mid, end) = (way[0], way[on / 2], way[on]);
    let l = len(sub(end, start)).max(1.0);
    let chord = unit(sub(start, end));
    let side = [-chord[1], chord[0]];
    let bow = dot(sub(mid, add(start, sub(end, start), 0.5)), side);
    // Less than that is only the grid.
    let bow = if bow.abs() < 0.7 + l * 0.008 {
        0.0
    } else {
        bow
    };
    let bend = (-8.0 * bow / (l * l)).clamp(-0.06, 0.06);
    let first = bend * l / 2.0;
    move |t: f64| {
        let (sin, cos) = (first + bend * t / 2.0).clamp(-1.2, 1.2).sin_cos();
        add(add(start, chord, t * cos), side, t * sin)
    }
}

type Far<'a> = &'a dyn Fn(P) -> f64;

/// What is thinned ends in one of the corners of a straight end. That part goes, and the line goes on to where a round
/// end just reaches the edge.
fn finish(way: &mut Vec<P>, far: Far, half: f64) {
    let all = long(way);
    if way.len() < 4 || all < half * 1.5 {
        return;
    }
    let at = |way: &[P], l: f64| {
        let mut s = 0.0;
        let passed = way.windows(2).position(|w| {
            s += len(sub(w[1], w[0]));
            s >= l
        });
        passed.map_or(way.len() - 1, |i| i + 1)
    };
    let r = far(way[at(way, (half * 2.2).min(all * 0.45))]).max(half * 0.5);
    way.drain(..at(way, (r * 1.7).min(all * 0.25)));
    let reach = |on: &dyn Fn(f64) -> P| {
        let steps = (1..).map(|k| f64::from(k) * 0.5);
        let inside = steps.take_while(|t| *t <= r * 8.0 && far(on(*t)) > 0.6);
        inside.last().unwrap_or(0.0)
    };
    let bent = lead(way, (r * 3.0).min(all * 0.5));
    // Where it was bent by a corner nearby, it would leave the glyph at its side.
    let way_on = unit(sub(way[0], way[at(way, (r * 1.2).min(all * 0.3))]));
    let start = way[0];
    let straight = move |t: f64| add(start, way_on, t);
    let (a, b) = (reach(&bent), reach(&straight));
    let on: &dyn Fn(f64) -> P = if b > a + r * 0.6 { &straight } else { &bent };
    let mut t = (a.max(if b > a + r * 0.6 { b } else { 0.0 }) + 0.5 - r).max(0.0);
    let mut front = Vec::new();
    while t > 0.0 {
        front.push(on(t));
        t -= 2.0;
    }
    front.append(way);
    *way = front;
}

/// Thinning makes corners round. Where a line turns within a short way, and the glyph has room for it, it gets its corner
/// back.
fn sharpen(way: &mut Vec<P>, far: Far) {
    let mut i = 1;
    while way.len() >= 8 && i + 1 < way.len() {
        let w = &way[..];
        let r = far(w[i]).max(2.0);
        let walk = |mut k: usize, back: bool, l: f64| {
            let mut s = 0.0;
            while s < l {
                let j = match back {
                    true if k > 0 => k - 1,
                    false if k + 1 < w.len() => k + 1,
                    _ => break,
                };
                s += len(sub(w[j], w[k]));
                k = j;
            }
            k
        };
        let (a, b) = (walk(i, true, r * 1.5), walk(i, false, r * 1.5));
        let (a0, b1) = (walk(a, true, r * 1.6), walk(b, false, r * 1.6));
        i += 1;
        if a0 == a || b == b1 {
            continue;
        }
        let (u, v) = (unit(sub(w[a], w[a0])), unit(sub(w[b1], w[b])));
        let here = dot(unit(sub(w[i - 1], w[a])), unit(sub(w[b], w[i - 1])));
        let cross = u[0] * v[1] - u[1] * v[0];
        if dot(u, v) > 0.62 || here > 0.93 || cross.abs() < 0.2 {
            continue;
        }
        let d = sub(w[b], w[a]);
        let t = (d[0] * v[1] - d[1] * v[0]) / cross;
        let p = add(w[a], u, t);
        if t < 0.0 || len(sub(p, w[i - 1])) > r * 1.3 || far(p) < r * 0.8 {
            continue;
        }
        way.splice(a + 1..b, [p]);
        i = a + 5;
    }
}

/// One end of a line, at a place where several meet.
struct Arm {
    edge: usize,
    end: usize,
    tip: P,
    /// Towards that place.
    way: P,
}

/// Near a place where lines meet, each of them is bent by the others. That part goes, and the rest is led on: two that go
/// on in the same direction stay one line, others end on that one, or all end at the point that they aim at.
fn meet(
    nodes: &mut [Node],
    edges: &mut [Edge],
    arms: &mut [Vec<Arm>],
    through: &mut [bool],
    far: Far,
    half: f64,
) {
    for (n, arms) in arms.iter_mut().enumerate() {
        if arms.len() < 2 || is_ring(arms) {
            continue;
        }
        let node = nodes[n].clone();
        for a in arms.iter_mut() {
            (a.tip, a.way) = edges[a.edge].from(a.end, |way| {
                let cut = (node.r * 1.15).min(long(way) * 0.4);
                let i = way.iter().position(|p| len(sub(*p, node.at)) > cut);
                let i = i.unwrap_or(way.len() / 2).min(way.len().saturating_sub(2));
                way.drain(..i);
                let far = (node.r * 1.2).max(6.0);
                let j = way.iter().position(|p| len(sub(*p, way[0])) > far);
                let j = j.unwrap_or(way.len() - 1);
                (way[0], unit(sub(way[0], way[j])))
            });
        }
        let along = |a: &Arm, b: &Arm| dot(a.way, b.way);
        let pairs = (0..arms.len()).flat_map(|i| (i + 1..arms.len()).map(move |j| (i, j)));
        let straight = pairs
            .map(|(i, j)| (along(&arms[i], &arms[j]), i, j))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .filter(|b| b.0 < -0.8);
        // The point with the least distance to all of them.
        let (mut m, mut v) = ([[1e-3, 0.0], [0.0, 1e-3]], node.at.map(|x| x * 1e-3));
        for a in arms.iter() {
            let q = [-a.way[1], a.way[0]];
            let c = dot(q, a.tip);
            for i in 0..2 {
                (0..2).for_each(|j| m[i][j] += q[i] * q[j]);
                v[i] += q[i] * c;
            }
        }
        let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
        let p = [
            (v[0] * m[1][1] - v[1] * m[0][1]) / det,
            (v[1] * m[0][0] - v[0] * m[1][0]) / det,
        ];
        let met = (det.abs() > 0.02 && len(sub(p, node.at)) < node.r * 1.6).then_some(p);
        // One of them goes on beyond that, as in the corners of M and N.
        let foot = || {
            let p = met.unwrap_or(node.at);
            let on = |a: &Arm| {
                let start = dot(sub(p, a.tip), a.way).max(0.0);
                let fits = |t: &f64| far(add(a.tip, a.way, *t)) > half * 0.85;
                let steps = (0..).map(|k| start + f64::from(k) * 0.5);
                let last = steps
                    .take_while(|t| *t < start + half * 6.0 && fits(t))
                    .last();
                last.map_or((0.0, a.tip), |t| (t - start, add(a.tip, a.way, t)))
            };
            (0..arms.len())
                .map(|i| (i, on(&arms[i])))
                .max_by(|a, b| a.1.0.total_cmp(&b.1.0))
                .filter(|(_, (t, _))| *t > half * 0.5)
                .map(|(i, (_, to))| (i, i, to))
        };
        let straight = straight.map(|(_, i, j)| (i, j, arms[j].tip));
        if let Some((i, j, to)) = straight.or_else(foot) {
            through[n] = true;
            let (from, line) = (arms[i].tip, sub(to, arms[i].tip));
            let side = |p: P| line[0] * (p[1] - from[1]) - line[1] * (p[0] - from[0]) > 0.0;
            let others = || (0..arms.len()).filter(|k| *k != i && *k != j);
            for k in others() {
                // That one goes straight on with another one as well.
                if others().any(|m| m != k && along(&arms[k], &arms[m]) < -0.8) {
                    continue;
                }
                edges[arms[k].edge].from(arms[k].end, |way| {
                    let on = lead(way, node.r * 3.0);
                    let (here, mut front, mut t) = (side(way[0]), Vec::new(), 1.0);
                    let mut hit = false;
                    while t < node.r * 3.5 && !hit {
                        let p = on(t);
                        front.push(p);
                        hit = side(p) != here;
                        t += 1.0;
                    }
                    // Beyond the end of that line there is nothing to end on.
                    let passed = |p: &P| dot(sub(*p, from), line) > dot(line, line);
                    if hit && i == j && front.last().is_some_and(passed) {
                        front = vec![to];
                    }
                    if !hit {
                        let along = dot(sub(node.at, from), line) / dot(line, line).max(1e-9);
                        front = vec![add(from, line, along.clamp(0.0, 1.0))];
                    }
                    front.reverse();
                    front.append(way);
                    *way = front;
                });
            }
            if i == j {
                edges[arms[i].edge].from(arms[i].end, |way| way.insert(0, to));
            }
            continue;
        }
        if let Some(p) = met {
            nodes[n].at = p;
        }
    }
}

fn is_ring(arms: &[Arm]) -> bool {
    arms.len() == 2 && arms[0].edge == arms[1].edge
}

/// The ways of the pen: lines that go on in the same direction are one.
fn strokes(nodes: &[Node], edges: &[Edge], arms: &[Vec<Arm>], through: &[bool]) -> Vec<Vec<P>> {
    let mut next: Vec<[Option<(usize, usize)>; 2]> = vec![[None; 2]; edges.len()];
    let meets = |n: usize| arms[n].len() > 1 && !is_ring(&arms[n]);
    for (n, arms) in arms.iter().enumerate().filter(|a| meets(a.0)) {
        let pairs = (0..arms.len()).flat_map(|i| (i + 1..arms.len()).map(move |j| (i, j)));
        let mut pairs: Vec<_> = pairs
            .map(|(i, j)| (dot(arms[i].way, arms[j].way), i, j))
            .collect();
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut used = vec![false; arms.len()];
        for (c, i, j) in pairs {
            if used[i] || used[j] || (arms.len() > 2 || through[n]) && c > -0.8 {
                continue;
            }
            (used[i], used[j]) = (true, true);
            let (a, b) = (&arms[i], &arms[j]);
            next[a.edge][a.end] = Some((b.edge, b.end));
            next[b.edge][b.end] = Some((a.edge, a.end));
        }
    }
    // Lines with an end first, then those that only go around.
    let open = (0..edges.len()).filter(|k| next[*k].iter().any(Option::is_none));
    let order: Vec<usize> = open.chain(0..edges.len()).collect();
    let mut used = vec![false; edges.len()];
    let mut out = Vec::new();
    for mut k in order {
        if used[k] {
            continue;
        }
        let mut end = usize::from(next[k][0].is_some());
        let mut way: Vec<P> = Vec::new();
        let point = |n: usize| (meets(n) && !through[n]).then(|| nodes[n].at);
        way.extend(point(edges[k].ends[end]));
        loop {
            used[k] = true;
            let seen = |k: usize, end: usize| {
                let mut w = edges[k].way.clone();
                if end == 1 {
                    w.reverse();
                }
                w
            };
            way.extend(seen(k, end));
            let last = edges[k].ends[1 - end];
            let Some((n, e)) = next[k][1 - end].filter(|n| !used[n.0]) else {
                way.extend(point(last));
                break;
            };
            let (from, to) = (way[way.len().saturating_sub(7)], way[way.len() - 1]);
            let w = seen(n, e);
            // A corner has a point of its own, and a line that just goes on needs none.
            let turn = dot(unit(sub(to, from)), unit(sub(w[w.len().min(7) - 1], w[0])));
            if turn < 0.9 {
                way.extend(point(last));
            }
            (k, end) = (n, e);
        }
        out.push(way);
    }
    out
}

/// Thinning says nothing of a beak on a bend, or of a foot that is hardly longer than wide. Where much of the glyph is left without
/// any line, the nearest one goes there, or a new one from it. `g`: only its size counts.
fn reach_the_rest(all: &mut Vec<Raw>, g: &Grid, far: &[f32], half: f64) {
    let (w, h) = (g.w, g.h);
    let mut free = vec![true; w * h];
    let cell = |p: P| {
        let [x, y] = p.map(|v| v.floor().max(0.0) as usize);
        (x < w && y < h).then_some(y * w + x)
    };
    // Every place that a line goes through, and which one.
    let mut on: Vec<(P, usize)> = Vec::new();
    for (k, raw) in all.iter().enumerate() {
        let r = raw.own.map_or(0.0, |own| own * FINE / 2.0 - half).max(0.0);
        for s in raw.points.windows(2) {
            let n = len(sub(s[1], s[0])).ceil().max(1.0);
            for m in 0..=n as u32 {
                on.push((add(s[0], sub(s[1], s[0]), f64::from(m) / n), k));
            }
        }
        if r > 0.0 {
            for (i, free) in free.iter_mut().enumerate() {
                let at = g.at(i);
                *free &= raw.points.iter().all(|m| len(sub(at, *m)) >= r);
            }
        }
    }
    for (p, _) in &on {
        if let Some(i) = cell(*p) {
            free[i] = false;
        }
    }
    let away = distance(&Grid { w, h, on: free });
    let lost = |i: usize| far[i] > 0.0 && f64::from(away[i]) > half * 1.35;
    let mut seen = vec![false; w * h];
    for i in 0..w * h {
        if seen[i] || !lost(i) {
            continue;
        }
        let (mut todo, mut own) = (vec![i], Vec::new());
        seen[i] = true;
        while let Some(k) = todo.pop() {
            own.push(k);
            for j in [k - 1, k + 1, k - w, k + w] {
                if !seen[j] && lost(j) {
                    seen[j] = true;
                    todo.push(j);
                }
            }
        }
        // As deep inside of it as it goes, and there as far away as possible.
        let most = own.iter().map(|k| far[*k]).fold(0.0, f32::max);
        if (own.len() as f64) < half * half * 0.5 || f64::from(most) < half * 0.45 {
            continue;
        }
        let deep = own.iter().filter(|k| far[**k] > most * 0.8);
        let Some(to) = deep.max_by(|a, b| away[**a].total_cmp(&away[**b])) else {
            continue;
        };
        let to = g.at(*to);
        // The nearest place from which the way there is in the glyph.
        let inside = |from: P| {
            let n = len(sub(to, from)).ceil().max(1.0);
            (0..=n as u32).all(|m| {
                let p = add(from, sub(to, from), f64::from(m) / n);
                cell(p).is_some_and(|i| far[i] > 0.0)
            })
        };
        let near = on.iter().map(|o| (len(sub(o.0, to)), o));
        let near = near.filter(|o| o.0 < half * 5.0 && inside(o.1.0));
        let Some((_, &(from, k))) = near.min_by(|a, b| a.0.total_cmp(&b.0)) else {
            continue;
        };
        let points = &all[k].points;
        let ends = [points[0], points[points.len() - 1]];
        let plain = all[k].own.is_none() && len(sub(ends[0], ends[1])) > half;
        let points = &mut all[k].points;
        if plain && len(sub(from, ends[0])) < 1.5 {
            points.insert(0, to);
        } else if plain && len(sub(from, ends[1])) < 1.5 {
            points.push(to);
        } else {
            all.push(Raw {
                points: vec![from, add(from, sub(to, from), 0.5), to],
                own: None,
            });
        }
    }
}

/// The strokes of a glyph. `rings`: what goes around it, in heights of a letter, closed, and the other way around for holes.
/// `most`: they are not thicker than this.
pub fn strokes_of(rings: &[Vec<P>], most: f64) -> Vec<Way> {
    let Some((from, w, h)) = reach(rings) else {
        return Vec::new();
    };
    let mut grid = paint(rings, from, w, h);
    let far = distance(&grid);
    let mut dots = touching_dots(&mut grid, &far);
    thin(&mut grid);
    let (mut nodes, mut edges) = net(&grid, &far);
    let count = degrees(nodes.len(), &edges);
    let single = nodes.iter().zip(&count).filter(|n| *n.1 == 0);
    let single: Vec<(P, f64)> = single.map(|(n, _)| (n.at, n.r)).collect();
    let half = usual(&edges).unwrap_or_default();
    let pieces = pieces(nodes.len(), &edges);
    prune(&nodes, &mut edges, half);
    // Small ones of which nothing is left, or less than they are thick, are dots, as the square ones that stand on a corner.
    for n in (0..nodes.len()).filter(|n| count[*n] > 0 && pieces[*n] == *n) {
        let own = || edges.iter().filter(|e| pieces[e.ends[0]] == n);
        let all = own().flat_map(|e| e.way.iter().copied().zip(e.r.iter().copied()));
        let Some(top) = all.max_by(|a, b| a.1.total_cmp(&b.1)) else {
            continue;
        };
        let left: f64 = own().filter(|e| !e.gone).map(|e| long(&e.way)).sum();
        if left < top.1 {
            dots.push(top);
            let own = edges.iter_mut().filter(|e| pieces[e.ends[0]] == n);
            own.for_each(|e| e.gone = true);
        }
    }
    join(&mut nodes, &mut edges);

    let widest = || far.iter().copied().fold(0.0, f32::max).into();
    let half = usual(&edges).unwrap_or_else(widest);
    dots.extend(single.into_iter().map(|(p, r)| (p, r.max(half))));

    let count = degrees(nodes.len(), &edges);
    for e in &mut edges {
        let [a, b] = e.ends;
        smooth(&mut e.way, a == b && count[a] == 2);
    }
    let far_all = far;
    let far = |p: P| {
        let far = &far_all;
        let [x, y] = p.map(|v| v.floor().max(0.0) as usize);
        (x < w && y < h)
            .then(|| f64::from(far[y * w + x]))
            .unwrap_or(0.0)
    };
    let mut drops: Vec<Raw> = Vec::new();
    for e in &mut edges {
        for end in 0..2 {
            if count[e.ends[end]] != 1 {
                continue;
            }
            e.from(end, |way| {
                // A knob at the end, as in Hindi, is a thick dot.
                let near = way
                    .iter()
                    .take_while(|p| len(sub(**p, way[0])) < half * 5.0);
                let top = near.enumerate().map(|(i, p)| (far(*p), i));
                if let Some((r, i)) = top.max_by(|a, b| a.0.total_cmp(&b.0))
                    && r > half * 1.5
                    // A line that is as thick all along has none, nor has one that only comes to where others are.
                    && way[i..].iter().any(|p| far(*p) < r * 0.85)
                {
                    dots.push((way[i], r));
                } else {
                    // A drop, as at the lower ends of the Bengali শ, is short and thick all along.
                    let least = way.iter().map(|p| far(*p)).fold(f64::MAX, f64::min);
                    if least > half * 1.5 && long(way) < least * 5.0 {
                        drops.push(Raw {
                            points: way.clone(),
                            own: Some(least * 2.0 / FINE),
                        });
                    }
                }
                finish(way, &far, half);
            });
        }
    }
    let mut arms: Vec<Vec<Arm>> = (0..nodes.len()).map(|_| Vec::new()).collect();
    for (edge, e) in edges.iter().enumerate() {
        for end in 0..2 {
            let tip = if end == 0 {
                e.way[0]
            } else {
                e.way[e.way.len() - 1]
            };
            arms[e.ends[end]].push(Arm {
                edge,
                end,
                tip,
                way: [0.0; 2],
            });
        }
    }
    let mut through = vec![false; nodes.len()];
    meet(&mut nodes, &mut edges, &mut arms, &mut through, &far, half);

    let mut out: Vec<Raw> = Vec::new();
    for mut points in strokes(&nodes, &edges, &arms, &through) {
        sharpen(&mut points, &far);
        out.push(Raw { points, own: None });
    }
    out.extend(dots.into_iter().map(|(p, r)| Raw {
        points: vec![p, add(p, [0.0, 1.0], 1.0)],
        own: Some(r * 2.0 / FINE),
    }));
    out.extend(drops);
    reach_the_rest(
        &mut out,
        &Grid {
            w,
            h,
            on: Vec::new(),
        },
        &far_all,
        half,
    );
    let thick = (half * 2.0 / FINE).min(most);
    out.into_iter()
        .map(|raw| {
            let points = raw.points.iter();
            let points: Vec<P> = points
                .map(|p| [0, 1].map(|i| (p[i] + from[i]) / FINE))
                .collect();
            fit(&points, raw.own.unwrap_or(thick))
        })
        .collect()
}

// --- Curves ---

/// Few curves for many points.
fn fit(w: &[P], thick: f64) -> Way {
    let mut all: Vec<[P; 4]> = Vec::new();
    let mut from = 0;
    for i in 1..w.len() {
        let last = i + 1 == w.len();
        let corner = last || {
            let a = sub(w[i], w[i.saturating_sub(3).max(from)]);
            let b = sub(w[(i + 3).min(w.len() - 1)], w[i]);
            dot(unit(a), unit(b)) < 0.8
        };
        if corner && (i - from > 2 || last) {
            curve(&w[from..=i], None, None, &mut all, 0);
            from = i;
        }
    }
    let mut out = Way {
        points: vec![w[0]],
        handles: vec![[0.0; 4]],
        thick,
    };
    for [a, b, c, d] in all {
        let leaves = sub(b, a);
        let n = out.handles.len() - 1;
        (out.handles[n][2], out.handles[n][3]) = (leaves[0], leaves[1]);
        let comes = sub(c, d);
        out.points.push(d);
        out.handles.push([comes[0], comes[1], 0.0, 0.0]);
    }
    out
}

/// One curve, or two where that is not near enough. `a`, `b`: which way it has to go at its ends, towards its middle.
/// After Schneider.
fn curve(w: &[P], a: Option<P>, b: Option<P>, out: &mut Vec<[P; 4]>, depth: u32) {
    let n = w.len();
    let (p, q) = (w[0], w[n - 1]);
    let (all, chord) = (long(w), sub(q, p));
    // It comes back to where it began.
    if n > 8 && len(chord) < all * 0.3 {
        let k = n / 2;
        let t = unit(sub(w[k + 3], w[k - 3]));
        let round = (len(chord) < all * 0.02).then(|| unit(sub(w[3], w[n - 4])));
        curve(&w[..=k], a.or(round), Some(back(t)), out, depth + 1);
        curve(&w[k..], Some(t), b.or(round.map(back)), out, depth + 1);
        return;
    }
    // Straight, as most lines of most letters are.
    let d = unit(chord);
    let off = w.iter().map(|v| {
        let e = sub(*v, p);
        (d[0] * e[1] - d[1] * e[0]).abs()
    });
    let free = a.is_none() && b.is_none();
    if n < 3 || free && off.fold(0.0, f64::max) < (NEAR * 1.3).max(all * 0.012) {
        // Without handles it has corners at its ends.
        out.push([p, p, q, q]);
        return;
    }
    let way = |back: bool| {
        let at = |i: usize| if back { w[n - 1 - i] } else { w[i] };
        let mut s = 0.0;
        let far = (1..n).find(|i| {
            s += len(sub(at(*i), at(i - 1)));
            s > 0.025
        });
        unit(sub(at(far.unwrap_or(n - 1)), at(0)))
    };
    let (a, b) = (
        a.unwrap_or_else(|| way(false)),
        b.unwrap_or_else(|| way(true)),
    );
    let mut u = vec![0.0; n];
    for i in 1..n {
        u[i] = u[i - 1] + len(sub(w[i], w[i - 1])) / all;
    }
    let mut best = (f64::MAX, n / 2, [p, p, q, q]);
    for _ in 0..4 {
        let (mut c, mut x) = ([[0.0; 2]; 2], [0.0; 2]);
        for i in 0..n {
            let (t, v) = (u[i], 1.0 - u[i]);
            let (b1, b2) = (3.0 * v * v * t, 3.0 * v * t * t);
            let (a1, a2) = (a.map(|k| k * b1), b.map(|k| k * b2));
            c[0][0] += dot(a1, a1);
            c[0][1] += dot(a1, a2);
            c[1][1] += dot(a2, a2);
            let there = add(p.map(|k| k * (v * v * v + b1)), q, t * t * t + b2);
            let rest = sub(w[i], there);
            x[0] += dot(a1, rest);
            x[1] += dot(a2, rest);
        }
        let det = c[0][0] * c[1][1] - c[0][1] * c[0][1];
        let solved = [
            (x[0] * c[1][1] - x[1] * c[0][1]) / det,
            (c[0][0] * x[1] - c[0][1] * x[0]) / det,
        ];
        let fits = |l: f64| det.abs() > 1e-14 && l > all * 0.02 && l < all * 1.5;
        let [l, r] = solved.map(|l| if fits(l) { l } else { all / 3.0 });
        let z = [p, add(p, a, l), add(q, b, r), q];
        let (mut worst, mut k) = (0.0, n / 2);
        for i in 1..n - 1 {
            let e = len(sub(on(&z, u[i]), w[i]));
            if e > worst {
                (worst, k) = (e, i);
            }
        }
        if worst < best.0 {
            best = (worst, k, z);
        }
        for i in 1..n - 1 {
            let (t, v) = (u[i], 1.0 - u[i]);
            let way = [0, 1].map(|k| {
                let d = |i: usize| z[i + 1][k] - z[i][k];
                3.0 * (v * v * d(0) + 2.0 * v * t * d(1) + t * t * d(2))
            });
            let m = dot(way, way);
            if m > 1e-12 {
                u[i] = (t - dot(sub(on(&z, t), w[i]), way) / m).clamp(0.0, 1.0);
            }
        }
    }
    if best.0 < NEAR || n < 6 || depth > 6 {
        out.push(best.2);
        return;
    }
    let k = best.1.clamp(2, n - 3);
    let t = unit(sub(w[(k + 3).min(n - 1)], w[k.saturating_sub(3)]));
    curve(&w[..=k], Some(a), Some(back(t)), out, depth + 1);
    curve(&w[k..], Some(t), Some(b), out, depth + 1);
}

/// A place on a curve.
pub fn on(z: &[P; 4], t: f64) -> P {
    let v = 1.0 - t;
    let w = [v * v * v, 3.0 * v * v * t, 3.0 * v * t * t, t * t * t];
    [0, 1].map(|k| (0..4).map(|i| w[i] * z[i][k]).sum())
}

/// What is wrong with the strokes of a glyph: how much of it is near no stroke, and how much of the strokes lies beside it,
/// as parts of all of it.
#[cfg(test)]
pub fn wrong(rings: &[Vec<P>], all: &[Way]) -> [f64; 2] {
    let Some((from, w, h)) = reach(rings) else {
        return [0.0; 2];
    };
    let (from, w, h) = (from.map(|v| v - 9.0), w + 18, h + 18);
    let glyph = paint(rings, from, w, h);
    let not = Grid {
        on: glyph.on.iter().map(|o| !o).collect(),
        ..glyph
    };
    let outside = distance(&not);
    let (mut bad, mut drawn) = (0, 0);
    // How far each cell is from the nearest stroke, less how thick that one is.
    let mut lost = 0;
    let mut free: Vec<(f64, Vec<bool>)> = Vec::new();
    for l in all {
        let at = free.iter().position(|f| f.0 == l.thick);
        let at = at.unwrap_or_else(|| {
            free.push((l.thick, vec![true; w * h]));
            free.len() - 1
        });
        for i in 1..l.points.len() {
            let (a, b) = (l.points[i - 1], l.points[i]);
            let (h0, h1) = (l.handles[i - 1], l.handles[i]);
            let z = [
                a,
                add(a, [h0[2], h0[3]], 1.0),
                add(b, [h1[0], h1[1]], 1.0),
                b,
            ];
            for k in 0..=60 {
                let p = on(&z, f64::from(k) / 60.0);
                let [x, y] = [0, 1].map(|i| (p[i] * FINE - from[i]).clamp(0.0, 1e5) as usize);
                if x < w && y < h {
                    free[at].1[y * w + x] = false;
                    drawn += 1;
                    bad += i32::from(outside[y * w + x] > 1.5);
                }
            }
        }
    }
    let far: Vec<(f64, Vec<f32>)> = free
        .into_iter()
        .map(|(thick, on)| (thick, distance(&Grid { w, h, on })))
        .collect();
    let mut ink = 0;
    for i in (0..w * h).filter(|i| !not.on[*i]) {
        ink += 1;
        let near = |(thick, far): &(f64, Vec<f32>)| {
            f64::from(far[i]) < (thick * FINE / 2.0).max(6.0) * 1.5 + 2.0
        };
        lost += i32::from(!far.iter().any(near));
    }
    [
        f64::from(lost) / f64::from(ink.max(1)),
        f64::from(bad) / f64::from(drawn.max(1)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bars that go from one point to another, as one glyph. A bar: `[x, y, x, y, half of how wide it is]`.
    fn bars(all: &[[f64; 5]]) -> Vec<Vec<P>> {
        let ring = |b: &[f64; 5]| {
            let (p, q) = ([b[0], b[1]], [b[2], b[3]]);
            let d = unit(sub(q, p));
            let side = [-d[1] * b[4], d[0] * b[4]];
            vec![
                add(p, side, 1.0),
                add(p, side, -1.0),
                add(q, side, -1.0),
                add(q, side, 1.0),
            ]
        };
        all.iter().map(ring).collect()
    }

    fn made(rings: &[Vec<P>]) -> Vec<Way> {
        let all = strokes_of(rings, 0.2);
        let w = wrong(rings, &all);
        assert!(w[0] < 0.02 && w[1] < 0.01, "{w:?} {all:?}");
        all
    }

    /// Whether some line comes that near to a place.
    fn comes(all: &[Way], p: P, near: f64) -> bool {
        let mut points = all.iter().flat_map(|w| &w.points);
        points.any(|q| len(sub(*q, p)) < near)
    }

    #[test]
    fn a_short_bar_across_a_line_is_kept() {
        let all = made(&bars(&[
            [0.2, 0.0, 0.2, 0.7, 0.04],
            [0.1, 0.35, 0.3, 0.35, 0.035],
        ]));
        assert_eq!(all.len(), 2, "{all:?}");
        assert!(comes(&all, [0.14, 0.35], 0.03) && comes(&all, [0.26, 0.35], 0.03));
    }

    #[test]
    fn corners_reach_as_far_as_they_did() {
        // As an M: where the slanted lines meet the others it is cut off straight, and wide.
        let all = made(&[vec![
            [0.0, 0.7],
            [0.0, 0.0],
            [0.12, 0.0],
            [0.29, 0.6],
            [0.49, 0.0],
            [0.63, 0.0],
            [0.63, 0.7],
            [0.53, 0.7],
            [0.53, 0.15],
            [0.34, 0.7],
            [0.24, 0.7],
            [0.1, 0.15],
            [0.1, 0.7],
        ]]);
        let top = all.iter().flat_map(|w| &w.points).map(|p| p[1]);
        let top = top.fold(1.0, f64::min);
        assert!((0.0..0.06).contains(&top), "{top}");
    }

    /// As at the lower end of the Thai ภ: it goes to the side only as far as the line is wide.
    #[test]
    fn a_short_foot_is_reached() {
        made(&[vec![
            [0.2, 0.0],
            [0.29, 0.0],
            [0.29, 0.7],
            [0.12, 0.7],
            [0.12, 0.61],
            [0.2, 0.61],
        ]]);
    }

    /// As in the Thai ก.
    #[test]
    fn a_beak_beside_a_line_is_reached() {
        made(&[vec![
            [0.2, 0.0],
            [0.29, 0.0],
            [0.29, 0.7],
            [0.2, 0.7],
            [0.2, 0.46],
            [0.05, 0.46],
            [0.08, 0.24],
            [0.2, 0.24],
        ]]);
    }

    /// As in the Bengali শ: two short drops hang on a crossing and are thick all along.
    #[test]
    fn drops_on_a_crossing_are_thick() {
        // From one place to another, with a round end at both, as thick as it says there.
        let bar = |a: P, b: P, thick: [f64; 2]| -> Vec<P> {
            let d = unit(sub(b, a));
            let half = |p: P, d: P, r: f64| {
                (0..=12).map(move |k| {
                    let (sin, cos) = (std::f64::consts::PI * f64::from(k) / 12.0).sin_cos();
                    add(add(p, [-d[1], d[0]], r * cos), d, r * sin)
                })
            };
            half(b, d, thick[1])
                .chain(half(a, back(d), thick[0]))
                .collect()
        };
        let on = [0.3, 0.3];
        made(&[
            bar([0.1, 0.1], on, [0.03; 2]),
            bar([0.5, 0.1], on, [0.03; 2]),
            bar([0.5, 0.1], [0.5, 0.7], [0.03; 2]),
            bar(on, [0.25, 0.43], [0.03, 0.11]),
            bar(on, [0.35, 0.43], [0.03, 0.11]),
        ]);
    }

    #[test]
    fn squares_that_stand_on_a_corner_are_dots() {
        let one = |x: f64| -> Vec<P> {
            let corner = |i: u32| {
                let (sin, cos) = (0.2 + f64::from(i) * std::f64::consts::FRAC_PI_2).sin_cos();
                [x + 0.05 * cos, 0.1 + 0.05 * sin]
            };
            (0..4).map(corner).collect()
        };
        let line = bars(&[[0.0, 0.4, 0.6, 0.4, 0.04]]).remove(0);
        let all = strokes_of(&[one(0.2), one(0.4), line], 0.2);
        assert_eq!(all.len(), 3, "{all:?}");
        for x in [0.2, 0.4] {
            let dot = all.iter().find(|w| len(sub(w.points[0], [x, 0.1])) < 0.01);
            assert!(dot.is_some_and(|d| d.thick > 0.05), "{all:?}");
        }
    }

    /// As in Japanese: cut off slanted, and a little wider there.
    #[test]
    fn the_end_of_a_line_has_no_hook() {
        let all = made(&[vec![
            [0.0, 0.0],
            [0.4, 0.0],
            [0.5, -0.012],
            [0.532, 0.096],
            [0.4, 0.08],
            [0.0, 0.08],
        ]]);
        assert_eq!(all.len(), 1, "{all:?}");
        let off = all[0].points.iter().map(|p| (p[1] - 0.04).abs());
        assert!(off.fold(0.0, f64::max) < 0.01, "{all:?}");
    }

    /// A line that is as thick everywhere has no blob in its middle, also if others are thinner.
    #[test]
    fn a_thick_line_has_no_blob() {
        let all = made(&bars(&[
            [0.1, 0.0, 0.1, 0.6, 0.04],
            [0.1, 0.3, 0.6, 0.3, 0.025],
            [0.6, 0.3, 0.6, 0.0, 0.025],
            [0.6, 0.0, 0.9, 0.0, 0.025],
        ]));
        assert!(all.iter().all(|w| long(&w.points) > 0.1), "{all:?}");
    }
}

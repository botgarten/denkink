//! Zoom without a limit: every depth has worlds of its own, with small coordinates.
//!
//! A world is a cell of `CELL` units. Those one level deeper are `STEP` times finer. A world's
//! place is a whole number of any size, so no depth loses precision, and what the GPU gets is the
//! same at every depth.
//!
//! A world holds its own strokes and what is visible of all others: `derive` copies a stroke from
//! a neighbour, from one level deeper, or from one level above. Copies of coarser strokes are cut
//! to the world's surroundings. A stroke that is very wide there is replaced by narrow ones along
//! its edge and wide ones inside, so that no pixel is judged by its distance to something far away.

use std::sync::Arc as Shared;
use crate::{
    Extra, HALO, HALO_BESIDE, Id, Image, Part, Stroke,
    area::{self, Area},
    cull,
    curve::{cubic, flatten},
};
use num_bigint::BigInt;
use std::f64::consts::{PI, TAU};
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};

type P = [f64; 2];

/// The first world has this many cells to each side of the one in the middle.
const ROOT: i64 = 4;
/// Doublings of the zoom between two depths.
pub const BITS: i32 = 10;
pub const STEP: f64 = (1 << BITS) as f64;
/// Side of a world in its units.
pub const CELL: f64 = (1 << 14) as f64;
/// The zoom that leads one level deeper, and the one that leads back.
pub const DEEPER: f64 = 256.0;
pub const BACK: f64 = 1.0 / 8.0;
/// How far strokes reach from the middle of a world: half of itself, plus half a view of 4,096 px
/// at `BACK` whose center may be as far as a whole cell away.
pub const REACH: f64 = 2.0 * CELL;
/// A copy may differ from its stroke by this much: 1/32 px at `DEEPER`.
const TOLERANCE: f64 = 0.03125 / DEEPER;
/// Half the width of the strokes along an edge: 16,384 px at `DEEPER`, 8 px at `BACK`. More than a
/// world one level deeper reaches, so that at most one side of such a stroke is visible there.
const EDGE: f64 = 64.0;
/// Up to this radius a stroke is copied as it is.
const NARROW: f64 = 2.0 * EDGE;
/// How far what is inside of the edge may be beside its place. It lies below the edge, so nobody sees that.
const HIDDEN: f64 = EDGE / 8.0;
/// The same for light, as a part of its radius. When it is drawn, its lines may be beside it by `HALO_BESIDE`.
const SOFT: f64 = HALO_BESIDE / 8.0;
const MAX_POINTS: usize = 20_000;
/// So many curves of an edge are followed by one thread at a time.
const PART: usize = 128;
/// From this radius on, a stroke that cannot be put together from several covers a world or it does
/// not: its edge can no longer be placed.
const GIANT: f64 = (1u64 << 40) as f64;
/// Light that reaches so many times farther than a world is the same everywhere in it, but for one step of 255.
const EVEN: f64 = 512.0;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    pub depth: i32,
    /// Shared, because every stroke has one, and they are copied often.
    cell: Shared<[BigInt; 2]>,
}

/// Takes points of one world to another: `p * scale + offset`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Map {
    pub scale: f64,
    pub offset: P,
}

impl Map {
    pub fn at(&self, p: P) -> P {
        [0, 1].map(|i| p[i] * self.scale + self.offset[i])
    }

    /// The box in the first world that `b` in the second one comes from.
    pub fn back(&self, b: [f64; 4]) -> [f64; 4] {
        [0, 1, 2, 3].map(|i| (b[i] - self.offset[i % 2]) / self.scale)
    }
}

fn to_f64(v: &BigInt) -> f64 {
    // Numbers beyond f64 only mean "very far away".
    let v = v.to_string().parse::<f64>().unwrap_or(f64::MAX);
    v.clamp(-1e300, 1e300)
}

fn whole(v: f64) -> BigInt {
    BigInt::from(v as i128)
}

impl Place {
    /// The world that every document begins with. It is larger than the others: it takes the place
    /// of the cells next to it, too.
    pub fn root() -> Self {
        Self {
            depth: 0,
            cell: Shared::new([BigInt::ZERO, BigInt::ZERO]),
        }
    }

    fn new(depth: i32, cell: [BigInt; 2]) -> Self {
        let near = |c: &BigInt| *c >= BigInt::from(-ROOT) && *c <= BigInt::from(ROOT);
        if depth == 0 && cell.iter().all(near) {
            Self::root()
        } else {
            let cell = Shared::new(cell);
            Self { depth, cell }
        }
    }

    pub fn is_root(&self) -> bool {
        self.depth == 0 && self.cell.iter().all(|c| *c == BigInt::ZERO)
    }

    /// How far from its middle the view may be before another world takes over.
    pub fn room(&self) -> f64 {
        if self.is_root() {
            CELL * (ROOT + 1) as f64
        } else {
            CELL
        }
    }

    /// The zoom that leads one level up.
    pub fn back(&self) -> f64 {
        if self.is_root() { BACK / 8.0 } else { BACK }
    }

    /// The whole numbers of its cell, for files.
    pub fn cell_bytes(&self) -> [Vec<u8>; 2] {
        [0, 1].map(|i| self.cell[i].to_signed_bytes_le())
    }

    /// None for a place that no zoom leads to within reason.
    pub fn from_bytes(depth: i32, cell: [&[u8]; 2]) -> Option<Self> {
        const DEEPEST: u32 = 10_000;
        // `abs` of the least number there is would be negative.
        if depth.unsigned_abs() > DEEPEST {
            return None;
        }
        // The number has about ten bits per level, on top of how far out the root was used.
        let longest = 32 + depth.unsigned_abs() as usize * BITS as usize / 8;
        if cell.iter().any(|c| c.len() > longest) {
            return None;
        }
        Some(Self::new(depth, cell.map(BigInt::from_signed_bytes_le)))
    }

    /// The world one level deeper around `p`.
    pub fn deeper(&self, p: P) -> Self {
        let at = |i: usize| (&self.cell[i] << BITS) + whole((p[i] * STEP / CELL).round());
        Self::new(self.depth + 1, [at(0), at(1)])
    }

    /// The world one level above.
    pub fn above(&self) -> Self {
        let half = BigInt::from(1 << (BITS - 1));
        let at = |i: usize| (&self.cell[i] + &half) >> BITS;
        Self::new(self.depth - 1, [at(0), at(1)])
    }

    /// The world at the same depth around `p`.
    pub fn beside(&self, p: P) -> Self {
        let at = |i: usize| &self.cell[i] + whole((p[i] / CELL).round());
        Self::new(self.depth, [at(0), at(1)])
    }

    /// The world around `p` at another depth, and where `p` is in it.
    pub fn lead(&self, mut p: P, depth: i32) -> (Self, P) {
        let mut place = self.clone();
        while place.depth != depth {
            let next = if place.depth < depth {
                place.deeper(p)
            } else {
                place.above()
            };
            p = place.to(&next).at(p);
            place = next;
        }
        (place, p)
    }

    pub fn to(&self, other: &Self) -> Map {
        let bits = BITS * (other.depth - self.depth);
        let offset = [0, 1].map(|i| {
            let (a, b) = (&self.cell[i], &other.cell[i]);
            if bits >= 0 {
                to_f64(&((a << bits) - b)) * CELL
            } else {
                to_f64(&(a - (b << -bits))) * CELL * f64::from(bits).exp2()
            }
        });
        Map {
            scale: f64::from(bits).exp2(),
            offset,
        }
    }

    /// How far its strokes reach from its middle.
    pub fn reach(&self) -> f64 {
        if self.is_root() { 8.0 * REACH } else { REACH }
    }
}

/// What a world that `map` leads to shows of a stroke, bottom first. `covers` tells if nothing
/// below it can be seen.
pub fn derive(s: &Stroke, map: &Map, reach: f64) -> (Vec<Stroke>, bool) {
    if let Some(Part::Area(a)) = &s.extra().part {
        let seen = area_stroke(a.seen(map, reach), s.color);
        return (seen.into_iter().collect(), false);
    }
    if let Some(image) = s.image() {
        return (
            derive_image(s, image, map, reach).into_iter().collect(),
            false,
        );
    }
    if s.is_dashed() {
        return derive(&s.with_gaps(), map, reach);
    }
    if map.scale > 1.0 {
        return closer(s, map, reach);
    }
    let b = map.back([-reach, -reach, reach, reach]);
    let c = cull::bbox(s).map(f64::from);
    if c[0] > b[2] || c[2] < b[0] || c[1] > b[3] || c[3] < b[1] {
        return (Vec::new(), false);
    }
    if map.scale < 1.0 {
        // Seen at 1/4x at most, most points of a stroke make no difference.
        let mut points = Vec::new();
        let mut pressure = Vec::new();
        flatten(s, 0.125 / DEEPER / map.scale, |p, w| {
            points.push(map.at(p).map(|v| v as f32));
            pressure.push(w as f32);
        });
        if points.len() < 2 {
            return (Vec::new(), false);
        }
        if s.pressure.is_empty() {
            pressure.clear();
        }
        let small = Stroke {
            width: (f64::from(s.width) * map.scale) as f32,
            color: s.color,
            pressure,
            // Straight from point to point. A curve through them would leave their box: there are
            // few, and they are far apart.
            curve: true,
            handles: vec![[0.0; 4]; points.len()],
            points,
            id: Id::NONE,
            extra: looks(s),
        };
        return (vec![small], false);
    }
    let mut out = s.clone();
    out.extra = looks(s);
    for p in &mut out.points {
        *p = map.at(p.map(f64::from)).map(|v| v as f32);
    }
    (vec![out], false)
}

/// Of everything that a stroke is besides a line, what a copy of it needs.
fn looks(s: &Stroke) -> Option<std::sync::Arc<Extra>> {
    let e = s.extra.as_ref()?;
    let looks = Extra {
        fill: e.fill,
        glow: e.glow,
        part: e.part.clone(),
        ..Extra::default()
    };
    (looks != Extra::default()).then(|| looks.into())
}

/// Something with a place in the order like a stroke, that only shows an area.
fn area_stroke(a: Area, color: [u8; 4]) -> Option<Stroke> {
    let b = a.bbox()?.map(|v| v as f32);
    let mut s = Stroke {
        points: vec![[b[0], b[1]], [b[2], b[3]]],
        width: 0.0,
        color,
        pressure: Vec::new(),
        curve: false,
        handles: Vec::new(),
        id: Id::NONE,
        extra: None,
    };
    s.set_extra(|e| e.part = Some(Part::Area(a.into())));
    Some(s)
}

/// The parts of a stroke one or more levels deeper: what is inside of it, its light, and the line.
fn closer(s: &Stroke, map: &Map, reach: f64) -> (Vec<Stroke>, bool) {
    let Some(e) = &s.extra else {
        return finer(s, map, reach);
    };
    if e.part == Some(Part::Halo) {
        return (halo(s, map, reach), false);
    }
    let (line, covers) = finer(s, map, reach);
    if covers {
        return (line, true);
    }
    let mut out = Vec::new();
    if let Some(fill) = e.fill {
        let seen = area::of(s, fill).seen(map, reach);
        out.extend(area_stroke(seen, fill.shown(s.color)));
    }
    if e.glow {
        out.extend(halo(s, map, reach));
    }
    out.extend(line);
    (out, false)
}

/// How strong light is in the middle of a world, if it is so wide that it is the same everywhere in there: as `light` in
/// lod.wgsl.
fn light_here(cubics: &[[P; 4]], pressures: &[[f64; 2]], radius: f64) -> f64 {
    /// Each cubic is looked at as so many straight lines.
    const PARTS: usize = 32;
    const LIGHT: f64 = 0.55;
    let halo = f64::from(HALO);
    let mut most: f64 = 0.0;
    for (&q, p) in cubics.iter().zip(pressures) {
        let path = Beside { q, aside: 0.0 };
        let mut a = path.at(0.0).0;
        for i in 1..=PARTS {
            let b = path.at(i as f64 / PARTS as f64).0;
            let way = sub(b, a);
            let t = (-dot(a, way) / dot(way, way).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
            let width = p[0] + (p[1] - p[0]) * (i as f64 - 1.0 + t) / PARTS as f64;
            let away = len(add(a, way, t)) / (radius * width).max(f64::MIN_POSITIVE);
            most = most.max(((1.0 - away) * halo / (halo - 1.0)).clamp(0.0, 1.0));
            a = b;
        }
    }
    LIGHT * most * most
}

/// The light around a stroke. It is soft, so it does not matter that its line is far away.
fn halo(s: &Stroke, map: &Map, reach: f64) -> Vec<Stroke> {
    let radius = f64::from(s.width) / 2.0 * map.scale * f64::from(HALO);
    let (cubics, pressures) = cubics(s, map, reach);
    if cubics.is_empty() {
        return Vec::new();
    }
    if radius > EVEN * reach {
        let light = light_here(&cubics, &pressures, radius);
        let mut color = s.color;
        color[3] = (f64::from(color[3]) * light).round() as u8;
        if color[3] == 0 {
            return Vec::new();
        }
        let all = Area {
            faces: vec![vec![
                [-reach, -reach],
                [reach, -reach],
                [reach, reach],
                [-reach, reach],
            ]],
            ..Area::default()
        };
        return area_stroke(all, color).into_iter().collect();
    }
    let mut cutter = Cutter::new(s, radius, reach).within(radius * SOFT);
    for (&q, &p) in cubics.iter().zip(&pressures) {
        cutter.follow(&Beside { q, aside: 0.0 }, p);
    }
    cutter.end();
    let mut out = cutter.out;
    for s in &mut out {
        s.width /= HALO;
        s.set_extra(|e| e.part = Some(Part::Halo));
    }
    out
}

/// The part of an image that is within reach.
fn derive_image(s: &Stroke, image: &Image, map: &Map, reach: f64) -> Option<Stroke> {
    let [a, b, _, d] = s.points[..] else {
        return None;
    };
    let at = |p: [f32; 2]| map.at(p.map(f64::from));
    let (from, x, y) = (at(a), sub(at(b), at(a)), sub(at(d), at(a)));
    // Where the corners of what is within reach lie on the image, from 0 to 1.
    let part = |p: P, e: P| dot(sub(p, from), e) / dot(e, e).max(f64::MIN_POSITIVE);
    let corners = [
        [-reach, -reach],
        [reach, -reach],
        [reach, reach],
        [-reach, reach],
    ];
    let range = |e: P| {
        let at = corners.map(|p| part(p, e));
        let least = at.iter().fold(f64::MAX, |a, &b| a.min(b)).max(0.0);
        [least, at.iter().fold(f64::MIN, |a, &b| a.max(b)).min(1.0)]
    };
    let ([u0, u1], [v0, v1]) = (range(x), range(y));
    if u0 >= u1 || v0 >= v1 {
        return None;
    }
    let corner = |u: f64, v: f64| add(add(from, x, u), y, v).map(|v| v as f32);
    let uv = image.uv.map(f64::from);
    let mix = |a: f64, b: f64, t: f64| (a + (b - a) * t) as f32;
    let mut out = Stroke {
        points: vec![
            corner(u0, v0),
            corner(u1, v0),
            corner(u1, v1),
            corner(u0, v1),
        ],
        width: 0.0,
        color: s.color,
        pressure: Vec::new(),
        curve: false,
        handles: Vec::new(),
        id: Id::NONE,
        extra: None,
    };
    let (data, l, t, r, b) = (&image.data, uv[0], uv[1], uv[2], uv[3]);
    let shown = Image {
        data: data.clone(),
        uv: [mix(l, r, u0), mix(t, b, v0), mix(l, r, u1), mix(t, b, v1)],
    };
    out.set_extra(|e| e.image = Some(shown));
    Some(out)
}

fn add(a: P, b: P, f: f64) -> P {
    [a[0] + b[0] * f, a[1] + b[1] * f]
}
fn sub(a: P, b: P) -> P {
    add(a, b, -1.0)
}
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn len(a: P) -> f64 {
    // `hypot` takes many times as long, and only helps with numbers that nothing here comes near.
    dot(a, a).sqrt()
}
fn mix(a: P, b: P, t: f64) -> P {
    add(a, sub(b, a), t)
}

/// Something with a position and a derivative for t in 0..1.
trait Path {
    fn at(&self, t: f64) -> (P, P);
    /// No point between these is farther than this from the one in the middle.
    fn bound(&self, t0: f64, t1: f64) -> f64;
}

/// A cubic, moved sideways by `aside`.
struct Beside {
    q: [P; 4],
    aside: f64,
}

/// The part of a cubic between two parameters.
fn part(q: &[P; 4], t0: f64, t1: f64) -> [P; 4] {
    let blossom = |a: f64, b: f64, c: f64| {
        let l = [0, 1, 2].map(|i| mix(q[i], q[i + 1], a));
        let m = [0, 1].map(|i| mix(l[i], l[i + 1], b));
        mix(m[0], m[1], c)
    };
    [
        blossom(t0, t0, t0),
        blossom(t0, t0, t1),
        blossom(t0, t1, t1),
        blossom(t1, t1, t1),
    ]
}

impl Beside {
    /// Direction of the cubic at t, also where it stands still.
    fn direction(&self, t: f64) -> P {
        let q = &self.q;
        let size = len(sub(q[3], q[0])) + len(sub(q[1], q[0])) + len(sub(q[2], q[3]));
        let mut v = self.speed(t);
        if len(v) <= size * 1e-9 {
            v = self.speed(if t < 0.5 { t + 1e-4 } else { t - 1e-4 });
        }
        let l = len(v);
        if l > 0.0 {
            [v[0] / l, v[1] / l]
        } else {
            [1.0, 0.0]
        }
    }

    fn speed(&self, t: f64) -> P {
        let d = [0, 1, 2].map(|i| sub(self.q[i + 1], self.q[i]));
        let v = mix(mix(d[0], d[1], t), mix(d[1], d[2], t), t);
        [v[0] * 3.0, v[1] * 3.0]
    }
}

impl Path for Beside {
    fn at(&self, t: f64) -> (P, P) {
        let q = &self.q;
        let l = [0, 1, 2].map(|i| mix(q[i], q[i + 1], t));
        let p = mix(mix(l[0], l[1], t), mix(l[1], l[2], t), t);
        let v = self.speed(t);
        if self.aside == 0.0 {
            return (p, v);
        }
        let d = self.direction(t);
        let bend = {
            let a = add(add(q[0], q[1], -2.0), q[2], 1.0);
            let b = add(add(q[1], q[2], -2.0), q[3], 1.0);
            let m = mix(a, b, t);
            [m[0] * 6.0, m[1] * 6.0]
        };
        // Change of the direction, which is at a right angle to it. Where the cubic stands still, as
        // at the ends of a line without handles, there is only what rounding left of it.
        let size = len(sub(q[3], q[0])) + len(sub(q[1], q[0])) + len(sub(q[2], q[3]));
        let speed = len(v);
        let turn = if speed > size * 1e-9 {
            (d[0] * bend[1] - d[1] * bend[0]) / speed
        } else {
            0.0
        };
        (
            add(p, [-d[1], d[0]], self.aside),
            add(v, d, -turn * self.aside),
        )
    }

    fn bound(&self, t0: f64, t1: f64) -> f64 {
        let c = part(&self.q, t0, t1);
        let mid = Beside { q: c, aside: 0.0 };
        let m = mid.at(0.5).0;
        let hull = c.iter().map(|&p| len(sub(p, m))).fold(0.0, f64::max);
        if self.aside == 0.0 {
            return hull;
        }
        // How far the direction can be from the one in the middle.
        let d = mid.direction(0.5);
        let turn = (0..3)
            .map(|i| sub(c[i + 1], c[i]))
            .filter(|v| len(*v) > 0.0)
            .map(|v| {
                let cos = dot(d, v) / len(v);
                // At least as much as `acos`, and at most a ninth more, but much quicker.
                if cos > 0.0 {
                    PI / 2.0 * (1.0 - cos).max(0.0).sqrt()
                } else {
                    2.0
                }
            })
            .fold(0.0, f64::max);
        hull + self.aside.abs() * turn
    }
}

struct Arc {
    center: P,
    radius: f64,
    from: f64,
    turn: f64,
}

impl Path for Arc {
    fn at(&self, t: f64) -> (P, P) {
        let (sin, cos) = (self.from + self.turn * t).sin_cos();
        let v = self.radius * self.turn;
        (
            add(self.center, [cos, sin], self.radius),
            [-sin * v, cos * v],
        )
    }

    fn bound(&self, t0: f64, t1: f64) -> f64 {
        self.radius * (self.turn * (t1 - t0) / 2.0).abs().min(2.0)
    }
}

/// Follows paths and keeps what lies near the world, as strokes of one width.
struct Cutter<'a> {
    of: &'a Stroke,
    radius: f64,
    reach: f64,
    /// Both grow with the radius. A wide stroke has points far away, which f32 cannot place
    /// better, and there would be more of them at every level.
    tolerance: f64,
    longest: f64,
    points: Vec<P>,
    handles: Vec<[P; 2]>,
    pressure: Vec<f64>,
    out: Vec<Stroke>,
}

impl<'a> Cutter<'a> {
    fn new(of: &'a Stroke, radius: f64, reach: f64) -> Self {
        Self {
            of,
            radius,
            reach,
            tolerance: TOLERANCE.max(radius / f64::from(1 << 22)),
            longest: reach.max(radius / 4.0),
            points: Vec::new(),
            handles: Vec::new(),
            pressure: Vec::new(),
            out: Vec::new(),
        }
    }

    /// Its lines may be so far beside their place.
    fn within(mut self, tolerance: f64) -> Self {
        self.tolerance = self.tolerance.max(tolerance);
        self
    }

    fn end(&mut self) {
        let points = std::mem::take(&mut self.points);
        let handles = std::mem::take(&mut self.handles);
        let pressure = std::mem::take(&mut self.pressure);
        if points.len() < 2 {
            return;
        }
        let single = |v: f64| v as f32;
        self.out.push(Stroke {
            points: points.iter().map(|p| p.map(single)).collect(),
            width: (self.radius * 2.0) as f32,
            color: self.of.color,
            pressure: if self.of.pressure.is_empty() {
                Vec::new()
            } else {
                pressure.into_iter().map(single).collect()
            },
            curve: true,
            handles: handles
                .iter()
                .map(|[a, b]| [a[0], a[1], b[0], b[1]].map(single))
                .collect(),
            id: Id::NONE,
            extra: None,
        });
    }

    fn follow(&mut self, path: &dyn Path, pressure: [f64; 2]) {
        self.span(path, pressure, 0.0, 1.0, 0);
    }

    fn span(&mut self, path: &dyn Path, pressure: [f64; 2], t0: f64, t1: f64, depth: u32) {
        let mid = (t0 + t1) / 2.0;
        let bound = path.bound(t0, t1);
        let m = path.at(mid).0;
        let away = [0, 1].map(|i| (m[i].abs() - self.reach).max(0.0));
        if len(away) > bound + self.radius {
            self.end();
            return;
        }
        let ((a, da), (b, db)) = (path.at(t0), path.at(t1));
        let third = (t1 - t0) / 3.0;
        let q = [a, add(a, da, third), add(b, db, -third), b];
        let fits = || {
            let fit = Beside { q, aside: 0.0 };
            [0.25, 0.5, 0.75].iter().all(|&t| {
                let real = path.at(t0 + (t1 - t0) * t).0;
                len(sub(fit.at(t).0, real)) <= self.tolerance
            })
        };
        if depth < 48 && (bound > self.longest || !fits()) {
            self.span(path, pressure, t0, mid, depth + 1);
            self.span(path, pressure, mid, t1, depth + 1);
            return;
        }
        let joins = self
            .points
            .last()
            .is_some_and(|&l| len(sub(l, a)) <= self.tolerance);
        if !joins || self.points.len() >= MAX_POINTS {
            self.end();
            self.points.push(a);
            self.handles.push([[0.0; 2]; 2]);
            self.pressure
                .push(pressure[0] + (pressure[1] - pressure[0]) * t0);
        }
        self.handles.last_mut().expect("a point")[1] = sub(q[1], a);
        self.points.push(b);
        self.handles.push([sub(q[2], b), [0.0; 2]]);
        self.pressure
            .push(pressure[0] + (pressure[1] - pressure[0]) * t1);
    }

    /// The line at distance `aside` all around the stroke.
    fn around(&mut self, cubics: &[[P; 4]], aside: f64) {
        let angle = |v: P| v[1].atan2(v[0]);
        let arc = |cutter: &mut Self, center: P, from: f64, turn: f64| {
            if (aside * turn).abs() > TOLERANCE / 2.0 {
                let arc = Arc {
                    center,
                    radius: aside,
                    from,
                    turn,
                };
                cutter.follow(&arc, [1.0; 2]);
            }
        };
        let ends: Vec<[f64; 2]> = cubics
            .iter()
            .map(|&q| {
                let b = Beside { q, aside: 0.0 };
                [0.0, 1.0].map(|t| angle(b.direction(t)))
            })
            .collect();
        let along = |cutter: &mut Self, side: f64, part: Range<usize>| {
            for i in part {
                let q = cubics[i];
                let path = Beside {
                    q,
                    aside: aside * side,
                };
                cutter.follow(&path, [1.0; 2]);
                if let Some(next) = ends.get(i + 1) {
                    let turn = (next[0] - ends[i][1] + PI).rem_euclid(TAU) - PI;
                    arc(cutter, q[3], ends[i][1] + side * PI / 2.0, turn);
                }
            }
            cutter.end();
        };
        let parts = |side: f64| {
            let n = cubics.len();
            (0..n)
                .step_by(PART)
                .map(move |i| (side, i..(i + PART).min(n)))
        };
        // The edge of a long stroke by hand can have half a million points, so its parts are made at the same time. They
        // begin where the ones before them end.
        let parts: Vec<_> = parts(1.0).chain(parts(-1.0)).collect();
        if parts.len() <= 2 {
            for (side, part) in parts {
                along(self, side, part);
            }
        } else {
            let threads = std::thread::available_parallelism().map_or(1, usize::from);
            let next = AtomicUsize::new(0);
            let blank = || Self::new(self.of, self.radius, self.reach).within(self.tolerance);
            let work = || {
                let mut made = Vec::new();
                while let Some((side, part)) = parts.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let mut cutter = blank();
                    along(&mut cutter, *side, part.clone());
                    made.push((*side < 0.0, part.start, cutter.out));
                }
                made
            };
            let mut made = std::thread::scope(|scope| {
                let others = threads.min(parts.len()) - 1;
                let others: Vec<_> = (0..others).map(|_| scope.spawn(work)).collect();
                let mut made = work();
                for o in others {
                    made.extend(o.join().expect("a thread that follows an edge"));
                }
                made
            });
            made.sort_by_key(|m| (m.0, m.1));
            self.out.extend(made.into_iter().flat_map(|m| m.2));
        }
        let (first, last) = (0, cubics.len() - 1);
        arc(self, cubics[first][0], ends[first][0] + PI / 2.0, PI);
        self.end();
        arc(self, cubics[last][3], ends[last][1] - PI / 2.0, PI);
        self.end();
    }
}

/// Whether some point of the cubic is at most this far from the middle of the world.
fn comes_within(q: &[P; 4], distance: f64, depth: u32) -> bool {
    let c = Beside { q: *q, aside: 0.0 };
    let (d, bound) = (len(c.at(0.5).0), c.bound(0.0, 1.0));
    d <= distance
        || (d <= distance + bound
            && depth < 24
            && (comes_within(&part(q, 0.0, 0.5), distance, depth + 1)
                || comes_within(&part(q, 0.5, 1.0), distance, depth + 1)))
}

/// The parts of a stroke that come near a world, and its width at their ends.
fn cubics(s: &Stroke, map: &Map, reach: f64) -> (Vec<[P; 4]>, Vec<[f64; 2]>) {
    let b = map.back([-reach, -reach, reach, reach]);
    let mut cubics = Vec::new();
    let mut pressures = Vec::new();
    for i in 0..s.points.len() - 1 {
        // Most of a long stroke is far away.
        let c = cull::bbox_part(s, i, i + 1).map(f64::from);
        if c[0] > b[2] || c[2] < b[0] || c[1] > b[3] || c[3] < b[1] {
            continue;
        }
        let q = if s.curve {
            cubic(s, i)
        } else {
            let (a, b) = (s.points[i].map(f64::from), s.points[i + 1].map(f64::from));
            [a, mix(a, b, 1.0 / 3.0), mix(a, b, 2.0 / 3.0), b]
        };
        if q[0] != q[3] || q[1] != q[0] || q[2] != q[3] {
            cubics.push(q.map(|p| map.at(p)));
            pressures.push([i, i + 1].map(|k| f64::from(s.pressure_at(k))));
        }
    }
    (cubics, pressures)
}

fn finer(s: &Stroke, map: &Map, reach: f64) -> (Vec<Stroke>, bool) {
    let radius = f64::from(s.width) / 2.0 * map.scale;
    let (cubics, pressures) = cubics(s, map, reach);
    if cubics.is_empty() {
        return (Vec::new(), false);
    }
    let along = |radius: f64, tolerance: f64| {
        let mut cutter = Cutter::new(s, radius, reach).within(tolerance);
        for (&q, &p) in cubics.iter().zip(&pressures) {
            cutter.follow(&Beside { q, aside: 0.0 }, p);
        }
        cutter.end();
        cutter.out
    };
    let all = || {
        let all = Stroke {
            points: vec![[-1.0, 0.0], [1.0, 0.0]],
            width: (8.0 * reach) as f32,
            color: s.color,
            pressure: Vec::new(),
            curve: false,
            handles: Vec::new(),
            id: Id::NONE,
            extra: None,
        };
        (vec![all], s.color[3] == 255)
    };
    let corner = reach * 2f64.sqrt();
    // Of a stroke whose width varies, the narrower end of each part counts.
    let covered = cubics.iter().zip(&pressures).any(|(q, p)| {
        let radius = radius * p[0].min(p[1]);
        radius > corner && comes_within(q, radius - corner, 0)
    });
    if covered {
        return all();
    }
    // A translucent stroke cannot be put together from several, and neither can one whose width
    // varies.
    let single = !s.pressure.is_empty() || s.color[3] < 255;
    if single && radius > GIANT {
        return (Vec::new(), false);
    }
    if single || radius <= NARROW {
        return (along(radius, 0.0), false);
    }
    let around = |aside: f64, radius: f64, tolerance: f64| {
        let mut cutter = Cutter::new(s, radius, reach).within(tolerance);
        cutter.around(&cubics, aside);
        cutter.out
    };
    // The inside. Its own edge is hidden below the narrow strokes. Of a very wide stroke, a band
    // that is wider than the world is enough.
    let band = 4.0 * reach;
    let mut out = if radius - EDGE > band {
        around(radius - EDGE - band, band, HIDDEN)
    } else {
        along(radius - EDGE, HIDDEN)
    };
    out.extend(around(radius - EDGE, EDGE, 0.0));
    (out, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_place_is_out_of_reach() {
        for depth in [i32::MIN, i32::MIN + 1, -10_001, 10_001, i32::MAX] {
            assert!(Place::from_bytes(depth, [&[0], &[0]]).is_none(), "{depth}");
        }
        assert!(Place::from_bytes(-10_000, [&[0], &[0]]).is_some());
    }

    /// Far below a stroke its light is one color, and stays the same all the way down.
    #[test]
    fn light_stays_the_same_far_below() {
        let mut s = stroke(vec![[0.0, 0.0], [100.0, 0.0]], 40.0, false);
        s.set_extra(|e| e.glow = true);
        // It ends 100 beside the line. Here it is 40 beside it.
        let share = (1.0f64 - 0.4) * 1.25;
        let light = (255.0 * 0.55 * share * share).round() as u8;
        let (mut at, mut from) = ([50.0, 40.0], Place::root());
        let mut seen = 0;
        for _ in 0..6 {
            let to = from.deeper(at);
            let whole = derive(&s, &Place::root().to(&to), REACH).0;
            let areas = whole.iter().filter_map(|s| match &s.extra().part {
                Some(Part::Area(a)) => Some((s.color, a)),
                _ => None,
            });
            for (color, a) in areas {
                assert_eq!(whole.len(), 1);
                assert!(color[3].abs_diff(light) <= 1, "{color:?}");
                let b = a.bbox().unwrap();
                assert!(b[0] <= -REACH && b[1] <= -REACH && b[2] >= REACH && b[3] >= REACH);
                seen += 1;
            }
            at = Place::root().to(&to).at([50.0, 40.0]);
            from = to;
        }
        assert!(seen >= 3, "{seen}");
    }

    fn stroke(points: Vec<[f32; 2]>, width: f32, curve: bool) -> Stroke {
        Stroke {
            points,
            width,
            color: [0, 0, 0, 255],
            pressure: Vec::new(),
            curve,
            handles: Vec::new(),
            id: Id::NONE,
            extra: None,
        }
    }

    /// Distance to the edge, negative inside. By many lines, so only good to about 1e-3 px here.
    fn depth(strokes: &[Stroke], p: P) -> f64 {
        let mut best = f64::MAX;
        for s in strokes {
            let r = f64::from(s.width) / 2.0;
            for i in 0..s.points.len() - 1 {
                let q = if s.curve {
                    cubic(s, i)
                } else {
                    let (a, b) = (s.points[i].map(f64::from), s.points[i + 1].map(f64::from));
                    [a, mix(a, b, 1.0 / 3.0), mix(a, b, 2.0 / 3.0), b]
                };
                let c = Beside { q, aside: 0.0 };
                if len(sub(c.at(0.5).0, p)) - c.bound(0.0, 1.0) - r < best {
                    best = best.min(nearest(&c, p) - r);
                }
            }
        }
        best
    }

    fn nearest(c: &Beside, p: P) -> f64 {
        let at = |t: f64| len(sub(c.at(t).0, p));
        let n = 32;
        let k = (0..=n)
            .min_by(|&a, &b| at(a as f64 / n as f64).total_cmp(&at(b as f64 / n as f64)))
            .unwrap();
        let (mut lo, mut hi) = (
            (k as f64 - 1.0).max(0.0) / n as f64,
            (k as f64 + 1.0).min(n as f64) / n as f64,
        );
        for _ in 0..80 {
            let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
            if at(a) < at(b) { hi = b } else { lo = a }
        }
        at((lo + hi) / 2.0)
    }

    #[test]
    fn lines_without_handles_stay_finite() {
        // As shapes, arrows and letters have them.
        for end in [[31.7f32, 12.9], [-0.3, 77.1], [5.5, 0.01]] {
            let mut s = stroke(vec![[0.013, 0.027], end, [40.1, 33.3]], 3.7, true);
            s.handles = vec![[0.0; 4]; 3];
            for zoom in [1e2, 1e3, 1e4, 1e5] {
                for at in [[0.013, 0.027], end.map(f64::from), [1.9, 0.5]] {
                    let map = Map {
                        scale: zoom,
                        offset: at.map(|v| -v * zoom),
                    };
                    let (parts, _) = finer(&s, &map, 4096.0);
                    let all = parts.iter().flat_map(|p| p.handles.iter().flatten());
                    assert!(all.into_iter().all(|v| v.abs() < 1e6), "{end:?} {zoom}");
                }
            }
        }
    }

    /// What is outside of its box is missing in some tiles.
    #[test]
    fn copies_from_afar_stay_in_their_box() {
        // Long ways with sharp turns, of which few points are left.
        let at = |i: usize| [(i * 37 % 11) as f32 * 90.0, (i * 53 % 13) as f32 * 70.0];
        let s = stroke((0..40).map(at).collect(), 3.0, true);
        let map = Map {
            scale: 1.0 / STEP,
            offset: [0.3, -0.2],
        };
        let (all, _) = derive(&s, &map, REACH);
        let b = cull::bbox(&all[0]).map(f64::from);
        flatten(&all[0], 1e-5, |p, _| {
            let inside = (0..2).all(|i| p[i] >= b[i] && p[i] <= b[i + 2]);
            assert!(inside, "{p:?} {b:?}");
        });
    }

    #[test]
    fn places_far_down_keep_their_precision() {
        let (mut place, mut p) = (Place::root(), [1234.567, -89.25]);
        let mut chain = vec![place.clone()];
        for _ in 0..40 {
            let next = place.deeper(p);
            let q = place.to(&next).at(p);
            assert!(q.iter().all(|v| v.abs() <= CELL / 2.0), "{q:?}");
            let up = next.to(&place).at(q);
            assert!((0..2).all(|i| (up[i] - p[i]).abs() < 1e-9));
            // The one above holds this one, though not always the same one that led here.
            let m = next.to(&next.above());
            assert!(m.offset.iter().all(|v| v.abs() <= CELL / 2.0 + 16.0) || next.depth == 1);
            (place, p) = (next, [q[0] + 0.3, q[1] - 0.7]);
            chain.push(place.clone());
        }
        assert_eq!(place.depth, 40);
        let side = place.beside([CELL * 3.0, -CELL]);
        assert_eq!(place.to(&side).offset, [-3.0 * CELL, CELL]);
        // Back up along the places above, and it is the root again.
        for _ in 0..40 {
            place = place.above();
        }
        assert_eq!(place, Place::root());
        assert_eq!(chain[7].to(&chain[7]).offset, [0.0; 2]);
    }

    /// Cuts strokes ever deeper around points on and near their edge, and compares each copy with
    /// what it was made from, at points all over the view.
    #[test]
    fn copies_look_like_what_they_were_made_from() {
        let zigzag = (0..9)
            .map(|i| [i as f32 * 7.0, (i % 2) as f32 * 11.0 + i as f32])
            .collect::<Vec<_>>();
        let hook = vec![[0.0, 0.0], [4.0, 1.0], [4.5, 1.2], [4.4, 1.6], [0.0, 3.0]];
        let cases = [
            (stroke(zigzag.clone(), 2.5, true), "curve"),
            (stroke(zigzag, 2.5, false), "corners"),
            (stroke(hook, 3.0, true), "sharp turn"),
            (stroke(vec![[5.0, 5.0], [5.02, 5.0]], 3.0, true), "dot"),
            (stroke(vec![[0.0, 0.0], [9.0, 40.0]], 0.01, true), "thin"),
        ];
        let check = |s: &Stroke, name: &str| {
            let mut checked = [0; 2];
            let r = f64::from(s.width) / 2.0;
            for k in 0..40 {
                // A point of the center line, then sideways to the edge or near it.
                let i = k % (s.points.len() - 1);
                let q = if s.curve {
                    cubic(&s, i)
                } else {
                    let (a, b) = (s.points[i].map(f64::from), s.points[i + 1].map(f64::from));
                    [a, mix(a, b, 1.0 / 3.0), mix(a, b, 2.0 / 3.0), b]
                };
                let aside = r * [1.0, -1.0, 0.99, 1.01, 0.5][k % 5];
                let mut p = Beside { q, aside }.at((k as f64 * 0.37).fract()).0;
                let (mut place, mut strokes) = (Place::root(), vec![s.clone()]);
                for level in 0..5 {
                    let next = place.deeper(p);
                    let map = place.to(&next);
                    let mut new: Vec<Stroke> = Vec::new();
                    for s in &strokes {
                        let (parts, covers) = derive(s, &map, next.reach());
                        if covers {
                            new.clear();
                        }
                        new.extend(parts);
                    }
                    assert!(new.len() < 60, "{name} {k} {level}: {} parts", new.len());
                    let far = new.iter().flat_map(|s| &s.points).flatten();
                    assert!(far.fold(0f32, |a, v| a.max(v.abs())) < 1e6);
                    for j in 0..60 {
                        // Closer and closer around the point that is looked at.
                        let size = REACH / f64::from(1 << (j % 12));
                        let a = j as f64 * 2.4;
                        let c = map.at(p);
                        let v = [c[0] + a.cos() * size * 0.7, c[1] + a.sin() * size * 0.7];
                        if v.iter().any(|v| v.abs() > REACH) {
                            continue;
                        }
                        let before = depth(
                            &strokes,
                            map.back([v[0], v[1], 0.0, 0.0])[..2].try_into().unwrap(),
                        ) * STEP;
                        let after = depth(&new, v);
                        // f32 at 2^15, and the search in this test.
                        let slack = 0.01 + before.abs() * 1e-5;
                        if before.abs() > slack {
                            checked[usize::from(before < 0.0)] += 1;
                            assert_eq!(
                                before < 0.0,
                                after < 0.0,
                                "{name} {k} level {level}: {before} became {after}"
                            );
                        }
                        // Near the edge, the distance itself has to be right.
                        if before.abs() < EDGE / 2.0 {
                            assert!(
                                (before - after).abs() < slack,
                                "{name} {k} level {level}: {before} became {after}"
                            );
                        }
                    }
                    (place, p, strokes) = (next, map.at(p), new);
                }
            }
            checked
        };
        let checked = std::thread::scope(|scope| {
            let threads: Vec<_> = cases
                .iter()
                .map(|(s, name)| scope.spawn(|| check(s, name)))
                .collect();
            threads.into_iter().fold([0; 2], |a, t| {
                let b = t.join().unwrap();
                [a[0] + b[0], a[1] + b[1]]
            })
        });
        assert!(checked.iter().all(|&n| n > 5_000), "{checked:?}");
    }

    /// Translucent strokes and those of varying width stay few, however wide they become.
    #[test]
    fn single_strokes_stay_small_at_any_depth() {
        for (color, pressure) in [
            (200, vec![]),
            (255, vec![0.5, 1.0, 0.1]),
            (90, vec![1.0; 3]),
        ] {
            let s = Stroke {
                color: [0, 0, 0, color],
                pressure,
                ..stroke(vec![[0.0, 0.0], [300.0, 0.0], [400.0, 900.0]], 3.0, false)
            };
            // In the middle of the line, at its edge and just next to it.
            for y in [0.0, 1.0, 1.5, 1.6, 40.0] {
                for level in 1..=30 {
                    let scale = STEP.powi(level);
                    let map = Map {
                        scale,
                        offset: [-150.0 * scale, -y * scale],
                    };
                    let (made, covers) = derive(&s, &map, REACH);
                    let points: usize = made.iter().map(|s| s.points.len()).sum();
                    assert!(points < 2000, "{points} points at level {level}, y {y}");
                    assert!(!covers || color == 255);
                    let finite = made.iter().flat_map(|s| &s.points).flatten();
                    assert!(finite.copied().all(f32::is_finite));
                }
            }
            let deep = Map {
                scale: STEP.powi(9),
                offset: [-150.0 * STEP.powi(9), 0.0],
            };
            assert_eq!(derive(&s, &deep, REACH).0.len(), 1);
            assert_eq!(derive(&s, &deep, REACH).0[0].color, s.color);
        }
    }
}

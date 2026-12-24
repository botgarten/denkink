//! The strokes, and how one of them becomes bytes.

use crate::smooth::Line;
use anyhow::{Context as _, ensure};
use bench_core::{Stroke, deep::Place, workload};
use rand::{RngCore, SeedableRng};
use rand_chacha::ChaCha8Rng;
use std::sync::Arc;

/// A stroke and the world it lies in, as the board has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    pub place: Place,
    pub stroke: Stroke,
}

impl Thing {
    /// This one with the width, color and layer of another.
    pub fn with_look(&self, look: &Look) -> Self {
        let mut t = self.clone();
        t.stroke.width = look.width;
        t.stroke.color = look.color;
        t.stroke.set_extra(|e| e.layer = layer_id(look.layer));
        t
    }

    pub fn look(&self) -> Look {
        Look {
            width: self.stroke.width,
            color: self.stroke.color,
            layer: self.stroke.extra().layer.n as u16,
        }
    }

    pub fn moved(&self, by: [f32; 2]) -> Self {
        let mut t = self.clone();
        for p in &mut t.stroke.points {
            *p = [p[0] + by[0], p[1] + by[1]];
        }
        t.stroke.tidy();
        t
    }

    /// Bytes that it takes in memory.
    pub fn size(&self) -> usize {
        size_of::<Self>() + self.stroke.points.capacity() * 8 + self.stroke.pressure.capacity() * 4
    }
}

/// The app has ids for layers by now. Here they are numbers, as they were when this was measured.
pub fn layer_id(layer: u16) -> bench_core::Id {
    bench_core::Id {
        who: 0,
        n: layer.into(),
    }
}

/// Everything about a stroke but its shape. Groups, texts and the like are left out in this trial.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub width: f32,
    pub color: [u8; 4],
    pub layer: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub struct Id {
    pub author: u32,
    pub n: u32,
}

impl Id {
    pub fn key(self) -> String {
        format!("{:08x}.{}", self.author, self.n)
    }

    pub fn from_key(key: &str) -> Self {
        let (a, n) = key.split_once('.').expect("a key of ours");
        Self {
            author: u32::from_str_radix(a, 16).expect("a key of ours"),
            n: n.parse().expect("a key of ours"),
        }
    }
}

/// A place in the order. There is always another one between two.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Order(pub Box<[u8]>);

impl Order {
    pub fn nth(n: u32) -> Self {
        Self(n.to_be_bytes().into())
    }

    pub fn between(a: &Self, b: &Self) -> Self {
        debug_assert!(a < b);
        let mut out = Vec::new();
        let mut open = false;
        for i in 0.. {
            let x = a.0.get(i).map_or(0, |v| u16::from(*v));
            let y = b.0.get(i).filter(|_| !open).map_or(256, |v| u16::from(*v));
            let mid = x.midpoint(y);
            if x != y && mid > x {
                out.push(mid as u8);
                break;
            }
            open |= x != y;
            out.push(x as u8);
        }
        Self(out.into())
    }
}

/// What one change does to one stroke.
#[derive(Clone, Debug)]
pub enum Edit {
    Add(Id, Order, Arc<Thing>),
    Shape(Id, Arc<Thing>),
    Look(Id, Look),
    Order(Id, Order),
    Remove(Id),
}

// ---- strokes ----

pub struct Dice(ChaCha8Rng);

impl Dice {
    pub fn new(seed: u64) -> Self {
        Self(ChaCha8Rng::seed_from_u64(seed))
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.0.next_u64() % n as u64) as usize
    }

    pub fn range(&mut self, from: f64, to: f64) -> f64 {
        from + (to - from) * (self.0.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

const COLORS: [[u8; 4]; 6] = [
    [17, 19, 28, 255],
    [47, 91, 234, 255],
    [224, 72, 98, 255],
    [30, 150, 100, 255],
    [240, 160, 40, 255],
    [130, 80, 200, 255],
];

/// The strokes of the recordings in `app/traces`, smoothed as the app does it.
fn recorded() -> Vec<(Vec<[f64; 2]>, f64)> {
    let all = [
        include_str!("../../../app/traces/handwriting.csv"),
        include_str!("../../../app/traces/sketching.csv"),
        include_str!("../../../app/traces/circles.csv"),
    ];
    let mut out = Vec::new();
    for text in all {
        let mut at = [0.0; 2];
        let mut live: Option<(Line, [f64; 2])> = None;
        for l in text.lines().skip(1) {
            let f: Vec<_> = l.split(',').collect();
            let (a, b): (f64, f64) = (f[2].parse().unwrap(), f[3].parse().unwrap());
            match f[1] {
                "move" => {
                    at = [a, b];
                    if let Some((line, from)) = &mut live {
                        line.push([a - from[0], b - from[1]]);
                    }
                }
                "primary" if a != 0.0 => live = Some((Line::new([0.0; 2], 3.0), at)),
                "primary" => {
                    let done = live.take().map(|(l, _)| l.out).filter(|p| p.len() > 1);
                    out.extend(done.map(|p| (p, 3.0)));
                }
                _ => {}
            }
        }
    }
    out
}

/// `n` strokes by hand: each a recorded one, turned, scaled and bent differently, so that none is a copy.
pub fn by_hand(n: usize) -> Vec<Thing> {
    let base = recorded();
    let mut dice = Dice::new(7);
    (0..n)
        .map(|_| {
            let (points, width) = &base[dice.below(base.len())];
            let (sin, cos) = dice.range(-0.4, 0.4).sin_cos();
            let size = dice.range(0.4, 1.4);
            let at = [dice.range(-2e4, 2e4), dice.range(-2e4, 2e4)];
            let (far, long, from) = (
                dice.range(0.5, 3.0),
                dice.range(20.0, 60.0),
                dice.range(0.0, 6.0),
            );
            let point = |p: &[f64; 2]| {
                let x = p[0] + far * (p[1] / long + from).sin();
                let y = p[1] + far * (p[0] / long + from).cos();
                let turned = [x * cos - y * sin, x * sin + y * cos];
                [0, 1].map(|i| (at[i] + turned[i] * size) as f32)
            };
            let mut stroke = Stroke {
                points: points.iter().map(point).collect(),
                width: *width as f32,
                color: COLORS[dice.below(6)],
                pressure: Vec::new(),
                curve: true,
                handles: Vec::new(),
                id: bench_core::Id::NONE,
                extra: None,
            };
            stroke.tidy();
            let place = Place::root();
            Thing { place, stroke }
        })
        .collect()
}

/// The strokes that all measurements since phase 1 used.
pub fn generated(n: usize) -> Vec<Thing> {
    let all = workload::generate(n, 42, false).into_iter();
    all.map(|mut stroke| {
        stroke.tidy();
        let place = Place::root();
        Thing { place, stroke }
    })
    .collect()
}

// ---- bytes ----

pub fn put(out: &mut Vec<u8>, mut v: u64) {
    while v > 127 {
        out.push(v as u8 | 128);
        v >>= 7;
    }
    out.push(v as u8);
}

pub fn put_signed(out: &mut Vec<u8>, v: i64) {
    put(out, (v << 1 ^ v >> 63) as u64);
}

pub struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    pub fn bytes(&mut self, n: usize) -> anyhow::Result<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n).context("it ends early")?;
        self.0 = b;
        Ok(a)
    }

    pub fn array<const N: usize>(&mut self) -> anyhow::Result<[u8; N]> {
        Ok(self.bytes(N)?.try_into()?)
    }

    pub fn whole(&mut self) -> anyhow::Result<u64> {
        let mut v = 0;
        for i in 0..10 {
            let [b] = self.array()?;
            v |= u64::from(b & 127) << (7 * i);
            if b < 128 {
                return Ok(v);
            }
        }
        anyhow::bail!("a number is too long")
    }

    pub fn signed(&mut self) -> anyhow::Result<i64> {
        let v = self.whole()?;
        Ok((v >> 1) as i64 ^ -((v & 1) as i64))
    }

    pub fn list(&mut self) -> anyhow::Result<&'a [u8]> {
        let n = self.whole()?;
        self.bytes(n as usize)
    }
}

/// The exponent of the grid that the points of a tidy stroke lie on, as in the file of the app.
fn grid(points: &[[f32; 2]]) -> i16 {
    let mut e = i16::MAX;
    for v in points.iter().flatten().filter(|v| **v != 0.0) {
        let bits = v.to_bits();
        let (power, digits) = (bits >> 23 & 0xff, bits & 0x7f_ffff);
        let digits = if power == 0 { digits } else { digits | 1 << 23 };
        e = e.min(power.max(1) as i16 - 150 + digits.trailing_zeros() as i16);
    }
    if e == i16::MAX { 0 } else { e }
}

/// The world and the points: differences of differences on a grid, as in the file of the app.
pub fn put_shape(out: &mut Vec<u8>, t: &Thing) {
    put_signed(out, t.place.depth.into());
    for b in t.place.cell_bytes() {
        put(out, b.len() as u64);
        out.extend(b);
    }
    let s = &t.stroke;
    out.push(u8::from(s.curve) | u8::from(!s.pressure.is_empty()) << 1);
    put(out, s.points.len() as u64);
    let e = grid(&s.points);
    out.extend(e.to_le_bytes());
    let step = f64::from(e).exp2();
    for i in 0..2 {
        let (mut last, mut way) = (0, 0);
        for p in &s.points {
            let v = (f64::from(p[i]) / step) as i64;
            put_signed(out, v - last - way);
            (last, way) = (v, v - last);
        }
    }
    s.pressure.iter().for_each(|v| out.extend(v.to_le_bytes()));
}

pub fn shape(r: &mut Reader, look: Look) -> anyhow::Result<Thing> {
    let depth = i32::try_from(r.signed()?)?;
    let place =
        Place::from_bytes(depth, [r.list()?, r.list()?]).context("a place is out of reach")?;
    let [flags] = r.array()?;
    let n = r.whole()? as usize;
    ensure!((2..=65_000).contains(&n), "a stroke is damaged");
    let step = f64::from(i16::from_le_bytes(r.array()?)).exp2();
    let mut points = vec![[0.0; 2]; n];
    for i in 0..2 {
        let (mut last, mut way) = (0i64, 0i64);
        for p in &mut points {
            way = way.wrapping_add(r.signed()?);
            last = last.wrapping_add(way);
            p[i] = (last as f64 * step) as f32;
        }
    }
    let mut pressure = Vec::new();
    if flags & 2 != 0 {
        for _ in 0..n {
            pressure.push(f32::from_le_bytes(r.array()?));
        }
    }
    let mut stroke = Stroke {
        points,
        width: look.width,
        color: look.color,
        pressure,
        curve: flags & 1 != 0,
        handles: Vec::new(),
        id: bench_core::Id::NONE,
        extra: None,
    };
    stroke.set_extra(|e| e.layer = layer_id(look.layer));
    Ok(Thing { place, stroke })
}

pub fn put_look(out: &mut Vec<u8>, l: &Look) {
    out.extend(l.width.to_le_bytes());
    out.extend(l.color);
    put(out, l.layer.into());
}

pub fn look(r: &mut Reader) -> anyhow::Result<Look> {
    Ok(Look {
        width: f32::from_le_bytes(r.array()?),
        color: r.array()?,
        layer: r.whole()? as u16,
    })
}

/// All of a stroke in one piece.
pub fn whole_bytes(order: &Order, t: &Thing) -> Vec<u8> {
    let mut out = Vec::with_capacity(t.stroke.points.len() * 3 + 32);
    put(&mut out, order.0.len() as u64);
    out.extend(&order.0);
    put_look(&mut out, &t.look());
    put_shape(&mut out, t);
    out
}

pub fn from_whole(b: &[u8]) -> anyhow::Result<(Order, Thing)> {
    let mut r = Reader(b);
    let order = Order(r.list()?.into());
    let l = look(&mut r)?;
    Ok((order, shape(&mut r, l)?))
}

pub fn shape_bytes(t: &Thing) -> Vec<u8> {
    let mut out = Vec::with_capacity(t.stroke.points.len() * 3 + 16);
    put_shape(&mut out, t);
    out
}

//! The file of a drawing. The same on every platform.
//!
//! All numbers are little-endian. A list starts with its length as u32, the strokes with u64.
//!
//!   "STROKES\0", version u32
//!   images:  files (PNG or the like), each with its length as u64
//!   length of the rest without the checksum before it was compressed u64
//!   compressed with zlib from here on:
//!   participants:  number u64, how many ids they have given u32
//!   layers:  id, name (list of UTF-8 bytes), visible u8, opacity f32
//!   layer that is drawn on u32, pattern of the paper u8 (none, dots, lines, squares)
//!   places:  depth i32, x and y as lists of the bytes of whole numbers (see `bench_core::deep`)
//!   view:    place u32, center 2 x f64, zoom f64
//!   places to come back to:  id, name, place u32, center 2 x f64, zoom f64
//!   texts:   content, width of the lines f32 (in heights of the letters, 0 = any)
//!   strokes, bottom first:  id, layer u32, place u32, width f32, RGBA 4 x u8, flags u8 (1 curve,
//!            2 pressure, 4 handles, 8 plain points, 16 more), points (see below), then per
//!            point if flagged: pressure f32, handles 4 x f32. More: u8 (1 group, 2 locked, 4 image,
//!            8 text, 16 arrow, 32 fill, 64 light around it, 128 card), then what is flagged there: id of the group, image u32
//!            and its part 4 x f32, text u32 and where it begins and its direction 4 x f32, the groups at
//!            both ends of an arrow, the fill (1 a face, 2 hatching, 4 more if it has a color of
//!            its own) u8 and that color 3 x u8, of a card its author and its source (lists of UTF-8 bytes),
//!            1 if an agent wrote it u8 and the id of the card it is about
//!   checksum of everything before it, u64
//!
//! An arrow with pressure is a dashed one, see `bench_core::dash`. Versions that do not know this show its whole line.
//!
//! An id is the place of a participant in their list and a number, both like the differences below. Of a
//! stroke, it is by how much its number is higher than that of the one before.
//!
//! Points start with their number as u32. Plain ones are 2 x f32 each. Otherwise an i16 e follows, then
//! all x, then all y as whole numbers times two to the power of e, which is exact. Neighbours lie at
//! similar distances, so what is written is by how much each distance differs from the one before,
//! with 7 bits per byte, the lowest first, and the sign in the lowest bit.
//!
//! Version 1 was not compressed, had no length and only plain points. Neither it nor version 2 had
//! images, texts, places to come back to, more than one layer or "more".
//!
//! Version 3 had no fill and no light. Up to version 4 there were no participants and no ids: groups had numbers
//! of their own, and strokes knew their layer by its place. When such a file is read everything gets an id,
//! each time the same one.
//!
//! A file of a newer version is refused, never changed.

use crate::doc::{Doc, Layer, MOST_LAYERS, Mark, Participant};
use crate::photo;
use anyhow::{Context as _, bail, ensure};
use backend_capsule::Drawn;
use backend_capsule::Pattern;
use bench_core::{
    Arrow, Card, Extra, Fill, Form, Id, Image, ImageData, Spiral, Stroke, Text, camera::Camera,
    deep::Place,
};
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use std::collections::{HashMap, HashSet};
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

const MAGIC: &[u8; 8] = b"STROKES\0";
/// For drawings with texts that older versions would count wrong, or that are bent. All others are written as `USUAL`, so that
/// older versions read them.
const VERSION: u32 = 6;
const USUAL: u32 = 5;
/// The renderer counts a stroke's points with 16 bits.
const MAX_POINTS: usize = 65_000;
/// Steps from the middle of a world that are counted.
const FURTHEST: i64 = 1 << 50;
/// Drawings are saved about once a second. More makes files a little smaller and takes much longer.
const LEVEL: u32 = 3;

#[derive(Debug, PartialEq)]
pub struct Document {
    pub strokes: Vec<(Place, Stroke)>,
    pub at: Place,
    pub cam: Camera,
    pub doc: Doc,
}

/// FNV-1a over words. It finds damage, not intent.
fn checksum(b: &[u8]) -> u64 {
    let step = |h: u64, v: u64| (h ^ v).wrapping_mul(0x0100_0000_01b3).rotate_left(23);
    let (words, rest) = b.as_chunks::<8>();
    let h = words.iter().fold(0xcbf2_9ce4_8422_2325, |h, w| {
        step(h, u64::from_le_bytes(*w))
    });
    rest.iter().fold(h, |h, &v| step(h, v.into()))
}

pub fn encode(strokes: &[Drawn], at: &Place, cam: Camera, doc: &Doc) -> Vec<u8> {
    let all: Vec<_> = strokes.iter().map(|d| (&d.place, d.stroke())).collect();
    encode_all(&all, at, cam, doc)
}

/// A number for each different thing.
struct Numbers<K, T> {
    all: Vec<T>,
    by: HashMap<K, u32>,
}

impl<K: std::hash::Hash + Eq, T> Numbers<K, T> {
    fn new() -> Self {
        Self {
            all: Vec::new(),
            by: HashMap::new(),
        }
    }

    fn of(&mut self, key: K, make: impl FnOnce() -> T) -> u32 {
        *self.by.entry(key).or_insert_with(|| {
            self.all.push(make());
            self.all.len() as u32 - 1
        })
    }
}

/// Strokes with the same of these share what is written about their text. A copy shares its words with the text that it is from, but
/// one of them may be bent or broken into lines in another way.
fn alike(t: &Text) -> (usize, u32, u32, usize) {
    let form = t.form.as_ref().map_or(0, |f| Arc::as_ptr(f) as usize);
    (
        t.content.as_ptr() as usize,
        t.wrap.to_bits(),
        t.strokes,
        form,
    )
}

pub fn encode_all(strokes: &[(&Place, &Stroke)], at: &Place, cam: Camera, doc: &Doc) -> Vec<u8> {
    let mut places: Vec<&Place> = vec![at];
    let mut index = HashMap::from([(at, 0u32)]);
    let marks = doc.marks.iter().map(|m| &m.at);
    for place in strokes.iter().map(|s| s.0).chain(marks) {
        index.entry(place).or_insert_with(|| {
            places.push(place);
            places.len() as u32 - 1
        });
    }
    let mut images: Numbers<usize, &ImageData> = Numbers::new();
    let mut texts: Numbers<_, &Text> = Numbers::new();
    for (_, s) in strokes.iter().filter(|s| s.1.extra.is_some()) {
        let e = s.extra();
        if let Some(i) = &e.image {
            images.of(Arc::as_ptr(&i.data) as usize, || &i.data);
        }
        if let Some(t) = &e.text {
            texts.of(alike(t), || t);
        }
    }
    let points: usize = strokes.iter().map(|s| s.1.points.len()).sum();
    let mut out = Vec::with_capacity(points * 3 + strokes.len() * 24 + 1024);
    let list = |out: &mut Vec<u8>, b: &[u8]| {
        out.extend((b.len() as u32).to_le_bytes());
        out.extend(b);
    };
    let floats = |out: &mut Vec<u8>, v: &[f64]| v.iter().for_each(|v| out.extend(v.to_le_bytes()));
    out.extend((doc.people.len() as u32).to_le_bytes());
    for p in &doc.people {
        out.extend(p.number.to_le_bytes());
        out.extend(p.count.to_le_bytes());
    }
    out.extend((doc.layers.len() as u32).to_le_bytes());
    for l in &doc.layers {
        write_id(&mut out, l.id, 0);
        list(&mut out, l.name.as_bytes());
        out.push(l.visible.into());
        out.extend(1f32.to_le_bytes());
    }
    out.extend(u32::from(doc.rank(doc.active)).to_le_bytes());
    out.push(doc.pattern as u8);
    out.extend((places.len() as u32).to_le_bytes());
    for p in places {
        out.extend(p.depth.to_le_bytes());
        p.cell_bytes().iter().for_each(|b| list(&mut out, b));
    }
    out.extend(0u32.to_le_bytes());
    floats(&mut out, &[cam.center[0], cam.center[1], cam.zoom]);
    out.extend((doc.marks.len() as u32).to_le_bytes());
    for m in &doc.marks {
        write_id(&mut out, m.id, 0);
        list(&mut out, m.name.as_bytes());
        out.extend(index[&m.at].to_le_bytes());
        floats(&mut out, &[m.cam.center[0], m.cam.center[1], m.cam.zoom]);
    }
    let more = texts.all.iter().any(|t| t.strokes > 0 || t.form.is_some());
    let version = if more { VERSION } else { USUAL };
    out.extend((texts.all.len() as u32).to_le_bytes());
    for t in &texts.all {
        list(&mut out, t.content.as_bytes());
        out.extend(t.wrap.to_le_bytes());
        if more {
            out.extend(t.strokes.to_le_bytes());
            write_form(&mut out, t.form.as_deref());
        }
    }
    out.extend((strokes.len() as u64).to_le_bytes());
    let mut last = 0;
    for &(place, s) in strokes {
        let e = s.extra();
        write_id(&mut out, s.id, last);
        last = s.id.n;
        out.extend(u32::from(doc.rank(e.layer)).to_le_bytes());
        out.extend(index[place].to_le_bytes());
        out.extend(s.width.to_le_bytes());
        out.extend(s.color);
        let (pressure, handles) = (!s.pressure.is_empty(), !s.handles.is_empty());
        let grid = grid(&s.points);
        let kinds = [
            e.group.is_some(),
            e.locked,
            e.image.is_some(),
            e.text.is_some(),
            e.arrow.is_some(),
            e.fill.is_some(),
            e.glow,
            e.card.is_some(),
        ];
        let bits = |all: &[bool]| (0..).zip(all).map(|(i, &on)| u8::from(on) << i).sum::<u8>();
        let more = bits(&kinds);
        out.push(bits(&[
            s.curve,
            pressure,
            handles,
            grid.is_none(),
            more != 0,
        ]));
        out.extend((s.points.len() as u32).to_le_bytes());
        if let Some(e) = grid {
            out.extend(e.to_le_bytes());
            let step = f64::from(e).exp2();
            for i in 0..2 {
                let (mut last, mut way) = (0, 0);
                for p in &s.points {
                    let v = (f64::from(p[i]) / step) as i64;
                    write_whole(&mut out, v - last - way);
                    (last, way) = (v, v - last);
                }
            }
        }
        let plain = s.points.iter().flatten().filter(|_| grid.is_none());
        let all = plain.chain(&s.pressure).chain(s.handles.iter().flatten());
        all.for_each(|v| out.extend(v.to_le_bytes()));
        if more == 0 {
            continue;
        }
        out.push(more);
        if e.group.is_some() {
            write_id(&mut out, e.group, 0);
        }
        if let Some(i) = &e.image {
            let n = images.by[&(Arc::as_ptr(&i.data) as usize)];
            out.extend(n.to_le_bytes());
            i.uv.iter().for_each(|v| out.extend(v.to_le_bytes()));
        }
        if let Some(t) = &e.text {
            let n = texts.by[&alike(t)];
            out.extend(n.to_le_bytes());
            let both = t.at.iter().chain(&t.em);
            both.for_each(|v| out.extend(v.to_le_bytes()));
        }
        if let Some(a) = e.arrow {
            write_id(&mut out, a.from, 0);
            write_id(&mut out, a.to, 0);
        }
        if let Some(f) = e.fill {
            let kind = if f.hatch { 2 } else { 1 };
            out.push(kind | if f.color.is_some() { 4 } else { 0 });
            out.extend(f.color.into_iter().flatten());
        }
        if let Some(c) = &e.card {
            list(&mut out, c.author.as_bytes());
            list(&mut out, c.source.as_bytes());
            out.push(c.agent.into());
            write_id(&mut out, c.on, 0);
        }
    }
    let files: usize = images.all.iter().map(|i| i.file.len() + 8).sum();
    let mut file = Vec::with_capacity(out.len() / 2 + files + 64);
    file.extend(MAGIC);
    file.extend(version.to_le_bytes());
    file.extend((images.all.len() as u32).to_le_bytes());
    for i in images.all {
        file.extend((i.file.len() as u64).to_le_bytes());
        file.extend(&i.file);
    }
    file.extend((out.len() as u64).to_le_bytes());
    let mut z = ZlibEncoder::new(file, Compression::new(LEVEL));
    let mut file = z
        .write_all(&out)
        .and_then(|()| z.finish())
        .expect("writing to memory");
    file.extend(checksum(&file).to_le_bytes());
    file
}

/// The largest power of two that all these are multiples of, as its exponent. None if the numbers of
/// steps would not be exact.
fn grid(points: &[[f32; 2]]) -> Option<i16> {
    let (mut e, mut largest) = (i16::MAX, 0f32);
    for v in points.iter().flatten().filter(|v| **v != 0.0) {
        let bits = v.to_bits();
        let (power, digits) = (bits >> 23 & 0xff, bits & 0x7f_ffff);
        let digits = if power == 0 { digits } else { digits | 1 << 23 };
        e = e.min(power.max(1) as i16 - 150 + digits.trailing_zeros() as i16);
        largest = largest.max(v.abs());
    }
    if largest == 0.0 {
        return Some(0);
    }
    (f64::from(largest) / f64::from(e).exp2() < FURTHEST as f64).then_some(e)
}

/// A kind, and its numbers.
fn write_form(out: &mut Vec<u8>, form: Option<&Form>) {
    let mut put = |kind: u8, all: &[f32]| {
        out.push(kind);
        out.extend((all.len() as u32).to_le_bytes());
        all.iter().for_each(|v| out.extend(v.to_le_bytes()));
    };
    match form {
        None => put(0, &[]),
        Some(Form::Block(c)) => put(1, c.as_flattened()),
        Some(Form::Line(p)) => put(2, p.as_flattened()),
        Some(Form::Spiral(s)) => put(3 + u8::from(s.left), &[s.radius, s.angle, s.shrink]),
    }
}

fn write_whole(out: &mut Vec<u8>, v: i64) {
    let mut v = (v << 1 ^ v >> 63) as u64;
    while v > 127 {
        out.push(v as u8 | 128);
        v >>= 7;
    }
    out.push(v as u8);
}

fn write_id(out: &mut Vec<u8>, id: Id, last: u32) {
    write_whole(out, id.who.into());
    write_whole(out, i64::from(id.n) - i64::from(last));
}

/// The ids in a file that is being read.
struct Ids {
    version: u32,
    /// Groups of older files by their numbers.
    groups: HashMap<u32, Id>,
    /// Those that strokes, layers and places have.
    given: HashSet<Id>,
}

/// So many ids nobody gives.
const MOST_IDS: u32 = 1 << 31;

impl Ids {
    /// None in older files.
    fn read(&self, r: &mut Reader, doc: &mut Doc, last: u32) -> anyhow::Result<Id> {
        if self.version < 5 {
            return Ok(Id::NONE);
        }
        let who = usize::try_from(r.whole()?)?;
        let n = u32::try_from(r.whole()?.saturating_add(last.into()))?;
        let p = doc
            .people
            .get_mut(who)
            .context("a participant is missing")?;
        ensure!(n < MOST_IDS, "an id is damaged");
        p.count = p.count.max(n);
        let who = who as u16;
        Ok(if n == 0 { Id::NONE } else { Id { who, n } })
    }

    /// Of a stroke, a layer or a place. If it has none, or one that another thing has already, it gets a
    /// new one: a drawing is worth more than an id. `none`: here that is one, too.
    fn own(&mut self, id: Id, doc: &mut Doc, none: bool) -> Id {
        if (id.is_some() || none) && self.given.insert(id) {
            return id;
        }
        doc.sit_down(0);
        loop {
            let id = doc.new_id();
            if self.given.insert(id) {
                return id;
            }
        }
    }

    fn group(&mut self, r: &mut Reader, doc: &mut Doc) -> anyhow::Result<Id> {
        if self.version >= 5 {
            return self.read(r, doc, 0);
        }
        Ok(match r.u32()? {
            0 => Id::NONE,
            n => *self.groups.entry(n).or_insert_with(|| doc.new_id()),
        })
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> anyhow::Result<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n).context("the file ends early")?;
        self.0 = b;
        Ok(a)
    }

    fn array<const N: usize>(&mut self) -> anyhow::Result<[u8; N]> {
        Ok(self.bytes(N)?.try_into()?)
    }

    fn u32(&mut self) -> anyhow::Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn f64(&mut self) -> anyhow::Result<f64> {
        let v = f64::from_le_bytes(self.array()?);
        ensure!(v.is_finite(), "a number is not finite");
        Ok(v)
    }

    fn f32(&mut self) -> anyhow::Result<f32> {
        let v = f32::from_le_bytes(self.array()?);
        ensure!(v.is_finite(), "a number is not finite");
        Ok(v)
    }

    fn many<const N: usize>(&mut self, n: usize) -> anyhow::Result<Vec<[f32; N]>> {
        let (words, _) = self.bytes(n * N * 4)?.as_chunks::<4>();
        let (all, _) = words.as_chunks::<N>();
        let all: Vec<_> = all.iter().map(|v| v.map(f32::from_le_bytes)).collect();
        let finite = all.iter().flatten().all(|v| v.is_finite());
        ensure!(finite, "a number is not finite");
        Ok(all)
    }

    fn camera(&mut self) -> anyhow::Result<Camera> {
        let cam = Camera {
            center: [self.f64()?, self.f64()?],
            zoom: self.f64()?,
        };
        ensure!((1e-3..=1e5).contains(&cam.zoom), "the zoom is out of reach");
        // Farther away, two pixels have the same coordinates.
        let near = cam.center.iter().all(|v| v.abs() < 1e13);
        ensure!(near, "the view is out of reach");
        Ok(cam)
    }

    fn form(&mut self) -> anyhow::Result<Option<Arc<Form>>> {
        let [kind] = self.array()?;
        let count = self.u32()? as usize;
        ensure!(count <= MAX_POINTS * 2, "a form is damaged");
        let all = (0..count).map(|_| self.f32());
        let all = all.collect::<anyhow::Result<Vec<f32>>>()?;
        ensure!(all.iter().all(|v| v.is_finite()), "a form is damaged");
        let points = all.as_chunks::<2>().0;
        Ok(match (kind, &all[..]) {
            (0, []) => None,
            (1, _) => Some(Form::Block(points.try_into().context("a form is damaged")?)),
            (2, _) if points.len() > 1 => Some(Form::Line(points.to_vec())),
            (3 | 4, &[radius, angle, shrink]) => Some(Form::Spiral(Spiral {
                radius,
                angle,
                shrink,
                left: kind == 4,
            })),
            _ => bail!("a form is damaged"),
        }
        .map(Arc::new))
    }

    /// What a stroke is besides a line.
    fn more(
        &mut self,
        e: &mut Extra,
        (ids, doc): (&mut Ids, &mut Doc),
        images: &[Arc<ImageData>],
        texts: &[Text],
        points: usize,
    ) -> anyhow::Result<()> {
        let [kinds] = self.array()?;
        let four = |r: &mut Self| anyhow::Ok([r.f32()?, r.f32()?, r.f32()?, r.f32()?]);
        if kinds & 1 != 0 {
            e.group = ids.group(self, doc)?;
        }
        e.locked = kinds & 2 != 0;
        if kinds & 4 != 0 {
            let data = images.get(self.u32()? as usize);
            ensure!(points == 4, "an image has no corners");
            e.image = Some(Image {
                data: data.context("an image is missing")?.clone(),
                uv: four(self)?,
            });
        }
        if kinds & 8 != 0 {
            let text = texts.get(self.u32()? as usize);
            let text = text.context("a text is missing")?.clone();
            let [x, y, dx, dy] = four(self)?;
            e.text = Some(Text {
                at: [x, y],
                em: [dx, dy],
                ..text
            });
        }
        if kinds & 16 != 0 {
            ensure!(points == 5, "an arrow has no tip");
            e.arrow = Some(Arrow {
                from: ids.group(self, doc)?,
                to: ids.group(self, doc)?,
            });
        }
        if kinds & 32 != 0 {
            let [kind] = self.array()?;
            ensure!(matches!(kind, 1 | 2 | 5 | 6), "a fill is damaged");
            e.fill = Some(Fill {
                hatch: kind & 2 != 0,
                color: if kind & 4 != 0 {
                    Some(self.array()?)
                } else {
                    None
                },
            });
        }
        e.glow = kinds & 64 != 0;
        if kinds & 128 != 0 {
            let mut text = || anyhow::Ok(String::from_utf8_lossy(self.list()?).into_owned());
            let (author, source) = (text()?, text()?);
            let [agent] = self.array()?;
            let on = ids.group(self, doc)?;
            e.card = Some(Arc::new(Card {
                author,
                agent: agent != 0,
                source,
                on,
            }));
        }
        Ok(())
    }

    /// Nearly all of a file are these.
    #[inline(always)]
    fn whole(&mut self) -> anyhow::Result<i64> {
        let mut v = 0u64;
        for i in 0..10 {
            let [b] = self.array()?;
            v |= u64::from(b & 127) << (7 * i);
            if b < 128 {
                return Ok((v >> 1) as i64 ^ -((v & 1) as i64));
            }
        }
        bail!("a number is too long")
    }

    /// Points on a grid.
    fn points(&mut self, n: usize) -> anyhow::Result<Vec<[f32; 2]>> {
        let e = i16::from_le_bytes(self.array()?);
        ensure!((-149..=127).contains(&e), "a grid is out of reach");
        let step = f64::from(e).exp2();
        let mut all = vec![[0.0; 2]; n];
        for i in 0..2 {
            let (mut last, mut way) = (0i64, 0i64);
            for p in &mut all {
                way = way.wrapping_add(self.whole()?);
                last = last.wrapping_add(way);
                p[i] = (last as f64 * step) as f32;
                let near = last.unsigned_abs() < FURTHEST as u64 && way.unsigned_abs() < 1 << 52;
                ensure!(near && p[i].is_finite(), "a point is out of reach");
            }
        }
        Ok(all)
    }

    fn list(&mut self) -> anyhow::Result<&'a [u8]> {
        let n = self.u32()?;
        self.bytes(n as usize)
    }
}

/// What to make of images.
#[derive(Clone, Copy, PartialEq)]
enum See {
    Whole,
    /// Grey, which is much faster.
    Grey,
    /// Instead of each there is only its name, see `merge`.
    Names,
}

pub fn decode(b: &[u8]) -> anyhow::Result<Document> {
    decode_with(b, See::Whole)
}

/// Strokes that came from another computer.
pub fn decode_names(b: &[u8]) -> anyhow::Result<Document> {
    decode_with(b, See::Names)
}

/// Several at the same time: reading them is most of what there is to do for a drawing with photos.
fn photos(files: &[&[u8]]) -> Vec<std::sync::Arc<bench_core::ImageData>> {
    let read = |file: &[u8]| {
        photo::read(file.to_vec()).unwrap_or_else(|_| photo::unreadable(file.to_vec()))
    };
    // More would need too much memory at once, on a phone.
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4);
    if files.len() < 2 {
        return files.iter().map(|f| read(f)).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        let one = || {
            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Some((i, read(files.get(i)?)))
        };
        std::iter::from_fn(one).collect::<Vec<_>>()
    };
    let mut all = std::thread::scope(|scope| {
        let others: Vec<_> = (1..threads).map(|_| scope.spawn(work)).collect();
        let mut all = work();
        for o in others {
            all.extend(o.join().expect("a thread that reads photos"));
        }
        all
    });
    all.sort_by_key(|a| a.0);
    all.into_iter().map(|a| a.1).collect()
}

fn decode_with(b: &[u8], see: See) -> anyhow::Result<Document> {
    ensure!(b.starts_with(MAGIC), "this is not a drawing");
    let mut r = Reader(&b[MAGIC.len()..]);
    let version = r.u32()?;
    ensure!(version <= VERSION, "a newer version of the app made this");
    let (body, sum) = b.split_last_chunk::<8>().context("the file ends early")?;
    ensure!(
        checksum(body) == u64::from_le_bytes(*sum),
        "the file is damaged"
    );
    let mut r = Reader(body.get(MAGIC.len() + 4..).context("the file ends early")?);
    let mut inside = Vec::new();
    let mut images = Vec::new();
    if version > 2 {
        let mut files = Vec::new();
        for _ in 0..r.u32()? {
            let n = u64::from_le_bytes(r.array()?);
            let file = r.bytes(usize::try_from(n)?)?;
            match see {
                See::Grey => images.push(photo::unreadable(Vec::new())),
                See::Names => images.push(crate::merge::unknown(file.try_into()?)),
                See::Whole => files.push(file),
            }
        }
        images.extend(photos(&files));
    }
    if version > 1 {
        let length = u64::from_le_bytes(r.array()?);
        // Not more than it says, whatever comes.
        let mut z = ZlibDecoder::new(r.0).take(length.saturating_add(1));
        z.read_to_end(&mut inside).context("the file is damaged")?;
        ensure!(inside.len() as u64 == length, "the file is damaged");
        r = Reader(&inside);
    }
    let mut doc = Doc::default();
    let mut ids = Ids {
        version,
        groups: HashMap::new(),
        given: HashSet::new(),
    };
    if version > 4 {
        let people = r.u32()?;
        let few = (1..=u32::from(u16::MAX)).contains(&people);
        ensure!(few, "the file has too many participants");
        doc.people.clear();
        for _ in 0..people {
            let number = u64::from_le_bytes(r.array()?);
            let count = r.u32()?;
            ensure!(count < MOST_IDS, "a participant is damaged");
            doc.people.push(Participant { number, count });
        }
    }
    let layers = r.u32()?;
    ensure!(
        (1..=MOST_LAYERS as u32).contains(&layers),
        "the file has too many layers"
    );
    let names = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    doc.layers.clear();
    for i in 0..layers {
        let id = ids.read(&mut r, &mut doc, 0)?;
        let id = ids.own(id, &mut doc, i == 0 || version > 4);
        let name = names(r.list()?);
        let [visible, ..] = r.array::<5>()?;
        doc.layers.push(Layer {
            id,
            name: if name.is_empty() {
                format!("Layer {}", i + 1)
            } else {
                name
            },
            visible: visible != 0,
        });
    }
    if version > 2 {
        let active = r.u32()?;
        ensure!(active < layers, "a layer is missing");
        doc.active = doc.layers[active as usize].id;
        doc.pattern = match r.array()? {
            [0] => Pattern::None,
            [1] => Pattern::Dots,
            [2] => Pattern::Lines,
            [3] => Pattern::Squares,
            _ => bail!("the paper is damaged"),
        };
    }
    let mut places = Vec::new();
    for _ in 0..r.u32()? {
        let depth = i32::from_le_bytes(r.array()?);
        let cell = [r.list()?, r.list()?];
        places.push(Place::from_bytes(depth, cell).context("a place is out of reach")?);
    }
    let place = |i: u32| {
        places
            .get(i as usize)
            .cloned()
            .context("a place is missing")
    };
    let at = place(r.u32()?)?;
    let cam = r.camera()?;
    let mut texts: Vec<Text> = Vec::new();
    if version > 2 {
        for _ in 0..r.u32()? {
            let id = ids.read(&mut r, &mut doc, 0)?;
            let id = ids.own(id, &mut doc, false);
            let name = names(r.list()?);
            doc.marks.push(Mark {
                id,
                name,
                at: place(r.u32()?)?,
                cam: r.camera()?,
            });
        }
        for _ in 0..r.u32()? {
            texts.push(Text {
                content: names(r.list()?).into(),
                wrap: r.f32()?,
                at: [0.0; 2],
                em: [0.0; 2],
                strokes: if version > 5 { r.u32()? } else { 0 },
                form: if version > 5 { r.form()? } else { None },
            });
        }
    }
    let count = u64::from_le_bytes(r.array()?);
    let mut strokes = Vec::new();
    let mut last = 0;
    for _ in 0..count {
        let id = ids.read(&mut r, &mut doc, last)?;
        last = id.n;
        let id = ids.own(id, &mut doc, false);
        let layer = doc.layers.get(r.u32()? as usize);
        let layer = layer.context("a layer is missing")?.id;
        let place = place(r.u32()?)?;
        let width = r.f32()?;
        let color = r.array()?;
        let [flags] = r.array()?;
        let n = r.u32()? as usize;
        if !(2..=MAX_POINTS).contains(&n) || flags > 31 || width < 0.0 {
            bail!("a stroke is damaged");
        }
        let points = if version == 1 || flags & 8 != 0 {
            r.many(n)?
        } else {
            r.points(n)?
        };
        let pressure = if flags & 2 == 0 {
            Vec::new()
        } else {
            r.many::<1>(n)?.into_iter().flatten().collect()
        };
        let handles = if flags & 4 == 0 {
            Vec::new()
        } else {
            r.many(n)?
        };
        let curve = flags & 1 != 0;
        let mut extra = Extra {
            layer,
            ..Extra::default()
        };
        if flags & 16 != 0 {
            r.more(
                &mut extra,
                (&mut ids, &mut doc),
                &images,
                &texts,
                points.len(),
            )?;
        }
        let mut s = Stroke {
            id,
            points,
            width,
            color,
            pressure,
            curve,
            handles,
            extra: None,
        };
        s.set_extra(|e| *e = extra);
        strokes.push((place, s));
    }
    ensure!(r.0.is_empty(), "the file goes on after its end");
    if version == 1 {
        // Since then this is done when a stroke is drawn. Where there are deeper details, they would
        // see the difference.
        let deepest = strokes.iter().map(|(p, _): &(Place, _)| p.depth).max();
        let last = strokes.iter_mut().filter(|(p, _)| Some(p.depth) == deepest);
        last.for_each(|(_, s)| s.tidy());
    }
    doc.me = 0;
    Ok(Document {
        strokes,
        at,
        cam,
        doc,
    })
}

/// Either the whole new file is there afterwards or the old one.
pub fn write(path: &Path, b: &[u8]) -> anyhow::Result<()> {
    // Two at a time would write into the same part.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    write_alone(path, b)
}

fn write_alone(path: &Path, b: &[u8]) -> anyhow::Result<()> {
    let dir = path.parent().context("no folder")?;
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().context("no file name")?;
    let part = dir.join(format!(".{}.part", name.to_string_lossy()));
    let mut f = std::fs::File::create(&part)?;
    f.write_all(b)?;
    f.sync_all()?;
    std::fs::rename(&part, path)?;
    Ok(())
}

/// It begins like one, whatever it is called.
pub fn is_drawing(b: &[u8]) -> bool {
    b.starts_with(MAGIC)
}

pub fn read(path: &Path) -> anyhow::Result<Document> {
    decode(&std::fs::read(path)?)
}

/// For what is written in a drawing. Its images are missing.
pub fn read_texts(path: &Path) -> anyhow::Result<Document> {
    decode_with(&std::fs::read(path)?, See::Grey)
}

#[cfg(any(test, feature = "trial"))]
/// Some bytes of a file changed, with a sum that is right again, as somebody with bad intentions
/// would make it. `dice`: a number below another one.
pub fn damaged(good: &[u8], mut dice: impl FnMut(u64) -> u64) -> Vec<u8> {
    let start = MAGIC.len() + 4;
    let mut r = Reader(&good[start..good.len() - 8]);
    for _ in 0..r.u32().unwrap() {
        let n = u64::from_le_bytes(r.array().unwrap());
        r.bytes(n as usize).unwrap();
    }
    let images = good.len() - 8 - r.0.len();
    let mut inside = Vec::new();
    ZlibDecoder::new(&r.0[8..])
        .read_to_end(&mut inside)
        .unwrap();
    let mut before = good[start..images].to_vec();
    for _ in 0..=dice(3) {
        // Mostly inside, where the strokes are.
        let part = if dice(8) == 0 {
            &mut before
        } else {
            &mut inside
        };
        let at = dice(part.len() as u64) as usize;
        let end = (at + 4).min(part.len());
        match dice(4) {
            0 => part[at] ^= 1 << dice(8),
            1 => part[at] = [0, 1, 127, 128, 255][dice(5) as usize],
            2 => {
                let v = [f32::MAX, 1e-40, -1e30, 1e12][dice(4) as usize].to_le_bytes();
                part[at..end].copy_from_slice(&v[..end - at]);
            }
            _ => part[at..end].fill([0, 255][dice(2) as usize]),
        }
    }
    let mut out = [&good[..start], &before].concat();
    out.extend((inside.len() as u64).to_le_bytes());
    let mut z = flate2::write::ZlibEncoder::new(out, flate2::Compression::fast());
    std::io::Write::write_all(&mut z, &inside).unwrap();
    let mut out = z.finish().unwrap();
    let sum = checksum(&out);
    out.extend(sum.to_le_bytes());
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use backend_capsule::TileRenderer;
    use std::time::Duration;

    /// A drawing over several depths, with every kind of stroke.
    fn drawing() -> (TileRenderer, Camera) {
        rune::gpu::register_wgsl_compiler();
        let mut r = TileRenderer::new(512, [Duration::ZERO; 2], 1 << 24);
        r.init(64, 64).unwrap();
        let mut cam = Camera {
            center: [100.0, -50.0],
            zoom: 1.0,
        };
        for i in 0..6 {
            let x = cam.center.map(|v| v as f32);
            r.finish_live(Stroke {
                points: vec![x, [x[0] + 3.0, x[1]], [x[0] + 4.0, x[1] + 9.5]],
                width: 1.5 + i as f32,
                color: [i, 2, 3, 200],
                pressure: if i % 2 == 0 {
                    vec![]
                } else {
                    vec![0.5, 1.0, 0.0]
                },
                curve: i != 2,
                handles: if i == 3 { vec![[0.5; 4]; 3] } else { vec![] },
                id: Id {
                    who: 0,
                    n: u32::from(i) + 1,
                },
                extra: None,
            })
            .unwrap();
            for _ in 0..12 {
                cam.zoom *= 2.0;
                r.travel(&mut cam);
            }
        }
        (r, cam)
    }

    #[test]
    fn a_drawing_survives_the_file() {
        let (mut r, cam) = drawing();
        assert!(r.depth() > 5);
        let all = r.document();
        let d = decode(&encode(&all, r.place(), cam, &Doc::default())).unwrap();
        assert_eq!((&d.at, d.cam), (r.place(), cam));
        assert_eq!(d.strokes.len(), 6);
        for (a, b) in all.iter().zip(&d.strokes) {
            assert_eq!((&a.place, a.stroke()), (&b.0, &b.1));
            assert!(a.id().is_some());
        }
    }

    /// As version 1 wrote it.
    fn encode_1(strokes: &[(Place, Stroke)], at: &Place, cam: Camera) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        let list = |out: &mut Vec<u8>, b: &[u8]| {
            out.extend((b.len() as u32).to_le_bytes());
            out.extend(b);
        };
        out.extend([1u32, 1, 0].iter().flat_map(|v| v.to_le_bytes()));
        out.push(1);
        out.extend(1f32.to_le_bytes());
        out.extend((strokes.len() as u32 + 1).to_le_bytes());
        for p in std::iter::once(at).chain(strokes.iter().map(|s| &s.0)) {
            out.extend(p.depth.to_le_bytes());
            p.cell_bytes().iter().for_each(|b| list(&mut out, b));
        }
        out.extend(0u32.to_le_bytes());
        let view = [cam.center[0], cam.center[1], cam.zoom];
        out.extend(view.iter().flat_map(|v| v.to_le_bytes()));
        out.extend((strokes.len() as u64).to_le_bytes());
        for (i, (_, s)) in strokes.iter().enumerate() {
            out.extend([0, i as u32 + 1].iter().flat_map(|v| v.to_le_bytes()));
            out.extend(s.width.to_le_bytes());
            out.extend(s.color);
            let (pressure, handles) = (!s.pressure.is_empty(), !s.handles.is_empty());
            out.push(u8::from(s.curve) | u8::from(pressure) << 1 | u8::from(handles) << 2);
            out.extend((s.points.len() as u32).to_le_bytes());
            let all = s.points.iter().flatten().chain(&s.pressure);
            let all = all.chain(s.handles.iter().flatten());
            all.for_each(|v| out.extend(v.to_le_bytes()));
        }
        out.extend(checksum(&out).to_le_bytes());
        out
    }

    #[test]
    fn insides_and_light_survive_the_file() {
        let mut s = Stroke {
            points: vec![[0.0, 0.0], [9.0, 0.0], [9.0, 9.0], [0.0, 0.0]],
            width: 1.0,
            color: [1, 2, 3, 255],
            pressure: Vec::new(),
            curve: true,
            handles: Vec::new(),
            id: Id { who: 0, n: 1 },
            extra: None,
        };
        let cam = Camera {
            center: [0.0; 2],
            zoom: 1.0,
        };
        let same = |s: &Stroke| {
            let root = Place::root();
            let b = encode_all(&[(&root, s)], &root, cam, &Doc::default());
            decode(&b).unwrap().strokes[0].1 == *s
        };
        assert!(same(&s));
        for color in [None, Some([7, 8, 9])] {
            for hatch in [false, true] {
                s.set_extra(|e| e.fill = Some(Fill { hatch, color }));
                assert!(same(&s));
            }
        }
        s.set_extra(|e| {
            (e.fill, e.glow) = (None, true);
            e.card = Some(Arc::new(Card {
                author: "scout".into(),
                agent: true,
                source: "https://example.com/ä".into(),
                on: Id { who: 0, n: 1 },
            }));
        });
        assert!(same(&s));
    }

    /// It has everything that there was up to then, see `tests`.
    #[test]
    fn a_file_without_ids_gets_the_same_ones_each_time() {
        let file = include_bytes!("../tests/version-4.strokes");
        assert_eq!(file[MAGIC.len()], 4);
        let mut d = decode(file).unwrap();
        assert_eq!(decode(file).unwrap(), d);
        assert_eq!(
            (d.strokes.len(), d.doc.layers.len(), d.doc.marks.len()),
            (9, 3, 2)
        );
        // Nothing has the id of something else.
        let own = d.strokes.iter().map(|s| s.1.id);
        let own = own.chain(d.doc.layers.iter().map(|l| l.id));
        let mut all: Vec<Id> = own.chain(d.doc.marks.iter().map(|m| m.id)).collect();
        let e = |i: usize| d.strokes[i].1.extra();
        let link = e(3).arrow.unwrap();
        assert_eq!(e(1).group, e(2).group);
        assert_eq!(e(1).group, e(8).group);
        assert_eq!(link.from, e(4).group);
        assert!(e(0).group.is_none() && link.to.is_some());
        all.extend([e(1).group, e(4).group, link.to]);
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
        // The lowest layer is the one that a drawing begins with.
        assert_eq!(d.doc.layers[0].name, "Unten");
        assert!(d.doc.layers[0].id.is_none());
        assert_eq!(e(0).layer, d.doc.layers[0].id);
        assert_eq!(e(8).layer, d.doc.layers[2].id);
        assert_eq!(all.iter().map(|i| i.n).max(), Some(d.doc.people[0].count));
        // Whoever opens it has made everything.
        d.doc.sit_down(5);
        assert_eq!(
            (d.doc.people.len(), d.doc.me, d.doc.people[0].number),
            (1, 0, 5)
        );
        // Saved in the new way, it stays like that.
        let all: Vec<_> = d.strokes.iter().map(|(p, s)| (p, s)).collect();
        assert_eq!(decode(&encode_all(&all, &d.at, d.cam, &d.doc)).unwrap(), d);
    }

    /// A drawing is worth more than an id.
    #[test]
    fn what_has_no_id_of_its_own_gets_one() {
        let root = Place::root();
        let cam = Camera {
            center: [0.0; 2],
            zoom: 1.0,
        };
        let mut doc = Doc::default();
        doc.sit_down(9);
        let one = Stroke {
            points: vec![[0.0, 0.0], [9.0, 0.0]],
            width: 1.0,
            color: [1, 2, 3, 255],
            pressure: Vec::new(),
            curve: true,
            handles: Vec::new(),
            id: doc.new_id(),
            extra: None,
        };
        let none = Stroke {
            id: Id::NONE,
            ..one.clone()
        };
        let last = Stroke {
            id: Id { who: 0, n: 40 },
            ..one.clone()
        };
        let all = [&one, &none, &one, &last].map(|s| (&root, s));
        let d = decode(&encode_all(&all, &root, cam, &doc)).unwrap();
        let ids: Vec<Id> = d.strokes.iter().map(|s| s.1.id).collect();
        assert_eq!((ids[0], ids[3]), (one.id, last.id));
        // Not in the name of somebody who did not give them.
        assert_eq!(ids[1..3], [1, 2].map(|n| Id { who: 1, n }));
        assert_eq!(d.doc.people[0].count, 40);
    }

    #[test]
    fn a_file_of_the_first_version_can_be_read() {
        let (mut r, cam) = drawing();
        let all: Vec<_> = r.document();
        let mut all: Vec<_> = all
            .iter()
            .map(|d| (d.place.clone(), d.stroke().clone()))
            .collect();
        // Not on any grid.
        for p in all.iter_mut().flat_map(|(_, s)| &mut s.points) {
            p[0] *= 1.000_123;
        }
        let d = decode(&encode_1(&all, r.place(), cam)).unwrap();
        assert_eq!((&d.at, d.cam), (r.place(), cam));
        // Only what has no details below it is rounded, and by less than anybody sees.
        let (last, others) = all.split_last().unwrap();
        assert_eq!(&d.strokes[..others.len()], others);
        let new = &d.strokes[others.len()].1;
        assert_ne!(new, &last.1);
        for (a, b) in new.points.iter().zip(&last.1.points) {
            assert!((0..2).all(|i| (a[i] - b[i]).abs() <= last.1.width / 2048.0));
        }
    }

    #[test]
    fn everything_else_survives_the_file() {
        let mut doc = Doc {
            pattern: Pattern::Dots,
            ..Doc::default()
        };
        doc.add_layer();
        doc.add_layer();
        doc.move_layer(Id::NONE, true);
        doc.layers[2].visible = false;
        doc.layers[1].name = "Entwürfe".into();
        let place = Place::root().deeper([3.0, 9.0]);
        // Two worked on it.
        doc.people[0].number = 0xdead_beef_0000_0001;
        doc.sit_down(77);
        assert_eq!(doc.me, 1);
        let id = doc.new_id();
        doc.marks.push(Mark {
            id,
            name: "Anfang".into(),
            at: place.clone(),
            cam: Camera {
                center: [5.0, 7.0],
                zoom: 3.5,
            },
        });
        let image = photo::read(photo::encode(&[9; 6 * 4], 3, 2).unwrap()).unwrap();
        let text: Arc<str> = "Hallo\nWelt".into();
        let groups = [doc.new_id(), doc.new_id()];
        let mut strokes = Vec::new();
        for i in 0..6u16 {
            let mut s = Stroke {
                points: vec![[i.into(), 1.0]; [2, 4, 2, 5, 2, 4][usize::from(i)]],
                width: 2.0,
                color: [1, 2, 3, 4],
                pressure: vec![],
                curve: false,
                handles: vec![],
                id: doc.new_id(),
                extra: None,
            };
            s.set_extra(|e| {
                e.layer = doc.layers[usize::from(i) / 2].id;
                let [a, b, none] = [groups[0], groups[1], Id::NONE];
                e.group = [none, a, a, none, b, none][usize::from(i)];
                e.locked = i == 4;
                e.image = matches!(i, 1 | 5).then(|| Image {
                    data: image.clone(),
                    uv: [0.0, 0.25, 0.5, 1.0],
                });
                e.text = (i == 2).then(|| Text {
                    content: text.clone(),
                    at: [1.5, 2.5],
                    em: [0.0, 14.0],
                    wrap: 30.0,
                    strokes: 3,
                    form: Some(Arc::new(Form::Line(vec![[0.0, 1.5], [4.0, -2.25]]))),
                });
                e.arrow = (i == 3).then_some(Arrow {
                    from: groups[0],
                    to: Id::NONE,
                });
            });
            strokes.push((place.clone(), s));
        }
        let all: Vec<_> = strokes.iter().map(|(p, s)| (p, s)).collect();
        let cam = doc.marks[0].cam;
        let file = encode_all(&all, &place, cam, &doc);
        let d = decode(&file).unwrap();
        let there = Doc {
            me: 0,
            ..doc.clone()
        };
        assert_eq!(d.doc, there);
        assert_eq!(d.strokes, strokes);
        // The image is there once.
        let count = file.windows(4).filter(|w| *w == b"IHDR").count();
        assert_eq!(count, 1);
        for i in (0..file.len()).step_by(3) {
            let mut bad = file.clone();
            bad[i] ^= 0x24;
            assert!(decode(&bad).is_err());
            let end = bad.len() - 8;
            let sum = checksum(&bad[..end]);
            bad[end..].copy_from_slice(&sum.to_le_bytes());
            let _ = decode(&bad);
            let _ = decode_with(&bad, See::Grey);
        }
    }

    #[test]
    fn every_number_survives_the_file() {
        let line = |points: Vec<[f32; 2]>| Stroke {
            points,
            width: 3.0,
            color: [0, 0, 0, 255],
            pressure: vec![],
            curve: true,
            handles: vec![],
            id: Id::NONE,
            extra: None,
        };
        let mut seed = 7u32;
        let mut random = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f32::from_bits(seed)
        };
        let mut wild = Vec::new();
        while wild.len() < 500 {
            let p = [random(), random()];
            wild.extend(Some(p).filter(|p| p.iter().all(|v| v.is_finite())));
        }
        let near: Vec<_> = wild.iter().map(|p| p.map(|v| v % 1e4)).collect();
        let strokes = [
            line(wild.clone()),
            line(near),
            line(vec![[0.0, -0.0], [0.0, 0.0]]),
            line(vec![[f32::MAX, f32::MIN], [0.0, 1.0]]),
            line(vec![[f32::MAX; 2]; 2]),
            line(vec![[f32::from_bits(1), 0.0], [-f32::MIN_POSITIVE, 0.0]]),
            line(vec![[16_777_216.0, -5.0], [1e-3, 0.1]]),
            line(vec![[16_777_216.0, -5.0], [0.5, 1.0 / 1024.0]]),
        ];
        assert!(grid(&strokes[0].points).is_none());
        assert!(grid(&strokes[6].points).is_none());
        assert_eq!(grid(&strokes[7].points), Some(-10));
        // Two at a time, so that single wild numbers get onto a grid, too.
        let pairs = wild.windows(2).map(|p| line(p.to_vec()));
        let strokes: Vec<_> = strokes.into_iter().chain(pairs).collect();
        let root = Place::root();
        let all: Vec<_> = strokes.iter().map(|s| (&root, s)).collect();
        let cam = Camera {
            center: [0.0; 2],
            zoom: 1.0,
        };
        let d = decode(&encode_all(&all, &root, cam, &Doc::default())).unwrap();
        assert_eq!(d.strokes.len(), strokes.len());
        for (a, b) in strokes.iter().zip(d.strokes) {
            let id = a.id;
            assert_eq!(*a, Stroke { id, ..b.1 });
        }
    }

    #[test]
    fn damage_is_noticed_and_never_crashes() {
        let (mut r, cam) = drawing();
        let good = encode(&r.document(), r.place(), cam, &Doc::default());
        for i in 0..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 0x41;
            assert!(decode(&bad).is_err(), "byte {i}");
            assert!(decode(&good[..i]).is_err(), "cut at {i}");
            // The same with a fitting checksum: it may be read, but must not panic.
            let end = bad.len() - 8;
            let sum = checksum(&bad[..end]);
            bad[end..].copy_from_slice(&sum.to_le_bytes());
            let _ = decode(&bad);
        }
        // Damage that was there before it was compressed.
        let start = MAGIC.len() + 16;
        let mut inside = Vec::new();
        let mut z = ZlibDecoder::new(&good[start..good.len() - 8]);
        z.read_to_end(&mut inside).unwrap();
        for i in 0..inside.len() {
            for flip in [0x41, 0x80, 0xff] {
                inside[i] ^= flip;
                let mut z = ZlibEncoder::new(good[..start].to_vec(), Compression::fast());
                z.write_all(&inside).unwrap();
                let mut bad = z.finish().unwrap();
                bad.extend(checksum(&bad).to_le_bytes());
                let _ = decode(&bad);
                inside[i] ^= flip;
            }
        }
    }

    #[test]
    #[ignore = "sizes and times of the files in FILES, separated by :"]
    fn how_large_files_are() {
        let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1e3;
        for f in std::env::var("FILES").unwrap().split(':') {
            let before = std::fs::read(f).unwrap();
            let d = decode(&before).unwrap();
            let all: Vec<_> = d.strokes.iter().map(|(p, s)| (p, s)).collect();
            let (mut write, mut read, mut size) = (Vec::new(), Vec::new(), 0);
            for _ in 0..9 {
                let t = std::time::Instant::now();
                let b = encode_all(&all, &d.at, d.cam, &d.doc);
                write.push(ms(t));
                let t = std::time::Instant::now();
                let again = decode(&b).unwrap();
                read.push(ms(t));
                assert!(again == d);
                size = b.len();
            }
            write.sort_by(f64::total_cmp);
            read.sort_by(f64::total_cmp);
            let (n, w, r, name) = (all.len(), write[4], read[4], f.rsplit('/').next().unwrap());
            println!("{n} strokes, {size} bytes, write {w:.2} ms, read {r:.2} ms, {name}");
        }
    }

    #[test]
    fn writing_replaces_the_file_as_a_whole() {
        let dir = std::env::temp_dir().join(format!("strokes-test-{}", std::process::id()));
        let path = dir.join("a.strokes");
        write(&path, b"one").unwrap();
        write(&path, b"two").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn photos_that_are_read_at_the_same_time_stay_in_order() {
        let file = |v: u8| {
            // The first ones take longest.
            let side = 400 - 30 * u32::from(v);
            photo::encode(&vec![v; (side * side * 4) as usize], side, side).unwrap()
        };
        let mut files: Vec<Vec<u8>> = (0..12).map(file).collect();
        files[5] = b"no photo".to_vec();
        let all = photos(&files.iter().map(Vec::as_slice).collect::<Vec<_>>());
        assert_eq!(all.len(), 12);
        for (i, image) in all.iter().enumerate() {
            assert_eq!(image.file, files[i], "{i}");
            assert_eq!(image.width, if i == 5 { 1 } else { 400 - 30 * i as u32 });
        }
    }
}

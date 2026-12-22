//! The file of a drawing. The same on every platform.
//!
//! All numbers are little-endian. A list starts with its length as u32, the strokes with u64.
//!
//!   "STROKES\0", version u32, length of the rest without the checksum before it was compressed u64
//!   compressed with zlib from here on:
//!   layers:  name (list of UTF-8 bytes), visible u8, opacity f32
//!   places:  depth i32, x and y as lists of the bytes of whole numbers (see `bench_core::deep`)
//!   view:    place u32, center 2 x f64, zoom f64
//!   strokes, bottom first:  layer u32, place u32, width f32, RGBA 4 x u8, flags u8 (1 curve,
//!            2 pressure, 4 handles, 8 plain points), points (see below), then per point if
//!            flagged: pressure f32, handles 4 x f32
//!   checksum of everything before it, u64
//!
//! Points start with their number as u32. Plain ones are 2 x f32 each. Otherwise an i16 e follows, then
//! all x, then all y as whole numbers times two to the power of e, which is exact. Neighbours lie at
//! similar distances, so what is written is by how much each distance differs from the one before,
//! with 7 bits per byte, the lowest first, and the sign in the lowest bit.
//!
//! Version 1 was not compressed, had no length and only plain points.
//!
//! There is one layer until the app has more. A file of a newer version is refused, never changed.

use anyhow::{Context as _, bail, ensure};
use backend_capsule::Drawn;
use bench_core::{Stroke, camera::Camera, deep::Place};
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::path::Path;

const MAGIC: &[u8; 8] = b"STROKES\0";
const VERSION: u32 = 2;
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

pub fn encode(strokes: &[Drawn], at: &Place, cam: Camera) -> Vec<u8> {
    let all: Vec<_> = strokes.iter().map(|d| (&d.place, d.stroke())).collect();
    encode_all(&all, at, cam)
}

fn encode_all(strokes: &[(&Place, &Stroke)], at: &Place, cam: Camera) -> Vec<u8> {
    let mut places: Vec<&Place> = vec![at];
    let mut index = HashMap::from([(at, 0u32)]);
    for &(place, _) in strokes {
        index.entry(place).or_insert_with(|| {
            places.push(place);
            places.len() as u32 - 1
        });
    }
    let points: usize = strokes.iter().map(|s| s.1.points.len()).sum();
    let mut out = Vec::with_capacity(points * 3 + strokes.len() * 24 + 1024);
    let list = |out: &mut Vec<u8>, b: &[u8]| {
        out.extend((b.len() as u32).to_le_bytes());
        out.extend(b);
    };
    out.extend(1u32.to_le_bytes());
    list(&mut out, b"");
    out.push(1);
    out.extend(1f32.to_le_bytes());
    out.extend((places.len() as u32).to_le_bytes());
    for p in places {
        out.extend(p.depth.to_le_bytes());
        p.cell_bytes().iter().for_each(|b| list(&mut out, b));
    }
    out.extend(0u32.to_le_bytes());
    for v in [cam.center[0], cam.center[1], cam.zoom] {
        out.extend(v.to_le_bytes());
    }
    out.extend((strokes.len() as u64).to_le_bytes());
    for &(place, s) in strokes {
        out.extend(0u32.to_le_bytes());
        out.extend(index[place].to_le_bytes());
        out.extend(s.width.to_le_bytes());
        out.extend(s.color);
        let (pressure, handles) = (!s.pressure.is_empty(), !s.handles.is_empty());
        let grid = grid(&s.points);
        let flags = [s.curve, pressure, handles, grid.is_none()];
        out.push((0..4).map(|i| u8::from(flags[i]) << i).sum());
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
    }
    let mut file = Vec::with_capacity(out.len() / 2 + 64);
    file.extend(MAGIC);
    file.extend(VERSION.to_le_bytes());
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

fn write_whole(out: &mut Vec<u8>, v: i64) {
    let mut v = (v << 1 ^ v >> 63) as u64;
    while v > 127 {
        out.push(v as u8 | 128);
        v >>= 7;
    }
    out.push(v as u8);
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

pub fn decode(b: &[u8]) -> anyhow::Result<Document> {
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
    if version > 1 {
        let length = u64::from_le_bytes(r.array()?);
        // Not more than it says, whatever comes.
        let mut z = ZlibDecoder::new(r.0).take(length.saturating_add(1));
        z.read_to_end(&mut inside).context("the file is damaged")?;
        ensure!(inside.len() as u64 == length, "the file is damaged");
        r = Reader(&inside);
    }
    let layers = r.u32()?;
    ensure!(
        layers == 1,
        "the file has layers, which this version has not"
    );
    r.list()?;
    r.bytes(5)?;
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
    let cam = Camera {
        center: [r.f64()?, r.f64()?],
        zoom: r.f64()?,
    };
    ensure!((1e-3..=1e5).contains(&cam.zoom), "the zoom is out of reach");
    let count = u64::from_le_bytes(r.array()?);
    let mut strokes = Vec::new();
    for _ in 0..count {
        ensure!(r.u32()? < layers, "a layer is missing");
        let place = place(r.u32()?)?;
        let width = r.f32()?;
        let color = r.array()?;
        let [flags] = r.array()?;
        let n = r.u32()? as usize;
        if !(2..=MAX_POINTS).contains(&n) || flags > 15 || width < 0.0 {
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
        let s = Stroke {
            points,
            width,
            color,
            pressure,
            curve,
            handles,
        };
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
    Ok(Document { strokes, at, cam })
}

/// Either the whole new file is there afterwards or the old one.
pub fn write(path: &Path, b: &[u8]) -> anyhow::Result<()> {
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

pub fn read(path: &Path) -> anyhow::Result<Document> {
    decode(&std::fs::read(path)?)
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
        let d = decode(&encode(&all, r.place(), cam)).unwrap();
        assert_eq!((&d.at, d.cam), (r.place(), cam));
        assert_eq!(d.strokes.len(), 6);
        for (a, b) in all.iter().zip(&d.strokes) {
            assert_eq!((&a.place, a.stroke()), (&b.0, &b.1));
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
    fn every_number_survives_the_file() {
        let line = |points: Vec<[f32; 2]>| Stroke {
            points,
            width: 3.0,
            color: [0, 0, 0, 255],
            pressure: vec![],
            curve: true,
            handles: vec![],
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
        let d = decode(&encode_all(&all, &root, cam)).unwrap();
        assert_eq!(d.strokes.len(), strokes.len());
        for (a, b) in strokes.iter().zip(&d.strokes) {
            assert_eq!(a, &b.1);
        }
    }

    #[test]
    fn damage_is_noticed_and_never_crashes() {
        let (mut r, cam) = drawing();
        let good = encode(&r.document(), r.place(), cam);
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
        let start = MAGIC.len() + 12;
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
    fn writing_replaces_the_file_as_a_whole() {
        let dir = std::env::temp_dir().join(format!("strokes-test-{}", std::process::id()));
        let path = dir.join("a.strokes");
        write(&path, b"one").unwrap();
        write(&path, b"two").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

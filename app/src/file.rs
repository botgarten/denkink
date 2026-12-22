//! The file of a drawing. The same on every platform.
//!
//! All numbers are little-endian. A list starts with its length as u32, the strokes with u64.
//!
//!   "STROKES\0", version u32
//!   layers:  name (list of UTF-8 bytes), visible u8, opacity f32
//!   places:  depth i32, x and y as lists of the bytes of whole numbers (see `bench_core::deep`)
//!   view:    place u32, center 2 x f64, zoom f64
//!   strokes, bottom first:  layer u32, place u32, width f32, RGBA 4 x u8, flags u8 (1 curve,
//!            2 pressure, 4 handles), points (list of 2 x f32), then per point if flagged:
//!            pressure f32, handles 4 x f32
//!   checksum of everything before it, u64
//!
//! There is one layer until the app has more. A file of a newer version is refused, never changed.

use anyhow::{Context as _, bail, ensure};
use backend_capsule::Drawn;
use bench_core::{Stroke, camera::Camera, deep::Place};
use std::collections::HashMap;
use std::io::Write as _;
use std::path::Path;

const MAGIC: &[u8; 8] = b"STROKES\0";
const VERSION: u32 = 1;
/// The renderer counts a stroke's points with 16 bits.
const MAX_POINTS: usize = 65_000;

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
    let mut places: Vec<&Place> = vec![at];
    let mut index = HashMap::from([(at, 0u32)]);
    for d in strokes {
        index.entry(&d.place).or_insert_with(|| {
            places.push(&d.place);
            places.len() as u32 - 1
        });
    }
    let points: usize = strokes.iter().map(|d| d.stroke().points.len()).sum();
    let mut out = Vec::with_capacity(points * 8 + strokes.len() * 24 + 1024);
    out.extend(MAGIC);
    out.extend(VERSION.to_le_bytes());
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
    for d in strokes {
        let s = d.stroke();
        out.extend(0u32.to_le_bytes());
        out.extend(index[&d.place].to_le_bytes());
        out.extend(s.width.to_le_bytes());
        out.extend(s.color);
        let (pressure, handles) = (!s.pressure.is_empty(), !s.handles.is_empty());
        out.push(u8::from(s.curve) | u8::from(pressure) << 1 | u8::from(handles) << 2);
        out.extend((s.points.len() as u32).to_le_bytes());
        let all = s.points.iter().flatten();
        let all = all.chain(&s.pressure).chain(s.handles.iter().flatten());
        all.for_each(|v| out.extend(v.to_le_bytes()));
    }
    out.extend(checksum(&out).to_le_bytes());
    out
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
        if !(2..=MAX_POINTS).contains(&n) || flags > 7 || width < 0.0 {
            bail!("a stroke is damaged");
        }
        let points = r.many(n)?;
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

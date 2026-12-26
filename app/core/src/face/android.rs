//! Pictures on a phone: packed and read by what the system has for it, see `media`. The camera is the business of the
//! app around this, which gives what it sees to `Picture::seen`.

use super::{SIDE, whole_in};
use crate::media::{Codec, Format};
use anyhow::{Context as _, ensure};
use rune::NativeSurface;
use rune::native_surface::{ByteFrame, ColorInfo, Format as Pixels};
use std::sync::Arc;
use std::time::Duration;

/// Nobody sends larger ones, whatever they say.
const LARGEST: usize = 1024;
/// `COLOR_FormatYUV420Planar` and `COLOR_FormatYUV420SemiPlanar`.
const APART: i32 = 19;
const PAIRS: i32 = 21;
/// So many pictures a codec may keep back.
const LATEST: u32 = 6;
/// A codec that needs longer than that is not waited for.
const SOON: Duration = Duration::from_millis(120);

/// Brightness, and after each other blue and red in half the size. As it is sent: BT.709, from 16 on.
struct Frame {
    size: [usize; 2],
    light: Vec<u8>,
    colors: Vec<u8>,
}

#[derive(Clone)]
pub struct Picture(Arc<Frame>);

/// What a camera gives: brightness, blue and red, how far apart their rows are, and the last two their pixels.
pub struct Raw<'a> {
    pub size: [usize; 2],
    pub planes: [&'a [u8]; 3],
    pub rows: [usize; 2],
    pub step: usize,
}

impl Raw<'_> {
    fn fits(&self) -> bool {
        let [w, h] = self.size;
        let end = |rows: usize, h: usize, w: usize| rows * h.saturating_sub(1) + w;
        let [y, u, v] = self.planes;
        let colors = end(
            self.rows[1],
            h / 2,
            (w / 2).saturating_sub(1) * self.step + 1,
        );
        w >= 16
            && h >= 16
            && y.len() >= end(self.rows[0], h, w)
            && u.len() >= colors
            && v.len() >= colors
    }
}

impl Picture {
    /// The middle of what a camera sees, turned to the right by so many quarters.
    pub fn seen(raw: &Raw, quarters: u8) -> Option<Self> {
        if !raw.fits() {
            return None;
        }
        let [w, h] = raw.size;
        let side = w.min(h);
        let (left, top) = ((w - side) / 2, (h - side) / 2);
        // Where in the camera's picture a point of the new one is.
        let from = |x: f32, y: f32| {
            let (x, y) = (x / SIDE as f32, y / SIDE as f32);
            let (x, y) = match quarters % 4 {
                0 => (x, y),
                1 => (y, 1.0 - x),
                2 => (1.0 - x, 1.0 - y),
                _ => (1.0 - y, x),
            };
            [
                left as f32 + x * side as f32 - 0.5,
                top as f32 + y * side as f32 - 0.5,
            ]
        };
        // Between four of them.
        let mixed = |[x, y]: [f32; 2], [w, h]: [usize; 2], at: &dyn Fn(usize, usize) -> u8| {
            let (x, y) = (x.clamp(0.0, w as f32 - 1.0), y.clamp(0.0, h as f32 - 1.0));
            let (i, j) = (x as usize, y as usize);
            let (s, t) = (x - i as f32, y - j as f32);
            let (k, l) = ((i + 1).min(w - 1), (j + 1).min(h - 1));
            let row = |y| f32::from(at(i, y)) * (1.0 - s) + f32::from(at(k, y)) * s;
            row(j) * (1.0 - t) + row(l) * t
        };
        let light = |p: [f32; 2]| mixed(p, raw.size, &|x, y| raw.planes[0][y * raw.rows[0] + x]);
        let color = |which: usize, p: [f32; 2]| {
            let p = p.map(|v| (v - 0.5) / 2.0);
            let at = |x: usize, y: usize| raw.planes[which][y * raw.rows[1] + x * raw.step];
            mixed(p, [w / 2, h / 2], &at) - 128.0
        };
        let mut f = Frame::new([SIDE; 2]);
        // Cameras count from 0 on and mix colors as in BT.601.
        for y in 0..SIDE / 2 {
            for x in 0..SIDE / 2 {
                let p = from(2.0 * x as f32 + 1.0, 2.0 * y as f32 + 1.0);
                let (blue, red) = (color(1, p), color(2, p));
                let part = -0.118_188 * blue - 0.212_685 * red;
                for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (x, y) = (2 * x + i, 2 * y + j);
                    let v = light(from(x as f32 + 0.5, y as f32 + 0.5)) + part;
                    f.light[y * SIDE + x] = (16.5 + v * 219.0 / 255.0).clamp(16.0, 235.0) as u8;
                }
                let both = [
                    1.018_640 * blue + 0.114_618 * red,
                    0.075_049 * blue + 1.025_327 * red,
                ];
                let to = y * SIDE + 2 * x;
                for (i, v) in both.into_iter().enumerate() {
                    f.colors[to + i] = (128.5 + v * 224.0 / 255.0).clamp(16.0, 240.0) as u8;
                }
            }
        }
        Some(Self(Arc::new(f)))
    }

    pub fn show(&self, on: &NativeSurface, n: u64) -> anyhow::Result<()> {
        let f = &self.0;
        let [w, h] = f.size.map(|v| v as u32);
        let planes = [f.light.clone(), f.colors.clone()];
        let bytes = ByteFrame::new(w, h, Pixels::Nv12Video, ColorInfo::default(), planes);
        on.push_bytes(bytes, n).map_err(anyhow::Error::msg)
    }

    /// The square in the middle of it, as large as it is sent.
    fn cut(&self) -> Self {
        let f = &self.0;
        if f.size == [SIDE; 2] {
            return self.clone();
        }
        let [w, h] = f.size;
        let side = w.min(h);
        let (left, top) = ((w - side) / 2 & !1, (h - side) / 2 & !1);
        let mut small = Frame::new([SIDE; 2]);
        for y in 0..SIDE {
            for x in 0..SIDE {
                let (i, j) = (left + x * side / SIDE, top + y * side / SIDE);
                small.light[y * SIDE + x] = f.light[j * w + i];
                if (x | y) & 1 == 0 {
                    let (from, to) = (j / 2 * w + i / 2 * 2, y / 2 * SIDE + x);
                    small.colors[to..to + 2].copy_from_slice(&f.colors[from..from + 2]);
                }
            }
        }
        Self(Arc::new(small))
    }

    /// One in which each point of the brightness is what `of` says, and all colors as well.
    #[cfg(any(test, feature = "trial"))]
    pub fn drawn([w, h]: [usize; 2], of: impl Fn(usize, usize) -> [u8; 3]) -> Self {
        let mut f = Frame::new([w, h]);
        for y in 0..h {
            for x in 0..w {
                let [light, blue, red] = of(x, y);
                f.light[y * w + x] = light;
                if (x | y) & 1 == 0 {
                    f.colors[y / 2 * w + x..][..2].copy_from_slice(&[blue, red]);
                }
            }
        }
        Self(Arc::new(f))
    }

    /// Brightness, blue and red at a point, and how large it is.
    #[cfg(any(test, feature = "trial"))]
    pub fn look(&self, x: usize, y: usize) -> ([u8; 3], [usize; 2]) {
        let f = &self.0;
        let w = f.size[0];
        let at = y / 2 * w + x / 2 * 2;
        ([f.light[y * w + x], f.colors[at], f.colors[at + 1]], f.size)
    }
}

impl Frame {
    fn new([w, h]: [usize; 2]) -> Self {
        Self {
            size: [w, h],
            light: vec![0; w * h],
            colors: vec![0; w * h / 2],
        }
    }
}

pub type Give = Arc<dyn Fn(Picture) + Send + Sync>;

// --- To bytes ---

/// Android begins each part with 0, 0, 1, and in the pictures that are sent its length is there.
fn with_lengths(b: &[u8]) -> Vec<u8> {
    let starts: Vec<usize> = (0..b.len().saturating_sub(2))
        .filter(|&i| b[i..i + 3] == [0, 0, 1])
        .collect();
    let mut out = Vec::with_capacity(b.len() + 8);
    for (i, &s) in starts.iter().enumerate() {
        let end = starts.get(i + 1).copied().unwrap_or(b.len());
        let mut part = &b[s + 3..end];
        // No part ends with a zero: that belongs to the next beginning.
        while let [rest @ .., 0] = part {
            part = rest;
        }
        if !part.is_empty() {
            out.extend((part.len() as u32).to_be_bytes());
            out.extend(part);
        }
    }
    out
}

pub struct Packer {
    codec: Codec,
    /// How far apart rows are in what it takes, and where the colors begin.
    row: usize,
    rows: usize,
    /// What one has to know to read the pictures.
    about: Vec<u8>,
    at: i64,
}

impl Packer {
    pub fn new(bits: u32, rate: u32) -> anyhow::Result<Self> {
        let how = |profile: bool| {
            let f = Format::new("video/avc")
                .with("width", SIDE as i32)
                .with("height", SIDE as i32)
                .with("color-format", PAIRS)
                .with("bitrate", bits as i32)
                .with("frame-rate", rate as i32)
                // Whoever needs a whole one asks for it.
                .with("i-frame-interval", 60)
                .with("max-bframes", 0)
                .with("priority", 0)
                .with("latency", 1)
                .with("color-standard", 1)
                .with("color-transfer", 3)
                .with("color-range", 2);
            match profile {
                // As much as every reader knows, and constant in what it needs.
                true => f
                    .with("bitrate-mode", 2)
                    .with("profile", 1)
                    .with("level", 512),
                false => f,
            }
        };
        const WHY: &str = "pictures cannot be sent";
        let codec =
            Codec::encoder(&how(true), WHY).or_else(|_| Codec::encoder(&how(false), WHY))?;
        let takes = codec.takes();
        let get = |name: &str| {
            takes
                .get(name)
                .map_or(SIDE, |v| (v.max(0) as usize).max(SIDE))
        };
        Ok(Self {
            row: get("stride"),
            rows: get("slice-height"),
            codec,
            about: Vec::new(),
            at: 0,
        })
    }

    /// Bits and pictures in a second.
    pub fn limit(&self, bits: u32, _: u32) {
        let how = Format::empty().with("video-bitrate", bits as i32);
        self.codec.set(&how);
    }

    /// The square that is sent, and its bytes. Not every picture gives some. `whole`: it can be read without the
    /// ones before.
    pub fn pack(&mut self, p: &Picture, whole: bool) -> anyhow::Result<(Picture, Option<Vec<u8>>)> {
        let small = p.cut();
        if whole && self.at > 0 {
            self.codec.set(&Format::empty().with("request-sync", 0));
        }
        let (row, rows, f) = (self.row, self.rows, &small.0);
        // In millionths of a second. It only has to go on.
        let time = self.at * 66_000;
        self.at += 1;
        let size = row * rows * 3 / 2;
        self.codec.fill(size, time, 0, SOON, |to| {
            let (light, colors) = to.split_at_mut(row * rows);
            for (to, from) in light.chunks_mut(row).zip(f.light.chunks(SIDE)) {
                to[..SIDE].copy_from_slice(from);
            }
            for (to, from) in colors.chunks_mut(row).zip(f.colors.chunks(SIDE)) {
                to[..SIDE].copy_from_slice(from);
            }
        })?;
        let mut bytes = None;
        while bytes.is_none() {
            let Some(out) = self.codec.take(SOON)? else {
                break;
            };
            let b = with_lengths(&out.data);
            if out.about {
                self.about = b;
            } else if !b.is_empty() {
                let knows = b.get(4).is_some_and(|k| k & 31 == 7);
                bytes = Some(match whole_in(&b) && !knows {
                    true => [&self.about[..], &b].concat(),
                    false => b,
                });
            }
        }
        Ok((small, bytes))
    }
}

// --- And back ---

#[derive(Default)]
pub struct Unpacker {
    ready: Option<Codec>,
    at: i64,
    /// So many went in without that one came out.
    late: u32,
}

impl Unpacker {
    /// None: it comes out later, together with the next ones.
    pub fn unpack(&mut self, b: &[u8]) -> anyhow::Result<Option<Picture>> {
        let done = self.read(b);
        if done.is_err() {
            // It begins anew with the next whole one.
            *self = Self::default();
        }
        done
    }

    fn read(&mut self, b: &[u8]) -> anyhow::Result<Option<Picture>> {
        let (mut rest, mut parts) = (b, Vec::with_capacity(b.len() + 16));
        let (mut kinds, mut inside) = (0u32, false);
        while let Some((n, more)) = rest.split_first_chunk() {
            let n = u32::from_be_bytes(*n) as usize;
            let part = more.get(..n).filter(|p| !p.is_empty());
            let part = part.context("a part of a picture is missing")?;
            let kind = part[0] & 31;
            kinds |= 1 << kind;
            inside |= !matches!(kind, 7 | 8);
            parts.extend([0, 0, 0, 1]);
            parts.extend(part);
            rest = &more[n..];
        }
        ensure!(rest.is_empty() && inside, "a picture is damaged");
        if self.ready.is_none() {
            ensure!(
                kinds >> 7 & 3 == 3 && kinds >> 5 & 1 == 1,
                "the first picture is missing"
            );
            let how = Format::new("video/avc")
                .with("width", SIDE as i32)
                .with("height", SIDE as i32)
                .with("color-format", PAIRS)
                .with("low-latency", 1)
                // The chips of Qualcomm keep one back of what a Mac sends, unless they are told that they come in
                // their sequence. Others do not know these words, and do not mind them.
                .with("vendor.qti-ext-dec-low-latency.enable", 1)
                .with("vendor.qti-ext-dec-picture-order.enable", 1)
                .with("priority", 0);
            // The first one that the system names is the one of the phone itself, and gives each picture at once. The
            // one of Android would keep one back.
            self.ready = Some(Codec::decoder(&how, "pictures cannot be read")?);
        }
        let codec = self.ready.as_mut().expect("just made");
        self.at += 1;
        // The first one takes longer.
        let soon = if self.at == 1 { 4 * SOON } else { SOON };
        codec.give(&parts, self.at * 66_000, 0, soon)?;
        // One that keeps some back is not waited for each time.
        let soon = if self.late > 0 { SOON / 10 } else { soon };
        let Some(out) = codec.take(soon)? else {
            self.late += 1;
            ensure!(self.late <= LATEST, "a picture is damaged");
            return Ok(None);
        };
        let gives = codec.gives.as_ref().context("no kind of picture")?;
        let p = frame_of(&out.data, gives).context("a picture of another kind")?;
        Ok(Some(p))
    }
}

fn frame_of(b: &[u8], gives: &Format) -> Option<Picture> {
    let get = |name: &str| usize::try_from(gives.get(name)?).ok();
    let (wide, high) = (get("width")?, get("height")?);
    let row = get("stride").filter(|v| *v > 0).unwrap_or(wide);
    let rows = get("slice-height").filter(|v| *v > 0).unwrap_or(high);
    // The codec can have a little more than there is to see.
    let end = |a: &str, all: usize| get(a).map_or(all, |v| v + 1);
    let (w, h) = (
        end("crop-right", wide) - get("crop-left").unwrap_or(0),
        end("crop-bottom", high) - get("crop-top").unwrap_or(0),
    );
    let fits = |v: usize| (16..=LARGEST).contains(&v) && v % 2 == 0;
    if !fits(w) || !fits(h) || row < w || rows < h {
        return None;
    }
    let mut f = Frame::new([w, h]);
    for y in 0..h {
        f.light[y * w..][..w].copy_from_slice(b.get(y * row..)?.get(..w)?);
    }
    let start = row * rows;
    for y in 0..h / 2 {
        let to = &mut f.colors[y * w..][..w];
        match gives.get("color-format")? {
            APART => {
                let half = row / 2;
                let blue = b.get(start + y * half..)?.get(..w / 2)?;
                let red = b
                    .get(start + half * (rows / 2) + y * half..)?
                    .get(..w / 2)?;
                for (to, (b, r)) in to.chunks_mut(2).zip(blue.iter().zip(red)) {
                    to.copy_from_slice(&[*b, *r]);
                }
            }
            PAIRS => to.copy_from_slice(b.get(start + y * row..)?.get(..w)?),
            _ => return None,
        }
    }
    Some(Picture(Arc::new(f)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is above in the hand is above for the others, however the camera is built in, and its colors stay.
    #[test]
    fn a_camera_that_lies_on_its_side_shows_people_upright() {
        // Bright on the left half of the camera's picture, and all of it a bit red.
        let [w, h] = [640, 480];
        let rows = [w + 32, w + 32];
        let mut light = vec![0; rows[0] * h];
        for y in 0..h {
            for x in 0..w {
                light[y * rows[0] + x] = if x < w / 2 { 200 } else { 40 };
            }
        }
        let colors = vec![[120u8, 150]; rows[1] / 2 * h / 2].concat();
        let raw = Raw {
            size: [w, h],
            planes: [&light, &colors, &colors[1..]],
            rows,
            step: 2,
        };
        let bright = |p: &Picture, x, y| p.look(x, y).0[0] > 100;
        let ends = [[20, 160], [300, 160], [160, 20], [160, 300]];
        for (quarters, is) in [
            (0, [true, false]),
            (1, [true, false]),
            (2, [false, true]),
            (3, [false, true]),
        ] {
            let p = Picture::seen(&raw, quarters).unwrap();
            let [a, b] = if quarters % 2 == 0 { [0, 1] } else { [2, 3] };
            let now = [a, b].map(|i: usize| bright(&p, ends[i][0], ends[i][1]));
            assert_eq!(now, is, "{quarters}");
            let ([_, blue, red], size) = p.look(160, 80);
            assert_eq!(size, [SIDE; 2]);
            assert!(
                blue.abs_diff(123) <= 2 && red.abs_diff(147) <= 2,
                "{blue} {red}"
            );
        }
        let short = Raw {
            planes: [&light[..1000], &colors, &colors[1..]],
            ..raw
        };
        assert!(Picture::seen(&short, 0).is_none());
    }

    #[test]
    fn parts_are_found_by_their_beginnings() {
        let b = [
            0, 0, 0, 1, 0x67, 1, 2, 0, 0, 0, 1, 0x68, 3, 0, 0, 1, 0x65, 4, 0, 5,
        ];
        let is = [
            &[0, 0, 0, 3, 0x67, 1, 2][..],
            &[0, 0, 0, 2, 0x68, 3],
            &[0, 0, 0, 4, 0x65, 4, 0, 5],
        ];
        assert_eq!(with_lengths(&b), is.concat());
        assert!(whole_in(&with_lengths(&b)) && with_lengths(&[]).is_empty());
    }
}

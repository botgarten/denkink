//! Faces on Linux and Windows: pictures as H.264 and back with OpenH264, computed on the processor. They are so small that
//! this takes about a millisecond. The cameras are in `camera_linux.rs` and `camera_windows.rs`.

use super::SIDE;
use anyhow::{Context as _, ensure};
use openh264::OpenH264API;
use openh264::decoder::{Decoder, DecoderConfig};
use openh264::encoder::{
    BitRate, Complexity, Encoder, EncoderConfig, FrameRate, IntraFramePeriod, Profile,
    RateControlMode, UsageType, VuiConfig,
};
use openh264::formats::{YUVSlices, YUVSource as _};
use rune::NativeSurface;
use rune::native_surface::{ByteFrame, ColorInfo, Format};
use std::cell::Cell;
use std::sync::Arc;

#[cfg(target_os = "linux")]
#[path = "camera_linux.rs"]
mod camera;
#[cfg(windows)]
#[path = "camera_windows.rs"]
mod camera;
pub use camera::Camera;

/// Nobody sends larger ones, whatever they say.
const LARGEST: usize = 1024;

/// A picture: its brightness, and blue and red together in half the size, by the rules of BT.709 for videos. Nobody
/// changes it any more.
#[derive(Clone)]
pub struct Picture(Arc<Planes>);

struct Planes {
    w: usize,
    h: usize,
    light: Vec<u8>,
    color: Vec<u8>,
}

/// Who gets the pictures.
pub type Give = Arc<dyn Fn(Picture) + Send + Sync>;

/// How a camera says what a color is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Brightness, blue, brightness, red.
    Yuyv,
    /// As here.
    Nv12,
}

impl Picture {
    fn new([w, h]: [usize; 2], light: Vec<u8>, color: Vec<u8>) -> Self {
        debug_assert!(w % 2 == 0 && h % 2 == 0 && light.len() == w * h && color.len() == w * h / 2);
        Self(Arc::new(Planes { w, h, light, color }))
    }

    /// From a camera, whose rows are `row` bytes long. Cameras go by the older rules of BT.601. None: there is less than it
    /// has said.
    pub fn of(kind: Kind, [w, h]: [usize; 2], row: usize, b: &[u8]) -> Option<Self> {
        let (w, h) = (w & !1, h & !1);
        let wide = if kind == Kind::Yuyv { 2 * w } else { w };
        let rows = if kind == Kind::Yuyv { h } else { h + h / 2 };
        if w == 0 || h == 0 || row < wide || b.len() < row * (rows - 1) + wide {
            return None;
        }
        let line = |y: usize| &b[y * row..][..wide];
        let (mut light, mut color) = (Vec::with_capacity(w * h), Vec::with_capacity(w * h / 2));
        match kind {
            Kind::Nv12 => {
                (0..h).for_each(|y| light.extend(line(y)));
                (h..rows).for_each(|y| color.extend(line(y)));
            }
            Kind::Yuyv => {
                for y in 0..h {
                    light.extend(line(y).as_chunks::<2>().0.iter().map(|p| p[0]));
                }
                for y in (0..h).step_by(2) {
                    let (a, b) = (line(y).as_chunks::<4>().0, line(y + 1).as_chunks::<4>().0);
                    let mid = |a: u8, b: u8| (u16::from(a) + u16::from(b)).div_ceil(2) as u8;
                    color.extend(
                        a.iter()
                            .zip(b)
                            .flat_map(|(a, b)| [mid(a[1], b[1]), mid(a[3], b[3])]),
                    );
                }
            }
        }
        newer(w, &mut light, &mut color);
        Some(Self::new([w, h], light, color))
    }

    /// From red, green and blue, with a fourth byte that does not matter.
    pub fn of_rgb([w, h]: [usize; 2], rgba: &[u8]) -> Option<Self> {
        let (full, w, h) = (w, w & !1, h & !1);
        if w == 0 || h == 0 || rgba.len() < full * (h - 1) * 4 + w * 4 {
            return None;
        }
        let at = |x: usize, y: usize| {
            let p = &rgba[(y * full + x) * 4..][..3];
            [i32::from(p[0]), i32::from(p[1]), i32::from(p[2])]
        };
        // In 65,536ths: the weights of BT.709, times 219 / 255 and 224 / 255.
        let light = |[r, g, b]: [i32; 3]| {
            ((11_966 * r + 40_254 * g + 4_064 * b + (16 << 16) + 32_768) >> 16) as u8
        };
        let mut lights = Vec::with_capacity(w * h);
        for y in 0..h {
            lights.extend((0..w).map(|x| light(at(x, y))));
        }
        let mut color = Vec::with_capacity(w * h / 2);
        for y in (0..h).step_by(2) {
            for x in (0..w).step_by(2) {
                let four = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
                let [r, g, b] = [0, 1, 2].map(|i| four.iter().map(|p| p[i]).sum::<i32>());
                let half = (128 << 18) + (1 << 17);
                color.push(
                    ((-6_596 * r - 22_189 * g + 28_784 * b + half) >> 18).clamp(0, 255) as u8,
                );
                color
                    .push(((28_784 * r - 26_145 * g - 2_639 * b + half) >> 18).clamp(0, 255) as u8);
            }
        }
        Some(Self::new([w, h], lights, color))
    }

    pub fn show(&self, on: &NativeSurface, n: u64) -> anyhow::Result<()> {
        let p = &*self.0;
        let planes = [p.light.clone(), p.color.clone()];
        let frame = ByteFrame::new(
            p.w as u32,
            p.h as u32,
            Format::Nv12Video,
            ColorInfo::default(),
            planes,
        );
        on.push_bytes(frame, n).map_err(anyhow::Error::msg)
    }

    /// The square in the middle, as small as it is sent. Each point is the mean of all that lie below it.
    fn small(&self) -> Self {
        let p = &*self.0;
        if [p.w, p.h] == [SIDE; 2] {
            return self.clone();
        }
        let side = p.w.min(p.h);
        let from = [(p.w - side) / 2 & !1, (p.h - side) / 2 & !1];
        let light = shrink::<1>(&p.light, p.w, from, side, SIDE);
        let half = from.map(|v| v / 2);
        let color = shrink::<2>(&p.color, p.w / 2, half, side / 2, SIDE / 2);
        Self::new([SIDE; 2], light, color)
    }

    /// One in which each point of the brightness is what `of` says, and all colors as well.
    #[cfg(any(test, feature = "trial"))]
    pub fn drawn([w, h]: [usize; 2], of: impl Fn(usize, usize) -> [u8; 3]) -> Self {
        let points = |step: usize| {
            let row = move |y: usize| (0..w).step_by(step).map(move |x| (x, y));
            (0..h).step_by(step).flat_map(row)
        };
        let light = points(1).map(|(x, y)| of(x, y)[0]).collect();
        let color = points(2)
            .flat_map(|(x, y)| [of(x, y)[1], of(x, y)[2]])
            .collect();
        Self::new([w, h], light, color)
    }

    /// Brightness, blue and red at a point, and how large it is.
    #[cfg(any(test, feature = "trial"))]
    pub fn look(&self, x: usize, y: usize) -> ([u8; 3], [usize; 2]) {
        let p = &*self.0;
        let c = (y / 2) * p.w + x / 2 * 2;
        (
            [p.light[y * p.w + x], p.color[c], p.color[c + 1]],
            [p.w, p.h],
        )
    }
}

/// Colors by the rules of BT.601 to those of BT.709. A face would be a little too red otherwise.
fn newer(w: usize, light: &mut [u8], color: &mut [u8]) {
    let half = |v: i32| (v + (1 << 15)) >> 16;
    for (i, c) in color.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let (b, r) = (i32::from(c[0]) - 128, i32::from(c[1]) - 128);
        // The product of both matrices, in 65,536ths.
        let more = half(-7_573 * b - 13_627 * r);
        let (x, y) = (i % (w / 2) * 2, i / (w / 2) * 2);
        for at in [
            y * w + x,
            y * w + x + 1,
            (y + 1) * w + x,
            (y + 1) * w + x + 1,
        ] {
            light[at] = (i32::from(light[at]) + more).clamp(0, 255) as u8;
        }
        c[0] = (half(66_758 * b + 7_512 * r) + 128).clamp(0, 255) as u8;
        c[1] = (half(4_918 * b + 67_196 * r) + 128).clamp(0, 255) as u8;
    }
}

/// A square of `side` points at `from` with `N` values each, in `to` points.
fn shrink<const N: usize>(
    px: &[u8],
    row: usize,
    from: [usize; 2],
    side: usize,
    to: usize,
) -> Vec<u8> {
    // Which points lie below one, and how much of each, in 256ths.
    let below = |i: usize| -> Vec<(usize, u32)> {
        let (a, b) = (i * side * 256 / to, (i + 1) * side * 256 / to);
        let one = |k: usize| {
            (
                k.min(side - 1),
                (b.min((k + 1) * 256) - a.max(k * 256)) as u32,
            )
        };
        (a / 256..b.div_ceil(256).max(a / 256 + 1))
            .map(one)
            .filter(|p| p.1 > 0)
            .collect()
    };
    let all: Vec<_> = (0..to).map(below).collect();
    // First each row, then the rows.
    let mut rows = vec![0u32; side * to * N];
    for (y, line) in rows.chunks_exact_mut(to * N).enumerate() {
        let px = &px[((y + from[1]) * row + from[0]) * N..][..side * N];
        for (out, below) in line.as_chunks_mut::<N>().0.iter_mut().zip(&all) {
            let sum: u32 = below.iter().map(|b| b.1).sum::<u32>().max(1);
            for (c, out) in out.iter_mut().enumerate() {
                let all: u32 = below.iter().map(|b| u32::from(px[b.0 * N + c]) * b.1).sum();
                *out = all * 256 / sum;
            }
        }
    }
    let mut out = Vec::with_capacity(to * to * N);
    let mut line = vec![0u64; to * N];
    for below in &all {
        line.fill(0);
        let sum: u64 = below.iter().map(|b| u64::from(b.1)).sum::<u64>().max(1);
        for (y, part) in below {
            let from = &rows[y * to * N..][..to * N];
            line.iter_mut()
                .zip(from)
                .for_each(|(l, v)| *l += u64::from(*v) * u64::from(*part));
        }
        out.extend(line.iter().map(|v| ((v / sum + 128) / 256).min(255) as u8));
    }
    out
}

// --- To bytes ---

/// Cuts pictures to a small square and writes them down.
pub struct Packer {
    encoder: Encoder,
    /// Bits and pictures in a second, as they are and as they should be.
    is: (u32, u32),
    wanted: Cell<(u32, u32)>,
}

impl Packer {
    pub fn new(bits: u32, rate: u32) -> anyhow::Result<Self> {
        let how = EncoderConfig::new()
            .bitrate(BitRate::from_bps(bits))
            .max_frame_rate(FrameRate::from_hz(rate as f32))
            .rate_control_mode(RateControlMode::Bitrate)
            // Without that it does not keep to its bits.
            .skip_frames(true)
            .usage_type(UsageType::CameraVideoRealTime)
            .profile(Profile::Baseline)
            .complexity(Complexity::Medium)
            // Whoever needs a whole one asks for it.
            .intra_frame_period(IntraFramePeriod::from_num_frames(0))
            .scene_change_detect(false)
            .num_threads(1)
            .vui(VuiConfig::bt709());
        let encoder = Encoder::with_api_config(OpenH264API::from_source(), how)
            .context("pictures cannot be sent")?;
        Ok(Self {
            encoder,
            is: (bits, rate),
            wanted: Cell::new((bits, rate)),
        })
    }

    /// Bits and pictures in a second.
    pub fn limit(&self, bits: u32, rate: u32) {
        self.wanted.set((bits, rate));
    }

    fn keep_limit(&mut self) {
        use openh264_sys2::{
            ENCODER_OPTION_BITRATE, ENCODER_OPTION_FRAME_RATE, ENCODER_OPTION_MAX_BITRATE,
            SBitrateInfo, SPATIAL_LAYER_ALL,
        };
        let (bits, rate) = self.wanted.get();
        let (mut hz, mut all) = (
            rate as f32,
            SBitrateInfo {
                iLayer: SPATIAL_LAYER_ALL,
                iBitrate: bits as i32,
            },
        );
        // More has to be allowed before it is used, and less used before it is not allowed any more.
        let mut order = [ENCODER_OPTION_MAX_BITRATE, ENCODER_OPTION_BITRATE];
        if bits < self.is.0 {
            order.reverse();
        }
        // SAFETY: as in codec_app_def.h: these take a `SBitrateInfo`, and the last one a float. Both live during the call.
        unsafe {
            let api = self.encoder.raw_api();
            for o in order {
                api.set_option(o, (&raw mut all).cast());
            }
            api.set_option(ENCODER_OPTION_FRAME_RATE, (&raw mut hz).cast());
        }
        self.is = (bits, rate);
    }

    /// The square that is sent, and its bytes. Not every picture gives some. `whole`: it can be read without the ones before.
    pub fn pack(&mut self, p: &Picture, whole: bool) -> anyhow::Result<(Picture, Option<Vec<u8>>)> {
        let small = p.small();
        let color = small.0.color.as_chunks::<2>().0;
        let blue: Vec<u8> = color.iter().map(|c| c[0]).collect();
        let red: Vec<u8> = color.iter().map(|c| c[1]).collect();
        let all = YUVSlices::new(
            (&small.0.light, &blue, &red),
            (SIDE, SIDE),
            (SIDE, SIDE / 2, SIDE / 2),
        );
        if self.is != self.wanted.get() {
            self.keep_limit();
        }
        if whole {
            self.encoder.force_intra_frame();
        }
        let done = self
            .encoder
            .encode(&all)
            .context("a picture cannot be packed")?;
        let mut b = Vec::new();
        for l in (0..done.num_layers()).filter_map(|i| done.layer(i)) {
            for part in (0..l.nal_count()).filter_map(|i| l.nal_unit(i)) {
                // Each begins with some zeros and a one. The others want to know how long it is instead.
                let start = part.iter().position(|v| *v != 0).map_or(0, |i| i + 1);
                let part = &part[start..];
                if !part.is_empty() {
                    b.extend((part.len() as u32).to_be_bytes());
                    b.extend(part);
                }
            }
        }
        Ok((small, (!b.is_empty()).then_some(b)))
    }
}

// --- And back ---

/// Reads the pictures of one person.
#[derive(Default)]
pub struct Unpacker {
    /// What one has to know to read them.
    sets: [Vec<u8>; 2],
    ready: Option<Decoder>,
}

impl Unpacker {
    pub fn unpack(&mut self, b: &[u8]) -> anyhow::Result<Option<Picture>> {
        const START: [u8; 4] = [0, 0, 0, 1];
        let (mut rest, mut sets) = (b, [const { Vec::new() }; 2]);
        let mut inside = Vec::with_capacity(b.len());
        while let Some((n, more)) = rest.split_first_chunk() {
            let n = u32::from_be_bytes(*n) as usize;
            let part = more.get(..n).filter(|p| !p.is_empty());
            let part = part.context("a part of a picture is missing")?;
            match part[0] & 31 {
                7 => sets[0] = part.to_vec(),
                8 => sets[1] = part.to_vec(),
                _ => {
                    inside.extend(START);
                    inside.extend(part);
                }
            }
            rest = &more[n..];
        }
        ensure!(
            rest.is_empty() && !inside.is_empty(),
            "a picture is damaged"
        );
        if sets.iter().all(|s| !s.is_empty()) && (sets != self.sets || self.ready.is_none()) {
            let how = DecoderConfig::new();
            self.ready = None;
            let new = Decoder::with_api_config(OpenH264API::from_source(), how)
                .context("pictures cannot be read")?;
            self.ready = Some(new);
            inside.splice(0..0, [&START, &sets[0][..], &START, &sets[1]].concat());
            self.sets = sets;
        }
        let ready = self
            .ready
            .as_mut()
            .context("the first picture is missing")?;
        let done = read(ready, &inside);
        if done.is_err() {
            // What it remembers may be damaged as well. The next whole one begins anew.
            self.ready = None;
        }
        done.map(Some)
    }
}

fn read(d: &mut Decoder, b: &[u8]) -> anyhow::Result<Picture> {
    let p = d.decode(b).context("a picture cannot be read")?;
    let p = p.context("a picture is damaged")?;
    let ((w, h), (sl, sb, sr)) = (p.dimensions(), p.strides());
    let fits = [w, h]
        .iter()
        .all(|v| (16..=LARGEST).contains(v) && v % 2 == 0);
    ensure!(fits, "a picture of {w} × {h}");
    let light = p
        .y()
        .chunks(sl)
        .take(h)
        .flat_map(|r| &r[..w])
        .copied()
        .collect();
    let rows = p.u().chunks(sb).zip(p.v().chunks(sr)).take(h / 2);
    let color = rows.flat_map(|(b, r)| {
        b[..w / 2]
            .iter()
            .zip(&r[..w / 2])
            .flat_map(|(b, r)| [*b, *r])
    });
    Ok(Picture::new([w, h], light, color.collect()))
}

/// What some cameras give: each picture as a JPEG, often without the tables that all of them share.
#[cfg(any(test, target_os = "linux"))]
pub fn of_jpeg(b: &[u8]) -> anyhow::Result<Picture> {
    let whole = with_tables(b);
    let limits = rune::ImageLimits::default();
    let (w, h, rgba) = rune::raster_rgba_contain(&whole, u32::MAX, u32::MAX, limits)
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    Picture::of_rgb([w as usize, h as usize], &rgba).context("a picture of the camera is empty")
}

/// Puts the usual tables (JPEG, K.3) before the picture if there are none.
#[cfg(any(test, target_os = "linux"))]
fn with_tables(b: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    let mut at = 2;
    while let Some([0xff, kind, high, low]) = b.get(at..at + 4) {
        match kind {
            0xc4 => return b.into(),
            0xda => {
                let mut all = b[..at].to_vec();
                all.extend(tables());
                all.extend(&b[at..]);
                return all.into();
            }
            _ => at += 2 + usize::from(u16::from_be_bytes([*high, *low])),
        }
    }
    b.into()
}

#[cfg(any(test, target_os = "linux"))]
fn tables() -> Vec<u8> {
    const COUNTS: [[u8; 16]; 4] = [
        [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0],
        [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125],
        [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0],
        [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119],
    ];
    const LIGHT: &[u8] = &[
        0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61,
        0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52,
        0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25,
        0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45,
        0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64,
        0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83,
        0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99,
        0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6,
        0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3,
        0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8,
        0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
    ];
    const COLOR: &[u8] = &[
        0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61,
        0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33,
        0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18,
        0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44,
        0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63,
        0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a,
        0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97,
        0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4,
        0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca,
        0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7,
        0xe8, 0xe9, 0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
    ];
    let few: Vec<u8> = (0..12).collect();
    let all = [(0x00, &few[..]), (0x10, LIGHT), (0x01, &few), (0x11, COLOR)];
    let mut out = Vec::new();
    for ((name, values), counts) in all.into_iter().zip(COUNTS) {
        out.extend([0xff, 0xc4]);
        out.extend((19 + values.len() as u16).to_be_bytes());
        out.push(name);
        out.extend(counts);
        out.extend(values);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn near(a: [u8; 3], b: [u8; 3], most: u8) -> bool {
        (0..3).all(|i| a[i].abs_diff(b[i]) <= most)
    }

    /// The same colors, once as a camera gives them and once from red, green and blue.
    #[test]
    fn colors_of_cameras_become_ours() {
        for (rgb, old) in [
            ([255u8, 255, 255], [235u8, 128, 128]),
            ([0, 0, 0], [16, 128, 128]),
            ([128, 128, 128], [126, 128, 128]),
            // As BT.601 has them.
            ([255, 0, 0], [81, 90, 240]),
            ([0, 255, 0], [145, 54, 34]),
            ([0, 0, 255], [41, 240, 110]),
            ([210, 160, 130], [163, 107, 152]),
        ] {
            let of = Picture::of_rgb([4, 4], &[rgb[0], rgb[1], rgb[2], 0].repeat(16))
                .unwrap()
                .look(1, 1)
                .0;
            let yuyv = [old[0], old[1], old[0], old[2]].repeat(8);
            let a = Picture::of(Kind::Yuyv, [4, 4], 8, &yuyv)
                .unwrap()
                .look(1, 1)
                .0;
            // With rows that are longer than they are wide.
            let mut nv12 = [old[0]; 6 * 4].to_vec();
            nv12.extend([old[1], old[2]].repeat(3 * 2));
            let b = Picture::of(Kind::Nv12, [4, 4], 6, &nv12)
                .unwrap()
                .look(1, 1)
                .0;
            assert!(
                near(of, a, 3) && near(a, b, 0),
                "{rgb:?}: {of:?} {a:?} {b:?}"
            );
        }
        // The camera has given less than it has said.
        assert!(Picture::of(Kind::Yuyv, [640, 480], 1280, &[0; 1000]).is_none());
        assert!(Picture::of(Kind::Nv12, [640, 480], 640, &[0; 640 * 480]).is_none());
        assert!(
            Picture::of_rgb([640, 480], &[0; 1000]).is_none()
                && Picture::of_rgb([0, 0], &[]).is_none()
        );
    }

    #[test]
    fn any_size_is_cut_to_a_square() {
        for [w, h] in [
            [640, 480],
            [1280, 720],
            [480, 640],
            [320, 240],
            [352, 288],
            [1920, 1080],
            [160, 120],
        ] {
            let side = w.min(h);
            let (left, top) = ((w - side) / 2, (h - side) / 2);
            // A quarter of the square is dark, and beside the square it is black.
            let p = Picture::drawn([w, h], |x, y| {
                match (x.checked_sub(left), y.checked_sub(top)) {
                    (Some(x), Some(y)) if x < side && y < side => [
                        if x < side / 2 && y < side / 2 {
                            60
                        } else {
                            180
                        },
                        100,
                        150,
                    ],
                    _ => [16, 128, 128],
                }
            });
            let s = p.small();
            let at = |x, y| s.look(x, y).0;
            assert_eq!(s.look(0, 0).1, [SIDE; 2]);
            assert!(
                near(at(5, 5), [60, 100, 150], 1),
                "{w} × {h}: {:?}",
                at(5, 5)
            );
            assert!(
                near(at(SIDE / 2 - 6, 9), [60, 100, 150], 1)
                    && near(at(SIDE / 2 + 6, 9), [180, 100, 150], 1)
            );
            assert!(
                near(at(SIDE - 5, SIDE - 5), [180, 100, 150], 1),
                "{w} × {h}"
            );
        }
    }

    /// A camera leaves out the tables, and the picture is the same with them.
    #[test]
    fn a_jpeg_without_tables_is_read() {
        let file = include_bytes!("../trial/sideways.jpg");
        let mut bare = file[..2].to_vec();
        let mut at = 2;
        loop {
            let (kind, n) = (
                file[at + 1],
                usize::from(u16::from_be_bytes([file[at + 2], file[at + 3]])),
            );
            if kind == 0xda {
                bare.extend(&file[at..]);
                break;
            }
            if kind != 0xc4 {
                bare.extend(&file[at..at + 2 + n]);
            }
            at += 2 + n;
        }
        assert!(bare.len() < file.len() && with_tables(file).len() == file.len());
        assert!(with_tables(&bare).len() > bare.len());
        let (a, b) = (of_jpeg(file).unwrap(), of_jpeg(&bare));
        // This file has tables of its own if it was made as small as possible. Then the usual ones do not fit.
        if let Ok(b) = b {
            assert_eq!(a.look(0, 0).1, b.look(0, 0).1);
        }
        assert!(of_jpeg(&file[..40]).is_err() && of_jpeg(&[]).is_err());
    }

    /// `limit` counts from the next picture on, and it does not need a whole one for that.
    #[test]
    fn less_is_sent_on_a_thin_line() {
        let mut dice = 1u32;
        let mut p = Packer::new(400_000, 15).unwrap();
        let mut sizes = [0; 2];
        for (k, size) in sizes.iter_mut().enumerate() {
            for i in 0..60 {
                let noise: Vec<u8> = (0..64 * 64)
                    .map(|_| {
                        dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        (dice >> 26) as u8 * 2 + 60
                    })
                    .collect();
                let sees = Picture::drawn([640, 480], |x, y| {
                    [noise[(y / 10 % 64) * 64 + (x / 10 + i) % 64], 128, 128]
                });
                let b = p.pack(&sees, false).unwrap().1.unwrap_or_default();
                assert_eq!(super::super::whole_in(&b), k == 0 && i == 0, "{k} {i}");
                if i >= 20 {
                    *size += b.len();
                }
            }
            p.limit(90_000, 8);
        }
        println!("{sizes:?}");
        assert!(sizes[1] * 3 < sizes[0] * 2, "{sizes:?}");
    }

    #[test]
    #[ignore = "prints how long a picture takes"]
    fn a_picture_is_quick() {
        let all: Vec<_> = (0..30)
            .map(|i| {
                Picture::drawn([640, 480], |x, y| {
                    [((x + i * 3) * y / 90 % 200 + 20) as u8, 110, 150]
                })
            })
            .collect();
        let (mut p, mut u) = (Packer::new(400_000, 15).unwrap(), Unpacker::default());
        let mut took = [0.0; 3];
        for s in all.iter().cycle().take(300) {
            let from = Instant::now();
            let small = s.small();
            took[0] += from.elapsed().as_secs_f64();
            let from = Instant::now();
            let b = p.pack(&small, false).unwrap().1.unwrap();
            took[1] += from.elapsed().as_secs_f64();
            let from = Instant::now();
            u.unpack(&b).unwrap();
            took[2] += from.elapsed().as_secs_f64();
        }
        println!(
            "cut, packed, read in ms: {:.2?}",
            took.map(|t| t * 1e3 / 300.0)
        );
    }
}

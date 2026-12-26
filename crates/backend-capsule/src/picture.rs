//! Strokes as a picture of their own, larger than a window if need be. It needs no window and can
//! be made on any thread, while the strokes go on to be changed.

use crate::kit::Kit;
use crate::tiles::{Drawn, PaperLook, TileRenderer};
use anyhow::Context as _;
use bench_core::{camera::Camera, deep::Place};
use std::time::{Duration, Instant};
use wgpu_target::Target;

/// The longer side of the largest picture, in px.
const LARGEST: f64 = 4096.0;
/// White around the strokes, in px.
const MARGIN: f64 = 32.0;
/// A picture that is not complete by then never will be.
const LONGEST: Duration = Duration::from_secs(60);

/// What a picture shows.
#[derive(Clone, Debug)]
pub struct Shot {
    /// Where the camera's coordinates belong.
    at: Place,
    cam: Camera,
    /// px.
    pub size: [u32; 2],
    dark: bool,
}

/// The box around strokes from any depth, and the world whose coordinates it is in.
pub fn around(strokes: &[Drawn]) -> Option<(Place, [f64; 4])> {
    // What was drawn farthest out has the largest coordinates.
    let at = &strokes.iter().min_by_key(|d| d.place.depth)?.place;
    let boxes = strokes.iter().map(|d| {
        let (map, b) = (d.place.to(at), d.bbox().map(f64::from));
        (map.at([b[0], b[1]]), map.at([b[2], b[3]]))
    });
    let (from, to) = boxes.reduce(|(a, b), (c, d)| {
        (
            [0, 1].map(|i| a[i].min(c[i])),
            [0, 1].map(|i| b[i].max(d[i])),
        )
    })?;
    Some((at.clone(), [from[0], from[1], to[0], to[1]]))
}

impl Shot {
    /// All of these strokes, from any depth. `seen`: as large as they are seen in this world at this
    /// zoom, unless that is too large. Otherwise as large as it goes. None without strokes.
    pub fn new(strokes: &[Drawn], seen: Option<(&Place, f64)>) -> Option<Self> {
        let (at, [x, y, right, bottom]) = around(strokes)?;
        let (from, to) = ([x, y], [right, bottom]);
        let sides = [0, 1].map(|i| to[i] - from[i]);
        let most = (LARGEST - 2.0 * MARGIN) / sides[0].max(sides[1]).max(f64::MIN_POSITIVE);
        let zoom = seen.map_or(most, |(place, zoom)| (zoom * at.to(place).scale).min(most));
        Some(Self {
            dark: false,
            at,
            cam: Camera {
                center: [0, 1].map(|i| (from[i] + to[i]) / 2.0),
                zoom,
            },
            size: sides.map(|v| (v * zoom + 2.0 * MARGIN).ceil().min(LARGEST) as u32),
        })
    }

    /// What a window of this size shows.
    pub fn at(at: Place, cam: Camera, size: [u32; 2]) -> Self {
        Self {
            at,
            cam,
            size,
            dark: false,
        }
    }

    /// The same as it looks on dark paper. For the app itself: other apps get white.
    pub fn on_dark(mut self, dark: bool) -> Self {
        self.dark = dark;
        self
    }

    /// The same with a longer side of at most so many pixels.
    pub fn within(strokes: &[Drawn], longest: f64) -> Option<Self> {
        let mut s = Self::new(strokes, None)?;
        let by = (longest / LARGEST).min(1.0);
        s.cam.zoom *= by;
        s.size = s.size.map(|v| (f64::from(v) * by).ceil().max(1.0) as u32);
        Some(s)
    }

    /// A view of a window of this size that shows everything, with some room around it, and the world
    /// it belongs to.
    pub fn view(&self, size: [f64; 2], room: f64) -> (Place, Camera) {
        let sides = self
            .size
            .map(|v| (f64::from(v) - 2.0 * MARGIN).max(1.0) / self.cam.zoom);
        let fit = |i: usize| (size[i] - 2.0 * room).max(1.0) / sides[i];
        let zoom = fit(0).min(fit(1));
        let center = self.cam.center;
        (self.at.clone(), Camera { center, zoom })
    }

    /// The world that its camera belongs to.
    pub fn world(&self) -> &Place {
        &self.at
    }

    pub fn camera(&self) -> Camera {
        self.cam
    }

    /// RGBA on white or dark paper, row by row. Blocks until it is done.
    pub fn draw(
        &self,
        strokes: &[Drawn],
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> anyhow::Result<Vec<u8>> {
        self.draw_with(strokes, device, queue, &Kit::default())
    }

    /// The same, for somebody who draws more than one on this device.
    pub fn draw_with(
        &self,
        strokes: &[Drawn],
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        kit: &Kit,
    ) -> anyhow::Result<Vec<u8>> {
        let [width, height] = self.size;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("picture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // Whatever a window has, which can be the other way round.
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        // Without tiles, which are only worth it for the next frames.
        let mut r = TileRenderer::new(512, [Duration::from_millis(4); 2], 0);
        r.cached = false;
        let target = Target {
            device: device.clone(),
            queue: queue.clone(),
            view: texture.create_view(&Default::default()),
            texture,
            adapter: String::new(),
            width,
            height,
        };
        r.init_with(target, kit)?;
        r.set_paper(PaperLook {
            dark: self.dark,
            ..PaperLook::default()
        });
        let copy = |d: &Drawn| (d.place.clone(), d.stroke().clone());
        r.open(strokes.iter().map(copy).collect(), &self.at)?;
        let mut cam = self.cam;
        r.travel(&mut cam);
        let start = Instant::now();
        // Strokes are coarser until the workers are done with them.
        while !r.frame(cam)?.sharp {
            r.finish();
            (start.elapsed() < LONGEST)
                .then_some(())
                .context("the picture never became sharp")?;
        }
        r.finish();
        r.read_pixels()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bench_core::{Id, Stroke, workload};

    /// Strokes around the middle of the view.
    fn add(r: &mut TileRenderer, cam: Camera, n: usize, seed: u64) {
        for mut s in workload::generate(n, seed, false) {
            for p in &mut s.points {
                *p = [0, 1].map(|i| {
                    let middle = [1280.0, 800.0][i];
                    (cam.center[i] + (f64::from(p[i]) - middle) / 2.0 / cam.zoom) as f32
                });
            }
            s.width = (f64::from(s.width) / cam.zoom) as f32;
            r.finish_live(s).unwrap();
        }
    }

    fn go(r: &mut TileRenderer, cam: &mut Camera, doublings: i32) {
        for _ in 0..doublings.abs() {
            cam.zoom *= f64::from(doublings.signum()).exp2();
            r.travel(cam);
        }
    }

    #[test]
    fn it_shows_all_strokes_like_a_window() {
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let gpu = Target::new(1, 1, usage).unwrap();
        for doublings in [-34, 0, 5, 23] {
            let mut r = TileRenderer::new(512, [Duration::from_millis(4); 2], 1 << 24);
            r.init(64, 64).unwrap();
            let mut cam = Camera {
                center: [1280.0, 800.0],
                zoom: 1.0,
            };
            go(&mut r, &mut cam, doublings);
            add(&mut r, cam, 60, 4);
            // Details that belong to a deeper world.
            go(&mut r, &mut cam, 9);
            add(&mut r, cam, 20, 5);
            go(&mut r, &mut cam, -9);
            let all = r.document();
            assert_eq!(all.len(), 80);
            let seen = Shot::new(&all, Some((r.place(), cam.zoom))).unwrap();
            let px = seen.draw(&all, &gpu.device, &gpu.queue).unwrap();
            let [w, h] = seen.size.map(|v| v as usize);
            assert_eq!(px.len(), w * h * 4);
            assert!((1200..1500).contains(&w), "{doublings}: {w} px wide");

            // Nothing is cut off, and there is only little white around it.
            let ink = |x: usize, y: usize| px[(y * w + x) * 4..][..3] != [255; 3];
            let row = |y| (0..w).any(|x| ink(x, y));
            let column = |x| (0..h).any(|y| ink(x, y));
            for white in [
                (0..h).position(row),
                (0..h).rev().position(row),
                (0..w).position(column),
                (0..w).rev().position(column),
            ] {
                let white = white.unwrap();
                assert!((30..60).contains(&white), "{doublings}: {white} px");
            }

            // A window with the same view, drawn with tiles.
            let mut window = TileRenderer::new(512, [Duration::from_millis(4); 2], 128 << 20);
            window.init(seen.size[0], seen.size[1]).unwrap();
            let strokes = all.iter().map(|d| (d.place.clone(), d.stroke().clone()));
            window.open(strokes.collect(), &seen.at).unwrap();
            let mut cam = seen.cam;
            window.travel(&mut cam);
            while !window.frame(cam).unwrap().sharp {
                window.finish();
            }
            window.finish();
            let same = window.read_pixels().unwrap();
            let far = |(a, b): (&u8, &u8)| a.abs_diff(*b) > 8;
            let off = px.iter().zip(&same).filter(|&p| far(p)).count();
            assert!(off < 100, "{doublings}: {off} values differ");

            // As large as it goes, it is the same picture with more pixels.
            let large = Shot::new(&all, None).unwrap();
            assert_eq!(large.size.into_iter().max(), Some(4096));
            let more = large.draw(&all, &gpu.device, &gpu.queue).unwrap();
            let share = |px: &[u8]| {
                let ink = px.chunks_exact(4).filter(|p| p[..3] != [255; 3]).count();
                ink as f64 / px.len() as f64
            };
            let ratio = share(&more) / share(&px);
            assert!((0.8..1.25).contains(&ratio), "{doublings}: {ratio}");
        }
        assert!(Shot::new(&[], None).is_none());
    }

    #[test]
    fn one_dot_is_enough() {
        let gpu = Target::new(1, 1, wgpu::TextureUsages::RENDER_ATTACHMENT).unwrap();
        let mut r = TileRenderer::new(512, [Duration::from_millis(4); 2], 1 << 24);
        r.init(64, 64).unwrap();
        r.finish_live(Stroke {
            points: vec![[5.0, 5.0], [5.01, 5.0]],
            width: 4.0,
            color: [0, 0, 0, 255],
            pressure: Vec::new(),
            curve: true,
            handles: Vec::new(),
            id: Id::NONE,
            extra: None,
        })
        .unwrap();
        let all = r.document();
        let shot = Shot::new(&all, Some((r.place(), 2.0))).unwrap();
        assert_eq!(shot.size, [73, 72]);
        let px = shot.draw(&all, &gpu.device, &gpu.queue).unwrap();
        assert_eq!(px[(36 * 73 + 36) * 4..][..4], [0, 0, 0, 255]);
        assert_eq!(px[..4], [255; 4]);
        // The same at night.
        let shot = shot.on_dark(true);
        let px = shot.draw(&all, &gpu.device, &gpu.queue).unwrap();
        assert_eq!(px[(36 * 73 + 36) * 4..][..4], [246, 246, 246, 255]);
        assert_eq!(px[..4], [17, 19, 28, 255]);
    }
}

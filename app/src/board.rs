//! What the pointer does to the canvas. Knows nothing about windows or the GPU's frame.

use crate::input::Input;
use backend_capsule::TileRenderer;
use bench_core::{Stroke, camera::Camera};

/// Width of the brush in px, whatever the zoom.
const BRUSH_PX: f64 = 5.0;
const BRUSH_COLOR: [u8; 4] = [24, 24, 32, 255];
const ZOOM: [f64; 2] = [1.0 / 64.0, 4096.0];
/// The renderer counts a stroke's points with 16 bits. A longer one goes on as a new stroke.
const MAX_POINTS: usize = 60_000;
/// Zoom per notch of the wheel.
const NOTCH: f64 = 1.1;

pub struct Board {
    pub cam: Camera,
    /// px.
    pub size: [f64; 2],
    /// Pixels per point.
    pub scale: f64,
    pointer: [f64; 2],
    panning: bool,
    live: Option<Stroke>,
    /// Points of the live stroke that the renderer has already.
    drawn: usize,
}

impl Board {
    pub fn new(cam: Camera) -> Self {
        Self {
            cam,
            size: [1.0, 1.0],
            scale: 1.0,
            pointer: [0.0; 2],
            panning: false,
            live: None,
            drawn: 0,
        }
    }

    pub fn drawing(&self) -> bool {
        self.live.is_some()
    }

    pub fn live_points(&self) -> usize {
        self.live.as_ref().map_or(0, |s| s.points.len())
    }

    fn world(&self, px: [f64; 2]) -> [f64; 2] {
        [0, 1].map(|i| self.cam.center[i] + (px[i] - self.size[i] / 2.0) / self.cam.zoom)
    }

    /// Keeps the world point under the pointer where it is.
    fn zoom_by(&mut self, factor: f64) {
        let before = self.world(self.pointer);
        self.cam.zoom = (self.cam.zoom * factor).clamp(ZOOM[0], ZOOM[1]);
        let after = self.world(self.pointer);
        for i in 0..2 {
            self.cam.center[i] += before[i] - after[i];
        }
    }

    /// `px`: how far the content moves.
    fn pan_by(&mut self, px: [f64; 2]) {
        for (c, d) in self.cam.center.iter_mut().zip(px) {
            *c -= d / self.cam.zoom;
        }
    }

    pub fn handle(&mut self, e: Input, r: &mut TileRenderer) -> anyhow::Result<()> {
        match e {
            Input::Move(p) => {
                let from = std::mem::replace(&mut self.pointer, p);
                if self.panning {
                    self.pan_by([p[0] - from[0], p[1] - from[1]]);
                }
                let at = self.world(p).map(|v| v as f32);
                if let Some(s) = &mut self.live
                    && s.points.last() != Some(&at)
                {
                    s.points.push(at);
                    if s.points.len() == MAX_POINTS {
                        let rest = Stroke {
                            points: vec![at],
                            ..s.clone()
                        };
                        self.finish(r)?;
                        (self.live, self.drawn) = (Some(rest), 0);
                    }
                }
            }
            Input::Primary(true) => {
                self.finish(r)?;
                self.live = Some(Stroke {
                    points: vec![self.world(self.pointer).map(|v| v as f32)],
                    width: (BRUSH_PX / self.cam.zoom) as f32,
                    color: BRUSH_COLOR,
                    pressure: Vec::new(),
                    curve: true,
                });
                self.drawn = 0;
            }
            Input::Primary(false) => self.finish(r)?,
            Input::Pan(on) => self.panning = on,
            Input::Scroll(d) => self.pan_by(d.map(|d| d * self.scale)),
            Input::Wheel(n) => self.zoom_by(NOTCH.powf(n)),
            Input::Pinch(d) => self.zoom_by((1.0 + d).max(0.1)),
        }
        Ok(())
    }

    fn finish(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        let Some(mut s) = self.live.take() else {
            return Ok(());
        };
        if let [p] = s.points[..] {
            // A dot: the shortest line that is not nothing at this zoom.
            s.points.push([p[0] + s.width * 0.01, p[1]]);
        }
        r.finish_live(s)
    }

    /// Hands the points that came since the last frame to the renderer.
    pub fn show_live(&mut self, r: &mut TileRenderer) {
        let Some(s) = &self.live else { return };
        if s.points.len() >= 2 && s.points.len() != self.drawn {
            r.draw_live(s, self.drawn);
            self.drawn = s.points.len();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn board() -> (Board, TileRenderer) {
        let mut b = Board::new(Camera {
            center: [100.0, 50.0],
            zoom: 2.0,
        });
        b.size = [800.0, 600.0];
        b.scale = 2.0;
        (b, TileRenderer::new(512, [Duration::ZERO; 2], 1 << 24))
    }

    #[test]
    fn zoom_keeps_the_point_under_the_pointer() {
        let (mut b, mut r) = board();
        b.handle(Input::Move([700.0, 20.0]), &mut r).unwrap();
        let before = b.world(b.pointer);
        b.handle(Input::Wheel(5.0), &mut r).unwrap();
        b.handle(Input::Pinch(-0.3), &mut r).unwrap();
        let after = b.world(b.pointer);
        assert!((0..2).all(|i| (before[i] - after[i]).abs() < 1e-9));
        for _ in 0..200 {
            b.handle(Input::Wheel(5.0), &mut r).unwrap();
        }
        assert_eq!(b.cam.zoom, ZOOM[1]);
    }

    #[test]
    fn pan_moves_the_content_with_the_pointer() {
        let (mut b, mut r) = board();
        b.handle(Input::Move([10.0, 10.0]), &mut r).unwrap();
        b.handle(Input::Pan(true), &mut r).unwrap();
        b.handle(Input::Move([30.0, 0.0]), &mut r).unwrap();
        b.handle(Input::Pan(false), &mut r).unwrap();
        b.handle(Input::Move([99.0, 99.0]), &mut r).unwrap();
        assert_eq!(b.cam.center, [90.0, 55.0]);
        b.handle(Input::Scroll([5.0, 0.0]), &mut r).unwrap();
        assert_eq!(b.cam.center, [85.0, 55.0]);
    }

    #[test]
    fn a_stroke_gets_every_point() {
        let (mut b, mut r) = board();
        b.handle(Input::Primary(true), &mut r).unwrap();
        for i in 0..50 {
            b.handle(Input::Move([f64::from(i), 7.0]), &mut r).unwrap();
        }
        b.handle(Input::Move([49.0, 7.0]), &mut r).unwrap();
        // The press at the pointer's old position, then every new position once.
        assert_eq!(b.live.as_ref().unwrap().points.len(), 51);
        assert_eq!(b.live.as_ref().unwrap().width, 2.5);
    }
}

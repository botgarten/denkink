//! What the pointer does to the canvas. Knows nothing about windows or the GPU's frame.

use crate::input::Input;
use crate::smooth::{Filter, Smoother};
use backend_capsule::{Drawn, TileRenderer};
use bench_core::{Stroke, camera::Camera};
use std::time::Instant;

const BRUSH_COLOR: [u8; 4] = [24, 24, 32, 255];
/// The zoom has no limits, except while drawing: a stroke is drawn in one coordinate system.
const ZOOM_DRAWING: [f64; 2] = [1.0 / 64.0, 4096.0];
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
    pub filter: Filter,
    smoother: Option<Smoother>,
    /// Where the clock of the filters starts.
    start: Instant,
    /// Points of the live stroke that the renderer has already.
    drawn: usize,
    /// The live stroke goes on from one that became too long.
    goes_on: bool,
    done: Vec<Step>,
    undone: Vec<Step>,
    /// Counts what changed the drawing.
    pub changes: u64,
}

/// What one undo takes back: the ids of a stroke, which can have more than one part.
struct Step {
    ids: Vec<u32>,
    /// Only once it is undone.
    parts: Vec<Drawn>,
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
            filter: Filter::None,
            smoother: None,
            start: Instant::now(),
            drawn: 0,
            goes_on: false,
            done: Vec::new(),
            undone: Vec::new(),
            changes: 0,
        }
    }

    /// Starts over with another drawing.
    pub fn reset(&mut self, cam: Camera) {
        let new = Self::new(cam);
        *self = Self {
            size: self.size,
            scale: self.scale,
            pointer: self.pointer,
            filter: self.filter,
            changes: self.changes,
            ..new
        };
    }

    fn undo(&mut self, r: &mut TileRenderer) {
        if let Some(mut step) = self.done.pop() {
            step.parts = step.ids.iter().map(|&i| r.drawn(i)).collect();
            r.delete(&step.ids);
            self.undone.push(step);
            self.changes += 1;
        }
    }

    fn redo(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        if let Some(mut step) = self.undone.pop() {
            let parts = std::mem::take(&mut step.parts);
            let ids = parts.iter().map(|d| r.restore(d));
            step.ids = ids.collect::<anyhow::Result<_>>()?;
            self.done.push(step);
            self.changes += 1;
        }
        Ok(())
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
        self.cam.zoom *= factor;
        if self.drawing() {
            self.cam.zoom = self.cam.zoom.clamp(ZOOM_DRAWING[0], ZOOM_DRAWING[1]);
        }
        let after = self.world(self.pointer);
        for i in 0..2 {
            self.cam.center[i] += before[i] - after[i];
        }
    }

    /// Lets the renderer change to the coordinates of another depth. Between strokes only.
    pub fn travel(&mut self, r: &mut TileRenderer) {
        if !self.drawing() {
            r.travel(&mut self.cam);
        }
    }

    /// `px`: how far the content moves.
    fn pan_by(&mut self, px: [f64; 2]) {
        for (c, d) in self.cam.center.iter_mut().zip(px) {
            *c -= d / self.cam.zoom;
        }
    }

    fn seconds(&self, at: Instant) -> f64 {
        at.saturating_duration_since(self.start).as_secs_f64()
    }

    /// Adds a point to the live stroke. px.
    fn draw_to(&mut self, px: [f64; 2], r: &mut TileRenderer) -> anyhow::Result<()> {
        let at = self.world(px).map(|v| v as f32);
        let Some(s) = self.live.as_mut().filter(|s| s.points.last() != Some(&at)) else {
            return Ok(());
        };
        s.points.push(at);
        if s.points.len() == MAX_POINTS {
            let rest = Stroke {
                points: vec![at],
                ..s.clone()
            };
            self.finish(r)?;
            (self.live, self.drawn) = (Some(rest), 0);
            self.goes_on = true;
        }
        Ok(())
    }

    /// Lets a filtered stroke catch up with a pointer that rests.
    pub fn settle(&mut self, now: Instant, r: &mut TileRenderer) -> anyhow::Result<()> {
        let (t, to) = (self.seconds(now), self.pointer);
        if self.filter != Filter::None
            && let Some(f) = &mut self.smoother
        {
            let p = f.push(t, to);
            if (p[0] - to[0]).hypot(p[1] - to[1]) > 0.1 {
                self.draw_to(p, r)?;
            }
        }
        Ok(())
    }

    pub fn handle(&mut self, at: Instant, e: Input, r: &mut TileRenderer) -> anyhow::Result<()> {
        match e {
            Input::Move(p) => {
                let from = std::mem::replace(&mut self.pointer, p);
                if self.panning {
                    self.pan_by([p[0] - from[0], p[1] - from[1]]);
                }
                let t = self.seconds(at);
                if let Some(f) = &mut self.smoother {
                    let p = f.push(t, p);
                    self.draw_to(p, r)?;
                }
            }
            Input::Primary(true) => {
                self.finish(r)?;
                self.travel(r);
                self.live = Some(Stroke {
                    points: vec![self.world(self.pointer).map(|v| v as f32)],
                    width: (crate::cursor::BRUSH_PT * self.scale / self.cam.zoom) as f32,
                    color: BRUSH_COLOR,
                    pressure: Vec::new(),
                    curve: true,
                    handles: Vec::new(),
                });
                self.drawn = 0;
                self.smoother = Some(Smoother::new(self.filter, self.seconds(at), self.pointer));
            }
            Input::Primary(false) => {
                // A filtered stroke still ends where the pointer was lifted.
                if self.smoother.take().is_some() {
                    self.draw_to(self.pointer, r)?;
                }
                self.finish(r)?;
            }
            Input::Cancel => {
                self.smoother = None;
                self.goes_on = false;
                if self.live.take().is_some() {
                    r.cancel_live();
                }
            }
            // While drawing, it is the stroke under the pointer that is taken back.
            Input::Undo if self.drawing() => self.handle(at, Input::Cancel, r)?,
            Input::Undo => self.undo(r),
            Input::Redo if self.drawing() => {}
            Input::Redo => self.redo(r)?,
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
            // A dot: the shortest line that is not nothing at this zoom. `show_live` draws the same.
            s.points.push([p[0] + s.width * 0.01, p[1]]);
        }
        let id = r.finish_live(s)?;
        let more = std::mem::take(&mut self.goes_on);
        match self.done.last_mut().filter(|_| more) {
            Some(step) => step.ids.push(id),
            None => self.done.push(Step {
                ids: vec![id],
                parts: Vec::new(),
            }),
        }
        self.undone.clear();
        self.changes += 1;
        Ok(())
    }

    /// Hands the points that came since the last frame to the renderer.
    pub fn show_live(&mut self, r: &mut TileRenderer) {
        let Some(s) = &self.live else { return };
        if let [p] = s.points[..]
            && self.drawn == 0
        {
            // A press shows a dot at once, in the middle of the pointer's ring.
            let dot = Stroke {
                points: vec![p, [p[0] + s.width * 0.01, p[1]]],
                ..s.clone()
            };
            r.draw_live(&dot, 0);
            self.drawn = 1;
        } else if s.points.len() >= 2 && s.points.len() != self.drawn {
            r.draw_live(s, self.drawn);
            self.drawn = s.points.len();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Trace;
    use std::time::Duration;

    fn board() -> (Board, TileRenderer) {
        rune::gpu::register_wgsl_compiler();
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
        b.handle(Instant::now(), Input::Move([700.0, 20.0]), &mut r)
            .unwrap();
        let before = b.world(b.pointer);
        b.handle(Instant::now(), Input::Wheel(5.0), &mut r).unwrap();
        b.handle(Instant::now(), Input::Pinch(-0.3), &mut r)
            .unwrap();
        let after = b.world(b.pointer);
        assert!((0..2).all(|i| (before[i] - after[i]).abs() < 1e-9));
    }

    #[test]
    fn a_stroke_can_be_taken_back() {
        let (mut b, mut r) = board();
        let now = Instant::now();
        for e in [
            Input::Primary(true),
            Input::Move([10.0, 10.0]),
            Input::Cancel,
            Input::Move([90.0, 10.0]),
            Input::Primary(false),
        ] {
            b.handle(now, e, &mut r).unwrap();
        }
        assert!(!b.drawing());
        assert_eq!(r.stroke_count(), 0);
    }

    #[test]
    fn undo_takes_back_one_stroke_at_a_time() {
        let (mut b, mut r) = board();
        r.init(200, 100).unwrap();
        let now = Instant::now();
        let play = |b: &mut Board, r: &mut TileRenderer, all: &[Input]| {
            all.iter().for_each(|&e| b.handle(now, e, r).unwrap());
            r.document().len()
        };
        let line = |y: f64| {
            [
                Input::Move([10.0, y]),
                Input::Primary(true),
                Input::Move([90.0, y]),
                Input::Primary(false),
            ]
        };
        play(&mut b, &mut r, &line(10.0));
        play(&mut b, &mut r, &line(20.0));
        assert_eq!(play(&mut b, &mut r, &line(30.0)), 3);
        let first = r.document()[0].stroke().clone();
        assert_eq!(play(&mut b, &mut r, &[Input::Undo, Input::Undo]), 1);
        assert_eq!(r.document()[0].stroke(), &first);
        assert_eq!(play(&mut b, &mut r, &[Input::Redo]), 2);
        // Undo while drawing only ends that stroke, and the release does nothing.
        let part = [&line(40.0)[..3], &[Input::Undo, Input::Primary(false)]].concat();
        assert_eq!(play(&mut b, &mut r, &part), 2);
        // A new stroke ends what could be brought back.
        play(&mut b, &mut r, &line(50.0));
        assert_eq!(play(&mut b, &mut r, &[Input::Redo]), 3);
        assert_eq!(play(&mut b, &mut r, &[Input::Undo; 5]), 0);
        assert_eq!(play(&mut b, &mut r, &[Input::Redo; 5]), 3);
    }

    #[test]
    fn a_very_long_stroke_is_one_step() {
        let (mut b, mut r) = board();
        r.init(200, 100).unwrap();
        let now = Instant::now();
        b.handle(now, Input::Primary(true), &mut r).unwrap();
        for i in 0..MAX_POINTS + 100 {
            let at = [(i % 700) as f64, (i / 700) as f64];
            b.handle(now, Input::Move(at), &mut r).unwrap();
        }
        b.handle(now, Input::Primary(false), &mut r).unwrap();
        assert_eq!(r.document().len(), 2);
        b.handle(now, Input::Undo, &mut r).unwrap();
        assert_eq!(r.document().len(), 0);
        b.handle(now, Input::Redo, &mut r).unwrap();
        assert_eq!(r.document().len(), 2);
    }

    /// Down to 2^350x and back, with a stroke on every stop.
    #[test]
    fn zoom_has_no_end() {
        let (mut b, mut r) = board();
        r.init(200, 100).unwrap();
        let now = Instant::now();
        let mut sum = 0.0;
        let wheel = |b: &mut Board, r: &mut TileRenderer, n: f64| {
            b.handle(now, Input::Wheel(n), r).unwrap();
            b.travel(r);
            assert!(b.cam.center.iter().all(|c| c.abs() < 40_000.0));
            assert!((1.0 / 64.0..=4096.0).contains(&b.cam.zoom));
        };
        for i in 0..510 {
            wheel(&mut b, &mut r, 5.0);
            sum += 5.0;
            if i % 30 == 0 {
                b.handle(now, Input::Move([300.0, 200.0]), &mut r).unwrap();
                b.handle(now, Input::Primary(true), &mut r).unwrap();
                b.handle(now, Input::Move([500.0, 350.0]), &mut r).unwrap();
                b.handle(now, Input::Wheel(200.0), &mut r).unwrap();
                assert_eq!(b.cam.zoom, ZOOM_DRAWING[1]);
                b.handle(now, Input::Wheel(-1.0), &mut r).unwrap();
                b.handle(now, Input::Primary(false), &mut r).unwrap();
                sum = 0.0;
                b.travel(&mut r);
            }
        }
        assert!(r.depth() >= 30, "{}", r.depth());
        assert!(sum > 0.0);
        while r.depth() > 0 {
            wheel(&mut b, &mut r, -5.0);
        }
        assert_eq!(r.depth(), 0);
    }

    #[test]
    fn pan_moves_the_content_with_the_pointer() {
        let (mut b, mut r) = board();
        b.handle(Instant::now(), Input::Move([10.0, 10.0]), &mut r)
            .unwrap();
        b.handle(Instant::now(), Input::Pan(true), &mut r).unwrap();
        b.handle(Instant::now(), Input::Move([30.0, 0.0]), &mut r)
            .unwrap();
        b.handle(Instant::now(), Input::Pan(false), &mut r).unwrap();
        b.handle(Instant::now(), Input::Move([99.0, 99.0]), &mut r)
            .unwrap();
        assert_eq!(b.cam.center, [90.0, 55.0]);
        b.handle(Instant::now(), Input::Scroll([5.0, 0.0]), &mut r)
            .unwrap();
        assert_eq!(b.cam.center, [85.0, 55.0]);
    }

    /// Every recording through every filter, then seen from 1x to the deepest zoom.
    #[test]
    fn filtered_strokes_at_any_zoom() {
        for filter in Filter::ALL {
            let (mut b, _) = board();
            b.cam.zoom = 1.0;
            b.filter = filter;
            rune::gpu::register_wgsl_compiler();
            let mut r = TileRenderer::new(512, [Duration::from_millis(4); 2], 1 << 26);
            r.init(800, 600).unwrap();
            r.load(&[]);
            let start = Instant::now();
            for name in ["handwriting", "sketching", "circles"] {
                let path = format!("{}/traces/{name}.csv", env!("CARGO_MANIFEST_DIR"));
                let trace = Trace::load(std::path::Path::new(&path)).unwrap();
                let mut frame = Duration::ZERO;
                for (t, e) in trace.0 {
                    // A frame every 8.3 ms, which lets a filtered stroke catch up.
                    while frame + Duration::from_micros(8333) < t {
                        frame += Duration::from_micros(8333);
                        b.settle(start + frame, &mut r).unwrap();
                        b.show_live(&mut r);
                    }
                    b.handle(start + t, e, &mut r).unwrap();
                }
            }
            for zoom in [1.0, 64.0, 1024.0, 4096.0] {
                for _ in 0..300 {
                    let cam = Camera {
                        center: b.world([400.0, 300.0]),
                        zoom,
                    };
                    let sharp = r.frame(cam).unwrap().sharp;
                    r.finish();
                    if sharp {
                        break;
                    }
                }
            }
        }
    }

    /// A press alone shows a dot at once, and the stroke goes on from it.
    #[test]
    fn a_press_shows_a_dot() {
        let (mut b, _) = board();
        rune::gpu::register_wgsl_compiler();
        let mut r = TileRenderer::new(512, [Duration::from_millis(4); 2], 1 << 24);
        r.init(800, 600).unwrap();
        r.load(&[]);
        b.handle(Instant::now(), Input::Move([10.0, 10.0]), &mut r)
            .unwrap();
        b.handle(Instant::now(), Input::Primary(true), &mut r)
            .unwrap();
        b.show_live(&mut r);
        assert_eq!(b.drawn, 1);
        b.show_live(&mut r);
        assert_eq!(b.drawn, 1);
        b.handle(Instant::now(), Input::Move([20.0, 10.0]), &mut r)
            .unwrap();
        b.show_live(&mut r);
        assert_eq!(b.drawn, 2);
    }

    #[test]
    fn a_stroke_gets_every_point() {
        let (mut b, mut r) = board();
        b.handle(Instant::now(), Input::Primary(true), &mut r)
            .unwrap();
        for i in 0..50 {
            b.handle(Instant::now(), Input::Move([f64::from(i), 7.0]), &mut r)
                .unwrap();
        }
        b.handle(Instant::now(), Input::Move([49.0, 7.0]), &mut r)
            .unwrap();
        // The press at the pointer's old position, then every new position once.
        assert_eq!(b.live.as_ref().unwrap().points.len(), 51);
        // 7 pt at a scale of 2 and a zoom of 2.
        assert_eq!(b.live.as_ref().unwrap().width, 7.0);
    }
}

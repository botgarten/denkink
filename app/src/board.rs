//! What the pointer does to the canvas. Knows nothing about windows or the GPU's frame.

use crate::cursor::{COLORS, ERASER, ERASER_PT, WIDTHS_PT};
use crate::input::{Input, Tool};
use crate::select::{self, Done, Select};
use crate::smooth::{Filter, Line, Smoother};
use backend_capsule::{Clip, Drawn, TileRenderer};
use bench_core::{Stroke, camera::Camera, deep::BITS};
use std::time::Instant;

/// What one step makes the width of chosen strokes.
const THICKER: f64 = 1.25;
/// The zoom has no limits, except while drawing: a stroke is drawn in one coordinate system.
const ZOOM_DRAWING: [f64; 2] = [1.0 / 64.0, 4096.0];
/// The renderer counts a stroke's points with 16 bits. A longer one goes on as a new stroke.
const MAX_POINTS: usize = 60_000;
/// Between copies that are pasted at the same place.
const PASTE_PT: f64 = 16.0;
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
    line: Option<Growing>,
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
    pub look: Look,
    select: Select,
    erasing: Option<Erasing>,
    /// What was copied. It outlives the drawing.
    clip: Option<Clip>,
    /// Something was copied just now, and other apps should get a picture of it.
    pub copied: bool,
    /// Where it was pasted last, and how often.
    pasted: ([f64; 2], u32),
    /// The trackpad is drawn on, so no pointer shows where the finger is.
    pub pad: bool,
}

/// A sweep with the eraser.
struct Erasing {
    /// The way on the canvas since the last frame. What lies on it goes at once, because deleting
    /// one stroke costs nearly as much as deleting many.
    way: Vec<[f64; 2]>,
    gone: Vec<Drawn>,
}

/// The part of the live stroke that `Line` still works on.
struct Growing {
    line: Line,
    /// Where it began on the canvas, and canvas units per point then.
    from: [f64; 2],
    pt: f64,
    /// Points of the stroke before it.
    before: usize,
}

/// What the pointer does, and what it looks like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub tool: Tool,
    /// Strokes are chosen.
    pub chosen: bool,
    /// Into `WIDTHS_PT` and `COLORS`.
    pub width: usize,
    pub color: usize,
    pub can_undo: bool,
    pub can_paste: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            tool: Tool::Brush,
            chosen: false,
            width: 2,
            color: 0,
            can_undo: false,
            can_paste: false,
        }
    }
}

/// What one undo takes back: strokes as they were, and what became of them.
struct Step {
    before: Vec<Drawn>,
    after: Vec<Drawn>,
    /// Of the frame around them, before and after.
    angles: [f64; 2],
}

fn keys_of(all: &[Drawn]) -> Vec<u32> {
    all.iter().map(|d| d.key).collect()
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
            line: None,
            start: Instant::now(),
            drawn: 0,
            goes_on: false,
            done: Vec::new(),
            undone: Vec::new(),
            changes: 0,
            look: Look::default(),
            select: Select::default(),
            erasing: None,
            clip: None,
            copied: false,
            pasted: ([0.0; 2], 0),
            pad: false,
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
            clip: self.clip.take(),
            look: Look {
                chosen: false,
                can_undo: false,
                ..self.look
            },
            ..new
        };
    }

    fn undo(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        if let Some(step) = self.done.pop() {
            r.replace(&keys_of(&step.after), &step.before)?;
            self.turn_frame(&step.before, step.angles[0]);
            self.undone.push(step);
            self.changed(r);
        }
        Ok(())
    }

    fn redo(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        if let Some(step) = self.undone.pop() {
            r.replace(&keys_of(&step.before), &step.after)?;
            self.turn_frame(&step.after, step.angles[1]);
            self.done.push(step);
            self.changed(r);
        }
        Ok(())
    }

    /// If these are the chosen strokes, their frame turns back with them.
    fn turn_frame(&mut self, strokes: &[Drawn], angle: f64) {
        if keys_of(strokes) == self.select.keys {
            self.select.angle = angle;
        }
    }

    fn changed(&mut self, r: &TileRenderer) {
        self.changes += 1;
        self.select.update(r);
    }

    /// Something new that can be undone. What was undone before cannot come back after it.
    fn note(&mut self, step: Step, r: &TileRenderer) {
        self.done.push(step);
        self.undone.clear();
        self.changed(r);
    }

    /// Changes the chosen strokes, or deletes them. `turn`: by how much that turns them.
    fn edit(
        &mut self,
        r: &mut TileRenderer,
        turn: f64,
        f: impl Fn(&TileRenderer, &[Drawn]) -> Vec<Drawn>,
    ) -> anyhow::Result<()> {
        let old = &self.select.keys;
        let before: Vec<Drawn> = old.iter().filter_map(|&k| r.drawn(k)).collect();
        if before.is_empty() {
            return Ok(());
        }
        let after = f(r, &before);
        r.replace(&keys_of(&before), &after)?;
        let angle = self.select.angle;
        self.select.angle += turn;
        let step = Step {
            before,
            after,
            angles: [angle, angle + turn],
        };
        self.note(step, r);
        Ok(())
    }

    /// A press is under way.
    pub fn drawing(&self) -> bool {
        self.live.is_some() || self.select.dragging() || self.erasing.is_some()
    }

    /// Canvas units per point.
    fn pt(&self) -> f64 {
        self.scale / self.cam.zoom
    }

    /// Erases what lies on the way of the sweep.
    fn erase(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        let pt = self.pt();
        let Some(e) = self.erasing.as_mut().filter(|e| e.way.len() > 1) else {
            return Ok(());
        };
        let near = ERASER_PT / 2.0 * pt;
        let keys = select::touched(&e.way, near, pt, r);
        e.way.drain(..e.way.len() - 1);
        // From deep inside a stroke that is wider than the window, nobody sees what would go.
        let most = self.size[0].min(self.size[1]) / self.cam.zoom;
        let depth = r.place().depth;
        let small = |d: &Drawn| {
            let up = f64::from(depth - d.place.depth) * f64::from(BITS);
            f64::from(d.stroke().width) * up.exp2() < most
        };
        let gone = keys.iter().filter_map(|&k| r.drawn(k)).filter(small);
        let gone: Vec<Drawn> = gone.collect();
        if !gone.is_empty() {
            r.erase(&keys_of(&gone))?;
            e.gone.extend(gone);
        }
        Ok(())
    }

    /// Ends a sweep. `keep`: what it erased stays away.
    fn end_erasing(&mut self, keep: bool, r: &mut TileRenderer) -> anyhow::Result<()> {
        if keep {
            self.erase(r)?;
        }
        let Some(e) = self.erasing.take() else {
            return Ok(());
        };
        r.overlay(None);
        if !keep {
            r.replace(&[], &e.gone)?;
        } else if !e.gone.is_empty() {
            let step = Step {
                before: e.gone,
                after: Vec::new(),
                angles: [0.0; 2],
            };
            self.note(step, r);
        }
        Ok(())
    }

    pub fn clip(&self) -> &[Drawn] {
        self.clip.as_ref().map_or(&[], Clip::strokes)
    }

    /// The chosen strokes, or all if there are none. Bottom first.
    pub fn chosen_or_all(&self, r: &mut TileRenderer) -> Vec<Drawn> {
        if self.select.keys.is_empty() {
            return r.document();
        }
        let keys = self.select.keys.iter();
        let mut chosen: Vec<Drawn> = keys.filter_map(|&k| r.drawn(k)).collect();
        chosen.sort_by_key(|d| d.key);
        chosen
    }

    fn copy(&mut self, r: &TileRenderer) {
        if let Some(c) = r.copy(&self.select.keys, self.cam.zoom) {
            self.clip = Some(c);
            self.pasted.1 = 0;
            self.copied = true;
        }
    }

    /// Adds what was copied and chooses it, so that it can be moved at once.
    fn paste(&mut self, at_pointer: bool, r: &mut TileRenderer) -> anyhow::Result<()> {
        self.travel(r);
        if self.clip.is_none() {
            return Ok(());
        }
        let inside = (0..2).all(|i| (0.0..self.size[i]).contains(&self.pointer[i]));
        let at = if at_pointer && inside {
            self.pointer
        } else {
            self.size.map(|v| v / 2.0)
        };
        // Again at the same place: a little beside the last one, so that both are seen.
        self.pasted = match self.pasted {
            (last, n) if last == at => (at, n + 1),
            _ => (at, 1),
        };
        let beside = f64::from(self.pasted.1 - 1) * PASTE_PT * self.scale;
        let to = self.world(at.map(|v| v + beside));
        self.use_tool(Tool::Select, r)?;
        let Some(clip) = &self.clip else {
            return Ok(());
        };
        let after = r.paste(clip, to, self.cam.zoom)?;
        let keys = keys_of(&after);
        let step = Step {
            before: Vec::new(),
            after,
            angles: [0.0; 2],
        };
        self.note(step, r);
        self.select.set(keys, r);
        Ok(())
    }

    fn use_tool(&mut self, tool: Tool, r: &mut TileRenderer) -> anyhow::Result<()> {
        self.end_erasing(true, r)?;
        self.smoother = None;
        self.line = None;
        self.finish(r)?;
        self.select.cancel(r);
        self.select = Select::default();
        r.overlay(None);
        self.look.tool = tool;
        Ok(())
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
            if self.look.tool == Tool::Select {
                r.overlay(None);
            }
            if r.travel(&mut self.cam) {
                self.select.update(r);
            }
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

    /// Lets the live stroke go on from its last point with a new `Line`.
    fn begin_line(&mut self) {
        let pt = self.pt();
        self.line = self.live.as_ref().and_then(|s| {
            let from = s.points.last()?.map(f64::from);
            Some(Growing {
                line: Line::new([0.0; 2], f64::from(s.width) / pt),
                from,
                pt,
                before: s.points.len() - 1,
            })
        });
    }

    /// Draws the smoothed line up to the pointer.
    fn draw_line(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        // At another zoom, other distances count.
        let pt = self.pt();
        if (self.line.as_ref()).is_some_and(|g| !(0.7..1.4).contains(&(g.pt / pt))) {
            self.begin_line();
        }
        let at = self.world(self.pointer);
        let (Some(g), Some(s)) = (&mut self.line, &mut self.live) else {
            return Ok(());
        };
        let same = g.line.push([0, 1].map(|i| (at[i] - g.from[i]) / g.pt));
        let point = |p: &[f64; 2]| [0, 1].map(|i| (g.from[i] + p[i] * g.pt) as f32);
        s.points.truncate(g.before + same);
        s.points.extend(g.line.out[same..].iter().map(point));
        self.drawn = self.drawn.min(g.before + same);
        if s.points.len() >= MAX_POINTS {
            self.split(r)?;
            self.begin_line();
        }
        Ok(())
    }

    /// Ends a stroke that became too long. Another one goes on from its last point.
    fn split(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        let rest = self.live.as_ref().map(|s| Stroke {
            points: s.points.last().copied().into_iter().collect(),
            ..s.clone()
        });
        self.finish(r)?;
        (self.live, self.drawn) = (rest, 0);
        self.goes_on = true;
        Ok(())
    }

    /// Adds a point to the live stroke. px.
    fn draw_to(&mut self, px: [f64; 2], r: &mut TileRenderer) -> anyhow::Result<()> {
        let at = self.world(px).map(|v| v as f32);
        let Some(s) = self.live.as_mut().filter(|s| s.points.last() != Some(&at)) else {
            return Ok(());
        };
        s.points.push(at);
        if s.points.len() == MAX_POINTS {
            self.split(r)?;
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
                if self.select.dragging() {
                    let (at, pt) = (self.world(p), self.pt());
                    self.select.drag(at, pt, r);
                }
                let to = self.world(p);
                if let Some(e) = &mut self.erasing {
                    e.way.push(to);
                }
                self.draw_line(r)?;
                let t = self.seconds(at);
                if let Some(f) = &mut self.smoother {
                    let p = f.push(t, p);
                    self.draw_to(p, r)?;
                }
            }
            Input::Primary(true) if self.look.tool == Tool::Select => {
                self.select.cancel(r);
                self.travel(r);
                self.select.press(self.world(self.pointer), self.pt());
            }
            Input::Primary(true) if self.look.tool == Tool::Eraser => {
                self.end_erasing(true, r)?;
                self.travel(r);
                self.erasing = Some(Erasing {
                    // A tap erases, too.
                    way: vec![self.world(self.pointer); 2],
                    gone: Vec::new(),
                });
            }
            Input::Primary(false) if self.erasing.is_some() => self.end_erasing(true, r)?,
            Input::Primary(false) if self.look.tool == Tool::Select => {
                let pt = self.pt();
                if let Done::Move(m) = self.select.release(pt, r) {
                    self.edit(r, m.rotation, |r, old| r.moved(&keys_of(old), &m))?;
                }
            }
            Input::Primary(true) => {
                self.finish(r)?;
                self.travel(r);
                self.live = Some(Stroke {
                    points: vec![self.world(self.pointer).map(|v| v as f32)],
                    width: (WIDTHS_PT[self.look.width] * self.pt()) as f32,
                    color: COLORS[self.look.color],
                    pressure: Vec::new(),
                    curve: true,
                    handles: Vec::new(),
                });
                self.drawn = 0;
                if self.filter == Filter::Line {
                    self.begin_line();
                } else {
                    let f = Smoother::new(self.filter, self.seconds(at), self.pointer);
                    self.smoother = Some(f);
                }
            }
            Input::Primary(false) => {
                self.line = None;
                // A filtered stroke still ends where the pointer was lifted.
                if self.smoother.take().is_some() {
                    self.draw_to(self.pointer, r)?;
                }
                self.finish(r)?;
            }
            Input::Cancel => {
                self.end_erasing(false, r)?;
                self.smoother = None;
                self.line = None;
                self.goes_on = false;
                if self.live.take().is_some() {
                    r.cancel_live();
                }
                self.select.cancel(r);
            }
            // While drawing, it is the stroke under the pointer that is taken back.
            Input::Undo if self.drawing() => self.handle(at, Input::Cancel, r)?,
            Input::Undo => self.undo(r)?,
            Input::Redo if self.drawing() => {}
            Input::Redo => self.redo(r)?,
            Input::Use(tool) => {
                if tool != self.look.tool {
                    self.use_tool(tool, r)?;
                }
            }
            // Not in the middle of a stroke or a move.
            Input::Delete
            | Input::Color(_)
            | Input::Width(_)
            | Input::Size(_)
            | Input::Leave
            | Input::Copy
            | Input::Cut
            | Input::Paste(_)
            | Input::All
                if self.drawing() => {}
            Input::Copy => self.copy(r),
            Input::Cut => {
                self.copy(r);
                self.edit(r, 0.0, |_, _| Vec::new())?;
            }
            Input::Paste(at_pointer) => self.paste(at_pointer, r)?,
            Input::All => {
                self.use_tool(Tool::Select, r)?;
                let all = keys_of(&r.document());
                self.select.set(all, r);
            }
            Input::Delete => self.edit(r, 0.0, |_, _| Vec::new())?,
            Input::Leave => {
                if self.select.keys.is_empty() {
                    self.use_tool(Tool::Brush, r)?;
                } else {
                    self.select.set(Vec::new(), r);
                }
            }
            // The eraser has none, so it is meant for the brush.
            Input::Color(_) | Input::Width(_) | Input::Size(_)
                if self.look.tool == Tool::Eraser =>
            {
                self.use_tool(Tool::Brush, r)?;
                self.handle(at, e, r)?;
            }
            Input::Color(i) => {
                self.look.color = usize::from(i).min(COLORS.len() - 1);
                let color = COLORS[self.look.color];
                self.edit(r, 0.0, |_, old| {
                    let new = |d: &Drawn| d.changed(|s| s.color = color);
                    old.iter().map(new).collect()
                })?;
            }
            Input::Width(up) if self.select.keys.is_empty() => {
                let i = self.look.width as i32 + if up { 1 } else { -1 };
                self.look.width = i.clamp(0, WIDTHS_PT.len() as i32 - 1) as usize;
            }
            Input::Size(i) => self.look.width = usize::from(i).min(WIDTHS_PT.len() - 1),
            Input::Width(up) => {
                let by = if up { THICKER } else { 1.0 / THICKER } as f32;
                self.edit(r, 0.0, |_, old| {
                    let new = |d: &Drawn| d.changed(|s| s.width *= by);
                    old.iter().map(new).collect()
                })?;
            }
            Input::Pan(on) => self.panning = on,
            Input::Scroll(d) => self.pan_by(d.map(|d| d * self.scale)),
            Input::Wheel(n) => self.zoom_by(NOTCH.powf(n)),
            Input::Pinch(d) => self.zoom_by((1.0 + d).max(0.1)),
        }
        self.look.chosen = !self.select.keys.is_empty();
        self.look.can_undo = !self.done.is_empty();
        self.look.can_paste = self.clip.is_some();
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
        // Now, and not when it is saved: what is drawn later beside it, however deep, sees it like this.
        s.tidy();
        let id = r.finish_live(s)?;
        let new = r.drawn(id).into_iter();
        let more = std::mem::take(&mut self.goes_on);
        match self.done.last_mut().filter(|_| more) {
            Some(step) => step.after.extend(new),
            None => {
                let (before, after) = (Vec::new(), new.collect());
                let step = Step {
                    before,
                    after,
                    angles: [0.0; 2],
                };
                self.note(step, r);
            }
        }
        Ok(())
    }

    /// The eraser's ring, for a finger on the trackpad.
    fn eraser(&self) -> Stroke {
        let (at, pt) = (self.world(self.pointer), self.pt());
        let circle = (0..=24).map(|k| {
            let (sin, cos) = (f64::from(k) / 24.0 * std::f64::consts::TAU).sin_cos();
            let r = ERASER_PT / 2.0 * pt;
            [at[0] + cos * r, at[1] + sin * r].map(|v| v as f32)
        });
        Stroke {
            points: circle.collect(),
            width: pt as f32,
            color: ERASER,
            pressure: Vec::new(),
            curve: true,
            handles: Vec::new(),
        }
    }

    /// Hands what came since the last frame to the renderer.
    pub fn show_live(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        self.erase(r)?;
        if self.look.tool == Tool::Select {
            r.overlay(self.select.line(self.pt()).as_ref());
        }
        if self.erasing.is_some() && self.pad {
            r.overlay(Some(&self.eraser()));
        }
        let Some(s) = &self.live else { return Ok(()) };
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
        Ok(())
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

    /// Three lines, one below the other, and the tool to choose them.
    fn three_lines() -> (Board, TileRenderer) {
        let (mut b, mut r) = board();
        r.init(200, 100).unwrap();
        for y in [100.0, 200.0, 300.0] {
            stroke(&mut b, &mut r, &[[100.0, y], [200.0, y], [300.0, y]]);
        }
        play(&mut b, &mut r, &[Input::Use(Tool::Select)]);
        (b, r)
    }

    #[test]
    fn copies_come_out_at_the_pointer_and_are_chosen() {
        let (mut b, mut r) = three_lines();
        // The first line, from 100 to 300.
        let tap = [
            Input::Move([200.0, 100.0]),
            Input::Primary(true),
            Input::Primary(false),
        ];
        play(&mut b, &mut r, &tap);
        play(&mut b, &mut r, &[Input::Copy, Input::Move([400.0, 400.0])]);
        assert_eq!(r.document().len(), 3);
        play(&mut b, &mut r, &[Input::Paste(true), Input::Paste(true)]);
        let old = [[100, 100], [100, 200], [100, 300]];
        assert_eq!(begins(&b, &mut r)[..3], old);
        // 16 pt at a scale of 2.
        assert_eq!(begins(&b, &mut r)[3..], [[300, 400], [332, 432]]);
        assert_eq!(b.select.keys.len(), 1);
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(r.document().len(), 4);
        play(&mut b, &mut r, &[Input::Redo]);
        assert_eq!(r.document().len(), 5);
        // Without a choice nothing is copied, and what was copied stays.
        play(&mut b, &mut r, &[Input::Copy, Input::All, Input::Cut]);
        assert_eq!((r.document().len(), b.look.can_undo), (0, true));
        // In another drawing, and in the middle of the window.
        r.load(&[]);
        b.reset(b.cam);
        play(&mut b, &mut r, &[Input::Paste(false)]);
        assert_eq!(b.select.keys.len(), 5);
        let left = begins(&b, &mut r).iter().map(|p| p[0]).min();
        // From 100 to 532 before.
        assert_eq!(left, Some(184));
    }

    /// Three lines, and one sweep across the second and the third.
    #[test]
    fn a_sweep_of_the_eraser_is_one_step() {
        let (mut b, mut r) = three_lines();
        let before: Vec<u32> = keys_of(&r.document());
        let down = [
            Input::Use(Tool::Eraser),
            Input::Move([200.0, 150.0]),
            Input::Primary(true),
        ];
        play(&mut b, &mut r, &down);
        assert_eq!(r.document().len(), 3);
        // Two events far apart, with both lines between them.
        play(&mut b, &mut r, &[Input::Move([210.0, 350.0])]);
        assert_eq!(keys_of(&r.document()), before[..1]);
        // Until the release, it can be taken back like a stroke.
        play(&mut b, &mut r, &[Input::Cancel]);
        assert_eq!(keys_of(&r.document()), before);
        play(&mut b, &mut r, &[Input::Primary(false)]);
        play(&mut b, &mut r, &down);
        play(
            &mut b,
            &mut r,
            &[Input::Move([200.0, 350.0]), Input::Primary(false)],
        );
        assert_eq!(keys_of(&r.document()), before[..1]);
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(keys_of(&r.document()), before);
        play(&mut b, &mut r, &[Input::Redo]);
        assert_eq!(keys_of(&r.document()), before[..1]);
        // Beside everything it leaves no step.
        let changes = b.changes;
        play(&mut b, &mut r, &down);
        play(&mut b, &mut r, &[Input::Primary(false)]);
        assert_eq!(b.changes, changes);
        // A color is for the brush.
        play(&mut b, &mut r, &[Input::Color(2)]);
        assert_eq!((b.look.tool, b.look.color), (Tool::Brush, 2));
    }

    #[test]
    fn a_stroke_wider_than_the_window_is_not_erased_from_inside() {
        let (mut b, mut r) = three_lines();
        // On the first line, first from close and then from another depth.
        for zoom in [100.0, 2000.0] {
            play(&mut b, &mut r, &[Input::Move([200.0, 100.0])]);
            while f64::from(r.place().depth * BITS).exp2() * b.cam.zoom < zoom {
                play(&mut b, &mut r, &[Input::Wheel(1.0)]);
            }
            let tap = [
                Input::Use(Tool::Eraser),
                Input::Primary(true),
                Input::Primary(false),
            ];
            play(&mut b, &mut r, &tap);
            assert_eq!(r.document().len(), 3, "{zoom}");
        }
        assert!(r.depth() > 0);
        while r.depth() > 0 || b.cam.zoom > 2.0 {
            play(&mut b, &mut r, &[Input::Wheel(-1.0)]);
        }
        play(
            &mut b,
            &mut r,
            &[Input::Primary(true), Input::Primary(false)],
        );
        assert_eq!(r.document().len(), 2);
    }

    fn play(b: &mut Board, r: &mut TileRenderer, all: &[Input]) {
        for &e in all {
            b.handle(Instant::now(), e, r).unwrap();
            b.travel(r);
            b.show_live(r).unwrap();
        }
    }

    fn stroke(b: &mut Board, r: &mut TileRenderer, points: &[[f64; 2]]) {
        play(b, r, &[Input::Move(points[0]), Input::Primary(true)]);
        points.iter().for_each(|&p| play(b, r, &[Input::Move(p)]));
        play(b, r, &[Input::Primary(false)]);
    }

    /// Where the lines begin, in px.
    fn begins(b: &Board, r: &mut TileRenderer) -> Vec<[i32; 2]> {
        let px = |p: [f32; 2], i: usize| {
            ((f64::from(p[i]) - b.cam.center[i]) * b.cam.zoom + b.size[i] / 2.0).round() as i32
        };
        let all = r.document();
        all.iter()
            .map(|d| [0, 1].map(|i| px(d.stroke().points[0], i)))
            .collect()
    }

    #[test]
    fn a_line_around_strokes_chooses_them() {
        let (mut b, mut r) = three_lines();
        // Around the upper two, crossing nothing. The third is only touched at its end.
        let around = [
            [60.0, 60.0],
            [350.0, 60.0],
            [350.0, 240.0],
            [280.0, 320.0],
            [60.0, 240.0],
        ];
        stroke(&mut b, &mut r, &around);
        assert_eq!(b.select.keys, [0, 1]);
        assert!(b.look.chosen);
        // Dragged from inside the frame.
        stroke(
            &mut b,
            &mut r,
            &[[200.0, 150.0], [210.0, 160.0], [250.0, 170.0]],
        );
        let moved = [[150, 120], [150, 220], [100, 300]];
        assert_eq!(begins(&b, &mut r), moved);
        assert_eq!(b.select.keys, [0, 1], "still chosen");
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(begins(&b, &mut r), [[100, 100], [100, 200], [100, 300]]);
        play(&mut b, &mut r, &[Input::Redo]);
        assert_eq!(begins(&b, &mut r), moved);
        // Outside: nothing is chosen any more.
        stroke(&mut b, &mut r, &[[600.0, 500.0]]);
        assert!(!b.look.chosen);
    }

    #[test]
    fn chosen_strokes_change_and_come_back() {
        let (mut b, mut r) = three_lines();
        stroke(&mut b, &mut r, &[[150.0, 204.0]]);
        assert_eq!(b.select.keys, [1], "a tap next to the line");
        let of = |r: &mut TileRenderer| {
            let d = r.document();
            let all = d.iter().map(|d| (d.stroke().color, d.stroke().width));
            all.collect::<Vec<_>>()
        };
        let before = of(&mut r);
        play(&mut b, &mut r, &[Input::Color(2), Input::Width(true)]);
        let after = of(&mut r);
        assert_eq!((after[0], after[2]), (before[0], before[2]));
        assert_eq!(after[1], (COLORS[2], before[1].1 * 1.25));
        play(&mut b, &mut r, &[Input::Delete]);
        assert_eq!(of(&mut r).len(), 2);
        assert!(!b.look.chosen);
        play(&mut b, &mut r, &[Input::Undo; 3]);
        assert_eq!(of(&mut r), before, "also in the old order");
        play(&mut b, &mut r, &[Input::Redo; 3]);
        assert_eq!(of(&mut r).len(), 2);
        // The first undo of all takes back drawing, which came before the changes.
        play(&mut b, &mut r, &[Input::Undo; 6]);
        assert_eq!(of(&mut r).len(), 0);
    }

    /// The frame's points in px.
    fn frame(b: &Board) -> Vec<[f64; 2]> {
        let line = b.select.line(b.pt()).expect("a frame");
        let px = |p: &[f32; 2], i: usize| {
            (f64::from(p[i]) - b.cam.center[i]) * b.cam.zoom + b.size[i] / 2.0
        };
        let points = line.points.iter();
        points.map(|p| [px(p, 0), px(p, 1)]).collect()
    }

    fn same(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
        let near = |(a, b): (&[f64; 2], &[f64; 2])| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.1;
        a.len() == b.len() && a.iter().zip(b).all(near)
    }

    #[test]
    fn the_frame_stays_turned_with_its_strokes() {
        let (mut b, mut r) = three_lines();
        let around = [[60.0, 60.0], [350.0, 60.0], [350.0, 240.0], [60.0, 240.0]];
        stroke(&mut b, &mut r, &around);
        assert_eq!(b.select.keys, [0, 1]);
        let upright = frame(&b);
        let knob = upright[1];
        let (press, to) = (Input::Primary(true), [knob[0] + 90.0, knob[1] + 50.0]);
        play(&mut b, &mut r, &[Input::Move(knob), press, Input::Move(to)]);
        let held = frame(&b);
        assert!(!same(&held, &upright));
        play(&mut b, &mut r, &[Input::Primary(false)]);
        assert!(same(&frame(&b), &held), "nothing jumps when it is let go");
        // It can be held at its new place, and goes on from there.
        let knob = held[1];
        let to = [knob[0] + 40.0, knob[1] + 90.0];
        play(&mut b, &mut r, &[Input::Move(knob), press, Input::Move(to)]);
        let further = frame(&b);
        play(&mut b, &mut r, &[Input::Primary(false)]);
        assert!(same(&frame(&b), &further) && !same(&further, &held));
        play(&mut b, &mut r, &[Input::Color(3)]);
        assert!(same(&frame(&b), &further));
        play(&mut b, &mut r, &[Input::Undo, Input::Undo]);
        assert!(same(&frame(&b), &held));
        play(&mut b, &mut r, &[Input::Undo]);
        assert!(same(&frame(&b), &upright));
        play(&mut b, &mut r, &[Input::Redo]);
        assert!(same(&frame(&b), &held));
    }

    #[test]
    fn a_second_finger_or_undo_ends_a_move() {
        let (mut b, mut r) = three_lines();
        stroke(&mut b, &mut r, &[[150.0, 200.0]]);
        let start = begins(&b, &mut r);
        for end in [Input::Cancel, Input::Undo, Input::Use(Tool::Brush)] {
            play(&mut b, &mut r, &[Input::Use(Tool::Select)]);
            stroke(&mut b, &mut r, &[[150.0, 200.0]]);
            let drag = [
                Input::Move([200.0, 200.0]),
                Input::Primary(true),
                Input::Move([400.0, 400.0]),
                end,
                Input::Primary(false),
            ];
            play(&mut b, &mut r, &drag);
            assert_eq!(begins(&b, &mut r), start, "{end:?}");
            assert!(!b.drawing());
        }
    }

    #[test]
    fn strokes_are_chosen_and_moved_from_another_depth() {
        let (mut b, mut r) = three_lines();
        // Out by 2^10: the lines are tiny, and what is drawn now belongs to the depth above.
        play(&mut b, &mut r, &[Input::Move([200.0, 200.0])]);
        for _ in 0..90 {
            play(&mut b, &mut r, &[Input::Wheel(-1.0)]);
        }
        assert_eq!(r.depth(), -1);
        let small = begins_here(&b, &mut r);
        let around = [
            [150.0, 150.0],
            [250.0, 150.0],
            [250.0, 250.0],
            [150.0, 250.0],
        ];
        stroke(&mut b, &mut r, &around);
        assert_eq!(b.select.keys.len(), 3);
        stroke(
            &mut b,
            &mut r,
            &[[200.0, 200.0], [230.0, 220.0], [300.0, 260.0]],
        );
        let to = begins_here(&b, &mut r);
        assert!((to[0] - small[0] - 100.0).abs() < 0.5 && (to[1] - small[1] - 60.0).abs() < 0.5);
        play(&mut b, &mut r, &[Input::Undo]);
        assert_eq!(begins_here(&b, &mut r), small);
    }

    /// The upper left corner of everything, in px.
    fn begins_here(b: &Board, r: &mut TileRenderer) -> [f64; 2] {
        let keys: Vec<u32> = r.document().iter().map(|d| d.key).collect();
        let f = r.bounds(&keys).unwrap();
        [0, 1].map(|i| (f[i] - b.cam.center[i]) * b.cam.zoom + b.size[i] / 2.0)
    }

    #[test]
    fn a_very_long_stroke_is_one_step() {
        for filter in [Filter::None, Filter::Line] {
            very_long_stroke(filter);
        }
    }

    fn very_long_stroke(filter: Filter) {
        let (mut b, mut r) = board();
        b.filter = filter;
        r.init(200, 100).unwrap();
        let now = Instant::now();
        b.handle(now, Input::Primary(true), &mut r).unwrap();
        for i in 0..MAX_POINTS + 100 {
            let at = [(i % 700) as f64, (i / 700) as f64].map(|v| match filter {
                Filter::Line => v * 4.0,
                _ => v,
            });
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
        b.filter = Filter::Line;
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
        for filter in Filter::ALL.into_iter().chain([Filter::Line]) {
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
                        b.show_live(&mut r).unwrap();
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
        b.show_live(&mut r).unwrap();
        assert_eq!(b.drawn, 1);
        b.show_live(&mut r).unwrap();
        assert_eq!(b.drawn, 1);
        b.handle(Instant::now(), Input::Move([20.0, 10.0]), &mut r)
            .unwrap();
        b.show_live(&mut r).unwrap();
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

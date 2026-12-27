//! What is only shown beside a drawing, and does not belong to it: where there is room for it, how it goes along when the
//! view moves, and how it becomes a part of the drawing if the person takes it.

use super::*;

/// A place on the canvas for something that is not on it.
#[derive(Clone, Debug)]
pub struct Beside {
    place: Place,
    at: P,
    /// How many pixels a unit of it had on the screen.
    zoom: f64,
}

/// Of a small drawing that is put down, in points, and the thickest line in which one can still see what it is.
const SIDE: f64 = 112.0;
const THICK: f64 = 5.0;
const LETTERS: f64 = 17.0;
/// What has to stay free around something, in points.
const AROUND: f64 = 10.0;

impl Board {
    /// Remembers what is at this pixel now.
    pub fn beside(&self, px: P, r: &TileRenderer) -> Beside {
        Beside {
            place: r.place().clone(),
            at: self.world(px),
            zoom: self.cam.zoom,
        }
    }

    /// Where it is now, in pixels, and how much larger than in the beginning.
    pub fn look_beside(&self, b: &Beside, r: &TileRenderer) -> (P, f64) {
        let map = b.place.to(r.place());
        let at = map.at(b.at);
        let px = [0, 1].map(|i| (at[i] - self.cam.center[i]) * self.cam.zoom + self.size[i] / 2.0);
        (px, map.scale * self.cam.zoom / b.zoom)
    }

    /// The upper left corner of a free box with this size, as close to `wanted` as possible, all in pixels. `taken` is not
    /// free either. None: there is no room in the window.
    pub fn room_beside(
        &self,
        wanted: P,
        size: P,
        taken: &[[f64; 4]],
        r: &mut TileRenderer,
    ) -> Option<P> {
        let (step, edge) = (12.0 * self.scale, AROUND * self.scale);
        let count = self.size.map(|v| (v / step).ceil().max(1.0) as usize);
        let mut full = vec![false; count[0] * count[1]];
        let mut fill = |p: P| {
            let c = p.map(|v| (v / step).floor());
            if (0..2).all(|i| c[i] >= 0.0 && c[i] < count[i] as f64) {
                full[c[1] as usize * count[0] + c[0] as usize] = true;
            }
        };
        let (from, to) = (self.world([0.0; 2]), self.world(self.size));
        let here = |p: [f32; 2]| {
            let p = p.map(f64::from);
            [0, 1].map(|i| (p[i] - self.cam.center[i]) * self.cam.zoom + self.size[i] / 2.0)
        };
        for (_, s) in r.look(&[from[0], from[1], to[0], to[1]]) {
            for w in s.points.windows(2) {
                let [a, b] = [here(w[0]), here(w[1])];
                let long = (b[0] - a[0]).hypot(b[1] - a[1]);
                // Far outside of the window it does not matter, and would take long.
                let steps = (long / step * 2.0).ceil().clamp(1.0, 4000.0) as u32;
                for k in 0..=steps {
                    let t = f64::from(k) / f64::from(steps);
                    fill([0, 1].map(|i| a[i] + (b[i] - a[i]) * t));
                }
            }
            s.points.iter().for_each(|p| fill(here(*p)));
        }
        let free = |x: f64, y: f64| {
            let b = [x - edge, y - edge, x + size[0] + edge, y + size[1] + edge];
            let apart = |t: &[f64; 4]| b[2] <= t[0] || t[2] <= b[0] || b[3] <= t[1] || t[3] <= b[1];
            let cells = |i: usize| {
                let from = (b[i] / step).floor().max(0.0) as usize;
                from..((b[i + 2] / step).ceil() as usize).min(count[i])
            };
            taken.iter().all(apart) && cells(1).all(|y| cells(0).all(|x| !full[y * count[0] + x]))
        };
        let last = [0, 1].map(|i| self.size[i] - size[i] - edge);
        let mut best: Option<(f64, P)> = None;
        let mut y = edge;
        while y <= last[1] {
            let mut x = edge;
            while x <= last[0] {
                let far = (x - wanted[0]).hypot(y - wanted[1]);
                if best.is_none_or(|b| far < b.0) && free(x, y) {
                    best = Some((far, [x, y]));
                }
                x += step;
            }
            y += step;
        }
        best.map(|b| b.1)
    }

    /// How many lines there are, and whether anything is written. Enough to know if there is something to think about.
    pub fn begun(&self, r: &mut TileRenderer) -> (usize, bool) {
        let all = r.document();
        let written = |d: &Drawn| d.stroke().extra().text.is_some();
        let lines = all.iter().filter(|d| !written(d)).count();
        (lines, all.iter().any(written))
    }

    /// Makes a picture of what the window shows, on white, with a longer side of at most so many pixels. None: there is no
    /// graphics card yet.
    #[allow(clippy::type_complexity)]
    pub fn paint_view(
        &self,
        most: f64,
        r: &mut TileRenderer,
    ) -> Option<Box<dyn FnOnce() -> anyhow::Result<([u32; 2], Vec<u8>)> + Send>> {
        let by = (most / self.size[0].max(self.size[1])).min(1.0);
        let cam = Camera {
            center: self.cam.center,
            zoom: self.cam.zoom * by,
        };
        let size = self.size.map(|v| (v * by).round().max(1.0) as u32);
        let shot = Shot::at(r.place().clone(), cam, size);
        let strokes = r.document();
        let target = r.target()?;
        let (device, queue) = (target.device.clone(), target.queue.clone());
        Some(Box::new(move || {
            Ok((shot.size, shot.draw(&strokes, &device, &queue)?))
        }))
    }

    /// Puts a small drawing on the canvas, with words below it, as if the person had made it: in the color and the width of
    /// the pen. `lines` are in a field with sides of `field`, and `middle` is where it goes, in pixels. It is one step
    /// for undoing, and it is chosen, so that it can be moved at once.
    pub fn put_beside(
        &mut self,
        lines: &[Vec<P>],
        field: f64,
        words: &str,
        middle: P,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        self.land(r);
        self.travel(r);
        self.use_tool(Tool::Select, r)?;
        self.show_active(r);
        let place = r.place().clone();
        let pt = self.scale / self.cam.zoom;
        let pen = self.settings.pens[Nib::Pen.pen()];
        let (layer, group) = (self.doc.active, self.doc.new_id());
        let to = self.world(middle);
        let corner = to.map(|v| v - SIDE / 2.0 * pt);
        let mut after = Vec::new();
        for l in lines {
            let mut s = Stroke {
                points: Vec::new(),
                width: (WIDTHS_PT[pen.width.min(WIDTHS_PT.len() - 1)].min(THICK) * pt) as f32,
                color: pen.color,
                pressure: Vec::new(),
                curve: true,
                handles: Vec::new(),
                id: self.doc.new_id(),
                extra: None,
            };
            let at = |p: &P| [0, 1].map(|i| corner[i] + p[i] / field * SIDE * pt);
            shapes::put(&Shape::Lines(l.iter().map(at).collect()), &mut s);
            s.tidy();
            s.set_extra(|e| (e.layer, e.group) = (layer, group));
            after.push(Drawn::new(place.clone(), s));
        }
        if !words.is_empty() {
            let em = LETTERS * pt;
            let below = if lines.is_empty() {
                0.0
            } else {
                SIDE * pt + em * 0.6
            };
            let at = [corner[0], corner[1] + below + em];
            let who = (self.doc.me, group);
            let text = self.letters(who, &place, (at, em, 14.0), words, pen.color);
            let own = |d: &Drawn| with(d, |e| e.layer = layer);
            after.extend(text.iter().map(own));
        }
        if after.is_empty() {
            return Ok(());
        }
        // On top of everything in its layer, as if it had just been drawn.
        let keys = r.keys_at_end(after.len(), self.doc.rank(layer), true);
        let after: Vec<Drawn> = after
            .into_iter()
            .zip(keys)
            .map(|(d, k)| d.with_key(k))
            .collect();
        let mut step = Step::default();
        self.put(&mut step, Vec::new(), after.clone(), r)?;
        self.note(step, r);
        self.select.set(keys_of(&after), r);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn board() -> (Board, TileRenderer) {
        rune::gpu::register_wgsl_compiler();
        let mut b = Board::new(Camera {
            center: [100.0, 50.0],
            zoom: 2.0,
        });
        b.size = [800.0, 600.0];
        b.scale = 2.0;
        let mut r = TileRenderer::new(512, [Duration::ZERO; 2], 1 << 24);
        r.init(800, 600).unwrap();
        (b, r)
    }

    fn draw(b: &mut Board, r: &mut TileRenderer, way: &[P]) {
        let now = Instant::now();
        b.handle(now, Input::Use(Tool::Brush), r).unwrap();
        b.handle(now, Input::Move(way[0]), r).unwrap();
        b.handle(now, Input::Primary(true), r).unwrap();
        for p in &way[1..] {
            b.handle(now, Input::Move(*p), r).unwrap();
        }
        b.handle(now, Input::Primary(false), r).unwrap();
    }

    const CROSS: [&[P]; 2] = [&[[0.0, 0.0], [100.0, 100.0]], &[[100.0, 0.0], [0.0, 100.0]]];

    fn cross() -> Vec<Vec<P>> {
        CROSS.map(<[P]>::to_vec).to_vec()
    }

    #[test]
    fn what_is_only_shown_changes_nothing() {
        let (mut b, mut r) = board();
        draw(
            &mut b,
            &mut r,
            &[[100.0, 100.0], [300.0, 120.0], [400.0, 300.0]],
        );
        let (changes, count, doc) = (b.changes, r.document().len(), b.doc.clone());
        let spot = b.beside([200.0, 200.0], &r);
        let room = b.room_beside([200.0, 200.0], [120.0, 80.0], &[], &mut r);
        assert!(room.is_some());
        assert_eq!(b.begun(&mut r), (1, false));
        let (size, px) = b.paint_view(400.0, &mut r).unwrap()().unwrap();
        assert_eq!((size, px.len()), ([400, 300], 400 * 300 * 4));
        assert!(
            px.chunks(4).any(|p| p[0] < 100),
            "the line is in the picture"
        );
        b.look_beside(&spot, &r);
        assert_eq!((b.changes, r.document().len()), (changes, count));
        assert!(b.doc == doc);
    }

    #[test]
    fn it_goes_along_with_the_view() {
        let (mut b, r) = board();
        let spot = b.beside([200.0, 100.0], &r);
        assert_eq!(b.look_beside(&spot, &r), ([200.0, 100.0], 1.0));
        b.cam.center[0] += 10.0;
        assert_eq!(b.look_beside(&spot, &r), ([180.0, 100.0], 1.0));
        b.cam.zoom *= 2.0;
        let (at, large) = b.look_beside(&spot, &r);
        assert_eq!(large, 2.0);
        // Twice as far from the middle, which is at 400, 300.
        assert_eq!(at, [-40.0, -100.0]);
    }

    #[test]
    fn it_finds_room_beside_what_is_there() {
        let (mut b, mut r) = board();
        let size = [200.0, 100.0];
        let at = b.room_beside([300.0, 200.0], size, &[], &mut r).unwrap();
        assert!((at[0] - 300.0).hypot(at[1] - 200.0) < 40.0);
        // A line right through there.
        draw(
            &mut b,
            &mut r,
            &[[250.0, 250.0], [400.0, 250.0], [600.0, 250.0]],
        );
        let at = b.room_beside([300.0, 200.0], size, &[], &mut r).unwrap();
        assert!(at[1] + size[1] < 250.0 || at[1] > 250.0, "{at:?}");
        // And not where a panel is.
        let panel = [0.0, 0.0, 800.0, 260.0];
        let at = b
            .room_beside([300.0, 200.0], size, &[panel], &mut r)
            .unwrap();
        assert!(at[1] > 260.0, "{at:?}");
        let all = [0.0, 0.0, 800.0, 600.0];
        assert_eq!(b.room_beside([300.0, 200.0], size, &[all], &mut r), None);
        assert_eq!(b.room_beside([0.0; 2], [900.0, 10.0], &[], &mut r), None);
    }

    #[test]
    fn what_is_taken_is_like_drawn_and_one_step() {
        let (mut b, mut r) = board();
        draw(
            &mut b,
            &mut r,
            &[[100.0, 100.0], [300.0, 120.0], [400.0, 300.0]],
        );
        let before = r.document().len();
        let changes = b.changes;
        b.put_beside(&cross(), 100.0, "Wer grillt?", [500.0, 300.0], &mut r)
            .unwrap();
        assert!(b.changes > changes && r.document().len() > before + 2);
        assert_eq!(b.chosen(&r).len(), r.document().len() - before);
        let all = r.document();
        let new = &all[before..];
        let group = new[0].stroke().extra().group;
        assert!(group.is_some() && new.iter().all(|d| d.stroke().extra().group == group));
        // In the pen that is used, and where it was put.
        let pen = b.settings.pens[Nib::Pen.pen()];
        assert!(new.iter().all(|d| d.stroke().color == pen.color));
        let keys = keys_of(&new[..2]);
        let around = r.bounds(&keys).unwrap();
        let (from, to) = (
            b.pixel([around[0], around[1]]),
            b.pixel([around[2], around[3]]),
        );
        let middle = [0, 1].map(|i| (from[i] + to[i]) / 2.0);
        assert!((middle[0] - 500.0).abs() < 4.0 && (middle[1] - 300.0).abs() < 4.0);
        // Nobody else has to know about it: undone once, all of it is gone.
        let me = b.doc.me;
        assert!(b.undo(me, &mut r).unwrap());
        assert_eq!(r.document().len(), before);
        assert!(b.redo(me, &mut r).unwrap());
        assert!(r.document().len() > before + 2);
        // Nothing at all is no step.
        let changes = b.changes;
        b.put_beside(&[], 100.0, "", [0.0; 2], &mut r).unwrap();
        assert_eq!(b.changes, changes);
    }

    #[test]
    fn it_is_made_of_lines_and_text_as_the_file_knows_them() {
        let (mut b, mut r) = board();
        b.put_beside(&cross(), 100.0, "Zelt", [400.0, 300.0], &mut r)
            .unwrap();
        let all = r.document();
        for d in &all {
            let e = d.stroke().extra();
            assert!(e.card.is_none() && e.arrow.is_none() && e.image.is_none());
        }
        // It can be found like any other text.
        let texts: Vec<_> = all
            .iter()
            .filter_map(|d| d.stroke().extra().text.clone())
            .collect();
        assert!(!texts.is_empty() && texts.iter().all(|t| *t.content == *"Zelt"));
    }
}

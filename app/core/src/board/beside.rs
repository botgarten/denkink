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

impl Beside {
    /// For somebody else.
    pub fn put(&self, out: &mut Vec<u8>) {
        crate::merge::put_place(out, &self.place);
        for v in [self.at[0], self.at[1], self.zoom] {
            out.extend(v.to_le_bytes());
        }
    }

    pub fn read(r: &mut crate::merge::Reader) -> anyhow::Result<Self> {
        let (place, at) = (r.place()?, [r.f64()?, r.f64()?]);
        let zoom = r.f64()?;
        let fits = zoom > 1e-9 && zoom < 1e9 && at.iter().all(|v| v.abs() < 1e13);
        anyhow::ensure!(fits, "a place nobody can be at");
        Ok(Self { place, at, zoom })
    }
}

/// What a person sees of the canvas, who may be somewhere else.
#[derive(Clone, Debug)]
pub struct Window {
    place: Place,
    cam: Camera,
    size: P,
    scale: f64,
}

impl Window {
    pub fn put(&self, out: &mut Vec<u8>) {
        crate::merge::put_place(out, &self.place);
        let (cam, size) = (&self.cam, self.size);
        for v in [
            cam.center[0],
            cam.center[1],
            cam.zoom,
            size[0],
            size[1],
            self.scale,
        ] {
            out.extend(v.to_le_bytes());
        }
    }

    pub fn read(r: &mut crate::merge::Reader) -> anyhow::Result<Self> {
        let (place, cam) = (r.place()?, r.camera()?);
        let (size, scale) = ([r.f64()?, r.f64()?], r.f64()?);
        let fits = size.iter().all(|v| (50.0..20_000.0).contains(v));
        anyhow::ensure!(
            fits && (0.5..8.0).contains(&scale),
            "no window is like that"
        );
        Ok(Self {
            place,
            cam,
            size,
            scale,
        })
    }

    /// In points.
    pub fn points(&self) -> P {
        self.size.map(|v| v / self.scale)
    }
}

/// Of a small drawing that is put down, in points, and the thickest line in which one can still see what it is.
pub const SIDE: f64 = 56.0;
const THICK: f64 = 2.8;
/// The words would be a little smaller beside that, but one has to read them.
pub const LETTERS: f64 = 12.0;
/// To the lower right of each line there is a light shadow: so far away, as parts of the side, so much wider than the line, and
/// its color, which one can see through.
pub const SHADOW: f64 = 0.04;
const SHADOW_WIDE: f64 = 1.15;
pub const SHADOW_COLOR: [u8; 4] = [104, 112, 134, 72];
/// What has to stay free around something, in points.
const AROUND: f64 = 10.0;

/// A small drawing with words that somebody else puts on the canvas.
pub struct Small<'a> {
    pub lines: &'a [Vec<P>],
    pub words: &'a str,
    /// Its upper left corner, in pixels.
    pub corner: P,
    /// Of the drawing, and where the lines of the words are broken, in points.
    pub side: f64,
    pub wrap: f64,
    /// The words are to its right, and not below its middle.
    pub right: bool,
    /// How high its letters are, in points.
    pub letters: f64,
}

/// Everything in the groups that one of these belongs to, but nothing that is locked. An arrow and the word beside it are not
/// meant as one thing, and what an arrow points at is alone in its group.
pub(super) fn whole_groups_of(hit: &[Drawn], r: &mut TileRenderer) -> Vec<Drawn> {
    let groups = groups_of(hit.iter());
    if groups.is_empty() {
        return Vec::new();
    }
    let mut all = r.document();
    all.retain(|d| {
        let e = d.stroke().extra();
        groups.contains(&e.group) && !e.locked
    });
    let mut of: HashMap<Id, (usize, bool, bool)> = HashMap::new();
    for d in &all {
        let e = d.stroke().extra();
        let one = of.entry(e.group).or_default();
        one.0 += 1;
        one.1 |= e.arrow.is_some();
        one.2 |= e.arrow.is_none() && e.text.is_none();
    }
    all.retain(|d| {
        let (count, arrow, line) = of[&d.stroke().extra().group];
        count > 1 && (line || !arrow)
    });
    all
}

/// One line in two, in the middle of its longest part, where nobody sees it.
fn halves(l: &[P]) -> Option<[Vec<P>; 2]> {
    let long = |i: &usize| (l[i + 1][0] - l[*i][0]).hypot(l[i + 1][1] - l[*i][1]);
    let i = (0..l.len().checked_sub(1)?).max_by(|a, b| long(a).total_cmp(&long(b)))?;
    let middle = [0, 1].map(|k| (l[i][k] + l[i + 1][k]) / 2.0);
    let first = l[..=i].iter().copied().chain([middle]);
    let second = [middle].into_iter().chain(l[i + 1..].iter().copied());
    Some([first.collect(), second.collect()])
}

impl Board {
    pub fn window(&self, r: &TileRenderer) -> Window {
        Window {
            place: r.place().clone(),
            cam: self.cam,
            size: self.size,
            scale: self.scale,
        }
    }

    /// Does something as if the window here were that of somebody else. None: this one.
    pub fn seen_from<T>(
        &mut self,
        w: Option<&Window>,
        r: &mut TileRenderer,
        does: impl FnOnce(&mut Self, &mut TileRenderer) -> T,
    ) -> T {
        let own = (self.cam, self.size, self.scale);
        if let Some(w) = w {
            let map = w.place.to(r.place());
            let cam = Camera {
                center: map.at(w.cam.center),
                zoom: w.cam.zoom / map.scale,
            };
            // From very far away nobody can say where that is.
            if cam.zoom.is_normal() && cam.center.iter().all(|v| v.is_finite()) {
                (self.cam, self.size, self.scale) = (cam, w.size, w.scale);
            }
        }
        let out = does(self, r);
        (self.cam, self.size, self.scale) = own;
        out
    }

    /// Whether this belongs to a group of several lines, as a small drawing does. The hand moves that as a whole, or it would
    /// be out of shape by mistake. A box with words in it is only one line, and so is what an arrow points at.
    pub(super) fn is_figure(&self, d: &Drawn, r: &mut TileRenderer) -> bool {
        let e = d.stroke().extra();
        if e.group.is_none() || e.arrow.is_some() {
            return false;
        }
        let (group, key) = (e.group, d.key);
        let other = |(k, s): &(u64, &Stroke)| {
            let e = s.extra();
            *k != key
                && e.group == group
                && e.text.is_none()
                && e.arrow.is_none()
                && e.image.is_none()
        };
        // The others are nearly always close to it.
        if let Some([a, b, c, d]) = r.bounds(&[key]) {
            let far = (c - a).max(d - b) + SIDE * self.pt();
            let near = [a - far, b - far, c + far, d + far];
            if r.look(&near).iter().any(other) {
                return true;
            }
        }
        // To go through all of them is only needed once for each change.
        let (changes, of, was) = self.figure.get();
        if (changes, of) == (self.changes, group) {
            return was;
        }
        let is = r.look(&[-1e12, -1e12, 1e12, 1e12]).iter().any(other);
        self.figure.set((self.changes, group, is));
        is
    }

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

    /// Puts a small drawing on the canvas as if the person had made it: in the color and the width of the pen. `lines` are
    /// in a field with sides of `field`, and `middle` is where it goes, in pixels. It is one step for undoing, and it is
    /// chosen, so that it can be moved at once.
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
        let color = self.settings.pens[Nib::Pen.pen()].color;
        let piece = Small {
            lines,
            words,
            corner: middle.map(|v| v - SIDE / 2.0 * self.scale),
            side: SIDE,
            wrap: 14.0 * LETTERS,
            right: false,
            letters: LETTERS,
        };
        let keys = self.put_pieces(&[piece], field, color, r)?;
        self.select.set(keys, r);
        Ok(())
    }

    /// Puts what somebody else has drawn on the canvas, in one step for undoing. Each piece is a group. The tool in use and
    /// what is chosen stay as they are, because the person may be in the middle of something. The keys of what is new.
    pub fn put_pieces(
        &mut self,
        pieces: &[Small],
        field: f64,
        color: [u8; 4],
        r: &mut TileRenderer,
    ) -> anyhow::Result<Vec<u64>> {
        self.show_active(r);
        let after = self.strokes_of(pieces, field, color, r);
        if after.is_empty() {
            return Ok(Vec::new());
        }
        let keys = keys_of(&after);
        let mut step = Step::default();
        self.put(&mut step, Vec::new(), after, r)?;
        self.note(step, r);
        // Nobody has pressed anything, and still there is something to undo now.
        self.refresh();
        Ok(keys)
    }

    /// The strokes of all that, on top of everything in the layer in use. They are not there yet.
    pub(super) fn strokes_of(
        &mut self,
        pieces: &[Small],
        field: f64,
        color: [u8; 4],
        r: &mut TileRenderer,
    ) -> Vec<Drawn> {
        let place = r.place().clone();
        let pt = self.scale / self.cam.zoom;
        let pen = self.settings.pens[Nib::Pen.pen()];
        let width = WIDTHS_PT[pen.width.min(WIDTHS_PT.len() - 1)].min(THICK);
        let layer = self.doc.active;
        let mut after = Vec::new();
        for p in pieces {
            let group = self.doc.new_id();
            let corner = self.world(p.corner);
            let side = p.side * pt;
            // The hand would bend a single line, see `is_figure`.
            let halves = match p.lines {
                [l] => halves(l),
                _ => None,
            };
            let lines = halves.as_ref().map_or(p.lines, |h| &h[..]);
            // All shadows are below all lines.
            let shaded = p.lines.iter().map(|l| (l, true));
            for (l, shadow) in shaded.chain(lines.iter().map(|l| (l, false))) {
                let (off, wide, color) = if shadow {
                    (SHADOW * side, SHADOW_WIDE, SHADOW_COLOR)
                } else {
                    (0.0, 1.0, color)
                };
                let mut s = Stroke {
                    points: Vec::new(),
                    // As thick as it looks in a larger one.
                    width: (width * (p.side / SIDE).min(1.0) * pt * wide) as f32,
                    color,
                    pressure: Vec::new(),
                    curve: true,
                    handles: Vec::new(),
                    id: self.doc.new_id(),
                    extra: None,
                };
                let at = |p: &P| [0, 1].map(|i| corner[i] + p[i] / field * side + off);
                shapes::put(&Shape::Lines(l.iter().map(at).collect()), &mut s);
                s.tidy();
                s.set_extra(|e| (e.layer, e.group) = (layer, group));
                after.push(Drawn::new(place.clone(), s));
            }
            if p.words.is_empty() {
                continue;
            }
            let em = p.letters * pt;
            let wrap = p.wrap / p.letters;
            let drawn = !p.lines.is_empty();
            let size = crate::font::Layout::new(p.words, wrap).size;
            let high = size[1] * em + 0.82 * em;
            let from = match (p.right, drawn) {
                (_, false) => corner,
                (true, _) => [corner[0] + side + 8.0 * pt, corner[1] + (side - high) / 2.0],
                // Below its middle, as on the shelf.
                (false, _) => [
                    corner[0] + (side - size[0] * em) / 2.0,
                    corner[1] + side + em * 0.6,
                ],
            };
            let at = [from[0], from[1] + 0.82 * em];
            let text = self.letters((self.doc.me, group), &place, (at, em, wrap), p.words, color);
            after.extend(text.iter().map(|d| with(d, |e| e.layer = layer)));
        }
        // On top of everything in its layer, as if it had just been drawn.
        let keys = r.keys_at_end(after.len(), self.doc.rank(layer), true);
        let after = after.into_iter().zip(keys);
        after.map(|(d, k)| d.with_key(k)).collect()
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
        // Each line has a shadow, which is below all of them.
        let shadow = |d: &&&Drawn| d.stroke().color == SHADOW_COLOR;
        assert_eq!(new.iter().take_while(|d| shadow(&d)).count(), CROSS.len());
        let own = new.iter().skip(CROSS.len());
        assert!(own.clone().all(|d| d.stroke().color == pen.color));
        let keys = keys_of(&new[CROSS.len()..][..2]);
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
    fn a_drawing_with_a_shadow_has_one_color_and_the_shadow_keeps_its_own() {
        let (mut b, mut r) = board();
        let middle = [300.0, 300.0];
        b.put_beside(&cross(), 100.0, "Zelt", middle, &mut r)
            .unwrap();
        b.refresh();
        assert!(b.look.chosen && b.look.current().is_some());
        let shadows = |r: &mut TileRenderer| {
            let all = r.document();
            let all = all.iter().filter(|d| d.stroke().color == SHADOW_COLOR);
            all.count()
        };
        assert_eq!(shadows(&mut r), cross().len());
        // Whatever the wheel gives is the color of all of it, so the wheel stays where it is.
        for c in [[200, 40, 60, 255], [20, 160, 90, 255]] {
            let ink = Input::Ink(u32::from_be_bytes(c));
            b.handle(Instant::now(), ink, &mut r).unwrap();
            assert_eq!(b.look.current(), Some(c));
            assert_eq!(shadows(&mut r), cross().len());
        }
        b.handle(Instant::now(), Input::Color(1), &mut r).unwrap();
        assert_eq!(b.look.current(), Some(b.look.palette()[1]));
    }

    #[test]
    fn what_somebody_else_puts_there_does_not_disturb() {
        let (mut b, mut r) = board();
        draw(
            &mut b,
            &mut r,
            &[[100.0, 100.0], [300.0, 120.0], [400.0, 300.0]],
        );
        let before = r.document().len();
        let lines = cross();
        let piece = |x: f64, right: bool| Small {
            lines: &lines,
            words: "Zelt leihen",
            corner: [x, 300.0],
            side: 40.0,
            wrap: 100.0,
            right,
            letters: LETTERS,
        };
        let pink = [236, 44, 124, 255];
        let all = [piece(100.0, false), piece(400.0, true)];
        let keys = b.put_pieces(&all, 100.0, pink, &mut r).unwrap();
        // The brush is still in the hand, and nothing is chosen.
        assert!(b.look.tool == Tool::Brush && b.chosen(&r).is_empty() && b.look.can_undo);
        let new: Vec<Drawn> = keys.iter().map(|k| r.drawn(*k).unwrap()).collect();
        assert_eq!(r.document().len(), before + new.len());
        let shadow = |d: &&Drawn| d.stroke().color == SHADOW_COLOR;
        assert_eq!(new.iter().filter(shadow).count(), 2 * lines.len());
        assert!(
            new.iter()
                .filter(|d| !shadow(d))
                .all(|d| d.stroke().color == pink)
        );
        assert_eq!(groups_of(new.iter()).len(), 2);
        // The words are below the first drawing, and to the right of the second.
        let edges = |right: bool, text: bool| {
            let n = groups_of(new[..1].iter());
            let keys: Vec<u64> = new
                .iter()
                .filter(|d| n.contains(&d.stroke().extra().group) != right)
                .filter(|d| d.stroke().extra().text.is_some() == text)
                .map(|d| d.key)
                .collect();
            r.bounds(&keys).unwrap()
        };
        assert!(edges(false, true)[1] > edges(false, false)[3]);
        assert!(edges(true, true)[0] > edges(true, false)[2]);
        // Whether they are wider than the drawing or not, both have the same middle.
        for words in ["Zelt", "Lichterkette mit Lampions"] {
            let one = Small {
                words,
                wrap: 400.0,
                ..piece(100.0, false)
            };
            let new = b.strokes_of(&[one], 100.0, pink, &mut r);
            let text = new
                .iter()
                .find_map(|d| d.stroke().extra().text.as_ref())
                .unwrap();
            let em = f64::from(text.em[0]);
            let wide = crate::font::Layout::new(words, 0.0).size[0] * em;
            let [x, _] = b.world([100.0 + 20.0 * b.scale, 0.0]);
            let middle = f64::from(text.at[0]) + wide / 2.0;
            assert!((middle - x).abs() < 0.01 * em, "{words}: {middle} {x}");
        }
        // All of it is one step.
        let me = b.doc.me;
        assert!(b.undo(me, &mut r).unwrap());
        assert_eq!(r.document().len(), before);
        assert!(b.put_pieces(&[], 100.0, pink, &mut r).unwrap().is_empty());
    }

    #[test]
    fn somebody_else_sees_something_else() {
        let (mut b, mut r) = board();
        let here = b.window(&r);
        let mut m = Vec::new();
        Window {
            cam: Camera {
                center: [5000.0, -300.0],
                zoom: 0.5,
            },
            size: [390.0, 700.0],
            scale: 1.0,
            ..here.clone()
        }
        .put(&mut m);
        let there = Window::read(&mut crate::merge::Reader(&m)).unwrap();
        assert_eq!(
            (there.points(), here.points()),
            ([390.0, 700.0], [400.0, 300.0])
        );
        let spot = b.seen_from(Some(&there), &mut r, |b, r| b.beside([195.0, 350.0], r));
        assert_eq!((spot.at, spot.zoom), ([5000.0, -300.0], 0.5));
        assert_eq!(
            (b.cam.center, b.size, b.scale),
            ([100.0, 50.0], [800.0, 600.0], 2.0)
        );
        let mut m = Vec::new();
        spot.put(&mut m);
        let back = Beside::read(&mut crate::merge::Reader(&m)).unwrap();
        assert_eq!((back.at, back.zoom), (spot.at, spot.zoom));
        // Whatever comes is read or refused.
        for n in 0..m.len() {
            assert!(Beside::read(&mut crate::merge::Reader(&m[..n])).is_err());
        }
        m.iter_mut().rev().take(8).for_each(|b| *b = 255);
        assert!(Beside::read(&mut crate::merge::Reader(&m)).is_err());
    }

    #[test]
    fn the_hand_does_not_bend_a_small_drawing() {
        let (mut b, mut r) = board();
        let wave = vec![vec![[0.0, 50.0], [50.0, 20.0], [100.0, 50.0]]];
        let shape = |b: &Board, r: &TileRenderer, keys: &[u64]| -> Vec<P> {
            let all: Vec<Drawn> = keys.iter().map(|k| r.drawn(*k).unwrap()).collect();
            let all = all.iter().flat_map(|d| d.stroke().points.clone());
            all.map(|p| b.pixel(p.map(f64::from)).map(f64::round))
                .collect()
        };
        for lines in [cross(), wave] {
            let small = Small {
                lines: &lines,
                words: "",
                corner: [200.0, 200.0],
                side: SIDE,
                wrap: 100.0,
                right: false,
                letters: LETTERS,
            };
            let keys = b
                .put_pieces(&[small], 100.0, [9, 9, 9, 255], &mut r)
                .unwrap();
            assert!(keys.len() > 1);
            let was = shape(&b, &r, &keys);
            // At the end of a line, where the hand would bend it.
            let from = was[0];
            b.handle(Instant::now(), Input::Use(Tool::Hand), &mut r)
                .unwrap();
            for e in [
                Input::Move(from),
                Input::Primary(true),
                Input::Move([from[0] + 20.0, from[1] + 10.0]),
                Input::Move([from[0] + 40.0, from[1] + 30.0]),
                Input::Primary(false),
            ] {
                b.handle(Instant::now(), e, &mut r).unwrap();
            }
            let moved: Vec<P> = was.iter().map(|p| [p[0] + 40.0, p[1] + 30.0]).collect();
            assert_eq!(shape(&b, &r, &keys), moved);
            let me = b.doc.me;
            assert!(b.undo(me, &mut r).unwrap() && b.undo(me, &mut r).unwrap());
        }
    }

    #[test]
    fn the_eraser_takes_a_small_drawing_as_a_whole() {
        for parts in [false, true] {
            let (mut b, mut r) = board();
            b.handle(Instant::now(), Input::Parts(parts), &mut r)
                .unwrap();
            draw(
                &mut b,
                &mut r,
                &[[600.0, 400.0], [650.0, 420.0], [700.0, 400.0]],
            );
            let lines = cross();
            let piece = |x: f64| Small {
                lines: &lines,
                words: "Zelt",
                corner: [x, 200.0],
                side: SIDE,
                wrap: 100.0,
                right: false,
                letters: LETTERS,
            };
            let all = [piece(100.0), piece(400.0)];
            let keys = b.put_pieces(&all, 100.0, [9, 9, 9, 255], &mut r).unwrap();
            let n = r.document().len();
            let swipe = |b: &mut Board, r: &mut TileRenderer, from: P, to: P| {
                for e in [
                    Input::Use(Tool::Eraser),
                    Input::Move(from),
                    Input::Primary(true),
                    Input::Move(to),
                    Input::Primary(false),
                ] {
                    b.handle(Instant::now(), e, r).unwrap();
                }
            };
            // Over one end of a line. Its other line and the words go as well, and nothing else does.
            swipe(&mut b, &mut r, [96.0, 196.0], [108.0, 208.0]);
            assert_eq!(r.document().len(), n - keys.len() / 2, "parts: {parts}");
            let me = b.doc.me;
            assert!(b.undo(me, &mut r).unwrap());
            assert_eq!(r.document().len(), n);
            // What is drawn by hand is in no group, so only a part of it goes if one wants that.
            swipe(&mut b, &mut r, [650.0, 380.0], [650.0, 460.0]);
            assert_eq!(r.document().len(), if parts { n + 1 } else { n - 1 });
        }
    }

    #[test]
    fn a_box_with_words_is_no_figure() {
        let (mut b, mut r) = board();
        let group = b.doc.new_id();
        let add = |b: &mut Board, r: &mut TileRenderer, x: f64, arrow: bool| -> Drawn {
            let id = b.doc.new_id();
            let mut s = Stroke {
                points: Vec::new(),
                width: 2.0,
                color: [9, 9, 9, 255],
                pressure: Vec::new(),
                curve: true,
                handles: Vec::new(),
                id,
                extra: None,
            };
            shapes::put(&Shape::Lines(vec![[x, 0.0], [x + 40.0, 30.0]]), &mut s);
            s.set_extra(|e| {
                e.group = group;
                e.arrow = arrow.then(Default::default);
            });
            let key = r.keys_at_end(1, 0, true)[0];
            let d = Drawn::new(r.place().clone(), s).with_key(key);
            let mut step = Step::default();
            b.put(&mut step, Vec::new(), vec![d.clone()], r).unwrap();
            b.note(step, r);
            d
        };
        let d = add(&mut b, &mut r, 0.0, false);
        assert!(!b.is_figure(&d, &mut r));
        let text = b.letters(
            (b.doc.me, group),
            &r.place().clone(),
            ([5.0, 20.0], 10.0, 0.0),
            "Garten",
            [9, 9, 9, 255],
        );
        let keys = r.keys_at_end(text.len(), 0, true);
        let text: Vec<Drawn> = text
            .into_iter()
            .zip(keys)
            .map(|(d, k)| d.with_key(k))
            .collect();
        let mut step = Step::default();
        b.put(&mut step, Vec::new(), text, &mut r).unwrap();
        b.note(step, &mut r);
        let arrow = add(&mut b, &mut r, 60.0, true);
        assert!(!b.is_figure(&d, &mut r) && !b.is_figure(&arrow, &mut r));
        // Another line makes it one, also far away, and undoing that takes it back.
        let far = add(&mut b, &mut r, 90_000.0, false);
        assert!(b.is_figure(&d, &mut r) && b.is_figure(&far, &mut r));
        let me = b.doc.me;
        assert!(b.undo(me, &mut r).unwrap());
        assert!(!b.is_figure(&d, &mut r));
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

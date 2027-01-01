//! Bends texts: with the hand at their corners and edges, or into a form with one press. The letters follow, and it stays
//! a text: it can be found, and whoever types in it again types in its form.

use super::writing::Block;
use super::*;
pub use crate::bent::Shape;
use crate::bent::{self, Knob};
use crate::{body, icons};
use backend_capsule::Moving;
use bench_core::{Form as TextForm, Text};

/// The edge of a text is held from a little farther away than its dots, but only from outside.
const INSIDE_PT: f64 = 3.0;
/// So far from it, a text shows no longer where it can be held.
const LEAVE_PT: f64 = 26.0;

/// Dots on a line leave so much of the letters free.
const APART_PT: f64 = 48.0;

/// All that a press makes of a text: a key, a name and a sign for the button.
pub const FORMS: [(&str, &str, &rune::Icon, Shape); 7] = [
    ("straight", "Straight text", &icons::STRAIGHT, Shape::Plain),
    ("free", "Bend it by its dots", &icons::FREE, Shape::Free),
    ("arc", "Text on an arc", &icons::ARC, Shape::Arc),
    ("wave", "Text on a wave", &icons::WAVE, Shape::Wave),
    ("circle", "Text in a circle", &icons::CIRCLE, Shape::Circle),
    ("spiral", "Text in a spiral", &icons::SPIRAL, Shape::Spiral),
    ("along", "Text along the line", &icons::ALONG, Shape::Along),
];

/// The text that the hand is at, and that shows where it can be bent.
pub(super) struct Framed {
    key: u64,
    text: Text,
    place: Place,
    block: Block,
    /// It shows that also before the hand has been there.
    waits: bool,
}

/// A text that is being bent. It is opened as if somebody typed in it.
pub(super) struct Bending {
    knob: Knob,
    /// The same one since it was pulled.
    now: Knob,
    /// Where it was taken, in heights of its letters.
    from: P,
    form: TextForm,
    /// Where the pointer is, if it has moved.
    to: Option<P>,
    /// Its letters as they are drawn until it is let go. The real ones are only hidden, because to change thousands of
    /// strokes in every frame takes longer than a frame. None: it has pictures in it, which cannot be drawn like that.
    flat: Option<bent::Flat>,
    /// What they have instead of one color for all.
    colors: Option<Vec<[u8; 4]>>,
    shown: Vec<Lines>,
}

impl Bending {
    /// Its real letters wait until it is let go.
    pub(super) fn is_apart(&self) -> bool {
        self.flat.is_some()
    }

    pub(super) fn has_moved(&self) -> bool {
        self.to.is_some()
    }

    fn show(&mut self, block: &Block, view: [f64; 4], pt: f64) {
        /// Smaller letters are not seen as such, and a spiral has very many of them.
        const LEAST_PT: f64 = 0.6;
        /// So many steps there are from one width to twice that.
        const STEPS: f64 = 6.0;
        let Some(flat) = &self.flat else { return };
        let form = form_of(block);
        let layout = &block.layout;
        let bent = bent::Bent::new(&form, layout.size, layout.back);
        let em = block.em[0].hypot(block.em[1]);
        let all = flat.bent(&bent, LEAST_PT * pt / em);
        let (at, along) = (block.at, block.em);
        let mut widths: HashMap<(i32, [u8; 4]), Vec<Vec<P>>> = HashMap::new();
        for (i, mut points, thick) in all {
            let mut edge = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
            for p in &mut points {
                let [x, y] = *p;
                *p = [
                    at[0] + along[0] * x - along[1] * y,
                    at[1] + along[1] * x + along[0] * y,
                ];
                edge = [
                    edge[0].min(p[0]),
                    edge[1].min(p[1]),
                    edge[2].max(p[0]),
                    edge[3].max(p[1]),
                ];
            }
            let room = em * 0.1;
            let seen = edge[0] < view[2] + room
                && edge[2] > view[0] - room
                && edge[1] < view[3] + room
                && edge[3] > view[1] - room;
            if seen {
                let wide = (thick.max(1e-9).log2() * STEPS).round() as i32;
                let color = self.colors.as_ref().and_then(|c| c.get(i));
                let color = *color.unwrap_or(&block.color);
                widths.entry((wide, color)).or_default().push(points);
            }
        }
        let one = |((wide, color), runs)| Lines {
            runs,
            width: em * (f64::from(wide) / STEPS).exp2(),
            color,
        };
        self.shown = widths.into_iter().map(one).collect();
    }
}

impl Framed {
    /// Its form, also if it has none yet.
    fn form(&self) -> TextForm {
        form_of(&self.block)
    }

    /// What is held at a place of the canvas.
    fn knob(&self, p: P, pt: f64, reach: f64) -> Option<Knob> {
        let (b, form) = (&self.block, self.form());
        let all = knobs_of(b, pt);
        let (at, pt) = (b.taken(p), pt / b.em[0].hypot(b.em[1]));
        let far = |q: P| (q[0] - at[0]).hypot(q[1] - at[1]);
        let near = all.iter().map(|(k, q)| (*k, far(*q)));
        let near = near.min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((k, _)) = near.filter(|n| n.1 < 1.3 * reach * pt) {
            return Some(k);
        }
        let most = if inside(&b.edge(), p) {
            INSIDE_PT
        } else {
            reach
        };
        let edge = bent::near_edge(&form, at).filter(|e| e.1 < most * pt);
        edge.map(|e| Knob::Edge(e.0))
    }

    fn is_near(&self, p: P, pt: f64) -> bool {
        let edge = self.block.edge();
        inside(&edge, p) || away(&edge, p) < LEAVE_PT * pt || self.knob(p, pt, HOLD_PT).is_some()
    }

    fn lines(&self, now: Option<Knob>, pt: f64) -> Vec<Lines> {
        lines_of(&self.block, now, pt)
    }
}

/// The dots that are shown, in heights of the letters. In the middle of a short edge, one would lie on the letters.
fn knobs_of(b: &Block, pt: f64) -> Vec<(Knob, P)> {
    const SHORT_PT: f64 = 48.0;
    let apart = APART_PT * pt / b.em[0].hypot(b.em[1]);
    let mut all = bent::knobs(&form_of(b), b.layout.size, b.layout.back, apart);
    let corners: Vec<P> = all
        .iter()
        .filter(|k| matches!(k.0, Knob::Corner(_)))
        .map(|k| b.put(k.1))
        .collect();
    all.retain(|(k, _)| match k {
        Knob::Side(i) => {
            let (a, b) = (corners[*i], corners[(i + 1) % 4]);
            (a[0] - b[0]).hypot(a[1] - b[1]) > SHORT_PT * pt
        }
        _ => true,
    });
    all
}

fn form_of(b: &Block) -> TextForm {
    b.form.as_deref().cloned().unwrap_or_else(|| {
        let plain = bent::plain(b.layout.size);
        TextForm::Block(plain.map(|p| p.map(|v| v as f32)))
    })
}

fn lines_of(b: &Block, now: Option<Knob>, pt: f64) -> Vec<Lines> {
    let mut all = knobs_of(b, pt);
    let mut held = now.and_then(|n| all.iter().position(|k| k.0 == n));
    if let (None, Some(Knob::On(x, apart))) = (held, now) {
        // The dots are even again when it is let go. Until then, the nearest one is at the pointer.
        let far = |k: &Knob| match k {
            Knob::On(y, _) => (x - y).abs(),
            _ => f64::MAX,
        };
        let near = (0..all.len()).min_by(|i, k| far(&all[*i].0).total_cmp(&far(&all[*k].0)));
        if let (Some(i), Some(by)) = (near, b.bent()) {
            all[i] = (Knob::On(x, apart), by.at([x, 0.0]));
            held = near;
        }
    }
    let dots: Vec<P> = all.iter().map(|k| b.put(k.1)).collect();
    // The edge of what goes along a line would only be in the way.
    let edge = match b.form.as_deref() {
        None | Some(TextForm::Block(_)) => b.edge(),
        _ => Vec::new(),
    };
    select::bends(&edge, &dots, held, pt)
}

/// A line so far above another one.
pub(super) fn beside(line: &[P], by: f64) -> Vec<P> {
    let n = line.len();
    let one = |i: usize| {
        let (a, b) = (line[i.saturating_sub(1)], line[(i + 1).min(n - 1)]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let long = d[0].hypot(d[1]).max(f64::MIN_POSITIVE);
        [line[i][0] + d[1] / long * by, line[i][1] - d[0] / long * by]
    };
    (0..n).map(one).collect()
}

fn inside(edge: &[P], p: P) -> bool {
    let next = edge.iter().cycle().skip(1);
    let cuts = |(a, b): &(&P, &P)| {
        (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
    };
    edge.iter().zip(next).filter(cuts).count() % 2 == 1
}

fn away(edge: &[P], p: P) -> f64 {
    let next = edge.iter().cycle().skip(1);
    let far = |(a, b): (&P, &P)| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let long = (d[0] * d[0] + d[1] * d[1]).max(f64::MIN_POSITIVE);
        let t = ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / long;
        let t = t.clamp(0.0, 1.0);
        (a[0] + d[0] * t - p[0]).hypot(a[1] + d[1] * t - p[1])
    };
    edge.iter().zip(next).map(far).fold(f64::MAX, f64::min)
}

/// The letters of spirals are at many depths, and no number is exact enough to turn all of them around one point, or to make
/// them larger. So they are laid out again around their middle. `depth`: where somebody looks at them from.
pub(super) fn exact(all: &mut [Drawn], depth: i32) {
    let mut groups: HashMap<Id, Vec<usize>> = HashMap::new();
    for (i, d) in all.iter().enumerate() {
        let e = d.stroke().extra();
        let form = e.text.as_ref().and_then(|t| t.form.as_deref());
        if matches!(form, Some(TextForm::Spiral(_))) {
            groups.entry(e.group).or_default().push(i);
        }
    }
    for mut own in groups.into_values() {
        // In the order of the letters.
        own.sort_by_key(|&i| all[i].key);
        let near = own
            .iter()
            .min_by_key(|&&i| (all[i].place.depth - depth).abs());
        let d = all[*near.expect("there is one")].clone();
        let Some(t) = d.stroke().extra().text.clone() else {
            continue;
        };
        let b = Block::of(&t, d.stroke().color);
        let new = b.strokes(&d.place, Id::NONE, Id::NONE);
        if new.len() != own.len() {
            // Somebody has erased some of it.
            continue;
        }
        let said = b.said(&d.place, HashSet::new());
        for (&i, (stroke, place)) in own.iter().zip(new) {
            let old = &all[i];
            let changed = old.changed(|s| {
                (s.points, s.handles) = (stroke.points, stroke.handles);
                s.width = stroke.width;
                s.set_extra(|e| e.text = Some(said.of(&place)));
            });
            all[i] = Drawn::new(place, Stroke::clone(changed.stroke())).with_key(old.key);
        }
    }
}

/// Strokes after a motion, seen from a depth.
pub(super) fn moved(all: Moving, depth: i32) -> Vec<Drawn> {
    let m = all.motion;
    let mut all = all.done();
    if m.rotation != 0.0 || m.scale != 1.0 {
        exact(&mut all, depth);
    }
    all
}

impl Board {
    /// What was chosen after a motion.
    pub(super) fn after_motion(
        &mut self,
        keys: &[u64],
        m: &Motion,
        r: &mut TileRenderer,
    ) -> Vec<Drawn> {
        let made = self.settled(keys.len());
        made.unwrap_or_else(|| moved(r.moving(keys, m), r.place().depth))
    }

    /// A text that is nothing but a text: no card, no word on an arrow, and not in one group with something else.
    fn can_be_bent(&self, d: &Drawn, r: &mut TileRenderer) -> bool {
        let e = d.stroke().extra();
        let Some(t) = e.text.as_ref().filter(|_| e.group.is_some() && !e.locked) else {
            return false;
        };
        let all = self.of_group(e.group, r);
        let own = |(d, _): &(Drawn, _)| {
            let e = d.stroke().extra();
            e.text.as_ref() == Some(t) && e.card.is_none() && !e.locked
        };
        all.iter().all(own) && !self.is_question(e.group)
    }

    /// The text that is there as the hand sees it.
    fn framed(&self, d: &Drawn, r: &TileRenderer) -> Option<Framed> {
        let t = d.stroke().extra().text.clone()?;
        let mut block = Block::of(&t, d.stroke().color);
        let map = d.place.to(r.place());
        block.at = map.at(block.at);
        block.em = block.em.map(|v| v * map.scale);
        Some(Framed {
            key: d.key,
            text: t,
            place: r.place().clone(),
            block,
            waits: false,
        })
    }

    /// So many points from a dot, it is taken. A finger covers what it points at.
    fn reach(&self) -> f64 {
        if self.steady > STILL_PT {
            2.0 * HOLD_PT
        } else {
            HOLD_PT
        }
    }

    /// Finds the text that the hand is at.
    pub(super) fn look_for_bends(&mut self, r: &mut TileRenderer) {
        if self.look.tool != Tool::Hand || self.select.also == Also::Add {
            self.framed = None;
            return;
        }
        if self.drawing() || self.panning {
            return;
        }
        let (p, pt) = (self.world(self.pointer), self.pt());
        if let Some(f) = self.framed.take() {
            let now = r.drawn(f.key);
            let now = now.filter(|d| d.stroke().extra().text.as_ref() == Some(&f.text));
            let f = match now {
                // It may have been turned, moved, or seen from elsewhere.
                Some(d) if f.place != *r.place() => {
                    let waits = f.waits;
                    self.framed(&d, r).map(|f| Framed { waits, ..f })
                }
                Some(_) => Some(f),
                None => None,
            };
            self.framed = f.and_then(|mut f| {
                let near = f.is_near(p, pt);
                f.waits &= !near;
                (near || f.waits).then_some(f)
            });
        }
        if self.framed.as_ref().is_none_or(|f| f.waits)
            && let Some((d, ..)) = self.found(r)
            && d.stroke().extra().text.is_some()
            && self.can_be_bent(&d, r)
        {
            // Too small to be held anywhere.
            let f = self.framed(&d, r);
            let high = |f: &Framed| f.block.em[0].hypot(f.block.em[1]) > 6.0 * pt;
            self.framed = f.filter(high).or(self.framed.take());
        }
    }

    /// Takes the hand, and shows where this text can be held.
    fn offer_bends(&mut self, id: Id, r: &mut TileRenderer) -> anyhow::Result<()> {
        self.use_tool(Tool::Hand, r)?;
        let d = self.find_shown(id, r).filter(|d| self.can_be_bent(d, r));
        let f = d.and_then(|d| self.framed(&d, r));
        self.framed = f.map(|f| Framed { waits: true, ..f });
        Ok(())
    }

    /// Takes a text where it can be bent. False: there is nothing like that.
    pub(super) fn take_bend(&mut self, r: &mut TileRenderer) -> bool {
        self.look_for_bends(r);
        let (p, pt) = (self.world(self.pointer), self.pt());
        let Some(f) = &self.framed else { return false };
        let Some(knob) = f.knob(p, pt, self.reach()) else {
            return false;
        };
        let (from, form) = (f.block.taken(p), f.form());
        let Some(d) = r.drawn(f.key) else {
            return false;
        };
        let Some(mut t) = self.open_apart(&d, r) else {
            return false;
        };
        self.touched.held(t.old.iter().map(Drawn::id).collect());
        let block = &t.blocks[0];
        let plain = block.layout.lines.iter().all(|l| l.emoji.is_none());
        // Letters that are seen small need fewer points.
        let seen = block.em[0].hypot(block.em[1]) / pt;
        let exact = (2.2 / seen).clamp(0.06, 0.4);
        let flat = plain.then(|| bent::Flat::new(&block.layout.lines, exact));
        if flat.is_some() {
            r.pick(&[], &keys_of(&t.old), [0.0; 2]);
        }
        let mut bending = Bending {
            knob,
            now: knob,
            from,
            form,
            to: None,
            flat,
            colors: block.colors(),
            shown: Vec::new(),
        };
        bending.show(block, self.seen_box(), pt);
        if !bending.is_apart() {
            t.takes_over();
        }
        self.typing = Some(t);
        self.bending = Some(bending);
        true
    }

    /// The pointer has moved.
    pub(super) fn pull_bend(&mut self, px: P) {
        let (to, pt) = (self.world(px), self.pt());
        let (Some(b), Some(t)) = (&mut self.bending, &self.typing) else {
            return;
        };
        let block = &t.blocks[0];
        let to = block.taken(to);
        let way = (to[0] - b.from[0]).hypot(to[1] - b.from[1]);
        if b.to.is_some() || way * block.em[0].hypot(block.em[1]) > 2.0 * pt {
            b.to = Some(to);
        }
    }

    /// Lets the letters follow. Once for each frame.
    pub(super) fn follow_bend(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        let (view, pt) = (self.seen_box(), self.pt());
        let (Some(b), Some(t)) = (&mut self.bending, &mut self.typing) else {
            return Ok(());
        };
        let Some(to) = b.to else { return Ok(()) };
        let block = &mut t.blocks[0];
        let (size, back) = (block.layout.size, block.layout.back);
        let new;
        (new, b.now) = bent::pulled(&b.form, b.knob, b.from, to, size, back);
        if block.form.as_deref() == Some(&new) {
            return Ok(());
        }
        block.form = Some(Arc::new(new));
        if b.flat.is_some() {
            b.show(block, view, pt);
            return Ok(());
        }
        self.lay(false, r)
    }

    /// What is seen of the canvas.
    pub(super) fn seen_box(&self) -> [f64; 4] {
        let (a, b) = (self.world([0.0; 2]), self.world(self.size));
        [a[0], a[1], b[0], b[1]]
    }

    /// `keep`: it stays as it is now.
    pub(super) fn end_bend(&mut self, keep: bool, r: &mut TileRenderer) -> anyhow::Result<()> {
        if keep {
            self.follow_bend(r)?;
        }
        let Some(b) = self.bending.take() else {
            return Ok(());
        };
        self.framed = None;
        let stays = !keep || b.to.is_none();
        if b.flat.is_none() {
            if let Some(t) = self.typing.as_mut().filter(|_| stays) {
                t.as_before();
            }
            return self.end_typing(r);
        }
        let Some(mut t) = self.typing.take() else {
            r.unpick();
            return Ok(());
        };
        if stays || !t.is_changed() {
            r.unpick();
            r.overlay(None);
            return Ok(());
        }
        let made = self.settled(t.old.len());
        let after = made.unwrap_or_else(|| self.anew(&mut t, r));
        let before = std::mem::take(&mut t.old);
        // To give back so much memory takes a while, too.
        std::thread::spawn(move || drop((t, b)));
        let mut step = Step::default();
        // What is on the screen stays until the new letters are ready.
        self.put(&mut step, before, after, r)?;
        r.overlay(None);
        self.pull_along(self.doc.me, &mut step, r)?;
        self.note(step, r);
        Ok(())
    }

    /// A text is being bent whose real letters wait until it is let go.
    pub(super) fn bends_apart(&self) -> bool {
        self.bending.as_ref().is_some_and(Bending::is_apart)
    }

    /// The letters of the text that is being bent.
    pub(super) fn bent_letters(&self, r: &TileRenderer) -> &[Lines] {
        let b = self.bending.as_ref().filter(|_| r.selection_shown());
        b.map_or(&[], |b| &b.shown)
    }

    /// What shows where a text can be bent, or is.
    pub(super) fn bend_lines(&self) -> Option<Vec<Lines>> {
        let pt = self.pt();
        if let (Some(b), Some(t)) = (&self.bending, &self.typing) {
            return Some(lines_of(&t.blocks[0], Some(b.now), pt));
        }
        let f = self.framed.as_ref()?;
        Some(f.lines(f.knob(self.world(self.pointer), pt, self.reach()), pt))
    }

    /// Where the text that the hand is at can be held, in pixels of the window.
    #[cfg(any(test, feature = "trial"))]
    pub fn knobs_seen(&self) -> Vec<P> {
        let Some(f) = &self.framed else {
            return Vec::new();
        };
        let b = &f.block;
        let apart = APART_PT * self.pt() / b.em[0].hypot(b.em[1]);
        let all = bent::knobs(&form_of(b), b.layout.size, b.layout.back, apart);
        all.iter().map(|k| self.pixel(b.put(k.1))).collect()
    }

    /// Gives all chosen texts a form.
    pub(super) fn shape_texts(&mut self, shape: Shape, r: &mut TileRenderer) -> anyhow::Result<()> {
        let view = self.seen_box();
        if let Some(t) = self.typing.as_mut().filter(|_| shape != Shape::Along) {
            // Whoever writes in it goes on with that.
            if t.is_card() || t.question || !t.holds_pen() {
                return Ok(());
            }
            let text = t.text.clone();
            t.blocks[0].text = text;
            t.blocks[0].bend_into(shape, None, view);
            self.lay(true, r)?;
            // Dots are for the hand. Without a word there are none yet.
            let t = self
                .typing
                .as_ref()
                .filter(|t| shape == Shape::Free && !t.is_empty());
            let first = t.and_then(|t| t.first());
            return first.map_or(Ok(()), |id| self.offer_bends(id, r));
        }
        let chosen: Vec<Drawn> = self
            .select
            .keys
            .iter()
            .filter_map(|&k| r.drawn(k))
            .collect();
        let line = self.line_for_text(&chosen, r);
        if shape == Shape::Along && line.is_none() {
            return Ok(());
        }
        let mut seen: Vec<(Id, Text)> = Vec::new();
        let (mut before, mut after) = (Vec::new(), Vec::new());
        for d in &chosen {
            let e = d.stroke().extra();
            let Some(text) = &e.text else { continue };
            if seen.iter().any(|(g, t)| *g == e.group && t == text) || !self.stands_alone(d, r) {
                continue;
            }
            seen.push((e.group, text.clone()));
            let Some(mut t) = self.open_apart(d, r) else {
                continue;
            };
            let block = &mut t.blocks[0];
            block.text = t.text.clone();
            let high = block.em[0].hypot(block.em[1]);
            let line = line.as_ref().map(|(l, half)| beside(l, half + 0.22 * high));
            block.bend_into(shape, line.as_deref(), view);
            after.extend(self.anew(&mut t, r));
            before.extend(t.old);
        }
        if before.is_empty() {
            return Ok(());
        }
        let gone: HashSet<u64> = before.iter().map(|d| d.key).collect();
        let others = chosen.iter().map(|d| d.key);
        let others = others.filter(|k| !gone.contains(k));
        let keys: Vec<u64> = others.chain(keys_of(&after)).collect();
        let first = after.first().map(Drawn::id);
        let mut step = Step::default();
        self.put(&mut step, before, after, r)?;
        self.pull_along(self.doc.me, &mut step, r)?;
        self.note(step, r);
        self.select.set(keys, r);
        match first {
            Some(id) if shape == Shape::Free => self.offer_bends(id, r),
            _ => Ok(()),
        }
    }

    /// Not in a card, and no word on an arrow.
    pub(super) fn stands_alone(&self, d: &Drawn, r: &mut TileRenderer) -> bool {
        let e = d.stroke().extra();
        if e.group.is_none() || e.locked || self.is_question(e.group) {
            return false;
        }
        let other = |(d, _): &(Drawn, _)| {
            let e = d.stroke().extra();
            e.card.is_some() || e.arrow.is_some()
        };
        !self.of_group(e.group, r).iter().any(other)
    }

    /// The one line that is chosen together with texts, as points on the canvas, and half its width.
    fn line_for_text(&self, chosen: &[Drawn], r: &TileRenderer) -> Option<(Vec<P>, f64)> {
        let mut lines = chosen.iter().filter(|d| {
            let s = d.stroke();
            s.extra().text.is_none() && s.image().is_none() && s.points.len() > 1
        });
        let (line, None) = (lines.next()?, lines.next()) else {
            return None;
        };
        line_of(line, r.place())
    }
}

/// A line for a text, as points in this world, and half its width.
fn line_of(line: &Drawn, to: &Place) -> Option<(Vec<P>, f64)> {
    let (all, half) = points_of(line, to)?;
    Some((upright(all), half))
}

/// The same as it was drawn.
pub(super) fn points_of(line: &Drawn, to: &Place) -> Option<(Vec<P>, f64)> {
    let map = line.place.to(to);
    let all = body::flat(line.stroke());
    let mut all: Vec<P> = all.into_iter().map(|p| map.at(p)).collect();
    all.dedup();
    let half = f64::from(line.stroke().width) / 2.0 * map.scale;
    (all.len() > 1).then_some((all, half))
}

/// However it was drawn, the letters do not stand on their heads.
pub(super) fn upright(mut all: Vec<P>) -> Vec<P> {
    if let (Some(a), Some(b)) = (all.first(), all.last())
        && b[0] < a[0]
        && (a[0] - b[0]) > (a[1] - b[1]).abs()
    {
        all.reverse();
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_inside_or_not() {
        let edge = [[0.0, 0.0], [4.0, 0.0], [4.0, 2.0], [0.0, 2.0]];
        assert!(inside(&edge, [1.0, 1.0]) && !inside(&edge, [5.0, 1.0]));
        assert!((away(&edge, [5.0, 1.0]) - 1.0).abs() < 1e-9);
    }
}

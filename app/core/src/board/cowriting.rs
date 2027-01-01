//! Writing in a text while somebody else does, too. What belongs together of the letters is in `script`; here it meets
//! the text on the canvas and the field in the window.
//!
//! One of the writers holds the pen: only their strokes go into the drawing. All others see the same letters, laid out
//! here, and when they end, the strokes from there take the place of theirs.

use super::writing::Typing;
use super::{Board, P};
use crate::script::{Edit, Paint, Retyped, Say, Shared, TextId};
use crate::select;
use backend_capsule::{Drawn, TileRenderer};
use bench_core::Id;
use std::collections::{HashMap, HashSet};

/// So many seconds the pen waits for pictures that belong to the text.
const PATIENCE: f64 = 4.0;

/// Where somebody else writes in the same text. Points of the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Caret {
    pub name: String,
    /// The name is shown for a while after something was written there. Later it would only hide the line above.
    pub named: bool,
    pub color: usize,
    /// Its lower and its upper end.
    pub ends: [[f32; 2]; 2],
}

/// So many seconds a name stays at a caret that does not move.
const NAMED: f64 = 3.0;

/// What waits for the others, for the window, and to be done here.
#[derive(Default)]
pub struct Cowriting {
    /// When the carets of the others moved last.
    moved: HashMap<u64, f64>,
    /// To the host, about a text by its group.
    pub mail: Vec<(Id, Say)>,
    /// What the field in the window becomes.
    pub retyped: Option<Retyped>,
    /// The pen comes here once the strokes can be changed, and since when that is so.
    pen: Option<f64>,
    /// Texts that nobody writes any more, and what they should be.
    unfinished: Vec<(Id, String)>,
}

impl Typing {
    /// The strokes of this text come from here.
    pub(super) fn holds_pen(&self) -> bool {
        let s = self.shared.as_ref();
        s.is_none_or(|s| s.is_ready() && s.pen)
    }

    /// Lets the text be what all writers have made of it. The caret stays behind its letter.
    fn follow(&mut self) -> Option<Retyped> {
        let s = self.shared.as_mut()?;
        self.text = s.text();
        self.marks = self.spots.each_ref().map(|m| s.byte_of(m.as_ref()));
        s.retype(&self.spots)
    }
}

impl Board {
    pub fn text_id(&self, group: Id) -> Option<TextId> {
        let p = self.doc.people.get(usize::from(group.who))?;
        Some((p.number, group.n))
    }

    pub fn group_of_text(&self, (number, n): TextId) -> Option<Id> {
        let at = self.doc.people.iter().position(|p| p.number == number)?;
        Some(Id { who: at as u16, n })
    }

    /// Others can hear what is written here, so what is being typed can be written together.
    pub fn write_together(&mut self) {
        // Nobody writes in a text that is bent. It only is as if it was open.
        if self.bending.is_some() {
            return;
        }
        let Some(t) = &mut self.typing else { return };
        if t.shared.is_some() || t.question || self.shared.is_none() {
            return;
        }
        let base = t.base.take().unwrap_or_else(|| t.was_text().into());
        let (shared, say) = Shared::open(&base, &t.text);
        t.shared = Some(shared);
        self.cowriting.mail.push((t.group(), say));
    }

    /// Nobody can hear it any more. Whoever writes goes on with what is there.
    pub fn write_alone(&mut self) {
        self.cowriting.mail.clear();
        self.cowriting.pen = None;
        if let Some(t) = &mut self.typing
            && let Some(s) = t.shared.take()
        {
            t.base = Some(s.base());
        }
    }

    /// The field has another text, or the caret is somewhere else in it. False: nobody else can write in this one.
    pub(super) fn write_shared(
        &mut self,
        text: &str,
        marks: [usize; 2],
        r: &mut TileRenderer,
    ) -> anyhow::Result<bool> {
        let me = self.number();
        let Some(t) = &mut self.typing else {
            return Ok(false);
        };
        let Some(s) = t.shared.as_mut().filter(|s| s.is_ready()) else {
            return Ok(false);
        };
        let letters = s.write(text, marks[1], me);
        let spots = s.spots(marks);
        let new = !letters.is_empty() || spots != t.spots;
        t.spots = spots;
        self.tell_letters(letters, new);
        self.after_letters(r)?;
        Ok(true)
    }

    /// The caret was put somewhere else on the canvas, and the field gets everything anew.
    pub(super) fn point_shared(&mut self) {
        let Some(t) = &mut self.typing else { return };
        let Some(s) = t.shared.as_mut().filter(|s| s.is_ready()) else {
            return;
        };
        s.refilled();
        t.spots = s.spots(t.marks);
        self.cowriting.retyped = None;
        self.tell_letters(Vec::new(), true);
    }

    fn tell_letters(&mut self, letters: Vec<crate::script::Letter>, new: bool) {
        let Some(t) = self.typing.as_ref().filter(|_| new) else {
            return;
        };
        let edit = Edit {
            letters,
            caret: t.spots[1].clone(),
            ..Edit::default()
        };
        self.cowriting.mail.push((t.group(), Say::Edit(edit)));
    }

    /// For what `restyle` has done.
    pub(super) fn tell_style(&mut self, color: [u8; 4], by: f64) {
        let Some(t) = self.typing.as_ref() else {
            return;
        };
        if t.shared.as_ref().is_some_and(Shared::is_ready) {
            let edit = Edit {
                style: Some((color, by as f32)),
                ..Edit::default()
            };
            self.cowriting.mail.push((t.group(), Say::Edit(edit)));
        }
    }

    /// For what `restyle` has painted.
    pub(super) fn tell_paint(&mut self, [a, b]: [usize; 2], color: [u8; 4]) {
        let Some(t) = self.typing.as_ref() else {
            return;
        };
        let Some(s) = t.shared.as_ref().filter(|s| s.is_ready()) else {
            return;
        };
        if let [Some(from), Some(to)] = s.spots([a.min(b), a.max(b)]) {
            let edit = Edit {
                paint: Some(Paint { from, to, color }),
                ..Edit::default()
            };
            self.cowriting.mail.push((t.group(), Say::Edit(edit)));
        }
    }

    fn after_letters(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        let Some(t) = &mut self.typing else {
            return Ok(());
        };
        if let Some(new) = t.follow() {
            self.cowriting.retyped = Some(new);
        }
        self.lay(true, r)
    }

    /// The host says something about a text, or somebody else who writes in it.
    pub fn hear_letters(
        &mut self,
        id: TextId,
        from: u64,
        say: &Say,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        let (me, group) = (self.number(), self.group_of_text(id));
        let Some(t) = self
            .typing
            .as_mut()
            .filter(|t| Some(t.group()) == group && t.shared.is_some())
        else {
            // It has ended here already.
            return Ok(());
        };
        let s = t.shared.as_mut().expect("just seen");
        match say {
            Say::Is(pen, all) if !s.is_ready() => {
                let letters = s.is(*pen, all.as_deref(), (&t.text, t.marks[1]), me);
                t.spots = s.spots(t.marks);
                if let Some(s) = self.shared.as_mut().filter(|_| !pen) {
                    let ids = t.before().iter().map(Drawn::id).chain(t.ids());
                    s.forget(&ids.collect());
                }
                let painted = t.new_inks();
                self.tell_letters(letters, true);
                // What was painted before anybody else could hear it.
                for (a, b, color) in painted {
                    self.tell_paint([a, b], color);
                }
                self.after_letters(r)
            }
            Say::Edit(e) if s.is_ready() => {
                s.hear(from, e);
                self.cowriting.moved.insert(from, self.now);
                if let Some((color, by)) = e.style {
                    t.restyle(color, f64::from(by));
                }
                if let Some(p) = &e.paint {
                    let s = t.shared.as_ref().expect("just seen");
                    let marks = [&p.from, &p.to].map(|p| s.byte_of(Some(p)));
                    t.text = s.text();
                    t.paint(marks, p.color);
                }
                self.after_letters(r)
            }
            Say::Ends(_) => {
                s.others.retain(|w| w.number != from);
                Ok(())
            }
            Say::Pen if s.is_ready() && !s.pen => {
                self.cowriting.pen = Some(self.now);
                self.take_pen(r)
            }
            Say::Is(..) | Say::Edit(_) | Say::Pen | Say::Open(_) => Ok(()),
        }
    }

    /// Whoever had the pen has ended. What they have left takes the place of what was only shown here, and from there
    /// it goes on.
    fn take_pen(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        let group = self.typing.as_ref().map_or(Id::NONE, Typing::group);
        // The picture of an emoji comes a little later than the letters around it.
        let lacks = self
            .shared
            .as_ref()
            .is_some_and(|s| s.merge.lacks_for(group));
        let since = self.cowriting.pen.map_or(0.0, |t| self.now - t);
        if r.gathers() || lacks && since < PATIENCE {
            return Ok(());
        }
        self.cowriting.pen = None;
        let Some(mut old) = self.put_away(r)? else {
            return Ok(());
        };
        // Without all of it, some of the strokes would be made twice.
        for _ in 0..200 {
            let waits = |s: &super::share::Shared| s.merge.waits_for(group);
            if !self.shared.as_ref().is_some_and(waits) {
                break;
            }
            self.bring_in(r)?;
        }
        if let Some(s) = &mut old.shared {
            s.pen = true;
        }
        self.typing = Some(match self.open_group(group, r) {
            Some(mut t) => {
                t.go_on_from(old);
                t
            }
            None => old.without_strokes(),
        });
        self.lay(true, r)
    }

    /// Ends what is typed as if it had never been here, and lets in what the others have made of it.
    pub(super) fn put_away(&mut self, r: &mut TileRenderer) -> anyhow::Result<Option<Typing>> {
        let Some(t) = self.typing.take() else {
            return Ok(None);
        };
        r.overlay(None);
        let now = t.as_drawn(r);
        // Not `replace`: until its picture is complete nothing of the others could come in.
        r.take_in(&super::keys_of(&now), t.before())?;
        self.changes += 1;
        // What was told of it, when nobody else could be heard, may have changed since. What all know counts.
        if let Some(s) = &mut self.shared {
            let ids: HashSet<Id> = t.before().iter().map(Drawn::id).chain(t.ids()).collect();
            s.forget(&ids);
            s.merge.look_at(t.before(), &ids);
        }
        self.bring_in(r)?;
        Ok(Some(t))
    }

    /// Opens a text or a card by its group.
    fn open_group(&self, group: Id, r: &mut TileRenderer) -> Option<Typing> {
        if let Some(t) = self.open_card(group, r) {
            return Some(t);
        }
        let keys = select::members(&HashSet::from([group]), r);
        let mut all = keys.into_iter().filter_map(|k| r.drawn(k));
        let first = all.find(|d| d.stroke().extra().text.is_some())?;
        self.open_text(&first, r)
    }

    /// See `Rooms::hear`. Only the host is asked for it, and does it when there is time.
    pub fn finish_text(&mut self, id: TextId, text: String) {
        if let Some(g) = self.group_of_text(id) {
            self.cowriting.unfinished.push((g, text));
        }
    }

    pub(super) fn finish_texts(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        if self.cowriting.pen.is_some() {
            self.take_pen(r)?;
        }
        if self.cowriting.unfinished.is_empty() || self.drawing() || r.gathers() {
            return Ok(());
        }
        let busy = self.shared.as_ref().is_some_and(|s| s.merge.is_waiting());
        if busy {
            return Ok(());
        }
        for (group, text) in std::mem::take(&mut self.cowriting.unfinished) {
            let Some(mut t) = self.open_group(group, r) else {
                continue;
            };
            t.text = text;
            self.typing = Some(t);
            self.lay(true, r)?;
            self.end_typing(r)?;
            if let Some(s) = &mut self.shared {
                s.whole.insert(group);
            }
        }
        Ok(())
    }

    fn is_named(&self, number: u64) -> bool {
        let moved = self.cowriting.moved.get(&number);
        moved.is_some_and(|t| self.now - t < NAMED)
    }

    /// A name at a caret is going to disappear.
    pub(super) fn names_carets(&self) -> bool {
        let shared = self.typing.as_ref().and_then(|t| t.shared.as_ref());
        shared.is_some_and(|s| s.others.iter().any(|w| self.is_named(w.number)))
    }

    /// What is being typed.
    #[cfg(any(test, feature = "trial"))]
    pub fn typed_text(&self) -> Option<&str> {
        self.typing.as_ref().map(|t| &t.text[..])
    }

    /// Where the others are who write in the same text.
    pub(super) fn carets(&self) -> Vec<Caret> {
        let Some(t) = &self.typing else {
            return Vec::new();
        };
        let Some(s) = t.shared.as_ref().filter(|s| s.is_ready()) else {
            return Vec::new();
        };
        let points = |p: P| {
            let px =
                [0, 1].map(|i| (p[i] - self.cam.center[i]) * self.cam.zoom + self.size[i] / 2.0);
            px.map(|v| (v / self.scale) as f32)
        };
        let seats: Vec<_> = self.seated().filter(|s| !s.3).collect();
        let one = |w: &crate::script::Writer| {
            let seat = seats.iter().find(|s| s.1 == w.number)?;
            let at = s.byte_of(Some(w.caret.as_ref()?)).min(t.text.len());
            Some(Caret {
                name: seat.2.into(),
                named: self.is_named(w.number),
                color: seat.4,
                ends: t.caret_at(at).map(points),
            })
        };
        s.others.iter().filter_map(one).collect()
    }
}

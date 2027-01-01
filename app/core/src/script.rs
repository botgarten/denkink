//! A text that several people write at the same time. Each letter has a place among all others that never changes, so
//! whoever has the same letters has the same text, in whatever sequence they came. One that was deleted keeps its place.
//!
//! The host knows who writes in which text, see `Rooms`: everything goes over it. One of the writers holds the pen: the
//! strokes of the text come from them, and whoever else writes only tells the letters. When they stop, the next one
//! gets it.

use crate::merge::{Reader, between, list, put};
use anyhow::{bail, ensure};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Bound::{Excluded, Unbounded};
use std::sync::atomic::{AtomicU16, Ordering};

/// Of a letter, among all others.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Spot(Box<[u8]>);

/// A letter that is new, or gone.
#[derive(Clone, Debug, PartialEq)]
pub struct Letter {
    at: Spot,
    is: char,
    gone: bool,
}

/// Of a text, the same for everybody: the number of who made its group, and which one it is of theirs.
pub type TextId = (u64, u32);

/// Longer ones are written alone.
const LONGEST: usize = 20_000;
/// The host remembers so many parts that were painted.
const MOST_PAINTS: usize = 2_000;

#[derive(Clone, Debug, Default)]
pub struct Script(BTreeMap<Spot, (char, bool)>);

/// How a text looked where somebody writes, letter by letter. None: it is not in the script any more.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub text: String,
    at: Vec<Option<Spot>>,
}

/// Where whoever begins to write is among their places: there is as much room before it as after it.
const MIDDLE: usize = 127 * 255 * 255;

impl Spot {
    /// One after the other. None ends with a zero, or nothing would come before it.
    fn after(begin: &[u8], n: usize) -> Self {
        let digits = [n / (255 * 255) % 255, n / 255 % 255, n % 255];
        Self([begin, &digits.map(|d| d as u8 + 1)].concat().into())
    }

    /// The next one of the same person, who goes on writing, or the one before, for whoever writes ever farther up.
    /// None: it is the place of somebody else.
    fn beside(&self, own: &[u8], on: bool) -> Option<Self> {
        let (begin, digits) = self.0.split_at(self.0.len().checked_sub(3)?);
        if begin.len() <= own.len() || !begin.ends_with(own) {
            return None;
        }
        let n = digits.iter().fold(0, |n, d| n * 255 + usize::from(*d) - 1);
        let n = if on { n + 1 } else { n.checked_sub(1)? };
        (n < 255 * 255 * 255).then(|| Self::after(begin, n))
    }
}

/// So many letters are the same at the beginning and at the end.
fn same_ends(a: &[char], b: &[char]) -> (usize, usize) {
    let first = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    let (a, b) = (&a[first..], &b[first..]);
    let last = a.iter().rev().zip(b.iter().rev());
    (first, last.take_while(|(a, b)| a == b).count())
}

impl View {
    /// The letter before this byte.
    pub fn before(&self, byte: usize) -> Option<Spot> {
        let n = self.text.char_indices().take_while(|c| c.0 < byte).count();
        self.at[..n].iter().rev().flatten().next().cloned()
    }

    /// The same places in another text, as far as both are the same.
    fn moved_to(&self, text: &str) -> Self {
        let (a, b): (Vec<char>, Vec<char>) = (self.text.chars().collect(), text.chars().collect());
        let (first, last) = same_ends(&a, &b);
        let at = |i: usize| match () {
            () if i < first => self.at[i].clone(),
            () if i >= b.len() - last => self.at[a.len() + i - b.len()].clone(),
            () => None,
        };
        Self {
            text: text.into(),
            at: (0..b.len()).map(at).collect(),
        }
    }
}

impl Script {
    /// The same text always has the same places.
    pub fn new(text: &str) -> Self {
        let one = |(i, c)| (Spot::after(&[128], i), (c, false));
        Self(text.chars().enumerate().map(one).collect())
    }

    pub fn text(&self) -> String {
        self.0.values().filter(|c| !c.1).map(|c| c.0).collect()
    }

    pub fn view(&self) -> View {
        let there = || self.0.iter().filter(|c| !c.1.1);
        View {
            text: self.text(),
            at: there().map(|c| Some(c.0.clone())).collect(),
        }
    }

    pub fn all(&self) -> Vec<Letter> {
        let one = |(at, &(is, gone)): (&Spot, &(char, bool))| Letter {
            at: at.clone(),
            is,
            gone,
        };
        self.0.iter().map(one).collect()
    }

    /// The byte behind this letter, or where it was.
    pub fn byte_after(&self, at: Option<&Spot>) -> usize {
        let Some(at) = at else { return 0 };
        let before = self.0.range(..=at.clone());
        before.filter(|c| !c.1.1).map(|c| c.1.0.len_utf8()).sum()
    }

    /// True: something of it was new.
    pub fn take(&mut self, all: &[Letter]) -> bool {
        let mut new = false;
        for l in all {
            let known = self.0.entry(l.at.clone());
            let known = known.or_insert_with(|| {
                new = true;
                (l.is, l.gone)
            });
            new |= l.gone && !known.1;
            known.1 |= l.gone;
        }
        new
    }

    /// Somebody who saw `from` has made `text` of it. Changes `from` into that, and returns what is new. `caret`: the
    /// byte where theirs is now, which says where among equal letters they have written.
    pub fn edit(&mut self, from: &mut View, text: &str, caret: usize, who: u64) -> Vec<Letter> {
        let (a, b): (Vec<char>, Vec<char>) = (from.text.chars().collect(), text.chars().collect());
        let behind = text.char_indices().filter(|c| c.0 >= caret).count();
        let both = a.iter().rev().zip(b.iter().rev());
        let last = both.take_while(|(a, b)| a == b).count().min(behind);
        let (first, _) = same_ends(&a[..a.len() - last], &b[..b.len() - last]);
        let mut new = Vec::new();
        for (i, at) in from.at[first..a.len() - last].iter().enumerate() {
            new.extend(at.clone().map(|at| Letter {
                at,
                is: a[first + i],
                gone: true,
            }));
        }
        let left = from.at[..first].iter().rev().flatten().next().cloned();
        let typed = &b[first..b.len() - last];
        let mut spots = Vec::with_capacity(typed.len());
        let mut before = left;
        for &c in typed {
            let at = self.place(before.as_ref(), who);
            self.0.insert(at.clone(), (c, false));
            new.push(Letter {
                at: at.clone(),
                is: c,
                gone: false,
            });
            spots.push(Some(at.clone()));
            before = Some(at);
        }
        self.take(&new);
        from.at.splice(first..a.len() - last, spots);
        from.text = text.into();
        new
    }

    /// A free place right behind this letter. Whoever writes beside their own letters gets places that begin like those, before
    /// as well as after them. Nobody else has such places. So what two write at the same place is never mixed up, in whatever
    /// order each of them does it. That it matters before as well is from "The Art of the Fugue" by Weidner and Kleppmann,
    /// <https://arxiv.org/abs/2305.00583>.
    fn place(&self, left: Option<&Spot>, who: u64) -> Spot {
        static RUNS: AtomicU16 = AtomicU16::new(0);
        let next = match left {
            Some(l) => self.0.range((Excluded(l.clone()), Unbounded)).next(),
            None => self.0.first_key_value(),
        };
        let next = next.map(|n| n.0);
        let own = tag(who);
        let on = left.and_then(|l| l.beside(&own[2..], true));
        if let Some(at) = on.filter(|at| next.is_none_or(|n| at < n && !n.0.starts_with(&at.0))) {
            return at;
        }
        // What was deleted keeps its place, so the one before it may be taken.
        let up = next.and_then(|n| n.beside(&own[2..], false));
        if let Some(at) = up.filter(|at| left.is_none_or(|l| l < at)) {
            return at;
        }
        let n = RUNS.fetch_add(1, Ordering::Relaxed);
        let run = [n / 255 % 255, n % 255].map(|d| d as u8 + 1);
        let tail = [&run[..], &own[2..]].concat();
        let (a, b) = (
            left.map_or(&[][..], |l| &l.0),
            next.map_or(&[255][..], |n| &n.0),
        );
        Spot::after(&between(a, b, &tail), MIDDLE)
    }
}

fn tag(who: u64) -> [u8; 6] {
    let hash = who.wrapping_mul(0x9e37_79b9_7f4a_7c15).to_be_bytes();
    [0, 1, 2, 3, 4, 5].map(|i| hash[i].max(1))
}

// --- What goes back and forth ---

#[derive(Clone, Debug, PartialEq)]
pub enum Say {
    /// Somebody begins to write in it, and this is what is there.
    Open(String),
    /// The answer: all letters, or none if nobody else writes there. True: whoever hears it holds the pen.
    Is(bool, Option<Vec<Letter>>),
    Edit(Edit),
    /// Somebody has ended. What they have left in the drawing, if they held the pen.
    Ends(Option<String>),
    /// Whoever held the pen has ended, and now it is this one.
    Pen,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edit {
    pub letters: Vec<Letter>,
    /// The caret is behind this one.
    pub caret: Option<Spot>,
    /// Another color, and so many times as large.
    pub style: Option<([u8; 4], f32)>,
    /// A part of it has another color. Older versions do not read that, and see it once the text is done.
    pub paint: Option<Paint>,
}

/// The letters behind the first place, up to and with the second one.
#[derive(Clone, Debug, PartialEq)]
pub struct Paint {
    pub from: Spot,
    pub to: Spot,
    pub color: [u8; 4],
}

pub fn encode(id: TextId, from: u64, say: &Say) -> Vec<u8> {
    let mut b = id.0.to_le_bytes().to_vec();
    b.extend(id.1.to_le_bytes());
    b.extend(from.to_le_bytes());
    let letters = |b: &mut Vec<u8>, all: &[Letter]| {
        put(b, all.len() as u64);
        for l in all {
            list(b, &l.at.0);
            put(b, u64::from(u32::from(l.is)) << 1 | u64::from(l.gone));
        }
    };
    match say {
        Say::Open(text) => {
            b.push(0);
            list(&mut b, text.as_bytes());
        }
        Say::Is(pen, all) => {
            b.extend([1, u8::from(*pen), u8::from(all.is_some())]);
            letters(&mut b, all.as_deref().unwrap_or_default());
        }
        Say::Edit(e) => {
            b.push(2);
            letters(&mut b, &e.letters);
            list(&mut b, e.caret.as_ref().map_or(&[], |c| &c.0));
            b.push(u8::from(e.style.is_some()));
            if let Some((color, by)) = e.style {
                b.extend(color);
                b.extend(by.to_le_bytes());
            }
            if let Some(p) = &e.paint {
                b.push(1);
                list(&mut b, &p.from.0);
                list(&mut b, &p.to.0);
                b.extend(p.color);
            }
        }
        Say::Ends(text) => {
            b.extend([3, u8::from(text.is_some())]);
            list(&mut b, text.as_deref().unwrap_or_default().as_bytes());
        }
        Say::Pen => b.push(4),
    }
    b
}

/// It comes from anybody.
pub fn decode(b: &[u8]) -> anyhow::Result<(TextId, u64, Say)> {
    fn spot(r: &mut Reader) -> anyhow::Result<Option<Spot>> {
        let b = r.list()?;
        ensure!(
            b.len() < 4000 && b.last() != Some(&0),
            "no place for a letter"
        );
        Ok((!b.is_empty()).then(|| Spot(b.into())))
    }
    fn letters(r: &mut Reader) -> anyhow::Result<Vec<Letter>> {
        let mut all = Vec::new();
        for _ in 0..r.whole()? {
            ensure!(all.len() < 20 * LONGEST, "too many letters");
            let Some(at) = spot(r)? else {
                bail!("a letter without a place")
            };
            let v = r.whole()?;
            let is = u32::try_from(v >> 1).ok().and_then(char::from_u32);
            let is = is.filter(|c| !c.is_control() || matches!(c, '\n' | '\t'));
            all.push(Letter {
                at,
                is: is.unwrap_or(' '),
                gone: v & 1 != 0,
            });
        }
        Ok(all)
    }
    let mut r = Reader(b);
    let id = (
        u64::from_le_bytes(r.array()?),
        u32::from_le_bytes(r.array()?),
    );
    let from = u64::from_le_bytes(r.array()?);
    let [what] = r.array()?;
    let text = |r: &mut Reader| r.list().map(|b| String::from_utf8_lossy(b).into_owned());
    let say = match what {
        0 => Say::Open(text(&mut r)?),
        1 => {
            let [pen, any] = r.array()?;
            let all = letters(&mut r)?;
            Say::Is(pen != 0, (any != 0).then_some(all))
        }
        2 => {
            let (letters, caret) = (letters(&mut r)?, spot(&mut r)?);
            let mut style = None;
            if r.array()? == [1] {
                let (color, by) = (r.array()?, f32::from_le_bytes(r.array()?));
                ensure!((0.01..100.0).contains(&by), "no size");
                style = Some((color, by));
            }
            let mut paint = None;
            if !r.0.is_empty() && r.array()? == [1] {
                let (Some(from), Some(to)) = (spot(&mut r)?, spot(&mut r)?) else {
                    bail!("a color without a place")
                };
                let color = r.array()?;
                paint = Some(Paint { from, to, color });
            }
            Say::Edit(Edit {
                letters,
                caret,
                style,
                paint,
            })
        }
        3 => {
            let [any] = r.array()?;
            let text = text(&mut r)?;
            Say::Ends((any != 0).then_some(text))
        }
        4 => Say::Pen,
        _ => bail!("unknown"),
    };
    Ok((id, from, say))
}

// --- Who writes where. Only the host has this ---

#[derive(Default)]
pub struct Rooms(HashMap<TextId, Room>);

struct Room {
    script: Script,
    pen: u64,
    writers: BTreeSet<u64>,
    carets: HashMap<u64, Spot>,
    /// For those who come later.
    paints: Vec<Paint>,
    /// What the last one who held the pen has left.
    left: Option<String>,
}

/// To whom, from whom, and what.
pub type Mail = (u64, TextId, u64, Say);

impl Rooms {
    /// Returns what the others have to hear, and a text that nobody writes any more but that is not in the drawing as it
    /// should be: somebody still wrote while the one with the pen had just ended.
    pub fn hear(&mut self, id: TextId, from: u64, say: Say) -> (Vec<Mail>, Option<String>) {
        let mut out = Vec::new();
        match say {
            Say::Open(text) => {
                if text.chars().count() > LONGEST {
                    return (out, None);
                }
                // After a line that was cut, they may be known still.
                if self.0.get(&id).is_some_and(|r| r.writers.contains(&from)) {
                    out = self.hear(id, from, Say::Ends(None)).0;
                }
                let Some(r) = self.0.get_mut(&id) else {
                    let room = Room {
                        script: Script::new(&text),
                        pen: from,
                        writers: BTreeSet::from([from]),
                        carets: HashMap::new(),
                        paints: Vec::new(),
                        left: None,
                    };
                    self.0.insert(id, room);
                    out.push((from, id, 0, Say::Is(true, None)));
                    return (out, None);
                };
                r.writers.insert(from);
                out.push((from, id, 0, Say::Is(false, Some(r.script.all()))));
                for (who, at) in &r.carets {
                    let caret = Edit {
                        caret: Some(at.clone()),
                        ..Edit::default()
                    };
                    out.push((from, id, *who, Say::Edit(caret)));
                }
                // From somebody who is there, or they would see a writer who is not.
                for p in &r.paints {
                    let paint = Edit {
                        paint: Some(p.clone()),
                        ..Edit::default()
                    };
                    out.push((from, id, r.pen, Say::Edit(paint)));
                }
            }
            Say::Edit(e) => {
                let Some(r) = self.0.get_mut(&id).filter(|r| r.writers.contains(&from)) else {
                    return (out, None);
                };
                r.script.take(&e.letters);
                if let Some(c) = &e.caret {
                    r.carets.insert(from, c.clone());
                }
                if e.style.is_some_and(|s| s.1 == 1.0) {
                    // All of it has one color.
                    r.paints.clear();
                }
                if let Some(p) = &e.paint {
                    r.paints.retain(|o| (&o.from, &o.to) != (&p.from, &p.to));
                    r.paints.push(p.clone());
                    // Nobody does that by hand.
                    let many = r.paints.len().saturating_sub(MOST_PAINTS);
                    r.paints.drain(..many);
                }
                let others = r.writers.iter().filter(|w| **w != from);
                out.extend(others.map(|w| (*w, id, from, Say::Edit(e.clone()))));
            }
            Say::Ends(text) => {
                let Some(r) = self.0.get_mut(&id) else {
                    return (out, None);
                };
                if !r.writers.remove(&from) {
                    return (out, None);
                }
                r.carets.remove(&from);
                if r.pen == from {
                    r.left = text;
                }
                for w in &r.writers {
                    out.push((*w, id, from, Say::Ends(None)));
                }
                match r.writers.first() {
                    Some(&next) if r.pen == from => {
                        r.pen = next;
                        out.push((next, id, 0, Say::Pen));
                    }
                    Some(_) => {}
                    None => {
                        let r = self.0.remove(&id).expect("just seen");
                        let is = r.script.text();
                        let there = r.left.as_deref().unwrap_or_default().trim();
                        return (out, (there != is.trim()).then_some(is));
                    }
                }
            }
            // Only the host says these.
            Say::Is(..) | Say::Pen => {}
        }
        (out, None)
    }

    /// Somebody is gone, wherever they were writing.
    pub fn leave(&mut self, who: u64) -> (Vec<Mail>, Vec<(TextId, String)>) {
        let own = self.0.iter().filter(|r| r.1.writers.contains(&who));
        let own: Vec<TextId> = own.map(|r| *r.0).collect();
        let (mut out, mut lost) = (Vec::new(), Vec::new());
        for id in own {
            let (mail, text) = self.hear(id, who, Say::Ends(None));
            out.extend(mail);
            lost.extend(text.map(|t| (id, t)));
        }
        (out, lost)
    }
}

// --- One who writes ---

/// Somebody else who writes in the same text.
#[derive(Clone, Debug, PartialEq)]
pub struct Writer {
    pub number: u64,
    pub caret: Option<Spot>,
}

/// What somebody knows of a text in which others may write, too.
#[derive(Debug, Default)]
pub struct Shared {
    script: Script,
    /// What was in it when it was opened here, and then. Until the host has answered.
    asked: Option<(String, String)>,
    /// As the field in the window has it, and what it is to become, by numbers.
    field: View,
    sent: Vec<(u32, View)>,
    serial: u32,
    pub pen: bool,
    pub others: Vec<Writer>,
}

/// For the field in the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Retyped {
    pub serial: u32,
    pub text: String,
    /// The other end of what is marked, and the caret.
    pub marks: [usize; 2],
}

/// What a field shows, and its selection: also the word that the keyboard is still at. On a phone that is every word
/// until the space after it.
pub fn shown(edit: &rune::TextEdit) -> (String, usize, usize) {
    let (from, to) = (edit.anchor.min(edit.focus), edit.anchor.max(edit.focus));
    match edit.preedit().filter(|p| !p.0.is_empty()) {
        Some((word, marks)) => {
            let text = [&edit.text[..from], word, &edit.text[to..]].concat();
            let (a, b) = marks.unwrap_or((word.len(), word.len()));
            (text, from + a.min(word.len()), from + b.min(word.len()))
        }
        None => (edit.text.clone(), edit.anchor, edit.focus),
    }
}

impl Retyped {
    /// The field can take it: everything from there is known, `told` is what was told last. And the keyboard is not at
    /// a word, or it would lose that. Until then it is only on the canvas.
    pub fn fits(edit: &rune::TextEdit, told: &(String, usize, usize)) -> bool {
        !edit.is_composing() && (&edit.text, edit.anchor, edit.focus) == (&told.0, told.1, told.2)
    }

    /// Puts it into the field.
    pub fn put_into(self, edit: &mut rune::TextEdit) {
        edit.amend_text(self.text);
        let [a, b] = self.marks;
        if (edit.anchor, edit.focus) != (a, b) {
            edit.set_selection(a, b);
        }
    }
}

impl Shared {
    /// `base`: what the others know of it, `now`: how it is here.
    pub fn open(base: &str, now: &str) -> (Self, Say) {
        let new = Self {
            asked: Some((base.into(), now.into())),
            pen: true,
            ..Self::default()
        };
        (new, Say::Open(now.into()))
    }

    pub fn is_ready(&self) -> bool {
        self.asked.is_none()
    }

    pub fn text(&self) -> String {
        self.script.text()
    }

    /// What the others know of it.
    pub fn base(&self) -> String {
        match &self.asked {
            Some((base, _)) => base.clone(),
            None => self.script.text(),
        }
    }

    /// The host has answered. `now`: what is in the field. Returns what of it the others do not know.
    pub fn is(
        &mut self,
        pen: bool,
        all: Option<&[Letter]>,
        (now, caret): (&str, usize),
        me: u64,
    ) -> Vec<Letter> {
        let Some((base, then)) = self.asked.take() else {
            return Vec::new();
        };
        self.pen = pen;
        let mut from = match all {
            Some(all) => {
                self.script.take(all);
                self.script.view().moved_to(&base)
            }
            None => {
                self.script = Script::new(&then);
                self.script.view()
            }
        };
        let new = self.script.edit(&mut from, now, caret, me);
        self.field = from;
        new
    }

    /// The field has this text now.
    pub fn write(&mut self, text: &str, caret: usize, me: u64) -> Vec<Letter> {
        self.script.edit(&mut self.field, text, caret, me)
    }

    pub fn hear(&mut self, from: u64, e: &Edit) -> bool {
        let known = self.others.iter().position(|w| w.number == from);
        let at = known.unwrap_or_else(|| {
            self.others.push(Writer {
                number: from,
                caret: None,
            });
            self.others.len() - 1
        });
        if e.caret.is_some() {
            self.others[at].caret.clone_from(&e.caret);
        }
        self.script.take(&e.letters)
    }

    /// Where these bytes of the field are among all letters.
    pub fn spots(&self, marks: [usize; 2]) -> [Option<Spot>; 2] {
        // Before the first letter there is a place as well.
        let first = || Spot([1].into());
        marks.map(|m| Some(self.field.before(m).unwrap_or_else(first)))
    }

    pub fn byte_of(&self, at: Option<&Spot>) -> usize {
        self.script.byte_after(at)
    }

    /// If the field does not have what is there now, it gets it.
    pub fn retype(&mut self, marks: &[Option<Spot>; 2]) -> Option<Retyped> {
        let now = self.script.view();
        if self.sent.last().map_or(&self.field, |s| &s.1) == &now {
            return None;
        }
        self.serial += 1;
        let text = now.text.clone();
        self.sent.push((self.serial, now));
        Some(Retyped {
            serial: self.serial,
            text,
            marks: marks.each_ref().map(|m| self.byte_of(m.as_ref())),
        })
    }

    /// The field has taken that.
    pub fn took(&mut self, serial: u32) {
        if let Some(i) = self.sent.iter().position(|s| s.0 == serial) {
            self.field = self.sent.drain(..=i).next_back().expect("just seen").1;
        }
    }

    /// The field was filled anew, with what is there now.
    pub fn refilled(&mut self) {
        self.sent.clear();
        self.field = self.script.view();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dice(u64);
    impl Dice {
        fn next(&mut self, below: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (self.0 >> 33) as usize % below.max(1)
        }
    }

    #[test]
    fn what_two_write_at_one_place_is_not_mixed() {
        let base = "Milk and bread";
        let (mut a, mut b) = (Script::new(base), Script::new(base));
        let (mut from_a, mut from_b) = (a.view(), b.view());
        let (mut of_a, mut of_b) = (Vec::new(), Vec::new());
        for n in 1..=5 {
            of_a.extend(a.edit(
                &mut from_a,
                &format!("Milk{} and bread", &", tea"[..n]),
                4 + n,
                7,
            ));
            of_b.extend(b.edit(
                &mut from_b,
                &format!("Milk{} and bread", &", nut"[..n]),
                4 + n,
                9,
            ));
        }
        a.take(&of_b);
        b.take(&of_a);
        assert_eq!(a.text(), b.text());
        let either = ["Milk, tea, nut and bread", "Milk, nut, tea and bread"];
        assert!(either.contains(&&a.text()[..]), "{}", a.text());
        // One deletes a word while the other one writes in it.
        let (mut from_a, mut from_b) = (a.view(), b.view());
        let of_a = a.edit(&mut from_a, &a.text().replace(" and bread", ""), 14, 7);
        let of_b = b.edit(
            &mut from_b,
            &b.text().replace("bread", "brown bread"),
            25,
            9,
        );
        a.take(&of_b);
        b.take(&of_a);
        assert_eq!(a.text(), b.text());
        assert!(a.text().ends_with("brown "), "{}", a.text());
    }

    /// Puts letters into a text one by one, as somebody does who types them there.
    fn type_at(s: &mut Script, v: &mut View, at: usize, words: &str, who: u64) -> Vec<Letter> {
        let mut out = Vec::new();
        for (i, c) in words.char_indices() {
            let mut text = v.text.clone();
            text.insert(at + i, c);
            out.extend(s.edit(v, &text, at + i + c.len_utf8(), who));
        }
        out
    }

    /// Two who do not see each other write at the same place. `f` writes the words of one of them.
    fn both(f: impl Fn(&mut Script, &mut View, &str, u64) -> Vec<Letter>) -> Vec<String> {
        let one = |seed: u64| {
            let (mut a, mut b) = (Script::new("[]"), Script::new("[]"));
            let (mut from_a, mut from_b) = (a.view(), b.view());
            let of_a = f(&mut a, &mut from_a, "tea", seed * 77 + 5);
            let of_b = f(&mut b, &mut from_b, "NUT", seed * 991 + 123_456);
            a.take(&of_b);
            b.take(&of_a);
            assert_eq!(a.text(), b.text());
            a.text()
        };
        (0..300).map(one).collect()
    }

    #[test]
    fn it_does_not_matter_in_which_order_each_of_them_writes() {
        let forward = both(|s, v, words, who| type_at(s, v, 1, words, who));
        assert!(forward.iter().all(|t| t == "[teaNUT]" || t == "[NUTtea]"));
        // Each letter before the last one.
        let back = both(|s, v, words, who| {
            let all = words.chars().rev();
            all.flat_map(|c| type_at(s, v, 1, &c.to_string(), who))
                .collect()
        });
        assert!(back.iter().all(|t| t == "[teaNUT]" || t == "[NUTtea]"));
        // A list, and whatever is new comes at its top.
        let list = both(|s, v, words, who| {
            let all = (1..=3).rev();
            all.flat_map(|n| type_at(s, v, 1, &format!("{words}{n} "), who))
                .collect()
        });
        let either = [
            "[tea1 tea2 tea3 NUT1 NUT2 NUT3 ]",
            "[NUT1 NUT2 NUT3 tea1 tea2 tea3 ]",
        ];
        assert!(list.iter().all(|t| either.contains(&&t[..])), "{}", list[0]);
    }

    /// Whatever they do to their own words, also delete all of them and begin anew.
    #[test]
    fn nobody_gets_into_the_words_of_somebody_else() {
        for seed in 0..2000u64 {
            let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let base = ["", "[]", "ab"][d.next(3)];
            let at = base.len() / 2;
            let mut told = Vec::new();
            let mut ends = Vec::new();
            for (who, sign) in [
                (seed + 3, 'x'),
                (seed * 31 + 1000, 'Y'),
                (seed * 7 + 90_000, '7'),
            ] {
                let mut s = Script::new(base);
                let mut v = s.view();
                let mut own = 0;
                let mut all = Vec::new();
                for _ in 0..d.next(40) {
                    let mut text = v.text.clone();
                    let i = at + d.next(own + 1);
                    let caret = if d.next(4) == 0 && own > 0 {
                        let (i, n) = (i.min(at + own - 1), 1 + d.next(3));
                        let n = n.min(at + own - i);
                        text.replace_range(i..i + n, "");
                        own -= n;
                        i
                    } else {
                        let n = 1 + d.next(3);
                        text.insert_str(i, &sign.to_string().repeat(n));
                        own += n;
                        i + n
                    };
                    all.extend(s.edit(&mut v, &text, caret, who));
                }
                told.push(all);
                ends.push(s);
            }
            for s in &mut ends {
                told.iter().for_each(|all| {
                    s.take(all);
                });
            }
            let text = ends[0].text();
            assert!(ends.iter().all(|s| s.text() == text));
            let mut signs: Vec<char> = text[at..text.len() - (base.len() - at)].chars().collect();
            signs.dedup();
            assert!(signs.len() <= 3, "{text}");
            let mut once = signs.clone();
            once.sort_unstable();
            once.dedup();
            assert_eq!(once.len(), signs.len(), "{text}");
        }
    }

    /// Three write at random, everything comes late and in turns that nobody knows, and one of them ends and begins
    /// again now and then. In the end all have the same, and the field of the window as well.
    #[test]
    fn whoever_writes_has_the_same_in_the_end() {
        const ID: TextId = (1, 1);
        for seed in 0..300u64 {
            let mut d = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let mut rooms = Rooms::default();
            let mut there = "Eins zwei drei".to_string();
            let mut all: Vec<Option<(Shared, String)>> = vec![None, None, None];
            // To the host, and from it, each in its sequence.
            let mut up: Vec<Vec<Say>> = vec![Vec::new(); 3];
            let mut down: Vec<Vec<(u64, Say)>> = vec![Vec::new(); 3];
            let letters = ['a', 'b', 'ü', '😀', ' ', '\n'];
            for step in 0..400 {
                let ends = step > 300;
                let i = d.next(3);
                match d.next(if ends { 2 } else { 5 }) {
                    0 if !up[i].is_empty() => {
                        let say = up[i].remove(0);
                        let (b, _) = (encode(ID, i as u64, &say), ());
                        let (id, from, say) = decode(&b).unwrap();
                        if let Say::Ends(Some(t)) = &say {
                            there.clone_from(t);
                        }
                        let (mail, lost) = rooms.hear(id, from, say);
                        if let Some(t) = lost {
                            there = t;
                        }
                        for (to, id, from, say) in mail {
                            let (_, from, say) = decode(&encode(id, from, &say)).unwrap();
                            down[to as usize].push((from, say));
                        }
                    }
                    1 if !down[i].is_empty() => {
                        let (from, say) = down[i].remove(0);
                        let Some((s, field)) = &mut all[i] else {
                            continue;
                        };
                        match say {
                            Say::Is(pen, l) => {
                                let letters =
                                    s.is(pen, l.as_deref(), (field, d.next(20)), i as u64);
                                up[i].push(Say::Edit(Edit {
                                    letters,
                                    ..Edit::default()
                                }));
                            }
                            Say::Edit(e) if s.is_ready() => {
                                s.hear(from, &e);
                            }
                            Say::Pen => s.pen = true,
                            _ => {}
                        }
                    }
                    2 if all[i].is_none() && d.next(3) == 0 => {
                        // Whatever is still on its way was for the last time.
                        if up[i].is_empty() && down[i].is_empty() {
                            let (s, say) = Shared::open(&there, &there);
                            all[i] = Some((s, there.clone()));
                            up[i].push(say);
                        }
                    }
                    3 if d.next(12) == 0 => {
                        if let Some((s, _)) = all[i].take_if(|a| a.0.is_ready()) {
                            up[i].push(Say::Ends(s.pen.then(|| s.text())));
                        }
                    }
                    _ => {
                        let Some((s, field)) = &mut all[i] else {
                            continue;
                        };
                        if s.is_ready() && d.next(2) == 0 {
                            if let Some(r) = s.retype(&[None, None]) {
                                *field = r.text;
                                s.took(r.serial);
                            }
                        }
                        if ends {
                            continue;
                        }
                        let mut now: Vec<char> = field.chars().collect();
                        let at = d.next(now.len() + 1);
                        if d.next(3) == 0 && at < now.len() {
                            let n = d.next(4).min(now.len() - at);
                            now.drain(at..at + n);
                        } else {
                            now.insert(at, letters[d.next(6)]);
                        }
                        *field = now.into_iter().collect();
                        if s.is_ready() {
                            let letters = s.write(field, d.next(30), i as u64);
                            up[i].push(Say::Edit(Edit {
                                letters,
                                ..Edit::default()
                            }));
                        }
                    }
                }
            }
            for _ in 0..6 {
                for i in 0..3 {
                    for say in std::mem::take(&mut up[i]) {
                        if let Say::Ends(Some(t)) = &say {
                            there.clone_from(t);
                        }
                        let (mail, lost) = rooms.hear(ID, i as u64, say);
                        there = lost.unwrap_or(there);
                        for (to, _, from, say) in mail {
                            down[to as usize].push((from, say));
                        }
                    }
                }
                for i in 0..3 {
                    for (from, say) in std::mem::take(&mut down[i]) {
                        let Some((s, field)) = &mut all[i] else {
                            continue;
                        };
                        match say {
                            Say::Is(pen, l) => {
                                let letters =
                                    s.is(pen, l.as_deref(), (field, d.next(20)), i as u64);
                                up[i].push(Say::Edit(Edit {
                                    letters,
                                    ..Edit::default()
                                }));
                            }
                            Say::Edit(e) if s.is_ready() => {
                                s.hear(from, &e);
                            }
                            Say::Pen => s.pen = true,
                            _ => {}
                        }
                    }
                }
            }
            let mut texts = Vec::new();
            for (s, field) in all.iter_mut().flatten() {
                if let Some(r) = s.retype(&[None, None]) {
                    *field = r.text;
                    s.took(r.serial);
                }
                assert_eq!(*field, s.text(), "seed {seed}");
                texts.push(field.clone());
            }
            assert!(
                texts.windows(2).all(|t| t[0] == t[1]),
                "seed {seed}: {texts:?}"
            );
            let pens = all.iter().flatten().filter(|a| a.0.pen).count();
            assert_eq!(pens, usize::from(!texts.is_empty()), "seed {seed}");
        }
    }

    #[test]
    fn a_damaged_message_does_no_harm() {
        let mut s = Script::new("Hallo");
        let mut v = s.view();
        let letters = s.edit(&mut v, "Hallo du", 8, 3);
        let e = Edit {
            caret: v.before(3),
            letters,
            style: Some(([1, 2, 3, 4], 2.0)),
            paint: None,
        };
        let b = encode((5, 6), 7, &Say::Edit(e.clone()));
        assert_eq!(decode(&b).unwrap(), ((5, 6), 7, Say::Edit(e.clone())));
        // With a color for a part of it. Older versions read up to there, as if it ended.
        let paint = Paint {
            from: Spot([1].into()),
            to: Spot([128, 2].into()),
            color: [9, 8, 7, 255],
        };
        let more = Edit {
            paint: Some(paint),
            ..e
        };
        let c = encode((5, 6), 7, &Say::Edit(more.clone()));
        assert!(c.starts_with(&b) && c.len() > b.len());
        assert_eq!(decode(&c).unwrap(), ((5, 6), 7, Say::Edit(more)));
        for n in b.len() + 1..c.len() {
            assert!(decode(&c[..n]).is_err(), "{n}");
        }
        for i in 0..b.len() {
            decode(&b[..i]).ok();
            for v in [0, 1, 127, 255] {
                let mut c = b.clone();
                c[i] = v;
                if let Ok((id, from, say)) = decode(&c) {
                    Rooms::default().hear(id, from, say.clone());
                    if let Say::Edit(e) = say {
                        s.take(&e.letters);
                        let mut v = s.view();
                        s.edit(&mut v, "x", 1, 9);
                    }
                }
            }
        }
    }
}

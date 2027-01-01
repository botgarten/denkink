//! How texts look, for those who have no hand: agents say which form a text shall have, and which of its words another color. They are
//! told the same about what is there.

use super::bending::{Shape, beside};
use super::cards::INK;
use super::inks::{Color, Inks};
use super::writing::{Block, laid_out, named};
use super::*;
use bench_core::Form as TextForm;

/// What a text shall go along. `T`: how somebody names a line that is there.
#[derive(Clone, Debug, PartialEq)]
pub enum Way<T> {
    Shape(Shape),
    Along(T),
    /// A line that is only meant. It becomes as long as the text, around the place where that is.
    Path(Vec<P>),
}

/// Forms that an agent can ask for by their names in `FORMS`.
pub fn shape_named(name: &str) -> Option<Shape> {
    let all = [
        Shape::Plain,
        Shape::Arc,
        Shape::Wave,
        Shape::Circle,
        Shape::Spiral,
    ];
    let found = FORMS.iter().find(|f| f.0 == name.trim().to_lowercase())?;
    Some(found.3).filter(|s| all.contains(s))
}

/// What one sees of a text, and its words do not say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Looks {
    /// `line`, `spiral` or `bent`.
    pub form: Option<&'static str>,
    /// Words with a color of their own.
    pub colored: Vec<(String, [u8; 3])>,
}

impl Looks {
    /// So many colored parts are told, and so much of each.
    const MOST: usize = 8;
    const LONG: usize = 40;

    pub(super) fn of(all: &[Drawn]) -> Self {
        let mut out = Self::default();
        let on_card = all.iter().any(|d| d.stroke().extra().card.is_some());
        let base = on_card.then_some(INK);
        for own in texts_in(all) {
            let Some(t) = &own[0].stroke().extra().text else {
                continue;
            };
            out.form = out.form.or(t.form.as_deref().map(|f| match f {
                TextForm::Line(_) => "line",
                TextForm::Spiral(_) => "spiral",
                TextForm::Block(_) => "bent",
            }));
            let first = own[0].stroke().color;
            let plain = base.is_none_or(|b| b == first);
            if plain && own.iter().all(|d| d.stroke().color == first) {
                continue;
            }
            for (from, to, [r, g, b, _]) in inks_of(&own, base).1.runs() {
                let words = t.content.get(from..to).unwrap_or("").trim();
                if !words.is_empty() && out.colored.len() < Self::MOST {
                    let words = words.chars().take(Self::LONG).collect();
                    out.colored.push((words, [r, g, b]));
                }
            }
        }
        out
    }
}

/// The strokes of each text among these, in the order of their letters.
pub(super) fn texts_in(all: &[Drawn]) -> Vec<Vec<Drawn>> {
    let mut out: Vec<Vec<Drawn>> = Vec::new();
    for d in all {
        let e = d.stroke().extra();
        if e.text.is_none() {
            continue;
        }
        let same = |o: &&mut Vec<Drawn>| {
            let f = o[0].stroke().extra();
            f.group == e.group && f.text == e.text
        };
        match out.iter_mut().rev().find(same) {
            Some(o) => o.push(d.clone()),
            None => out.push(vec![d.clone()]),
        }
    }
    out.iter_mut().for_each(|o| o.sort_by_key(|d| d.key));
    out
}

/// The color of a text, and the parts of it that have another one. `own`: all of its strokes. `base`: what it has anyway, as on a
/// card. Otherwise it is what most of its letters have.
pub(super) fn inks_of(own: &[Drawn], base: Option<Color>) -> (Color, Inks) {
    let colors: Vec<Color> = own.iter().map(|d| d.stroke().color).collect();
    let text = own.first().and_then(|d| d.stroke().extra().text.as_ref());
    let Some(t) = text else {
        return (INK, Inks::default());
    };
    let (base, inks) = Inks::read(&laid_out(t), &colors, base);
    (base.unwrap_or(colors[0]), inks)
}

/// Where a text says this: each place, as bytes. As whole words, if it is there like that, and otherwise wherever it is.
fn places(text: &str, words: &str) -> Vec<(usize, usize)> {
    let words = words.trim().trim_matches(['"', '“', '”', '„', '»', '«']);
    let (all, meant): (Vec<(usize, char)>, Vec<char>) =
        (text.char_indices().collect(), words.chars().collect());
    if meant.is_empty() {
        return Vec::new();
    }
    let find = |same: fn(char, char) -> bool| -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut i = 0;
        while i + meant.len() <= all.len() {
            let here = all[i..].iter().zip(&meant).all(|(a, b)| same(a.1, *b));
            if here {
                out.push((i, i + meant.len()));
            }
            i += if here { meant.len() } else { 1 };
        }
        out
    };
    let mut found = find(|a, b| a == b);
    if found.is_empty() {
        found = find(|a, b| a.to_lowercase().eq(b.to_lowercase()));
    }
    let joins = |a: Option<char>, b: Option<char>| {
        let in_word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        in_word(a) && in_word(b)
    };
    let at = |i: usize| all.get(i).map(|c| c.1);
    let whole = |&(a, b): &(usize, usize)| {
        let before = a.checked_sub(1).and_then(at);
        !joins(before, at(a)) && !joins(at(b - 1), at(b))
    };
    if found.iter().any(whole) {
        found.retain(whole);
    }
    let byte = |i: usize| all.get(i).map_or(text.len(), |c| c.0);
    found.into_iter().map(|(a, b)| (byte(a), byte(b))).collect()
}

/// The letters of these words in another color: those that change, before and after. None: nothing here says that.
pub(super) fn painted(
    all: &[Drawn],
    words: &str,
    [red, green, blue]: [u8; 3],
) -> Option<(Vec<Drawn>, Vec<Drawn>)> {
    let (mut before, mut after, mut any) = (Vec::new(), Vec::new(), false);
    for own in texts_in(all) {
        let Some(t) = &own[0].stroke().extra().text else {
            continue;
        };
        let places = places(&t.content, words);
        let layout = laid_out(t);
        // Somebody has erased some of it, and nobody knows which letter is which.
        if places.is_empty() || layout.lines.len() != own.len() {
            continue;
        }
        any = true;
        for (d, cell) in own.iter().zip(layout.cells_of_lines()) {
            let from = layout.cells[cell].from;
            let color = [red, green, blue, d.stroke().color[3]];
            let meant = places.iter().any(|p| (p.0..p.1).contains(&from));
            if meant && d.stroke().image().is_none() && d.stroke().color != color {
                before.push(d.clone());
                after.push(d.changed(|s| s.color = color));
            }
        }
    }
    any.then_some((before, after))
}

impl Board {
    /// A text in another form, where it is. Its strokes stay the same ones, and if there are more, those are of `who` and have no key
    /// yet. A line is in the world of the first one, with half its width.
    pub(super) fn formed(
        &mut self,
        who: u16,
        own: &[Drawn],
        way: &Way<(Vec<P>, f64)>,
    ) -> Vec<Drawn> {
        let Some(d) = own.first() else {
            return Vec::new();
        };
        let e = d.stroke().extra();
        let Some(t) = &e.text else {
            return own.to_vec();
        };
        let (color, inks) = inks_of(own, None);
        let mut b = Block::of(t, color);
        b.inks = inks;
        let high = b.em[0].hypot(b.em[1]);
        match way {
            Way::Shape(s) => b.bend_into(*s, None, EVERYWHERE),
            Way::Along((line, half)) => {
                let line = beside(line, half + 0.22 * high);
                b.bend_into(Shape::Along, Some(&line), EVERYWHERE);
            }
            Way::Path(p) => {
                let long = crate::font::Layout::new(&b.text, 0.0).size[0].max(1.0) * high;
                let edge = b.edge();
                let Some(line) = sized(p, long, middle(&edge)) else {
                    return own.to_vec();
                };
                b.bend_into(Shape::Along, Some(&line), EVERYWHERE);
            }
        }
        let laid = b.strokes(&d.place, e.group, e.layer);
        let said = b.said(&d.place, HashSet::new()).as_in(own);
        let more = (own.len()..laid.len()).map(|_| (0, self.doc.id_of(who)));
        let more: Vec<(u64, Id)> = more.collect();
        let names = own.iter().map(|d| (d.key, d.id())).chain(more);
        named(laid.into_iter(), names, &said)
    }
}

/// A line as one sees it. What is drawn for somebody can be made of several strokes that go on from each other.
pub(super) struct Course {
    /// Of the last one that was drawn.
    pub key: u64,
    pub points: Vec<P>,
    /// Half its width.
    pub half: f64,
}

impl Course {
    /// It does not go around anything.
    pub fn is_open(&self) -> bool {
        let (Some(a), Some(b)) = (self.points.first(), self.points.last()) else {
            return false;
        };
        (a[0] - b[0]).hypot(a[1] - b[1]) > 0.2 * long(&self.points)
    }

    /// From left to right, so that letters do not stand on their heads.
    fn for_text(&self) -> (Vec<P>, f64) {
        (bending::upright(self.points.clone()), self.half)
    }
}

/// The lines among these strokes, in this world.
pub(super) fn courses(all: &[Drawn], to: &Place) -> Vec<Course> {
    let mut out: Vec<(Id, Course)> = Vec::new();
    for d in all.iter().filter(|d| is_line(d)) {
        let Some((points, half)) = bending::points_of(d, to) else {
            continue;
        };
        let group = d.stroke().extra().group;
        let meets = |o: &&mut (Id, Course)| {
            let end = o.1.points[o.1.points.len() - 1];
            let far = (end[0] - points[0][0]).hypot(end[1] - points[0][1]);
            group.is_some() && o.0 == group && o.1.half == half && far < half
        };
        match out.last_mut().filter(meets) {
            Some((_, o)) => {
                o.points.extend(&points[1..]);
                o.key = o.key.max(d.key);
            }
            None => out.push((
                group,
                Course {
                    key: d.key,
                    points,
                    half,
                },
            )),
        }
    }
    out.into_iter().map(|o| o.1).collect()
}

/// These are one line and nothing else, besides its shadow.
pub(super) fn one_course(all: &[Drawn], to: &Place) -> Option<Course> {
    let shadow = |d: &Drawn| select::is_shadow(d.stroke());
    if !all.iter().all(|d| shadow(d) || is_line(d)) {
        return None;
    }
    let mut lines = courses(all, to);
    lines.pop().filter(|_| lines.is_empty())
}

/// The line among these that a text can go along, in the world of its first letter, with half its width: the longest one. If it goes
/// along one of them already, somebody means another one, and the newest of them.
pub(super) fn line_among(all: &[Drawn], text: &[Drawn]) -> Option<(Vec<P>, f64)> {
    /// What is so much shorter than the longest one is a detail.
    const SHORT: f64 = 0.4;
    let mut lines = courses(all, &text.first()?.place);
    let most = lines.iter().map(|l| long(&l.points)).fold(0.0, f64::max);
    lines.retain(|l| long(&l.points) >= SHORT * most);
    let (old, others): (Vec<_>, Vec<_>) = lines
        .into_iter()
        .partition(|l| follows(text, l) == Some(true));
    let best = if old.is_empty() {
        let by = |a: &Course, b: &Course| long(&a.points).total_cmp(&long(&b.points));
        others.into_iter().max_by(by)
    } else {
        let newest = others.into_iter().max_by_key(|l| l.key);
        newest.or(old.into_iter().next())
    };
    best.map(|l| l.for_text())
}

/// A text can go along it.
fn is_line(d: &Drawn) -> bool {
    let s = d.stroke();
    let plain = s.extra().text.is_none() && s.image().is_none();
    plain && s.points.len() > 1 && !select::is_shadow(s) && !select::only_fill(s)
}

/// These are letters that go along some line.
pub(super) fn is_led(d: &Drawn) -> bool {
    let text = d.stroke().extra().text.as_ref();
    let form = text.and_then(|t| t.form.as_deref());
    matches!(form, Some(TextForm::Line(_)))
}

/// Whether a text goes along this line, in the world of its first letter. False: it is close to that, but the line or the text has
/// changed since `formed` has put it there.
pub(super) fn follows(text: &[Drawn], line: &Course) -> Option<bool> {
    /// So many places are looked at.
    const PLACES: usize = 24;
    let d = text.first().filter(|d| is_led(d))?;
    let b = Block::of(d.stroke().extra().text.as_ref()?, INK);
    let high = b.em[0].hypot(b.em[1]);
    let places = |b: &Block| -> Option<Vec<P>> {
        let bent = b.bent()?;
        let at = |i: usize| b.layout.size[0] * i as f64 / (PLACES - 1) as f64;
        Some((0..PLACES).map(|i| b.put(bent.at([at(i), 0.0]))).collect())
    };
    let now = places(&b)?;
    let (way, half) = line.for_text();
    let (mut count, mut off) = (0, 0.0);
    for p in &now {
        // How far it is from there, and whether that is beyond an end: the text may be longer.
        let parts = way.windows(2).enumerate().map(|(k, w)| {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
            let to = [p[0] - w[0][0], p[1] - w[0][1]];
            let part = (to[0] * d[0] + to[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-18);
            let beyond = k == 0 && part < 0.0 || k + 2 == way.len() && part > 1.0;
            let part = part.clamp(0.0, 1.0);
            ((to[0] - d[0] * part).hypot(to[1] - d[1] * part), beyond)
        });
        let near = parts.min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((far, false)) = near {
            count += 1;
            off += (far - (half + 0.22 * high)).abs();
        }
    }
    if count * 3 <= PLACES || off / f64::from(count as u32) > high {
        return None;
    }
    let mut anew = b.clone();
    let line = beside(&way, half + 0.22 * high);
    anew.bend_into(Shape::Along, Some(&line), EVERYWHERE);
    let far = |(a, b): (&P, &P)| (a[0] - b[0]).hypot(a[1] - b[1]);
    Some(
        now.iter()
            .zip(&places(&anew)?)
            .all(|p| far(p) < 0.15 * high),
    )
}

/// A text that somebody else bends stays where it is, whether one sees that or not.
const EVERYWHERE: [f64; 4] = [f64::MIN, f64::MIN, f64::MAX, f64::MAX];

fn long(line: &[P]) -> f64 {
    let all = line.windows(2);
    all.map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .sum()
}

/// The middle of the box around these.
fn middle(p: &[P]) -> P {
    [0, 1].map(|i| {
        let all = || p.iter().map(|p| p[i]);
        (all().fold(f64::MAX, f64::min) + all().fold(f64::MIN, f64::max)) / 2.0
    })
}

/// The same line, so long and around this place. None: it is none.
fn sized(p: &[P], to: f64, at: P) -> Option<Vec<P>> {
    let by = to / long(p);
    if !by.is_finite() || by <= 0.0 {
        return None;
    }
    let mid = middle(p);
    let one = |p: &P| [0, 1].map(|i| at[i] + (p[i] - mid[i]) * by);
    Some(p.iter().map(one).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_found_as_they_are_meant() {
        let of = |text: &str, words: &str| -> Vec<String> {
            let all = places(text, words).into_iter();
            all.map(|(a, b)| text[a..b].to_string()).collect()
        };
        let text = "Der Preis ist heiß, und Preise an der Wand: PREIS";
        assert_eq!(places(text, "Preis"), [(4, 9)]);
        // Not like that, but meant.
        assert_eq!(of(text, "“preis”"), ["Preis", "PREIS"]);
        assert_eq!(of(text, "an"), ["an"]);
        assert_eq!(of(text, "reis"), ["reis", "reis"]);
        assert_eq!(of("漢字かな交じり文", "かな"), ["かな"]);
        assert_eq!(of("12 € und 12 €", "12 €").len(), 2);
        assert!(of(text, " ").is_empty() && of(text, "Zelt").is_empty() && of("", "a").is_empty());
    }

    #[test]
    fn forms_have_names() {
        assert_eq!(shape_named(" Wave"), Some(Shape::Wave));
        assert_eq!(shape_named("straight"), Some(Shape::Plain));
        // Those are for a hand, and for a line that has to be named.
        assert_eq!(shape_named("free").or(shape_named("along")), None);
    }

    #[test]
    fn a_line_becomes_as_long_as_it_has_to_be() {
        let p = sized(&[[0.0, 0.0], [3.0, 4.0]], 10.0, [100.0, 50.0]).unwrap();
        assert!((long(&p) - 10.0).abs() < 1e-9 && middle(&p) == [100.0, 50.0]);
        assert!(sized(&[[1.0, 1.0]; 3], 10.0, [0.0; 2]).is_none());
        assert!(sized(&[], 10.0, [0.0; 2]).is_none());
    }
}

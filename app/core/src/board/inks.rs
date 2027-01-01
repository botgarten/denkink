//! Parts of a text that have a color of their own. Nothing says so in a drawing: each letter is a stroke, and has its color. So it is
//! read from the letters when somebody opens the text, and older versions show the same.

use crate::font::Layout;
use unicode_segmentation::UnicodeSegmentation as _;

pub type Color = [u8; 4];

/// Bytes from and up to, in the order of the text. What is between them has the color of the text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inks(Vec<(usize, usize, Color)>);

impl Inks {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn runs(&self) -> impl Iterator<Item = (usize, usize, Color)> + '_ {
        self.0.iter().copied()
    }

    pub fn of(&self, byte: usize) -> Option<Color> {
        let i = self.0.partition_point(|r| r.1 <= byte);
        self.0.get(i).filter(|r| r.0 <= byte).map(|r| r.2)
    }

    /// `base`: what the text has anyway.
    pub fn paint(&mut self, from: usize, to: usize, color: Color, base: Color) {
        if from >= to {
            return;
        }
        let mut all = Vec::with_capacity(self.0.len() + 2);
        for &(a, b, c) in &self.0 {
            all.extend([(a, b.min(from), c), (a.max(to), b, c)]);
        }
        if color != base {
            all.push((from, to, color));
        }
        self.set(all);
    }

    fn set(&mut self, mut all: Vec<(usize, usize, Color)>) {
        all.retain(|r| r.0 < r.1);
        all.sort_by_key(|r| r.0);
        self.0.clear();
        for r in all {
            match self.0.last_mut() {
                Some(l) if l.1 == r.0 && l.2 == r.2 => l.1 = r.1,
                _ => self.0.push(r),
            }
        }
    }

    /// Somebody writes in it. What is written there gets the color of what it takes the place of, or else of the letter before it.
    pub fn follow(&mut self, old: &str, new: &str) {
        self.follow_as(old, new, false);
    }

    /// The same if somebody has said what shall stand there: words that are put beside a colored one are not a part of that.
    pub fn follow_words(&mut self, old: &str, new: &str) {
        self.follow_as(old, new, true);
    }

    fn follow_as(&mut self, old: &str, new: &str, words: bool) {
        if self.0.is_empty() || old == new {
            return;
        }
        let (a, b) = (old.as_bytes(), new.as_bytes());
        let first = a.iter().zip(b).take_while(|(a, b)| a == b).count();
        let first = (0..=first)
            .rev()
            .find(|&i| old.is_char_boundary(i) && new.is_char_boundary(i));
        let first = first.unwrap_or(0);
        let rest = a[first..].iter().rev().zip(b[first..].iter().rev());
        let last = rest.take_while(|(a, b)| a == b).count();
        let whole =
            |n: &usize| old.is_char_boundary(a.len() - n) && new.is_char_boundary(b.len() - n);
        let last = (0..=last).rev().find(whole).unwrap_or(0);
        let (gone, come) = (a.len() - last, b.len() - last);
        // From the last one on, so that those before it are still where they were.
        let all = edits(&old[first..gone], &new[first..come]);
        for (x, to, is) in all.into_iter().rev() {
            let (x, to) = (first + x, first + to);
            let beside = match x {
                0 => is.ends_with(char::is_whitespace),
                _ => is.starts_with(char::is_whitespace),
            };
            self.replace(x, to, is.len(), words && x == to && beside);
        }
    }

    /// So many bytes are now where others were. `apart`: they have a color only if it is the same before and after them.
    fn replace(&mut self, first: usize, gone: usize, long: usize, apart: bool) {
        let come = first + long;
        let color = match gone > first {
            _ if apart && (first == 0 || self.of(first) != self.of(first - 1)) => None,
            // Of several colors, none is meant for all that comes.
            true => self
                .of(first)
                .filter(|_| self.0.iter().any(|r| r.0 <= first && r.1 >= gone)),
            false => self.of(first.saturating_sub(1)),
        };
        let mut all = Vec::with_capacity(self.0.len() + 2);
        for &(x, y, c) in &self.0 {
            all.push((x, y.min(first), c));
            if y > gone {
                all.push((x.max(gone) - gone + come, y - gone + come, c));
            }
        }
        all.extend(color.map(|c| (first, come, c)));
        self.set(all);
    }

    /// Of a part of the text that begins at a byte.
    pub fn part(&self, from: usize, long: usize) -> Self {
        let one = |&(a, b, c): &(usize, usize, Color)| {
            let (a, b) = (a.max(from), b.min(from + long));
            (a < b).then(|| (a - from, b - from, c))
        };
        Self(self.0.iter().filter_map(one).collect())
    }

    /// Adds those of a text that begins at a byte of this one.
    pub fn add(&mut self, from: usize, other: &Self) {
        let moved = other.0.iter().map(|&(a, b, c)| (a + from, b + from, c));
        let all = self.0.iter().copied().chain(moved).collect();
        self.set(all);
    }

    /// What the strokes of a text say, in their order: the color that most of them have, unless `base` is known, and the others. If
    /// some of them are gone, nobody knows which is which.
    pub fn read(layout: &Layout, colors: &[Color], base: Option<Color>) -> (Option<Color>, Self) {
        let Some(&first) = colors.first() else {
            return (base, Self::default());
        };
        if colors.iter().all(|c| *c == first) && base.is_none_or(|b| b == first) {
            return (Some(first), Self::default());
        }
        let mut count: Vec<(Color, usize)> = Vec::new();
        for c in colors {
            match count.iter_mut().find(|n| n.0 == *c) {
                Some(n) => n.1 += 1,
                None => count.push((*c, 1)),
            }
        }
        // The first one of those that are as many.
        let most = count.iter().rev().max_by_key(|n| n.1).map(|n| n.0);
        let base = base.or(most).unwrap_or(first);
        if colors.len() != layout.lines.len() {
            return (Some(base), Self::default());
        }
        let mut of: Vec<Option<Color>> = vec![None; layout.cells.len()];
        for ((l, cell), c) in layout.lines.iter().zip(layout.cells_of_lines()).zip(colors) {
            // A picture has none.
            if l.emoji.is_none()
                && let Some(own) = of.get_mut(cell)
            {
                own.get_or_insert(*c);
            }
        }
        let cells = layout.cells.iter().zip(of);
        let mut cells: Vec<_> = cells.map(|(c, color)| (c.from, c.to, color)).collect();
        cells.sort_by_key(|c| c.0);
        let (mut all, mut now) = (Vec::new(), base);
        for (i, &(from, to, color)) in cells.iter().enumerate() {
            // A space looks like what is before it, and the end of a row belongs to it.
            now = color.unwrap_or(now);
            if now != base {
                all.push((from, cells.get(i + 1).map_or(to, |n| n.0), now));
            }
        }
        let mut out = Self::default();
        out.set(all);
        (Some(base), out)
    }
}

/// Which bytes were replaced, and by what. Somebody can have changed several words at once, or several people one each.
fn edits<'a>(old: &str, new: &'a str) -> Vec<(usize, usize, &'a str)> {
    /// More than that is another text.
    const MOST: usize = 400;
    let words = |s: &'_ str| -> Vec<(usize, usize)> {
        s.split_word_bound_indices()
            .map(|(i, w)| (i, i + w.len()))
            .take(MOST + 1)
            .collect()
    };
    let all = vec![(0, old.len(), new)];
    if old.is_empty() || new.is_empty() {
        return all;
    }
    let (a, b) = (words(old), words(new));
    if a.len() > MOST || b.len() > MOST {
        return all;
    }
    let same = |i: usize, k: usize| old[a[i].0..a[i].1] == new[b[k].0..b[k].1];
    // So many words are the same from here on.
    let wide = b.len() + 1;
    let mut most = vec![0_u16; (a.len() + 1) * wide];
    for i in (0..a.len()).rev() {
        for k in (0..b.len()).rev() {
            most[i * wide + k] = match same(i, k) {
                true => most[(i + 1) * wide + k + 1] + 1,
                false => most[(i + 1) * wide + k].max(most[i * wide + k + 1]),
            };
        }
    }
    let mut out = Vec::new();
    let (mut i, mut k) = (0, 0);
    // Where the last ones that are the same have ended.
    let (mut x, mut y) = (0, 0);
    let mut gap = |x: usize, to: usize, y: usize, up: usize| {
        if to > x || up > y {
            out.push((x, to, &new[y..up]));
        }
    };
    while i < a.len() && k < b.len() {
        if same(i, k) {
            gap(x, a[i].0, y, b[k].0);
            (x, y) = (a[i].1, b[k].1);
            (i, k) = (i + 1, k + 1);
        } else if most[(i + 1) * wide + k] >= most[i * wide + k + 1] {
            i += 1;
        } else {
            k += 1;
        }
    }
    gap(x, old.len(), y, new.len());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const INK: Color = [0, 0, 0, 255];
    const RED: Color = [255, 0, 0, 255];
    const BLUE: Color = [0, 0, 255, 255];

    /// The color of each letter, as one letter: `.` is that of the text.
    fn seen(i: &Inks, text: &str) -> String {
        let one = |(at, _): (usize, char)| match i.of(at) {
            None => '.',
            Some(RED) => 'r',
            Some(_) => 'b',
        };
        text.char_indices().map(one).collect()
    }

    #[test]
    fn parts_are_painted_over_each_other() {
        let mut i = Inks::default();
        let text = "0123456789";
        i.paint(2, 8, RED, INK);
        i.paint(4, 6, BLUE, INK);
        assert_eq!(seen(&i, text), "..rrbbrr..");
        i.paint(6, 7, BLUE, INK);
        assert_eq!(i.runs().count(), 3);
        i.paint(3, 5, INK, INK);
        assert_eq!(seen(&i, text), "..r..bbr..");
        assert_eq!(seen(&i.part(5, 3), "567"), "bbr");
        i.paint(0, 10, INK, INK);
        assert!(i.is_empty());
    }

    #[test]
    fn colors_stay_at_their_letters() {
        for (old, new, is) in [
            // Written in front of it, at its end, in the middle and far behind it.
            ("ein rotes Wort", "nur ein rotes Wort", "........rrrrr....."),
            ("ein rotes Wort", "ein roteste Wort", "....rrrrrrr....."),
            ("ein rotes Wort", "ein röstes Wort", "....rrrrrr....."),
            ("ein rotes Wort", "ein rotes Wort da", "....rrrrr........"),
            // Something else in its place, a part of it is gone, and all of it.
            ("ein rotes Wort", "ein blau Wort", "....rrrr....."),
            ("ein rotes Wort", "ein ros Wort", "....rrr....."),
            ("ein rotes Wort", "ein  Wort", "........."),
            ("ein rotes Wort", "", ""),
            // In several places at once.
            (
                "ein rotes Wort",
                "nur ein rotes und Wort",
                "........rrrrrrrrr.....",
            ),
            ("ein rotes Wort", "kein rostes Wert", ".....rrrrrr....."),
        ] {
            let mut i = Inks::default();
            i.paint(4, 9, RED, INK);
            i.follow(old, new);
            assert_eq!(seen(&i, new), is, "{new}");
            assert!(
                i.runs()
                    .all(|r| new.is_char_boundary(r.0) && new.is_char_boundary(r.1))
            );
        }
    }

    #[test]
    fn words_beside_a_colored_one_are_apart() {
        for (new, typed, said) in [
            ("so rot", "rrrrrr", "...rrr"),
            ("hochrot", "rrrrrrr", "rrrrrrr"),
            ("rot und so", "rrrrrrrrrr", "rrr......."),
            ("rotes", "rrrrr", "rrrrr"),
            ("so rot und", "rrrrrrrrrr", "...rrr...."),
        ] {
            let mut i = Inks::default();
            i.paint(0, 3, RED, INK);
            let mut k = i.clone();
            i.follow("rot", new);
            k.follow_words("rot", new);
            assert_eq!([seen(&i, new), seen(&k, new)], [typed, said], "{new}");
        }
        // Between two of the same color it is one of them.
        let mut i = Inks::default();
        i.paint(0, 7, RED, INK);
        i.follow_words("rot rot", "rot und rot");
        assert_eq!(seen(&i, "rot und rot"), "rrrrrrrrrrr");
    }

    /// Whatever the letters are made of, each part is found again in their colors.
    #[test]
    fn colors_are_read_from_the_strokes() {
        for text in [
            "Zwei Wörter, äöü; und\nnoch eine Zeile",
            "漢字かな交じり文と続き",
            "שלום עולם וכל השאר",
            "Hi 😀 du und 👍 ich",
        ] {
            let layout = Layout::new(text, 9.0);
            let marks: Vec<usize> = text.char_indices().map(|c| c.0).collect();
            for (a, b) in [(0, 2), (3, 7), (5, marks.len() - 1)] {
                let mut i = Inks::default();
                i.paint(marks[a], marks[b], RED, INK);
                let of = |n: usize| i.of(layout.cells[n].from).unwrap_or(INK);
                let colors: Vec<Color> = layout.cells_of_lines().into_iter().map(of).collect();
                assert_eq!(colors.len(), layout.lines.len());
                let (base, read) = Inks::read(&layout, &colors, Some(INK));
                assert_eq!(base, Some(INK));
                for (l, cell) in layout.lines.iter().zip(layout.cells_of_lines()) {
                    let at = layout.cells[cell].from;
                    let same = read.of(at) == i.of(at) || l.emoji.is_some();
                    assert!(same, "{text}: byte {at} of {a} to {b}");
                }
                assert!(Inks::read(&layout, &colors[1..], None).1.is_empty());
            }
        }
    }
}

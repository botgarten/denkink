//! Finds texts, places and layers by a few letters. Exact finds come first, then those with a wrong
//! or missing letter, then those that only have the letters in this order.

use std::ops::Range;

/// What was found, and what to do with it.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// The keys of its strokes, and the name of its layer if that says anything.
    Text(Vec<u64>, Option<String>),
    Place(usize),
    Layer(u16),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub kind: Kind,
    pub name: String,
    /// In a layer that is not shown.
    pub hidden: bool,
    /// Simple letters, each with where it comes from in `name`.
    plain: Vec<(char, u32)>,
    /// Which letters there are, to skip quickly what cannot match.
    has: u64,
}

/// One line of the results.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub entry: usize,
    /// The part of the name that is shown, and what to emphasize in it, in bytes.
    pub shown: String,
    pub marks: Vec<Range<usize>>,
}

#[derive(Default)]
pub struct Search {
    pub entries: Vec<Entry>,
    pub hits: Vec<Hit>,
    /// The hit that is chosen.
    pub at: usize,
    /// The view has gone to it.
    pub seen: bool,
    /// How many there are, also those that are not listed.
    pub count: usize,
    /// The drawing has been asked what there is.
    pub ready: bool,
}

/// Nobody looks at more.
const LISTED: usize = 60;
/// Letters of a long text that are shown.
const SHOWN: usize = 54;

/// Without accents, in lower case. One letter can become two.
fn simple(c: char, mut out: impl FnMut(char)) {
    for c in c.to_lowercase() {
        match c {
            'ä' | 'à' | 'á' | 'â' | 'ã' | 'å' | 'ą' => out('a'),
            'ç' | 'ć' | 'č' => out('c'),
            'ď' => out('d'),
            'è' | 'é' | 'ê' | 'ë' | 'ę' | 'ě' => out('e'),
            'ğ' => out('g'),
            'ì' | 'í' | 'î' | 'ï' | 'ı' => out('i'),
            'ł' => out('l'),
            'ñ' | 'ń' | 'ň' => out('n'),
            'ö' | 'ò' | 'ó' | 'ô' | 'õ' | 'ø' => out('o'),
            'ř' => out('r'),
            'ś' | 'š' | 'ş' => out('s'),
            'ť' => out('t'),
            'ü' | 'ù' | 'ú' | 'û' | 'ů' => out('u'),
            'ý' | 'ÿ' => out('y'),
            'ź' | 'ż' | 'ž' => out('z'),
            'ё' => out('е'),
            'ß' => "ss".chars().for_each(&mut out),
            'æ' => "ae".chars().for_each(&mut out),
            'œ' => "oe".chars().for_each(&mut out),
            // Parts of an accent on its own.
            '\u{300}'..='\u{36f}' => {}
            c => out(c),
        }
    }
}

fn bit(c: char) -> u64 {
    1 << (u32::from(c) % 64)
}

impl Entry {
    pub fn new(kind: Kind, name: String, hidden: bool) -> Self {
        let mut plain = Vec::with_capacity(name.len());
        for (i, c) in (0..).zip(name.char_indices()).map(|(_, c)| c) {
            simple(c, |c| {
                plain.push((if c.is_whitespace() { ' ' } else { c }, i as u32));
            });
        }
        let has = plain.iter().fold(0, |a, c| a | bit(c.0));
        Self {
            kind,
            name,
            hidden,
            plain,
            has,
        }
    }

    fn begins_word(&self, i: usize) -> bool {
        i == 0 || !self.plain[i - 1].0.is_alphanumeric() && self.plain[i].0.is_alphanumeric()
    }

    fn ends_word(&self, end: usize) -> bool {
        self.plain.get(end).is_none_or(|c| !c.0.is_alphanumeric())
    }

    /// How well a word fits, and the letters it fits to.
    fn rate(&self, word: &Word) -> Option<(f64, Vec<usize>)> {
        let missing = (word.has & !self.has).count_ones() as usize;
        let n = word.letters.len();
        if missing > word.errors {
            return None;
        }
        let place = |from: usize, to: usize| {
            let begins = if self.begins_word(from) { 26.0 } else { 0.0 };
            let ends = if self.ends_word(to) { 10.0 } else { 0.0 };
            // Of equal ones the first.
            begins + ends - (from as f64 / 40.0).min(6.0)
        };
        if missing == 0 {
            let all = self.plain.windows(n).enumerate();
            let same = all.filter(|(_, w)| w.iter().zip(&word.letters).all(|(a, b)| a.0 == *b));
            let best = same
                .map(|(i, _)| (100.0 + place(i, i + n), i))
                .max_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((score, i)) = best {
                return Some((score, (i..i + n).collect()));
            }
        }
        let near = self.nearly(word).map(|(errors, at)| {
            let score = 72.0 - 16.0 * errors as f64 + place(at.start, at.end) * 0.6;
            (score, at.collect::<Vec<_>>())
        });
        let loose = (missing == 0).then(|| self.loosely(word)).flatten();
        match (near, loose) {
            (Some(a), Some(b)) => Some(if a.0 >= b.0 { a } else { b }),
            (a, b) => a.or(b),
        }
    }

    /// The part with the fewest wrong, missing, additional or swapped letters, if few enough.
    fn nearly(&self, word: &Word) -> Option<(usize, Range<usize>)> {
        if word.errors == 0 {
            return None;
        }
        let n = word.letters.len();
        // For each letter of the word: errors up to there, and where that part begins.
        let first: Vec<(usize, usize)> = (0..=n).map(|i| (i, 0)).collect();
        let (mut older, mut last) = (first.clone(), first);
        let mut now = last.clone();
        let mut best: Option<(usize, f64, Range<usize>)> = None;
        for (j, &(c, _)) in self.plain.iter().enumerate() {
            now[0] = (0, j + 1);
            for i in 1..=n {
                let right = word.letters[i - 1] == c;
                let mut b = (last[i - 1].0 + usize::from(!right), last[i - 1].1);
                for o in [(now[i - 1].0 + 1, now[i - 1].1), (last[i].0 + 1, last[i].1)] {
                    if o.0 < b.0 {
                        b = o;
                    }
                }
                let swapped = i > 1
                    && j > 0
                    && word.letters[i - 2] == c
                    && word.letters[i - 1] == self.plain[j - 1].0;
                if swapped && older[i - 2].0 + 1 < b.0 {
                    b = (older[i - 2].0 + 1, older[i - 2].1);
                }
                now[i] = b;
            }
            let (errors, from) = now[n];
            if errors <= word.errors && from <= j {
                let whole = f64::from(u8::from(self.begins_word(from)))
                    + f64::from(u8::from(self.ends_word(j + 1))) * 0.5;
                let better = best.as_ref().is_none_or(|b| (errors, -whole) < (b.0, -b.1));
                if better {
                    best = Some((errors, whole, from..j + 1));
                }
            }
            std::mem::swap(&mut older, &mut last);
            std::mem::swap(&mut last, &mut now);
        }
        // With most of a short word wrong, everything would be similar.
        best.map(|(errors, _, at)| (errors, at))
    }

    /// The letters in this order, not far from each other: "gpl" for "Gartenplan".
    fn loosely(&self, word: &Word) -> Option<(f64, Vec<usize>)> {
        let n = word.letters.len();
        if n < 2 {
            return None;
        }
        let reach = n * 5 + 6;
        let mut best: Option<(f64, Vec<usize>)> = None;
        let starts = (0..self.plain.len()).filter(|&i| self.plain[i].0 == word.letters[0]);
        for start in starts.filter(|&i| self.begins_word(i)) {
            let mut at = vec![start];
            for c in &word.letters[1..] {
                let from = at[at.len() - 1] + 1;
                let to = (start + reach).min(self.plain.len());
                let next = |i: &usize| self.plain[*i].0 == *c;
                // Rather at the beginning of a word.
                let word_start = (from..to).find(|i| next(i) && self.begins_word(*i));
                let Some(i) = word_start.or_else(|| (from..to).find(next)) else {
                    break;
                };
                at.push(i);
            }
            if at.len() < n {
                continue;
            }
            let words = at.iter().filter(|&&i| self.begins_word(i)).count() as f64;
            let gaps = (at[n - 1] - start + 1 - n) as f64;
            let score = 34.0 + 12.0 * words / n as f64 - 14.0 * gaps / reach as f64;
            if best.as_ref().is_none_or(|b| score > b.0) {
                best = Some((score, at));
            }
        }
        best
    }

    /// The line of the name with these letters, cut to what fits.
    fn show(&self, letters: &[usize]) -> (String, Vec<Range<usize>>) {
        let mut at: Vec<usize> = letters.iter().map(|&i| self.plain[i].1 as usize).collect();
        at.sort_unstable();
        at.dedup();
        let first = at.first().copied().unwrap_or(0);
        let lines = |c: char| c == '\n' || c == '\r';
        let mut from = self.name[..first].rfind(lines).map_or(0, |i| i + 1);
        let to = self.name[first..]
            .find(lines)
            .map_or(self.name.len(), |i| first + i);
        let mut out = String::new();
        // So that some words before it can be seen, but the find is always there.
        let before = self.name[from..first].chars().count();
        let line = self.name[from..to].chars().count();
        if line > SHOWN && before > SHOWN / 2 {
            let skip = before - SHOWN / 3;
            let cut = self.name[from..]
                .char_indices()
                .nth(skip)
                .map_or(0, |c| c.0);
            let space = self.name[from + cut..first].find(' ').map_or(0, |i| i + 1);
            from += cut + space;
            out.push('…');
        }
        let mut marks: Vec<Range<usize>> = Vec::new();
        for (count, (i, c)) in self.name[from..to].char_indices().enumerate() {
            if count >= SHOWN {
                out.push('…');
                break;
            }
            let start = out.len();
            out.push(if c.is_whitespace() { ' ' } else { c });
            if at.binary_search(&(from + i)).is_ok() {
                match marks.last_mut().filter(|m| m.end == start) {
                    Some(m) => m.end = out.len(),
                    None => marks.push(start..out.len()),
                }
            }
        }
        (out, marks)
    }
}

struct Word {
    letters: Vec<char>,
    has: u64,
    errors: usize,
}

impl Search {
    /// Everything there is, with nothing to look for yet.
    pub fn begin(&mut self, entries: Vec<Entry>) {
        (self.entries, self.ready) = (entries, true);
        self.look_for("");
    }

    pub fn look_for(&mut self, text: &str) {
        (self.at, self.seen) = (0, false);
        let mut words: Vec<Word> = Vec::new();
        for w in text.split_whitespace() {
            let mut letters = Vec::new();
            w.chars().for_each(|c| simple(c, |c| letters.push(c)));
            if letters.is_empty() {
                continue;
            }
            words.push(Word {
                has: letters.iter().fold(0, |a, c| a | bit(*c)),
                errors: match letters.len() {
                    0..=3 => 0,
                    4..=7 => 1,
                    _ => 2,
                },
                letters,
            });
        }
        let mut found: Vec<(f64, usize, Vec<usize>)> = Vec::new();
        'entries: for (i, e) in self.entries.iter().enumerate() {
            let (mut sum, mut letters) = (0.0, Vec::new());
            for w in &words {
                let Some((score, at)) = e.rate(w) else {
                    continue 'entries;
                };
                sum += score;
                letters.extend(at);
            }
            let mut score = sum / words.len().max(1) as f64;
            if !words.is_empty() {
                // A name that says little else is meant rather than a long text.
                let used = letters.len() as f64 / e.plain.len().max(1) as f64;
                score += 10.0 * used.min(1.0);
                if !matches!(e.kind, Kind::Text(..)) {
                    score += 4.0;
                }
            }
            if e.hidden {
                score -= 3.0;
            }
            found.push((score, i, letters));
        }
        self.count = found.len();
        // Without anything to look for, in the order they came.
        if !words.is_empty() {
            found.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        }
        found.truncate(LISTED);
        let hits = found.into_iter().map(|(_, entry, letters)| {
            let (shown, marks) = self.entries[entry].show(&letters);
            Hit {
                entry,
                shown,
                marks,
            }
        });
        self.hits = hits.collect();
    }

    /// To the next or the previous hit, round and round.
    pub fn step(&mut self, next: bool) {
        let n = self.hits.len();
        if n > 0 {
            // The first one is only looked at at first.
            let by = if !self.seen && next {
                0
            } else if next {
                1
            } else {
                n - 1
            };
            self.at = (self.at + by) % n;
        }
    }

    pub fn chosen(&self) -> Option<&Entry> {
        self.hits.get(self.at).map(|h| &self.entries[h.entry])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(names: &[&str]) -> Search {
        let mut s = Search::default();
        let one = |n: &&str| Entry::new(Kind::Place(0), n.to_string(), false);
        s.begin(names.iter().map(one).collect());
        s
    }

    fn found(s: &mut Search, text: &str) -> Vec<String> {
        s.look_for(text);
        s.hits.iter().map(|h| h.shown.clone()).collect()
    }

    #[test]
    fn the_best_comes_first() {
        let mut s = with(&[
            "Einkaufen für die Gartenparty",
            "Plan",
            "Hochbeet bauen",
            "Gartenplan 2027",
            "Der alte Garten",
            "Straße nach Köln",
        ]);
        assert_eq!(found(&mut s, "").len(), 6);
        assert_eq!(found(&mut s, "garten")[0], "Der alte Garten");
        assert_eq!(found(&mut s, "garten").len(), 3);
        assert_eq!(found(&mut s, "plan")[..2], ["Plan", "Gartenplan 2027"]);
        // Several words in any order, and without accents or capitals.
        assert_eq!(found(&mut s, "2027 GART"), ["Gartenplan 2027"]);
        assert_eq!(found(&mut s, "strasse koln"), ["Straße nach Köln"]);
        assert_eq!(found(&mut s, "fur"), ["Einkaufen für die Gartenparty"]);
        // Wrong, missing, additional and swapped letters.
        for typo in ["hochbeat", "hochbet", "hochbeeet", "hochebet", "bauenn"] {
            assert_eq!(
                found(&mut s, typo).first().map(String::as_str),
                Some("Hochbeet bauen"),
                "{typo}"
            );
        }
        assert_eq!(found(&mut s, "gpl"), ["Gartenplan 2027"]);
        assert_eq!(found(&mut s, "hb")[0], "Hochbeet bauen");
        assert!(found(&mut s, "xyz").is_empty() && s.chosen().is_none());
        assert!(found(&mut s, "zebra").is_empty());
    }

    #[test]
    fn the_find_is_shown_and_marked() {
        let long = format!(
            "Erste Zeile\n{} die Tomaten gießen {}",
            "viele Worte ".repeat(12),
            "und mehr ".repeat(20)
        );
        let mut s = with(&[&long, "Größe"]);
        s.look_for("tomaten giessen");
        let h = &s.hits[0];
        let marked: Vec<&str> = h.marks.iter().map(|m| &h.shown[m.clone()]).collect();
        assert_eq!(marked, ["Tomaten", "gießen"]);
        assert!(h.shown.starts_with('…') && h.shown.ends_with('…'));
        assert!(h.shown.chars().count() <= SHOWN + 2);
        s.look_for("gros");
        assert_eq!(
            (&s.hits[0].shown[..], &s.hits[0].marks[..]),
            ("Größe", &[0..6][..])
        );
    }

    #[test]
    fn it_goes_round_and_round() {
        let mut s = with(&["a1", "a2", "a3"]);
        s.look_for("a");
        s.step(true);
        assert_eq!(s.at, 0);
        s.seen = true;
        s.step(true);
        assert_eq!(s.at, 1);
        s.step(false);
        s.step(false);
        assert_eq!(s.at, 2);
        s.step(true);
        assert_eq!(s.at, 0);
    }

    #[test]
    fn thousands_of_texts_take_no_time() {
        let words = [
            "Garten", "Hochbeet", "Rechnung", "Skizze", "Straße", "Projekt", "Notiz", "Idee",
        ];
        let mut s = Search::default();
        let text = |i: usize| {
            let all = (0..12).map(|k| words[(i * 7 + k * k * 3 + i / 9) % 8]);
            all.collect::<Vec<_>>().join(" ") + &format!(" {i}")
        };
        s.begin(
            (0..5000)
                .map(|i| Entry::new(Kind::Place(i), text(i), false))
                .collect(),
        );
        for look in ["g", "garten", "rechnugn", "skz", "4711"] {
            let start = std::time::Instant::now();
            s.look_for(look);
            let ms = start.elapsed().as_secs_f64() * 1e3;
            println!("{look}: {} in {ms:.1} ms", s.count);
            assert!(!s.hits.is_empty(), "{look}");
            // Without optimization, and beside all other tests.
            assert!(ms < 1000.0, "{look}: {ms} ms");
        }
        assert!(s.hits[0].shown.contains("4711"));
    }
}

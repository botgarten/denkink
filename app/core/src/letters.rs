//! Lines of text in any script. Rune chooses the fonts, joins and orders the letters, and breaks the lines; `middle` makes
//! strokes of what it chose. Letters of our own are a font for it, see `pen_font`, so that it knows how wide they are.
//!
//! Only texts with letters that `font` does not have come here. All others look the same on every computer, and are laid
//! out without any font.

use crate::font::{self, Cell, LINE, Layout, Line};
use crate::middle::{self, Way};
use rune_core::tok::TextStyle;
use rune_font::{F2Dot14, FontRef, GlyphId, GlyphScratch, OutlineSink};
use rune_text::{FontConfig, RichLayoutOptions, TextSystem};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

type P = [f64; 2];

/// Letters are laid out with this height. Fonts are made for it, and so many times larger there is nothing to round.
const SIZE: f32 = 20.0;
const TIMES: f32 = 8.0;
const EM: f64 = (SIZE * TIMES) as f64;
/// The name of our own letters among the fonts.
const PEN: &str = "Denkink Pen";
/// Units of our own font for the height of a letter.
const UNITS: f64 = 1000.0;
/// So many glyphs are remembered, and so many texts.
const GLYPHS: usize = 20_000;
const TEXTS: usize = 24;

/// Chinese characters of PingFang come without outlines, so others are asked first. Hiragino Sans GB has the traditional
/// ones as well.
#[cfg(target_os = "macos")]
const CHINESE: &str = "Hiragino Sans GB, Heiti SC, Songti SC, Arial Unicode MS";
#[cfg(target_os = "macos")]
const JAPANESE: &str = "Hiragino Sans, Hiragino Kaku Gothic ProN, Hiragino Sans GB";
/// The fonts that macOS would take for these say that they are only for looking and printing. These may be embedded in what
/// one goes on working at. Geeza Pro may, too, but has thin letters beside thick ones.
#[cfg(target_os = "macos")]
const FREER: [([u8; 4], &str); 5] = [
    (*b"Arab", "Arial Unicode MS"),
    (*b"Deva", "Kohinoor Devanagari"),
    (*b"Beng", "Kohinoor Bangla"),
    (*b"Taml", "Tamil Sangam MN"),
    (*b"Telu", "Kohinoor Telugu"),
];
/// For letters that the first choice has no outlines of.
const OTHERS: [&str; 6] = [
    "Noto Sans",
    "Noto Sans CJK SC",
    "Arial Unicode MS",
    "Segoe UI",
    "Microsoft YaHei",
    "DejaVu Sans",
];

/// What goes around a glyph, with curves as short straight lines, in heights of a letter and with y down.
#[derive(Default)]
struct Rings {
    all: Vec<Vec<P>>,
    at: P,
    by: f64,
}

impl Rings {
    fn point(&self, x: f32, y: f32) -> P {
        [f64::from(x) * self.by, -f64::from(y) * self.by]
    }

    fn curve(&mut self, z: [P; 4]) {
        if let Some(r) = self.all.last_mut() {
            r.extend((1..=10).map(|i| middle::on(&z, f64::from(i) / 10.0)));
        }
        self.at = z[3];
    }
}

impl OutlineSink for Rings {
    fn move_to(&mut self, x: f32, y: f32) {
        self.at = self.point(x, y);
        self.all.push(vec![self.at]);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.at = self.point(x, y);
        if let Some(r) = self.all.last_mut() {
            r.push(self.at);
        }
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (a, c, b) = (self.at, self.point(cx, cy), self.point(x, y));
        let near = |p: P| [0, 1].map(|i| p[i] + (c[i] - p[i]) * 2.0 / 3.0);
        self.curve([a, near(a), near(b), b]);
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let z = [
            self.at,
            self.point(ax, ay),
            self.point(bx, by),
            self.point(x, y),
        ];
        self.curve(z);
    }

    fn close(&mut self) {}
}

/// Which face, and how it is set: its bytes, its place in the file, and its axes.
type Face = (usize, u32, Vec<i16>);
/// Glyphs that hang together, and where each of them is, in thousandths.
type Group = Vec<(u32, [i32; 2])>;

struct Fonts {
    system: TextSystem,
    /// For Japanese, Chinese characters look a little different.
    #[cfg(target_os = "macos")]
    japanese: bool,
    /// Scripts whose first font has no outlines, and how many of `OTHERS` were tried.
    poor: HashMap<[u8; 4], usize>,
    rings: HashMap<(Face, u32), Rc<Vec<Vec<P>>>>,
    groups: HashMap<(Face, Group), Rc<Vec<Way>>>,
    texts: Vec<(Arc<str>, u64, Layout)>,
}

thread_local! {
    /// With the fonts of the system. Finding them takes a moment, so it is kept.
    static FONTS: RefCell<Option<Fonts>> = const { RefCell::new(None) };
}

/// A text with letters that we do not have ourselves, for letters of height 1. None: it could not be laid out.
pub fn layout(text: &str, wrap: f64) -> Option<Layout> {
    FONTS.with_borrow_mut(|f| f.get_or_insert_with(Fonts::new).layout(text, wrap))
}

impl Fonts {
    fn new() -> Self {
        let config = FontConfig::new()
            .with_font(pen_font())
            .bundled_fonts(true)
            .families(PEN, PEN);
        #[cfg(target_os = "macos")]
        let config = FREER.iter().fold(
            config.script_fallback(*b"Hani", CHINESE),
            |config, (script, name)| config.script_fallback(*script, *name),
        );
        Self {
            system: TextSystem::with_config(config),
            #[cfg(target_os = "macos")]
            japanese: false,
            poor: HashMap::new(),
            rings: HashMap::new(),
            groups: HashMap::new(),
            texts: Vec::new(),
        }
    }

    fn layout(&mut self, text: &str, wrap: f64) -> Option<Layout> {
        let known = |t: &(Arc<str>, u64, Layout)| t.1 == wrap.to_bits() && &*t.0 == text;
        if let Some(i) = self.texts.iter().position(known) {
            let found = self.texts.remove(i);
            self.texts.push(found);
            return self.texts.last().map(|t| t.2.clone());
        }
        #[cfg(target_os = "macos")]
        {
            let kana = text.chars().any(|c| matches!(c, '\u{3041}'..='\u{30ff}'));
            if kana != self.japanese {
                self.japanese = kana;
                let fonts = if kana { JAPANESE } else { CHINESE };
                self.system.set_script_fallback(*b"Hani", fonts);
            }
        }
        // Another font for letters that came without outlines. Each script has only so many.
        let mut made = self.made(text, wrap)?;
        for _ in 0..OTHERS.len() {
            let lacks = made.1.clone();
            let mut any = false;
            for script in lacks {
                let tried = self.poor.entry(script).or_insert(0);
                if let Some(name) = OTHERS.get(*tried) {
                    *tried += 1;
                    any |= self.system.set_script_fallback(script, name);
                }
            }
            if !any {
                break;
            }
            made = self.made(text, wrap)?;
        }
        if self.texts.len() >= TEXTS {
            self.texts.remove(0);
        }
        self.texts
            .push((text.into(), wrap.to_bits(), made.0.clone()));
        Some(made.0)
    }

    /// The text, and the scripts of letters that there are no outlines of.
    fn made(&mut self, text: &str, wrap: f64) -> Option<(Layout, HashSet<[u8; 4]>)> {
        let wide = (wrap > 0.0).then_some((wrap * EM) as f32);
        let style = TextStyle::new(SIZE, 400.0);
        let options = RichLayoutOptions::new().wrap_anywhere();
        self.system.begin_frame();
        let laid = self
            .system
            .layout_rich_with(text, &[], style, TIMES, wide, options);
        let mut out = Set {
            lines: Vec::new(),
            cells: Vec::new(),
            lacks: HashSet::new(),
            rows: Vec::new(),
        };
        for (row, line) in laid.lines().enumerate() {
            out.rows.push(line.text_range().end);
            for run in line.glyph_runs() {
                self.set_run(text, run, row, &mut out);
            }
        }
        out.into_layout(text)
    }

    fn set_run(&mut self, text: &str, run: rune_text::GlyphRunView<'_>, row: usize, out: &mut Set) {
        let down = row as f64 * LINE;
        let back = run.is_rtl();
        let face = run.font();
        let bytes: &[u8] = face.blob.as_ref();
        let Ok(font) = FontRef::from_index(bytes, face.index) else {
            return;
        };
        let ours = font
            .name()
            .ok()
            .and_then(|n| n.family_name())
            .is_some_and(|n| n == PEN);
        let coords = run.normalized_coords();
        let key: Face = (bytes.as_ptr() as usize, face.index, coords.to_vec());
        let coords: Vec<F2Dot14> = coords.iter().map(|v| F2Dot14::from_raw(*v)).collect();
        let by = font
            .head()
            .map_or(1e-3, |h| 1.0 / f64::from(h.units_per_em));

        // What is where, for the caret, and whatever is not of a font.
        let start = f64::from(run.offset()) / EM;
        let mut edge = start;
        let mut foreign: Vec<std::ops::Range<usize>> = Vec::new();
        for c in run.visual_clusters() {
            let (range, wide) = (c.text_range(), f64::from(c.advance()) / EM);
            let x = [edge, edge + wide];
            edge += wide;
            let Some(part) = text.get(range.clone()) else {
                continue;
            };
            if part.starts_with(['\n', '\r']) {
                continue;
            }
            out.cells.push(Cell {
                from: range.start,
                to: range.end,
                x,
                y: down,
                back,
            });
            if font::is_emoji(part) {
                out.lines.push(font::emoji(part, (x[0] + x[1]) / 2.0, down));
            } else if ours {
                let mut at = x[0];
                for c in part.chars() {
                    out.lines.extend(font::letter(c, [at, down]));
                    at += font::width(c);
                }
            } else if !part.trim().is_empty() {
                foreign.push(range);
            }
        }
        if ours || foreign.is_empty() {
            return;
        }

        let base = f64::from(run.baseline());
        let joined = text[foreign[0].clone()].chars().any(hangs_together);
        let mut group: Option<(Group, P, f64)> = None;
        let mut groups: Vec<(Group, P)> = Vec::new();
        let mut empty = true;
        for g in run.positioned_glyphs() {
            let at = [f64::from(g.x) / EM, (f64::from(g.y) - base) / EM];
            let rings = self
                .rings
                .entry((key.clone(), g.id))
                .or_insert_with(|| {
                    let mut out = Rings {
                        by,
                        ..Rings::default()
                    };
                    let mut scratch = GlyphScratch::default();
                    let id = GlyphId::new(g.id as u16);
                    let _ = font.outline_glyph(id, &coords, &mut scratch, &mut out);
                    Rc::new(if g.id == 0 { Vec::new() } else { out.all })
                })
                .clone();
            let x = || rings.iter().flatten().map(|p| p[0]);
            let (Some(left), Some(right)) = (x().reduce(f64::min), x().reduce(f64::max)) else {
                continue;
            };
            empty = false;
            // Letters that touch are drawn in one go, or there would be a gap between round ends.
            if let Some((all, from, edge)) = &mut group
                && joined
                && at[0] + left < *edge + 0.012
            {
                let off = [0, 1].map(|i| ((at[i] - from[i]) * 1000.0).round() as i32);
                all.push((g.id, off));
                *edge = edge.max(at[0] + right);
                continue;
            }
            groups.extend(group.take().map(|g| (g.0, g.1)));
            group = Some((vec![(g.id, [0; 2])], at, at[0] + right));
        }
        groups.extend(group.map(|g| (g.0, g.1)));
        if empty {
            out.lacks.extend(foreign.iter().filter_map(|r| {
                let c = text[r.clone()].chars().next()?;
                rune_text::fonts::script_fonts::char_script_tag(c, &Default::default())
            }));
            for r in foreign {
                if let Some(c) = out.cells.iter().rev().find(|c| c.from == r.start) {
                    out.lines.extend(font::missing_at([c.x[0], down]));
                }
            }
            return;
        }
        for (group, at) in groups {
            let ways = self.strokes(&key, group);
            out.lines.extend(ways.iter().map(|w| {
                let points = w.points.iter();
                Line {
                    points: points
                        .map(|p| [p[0] + at[0], p[1] + at[1] + down])
                        .collect(),
                    handles: w.handles.clone(),
                    emoji: None,
                    thick: w.thick,
                }
            }));
        }
    }

    fn strokes(&mut self, face: &Face, group: Group) -> Rc<Vec<Way>> {
        if let Some(w) = self.groups.get(&(face.clone(), group.clone())) {
            return w.clone();
        }
        let mut all: Vec<Vec<P>> = Vec::new();
        for (id, off) in &group {
            let off = off.map(|v| f64::from(v) / 1000.0);
            if let Some(r) = self.rings.get(&(face.clone(), *id)) {
                all.extend(
                    r.iter()
                        .map(|r| r.iter().map(|p| [p[0] + off[0], p[1] + off[1]]).collect()),
                );
            }
        }
        let made = Rc::new(middle::strokes_of(&all, font::WIDTH));
        if self.groups.len() > GLYPHS {
            self.groups.clear();
            self.rings.clear();
        }
        self.groups.insert((face.clone(), group), made.clone());
        made
    }
}

/// Letters of these scripts are written in one go, or hang on one line.
fn hangs_together(c: char) -> bool {
    matches!(u32::from(c),
        0x600..=0x8ff | 0xfb50..=0xfdff | 0xfe70..=0xfeff // Arabic and its relatives
        | 0x900..=0xa7f | 0x1800..=0x18af | 0xa8e0..=0xa8ff // Hindi, Bengali, Punjabi, Mongolian
    )
}

/// What has been set so far.
struct Set {
    lines: Vec<Line>,
    cells: Vec<Cell>,
    lacks: HashSet<[u8; 4]>,
    /// Of each row: the byte that it ends with.
    rows: Vec<usize>,
}

impl Set {
    fn into_layout(mut self, text: &str) -> Option<(Layout, HashSet<[u8; 4]>)> {
        let rows = self.rows.len().max(1);
        // From the left edge of what is written, whichever way it goes.
        let mut ends: Vec<(usize, P)> = Vec::new();
        let edge = |cells: &[Cell], i: usize, f: fn(f64, f64) -> f64| {
            cells.iter().map(|c| c.x[i]).reduce(f)
        };
        let left = edge(&self.cells, 0, f64::min).unwrap_or(0.0);
        let shift = |x: f64| x - left;
        for c in &mut self.cells {
            c.x = c.x.map(shift);
        }
        for l in &mut self.lines {
            l.points.iter_mut().for_each(|p| p[0] = shift(p[0]));
        }
        let wide = edge(&self.cells, 1, f64::max).unwrap_or(0.0);
        // Where a caret stands after the last letter of a row that ends by itself.
        let mut from = 0;
        for (i, &end) in self.rows.iter().enumerate() {
            let y = i as f64 * LINE;
            let whole = text.get(from..end).unwrap_or_default();
            let hard = whole.ends_with('\n') || i + 1 == rows;
            from = end;
            let end = end - usize::from(whole.ends_with('\n'));
            if !hard {
                continue;
            }
            let own = self.cells.iter().filter(|c| c.y == y);
            let last = own.max_by_key(|c| c.to);
            let x = last.map_or(0.0, |c| if c.back { c.x[0] } else { c.x[1] });
            ends.push((end, [x, y]));
        }
        let back = self.cells.iter().min_by_key(|c| c.from);
        let back = back.is_some_and(|c| c.back);
        let layout = Layout::of(
            self.lines,
            self.cells,
            ends,
            [wide, (rows - 1) as f64 * LINE],
            back,
        );
        Some((layout, self.lacks))
    }
}

// --- Our own letters as a font ---

/// A font in which each of our letters is as wide as we draw it, and nothing can be seen.
fn pen_font() -> Vec<u8> {
    let mut letters: Vec<char> = font::own_letters().collect();
    letters.extend([' ', '\u{a0}']);
    letters.sort_unstable();
    letters.dedup();
    let units = |v: f64| (v * UNITS).round() as i32;
    let be16 = |v: i32| (v as i16).to_be_bytes();
    let count = letters.len() + 1;

    let mut head = Vec::new();
    for v in [1u32 << 16, 1 << 16, 0, 0x5f0f_3cf5] {
        head.extend(v.to_be_bytes());
    }
    head.extend(0u16.to_be_bytes());
    head.extend((UNITS as u16).to_be_bytes());
    head.extend([0; 16]);
    for v in [0, units(-0.25), units(1.0), units(0.95), 0, 8, 2, 0, 0] {
        head.extend(be16(v));
    }

    let mut hhea = Vec::from((1u32 << 16).to_be_bytes());
    for v in [units(0.95), units(-0.25), 0, units(1.2)] {
        hhea.extend(be16(v));
    }
    hhea.extend([0; 22]);
    hhea.extend((count as u16).to_be_bytes());

    let mut maxp = Vec::from((1u32 << 16).to_be_bytes());
    maxp.extend((count as u16).to_be_bytes());
    maxp.extend([0; 26]);

    let mut hmtx = Vec::new();
    for wide in std::iter::once(0.5).chain(letters.iter().map(|c| font::width(*c))) {
        hmtx.extend(be16(units(wide)));
        hmtx.extend(be16(0));
    }

    // One group for each letter.
    let mut cmap = Vec::new();
    for v in [0u16, 1, 3, 10] {
        cmap.extend(v.to_be_bytes());
    }
    cmap.extend(12u32.to_be_bytes());
    cmap.extend(12u16.to_be_bytes());
    cmap.extend(0u16.to_be_bytes());
    for v in [16 + 12 * letters.len(), 0, letters.len()] {
        cmap.extend((v as u32).to_be_bytes());
    }
    for (i, c) in letters.iter().enumerate() {
        for v in [u32::from(*c), u32::from(*c), i as u32 + 1] {
            cmap.extend(v.to_be_bytes());
        }
    }

    let mut pairs: Vec<(u32, i32)> = Vec::new();
    for (i, a) in letters.iter().enumerate() {
        for (k, b) in letters.iter().enumerate() {
            let by = units(font::kern(*a, *b));
            if by != 0 {
                pairs.push(((i as u32 + 1) << 16 | (k as u32 + 1), by));
            }
        }
    }
    // The length of this kind of table is a small number.
    pairs.truncate(10_900);
    let mut kern = Vec::new();
    let power = (pairs.len().max(1)).ilog2();
    let most = 6 << power;
    let size = 14 + 6 * pairs.len();
    for v in [
        0,
        1,
        0,
        size,
        1,
        pairs.len(),
        most,
        power as usize,
        6 * pairs.len() - most.min(6 * pairs.len()),
    ] {
        kern.extend((v as u16).to_be_bytes());
    }
    for (pair, by) in &pairs {
        kern.extend(pair.to_be_bytes());
        kern.extend(be16(*by));
    }

    let mut name = Vec::new();
    let text: Vec<u8> = PEN.encode_utf16().flat_map(u16::to_be_bytes).collect();
    for v in [0, 2, 6 + 12 * 2] {
        name.extend((v as u16).to_be_bytes());
    }
    for id in [1, 4] {
        for v in [3, 1, 0x409, id, text.len(), 0] {
            name.extend((v as u16).to_be_bytes());
        }
    }
    name.extend(&text);

    let mut os2 = vec![0u8; 96];
    let mut put = |at: usize, v: i32| os2[at..at + 2].copy_from_slice(&be16(v));
    put(0, 4);
    put(2, units(0.5));
    put(4, 400);
    put(6, 5);
    put(62, 0x40);
    put(64, 0x20);
    put(66, 0x7fff);
    put(68, units(0.95));
    put(70, units(-0.25));
    put(74, units(0.95));
    put(76, units(0.25));
    put(86, units(0.5));
    put(88, units(0.7));

    let mut post = vec![0u8; 32];
    post[1] = 3;
    let loca = vec![0u8; 2 * (count + 1)];
    // In the order of their names.
    let tables: [(&[u8; 4], Vec<u8>); 11] = [
        (b"OS/2", os2),
        (b"cmap", cmap),
        (b"glyf", vec![0; 4]),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"kern", kern),
        (b"loca", loca),
        (b"maxp", maxp),
        (b"name", name),
        (b"post", post),
    ];
    let mut out = Vec::from((1u32 << 16).to_be_bytes());
    for v in [tables.len() as u16, 128, 3, 48] {
        out.extend(v.to_be_bytes());
    }
    let mut at = 12 + 16 * tables.len();
    for (tag, data) in &tables {
        out.extend(*tag);
        let words = data.chunks(4).map(|c| {
            let mut w = [0; 4];
            w[..c.len()].copy_from_slice(c);
            u32::from_be_bytes(w)
        });
        out.extend(words.fold(0u32, u32::wrapping_add).to_be_bytes());
        out.extend((at as u32).to_be_bytes());
        out.extend((data.len() as u32).to_be_bytes());
        at += data.len().next_multiple_of(4);
    }
    for (_, data) in &tables {
        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    /// For looking at it: `OUT=folder cargo test -- letters::tests::pictures`.
    fn picture(name: &str, texts: &[&str], wrap: f64) {
        let Ok(out) = std::env::var("OUT") else {
            return;
        };
        let (mut all, mut y) = (String::new(), 1.2);
        for t in texts {
            let l = Layout::new(t, wrap);
            for line in l.lines.iter().filter(|l| l.emoji.is_none()) {
                let at = |p: P| format!("{:.4} {:.4}", p[0] + 0.3, p[1] + y);
                let _ = write!(all, "<path d='M{}", at(line.points[0]));
                for i in 1..line.points.len() {
                    let (a, b) = (line.points[i - 1], line.points[i]);
                    let (h, k) = (line.handles[i - 1], line.handles[i]);
                    let (c, d) = ([a[0] + h[2], a[1] + h[3]], [b[0] + k[0], b[1] + k[1]]);
                    let _ = write!(all, "C{} {} {}", at(c), at(d), at(b));
                }
                let _ = write!(all, "' stroke-width='{:.4}'/>", line.thick);
            }
            y += l.size[1] + 1.6;
        }
        let svg = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 {y:.2}'><rect width='24' height='{y:.2}' fill='white'/><g fill='none' stroke='#141b34' stroke-linecap='round' stroke-linejoin='round'>{all}</g></svg>"
        );
        std::fs::write(format!("{out}/{name}.svg"), svg).unwrap();
    }

    /// How many of these there are, and those of which some of the glyph is near no stroke, or some of the strokes are beside
    /// it. In hundredths.
    fn faults(all: impl Iterator<Item = u32>) -> (usize, Vec<(String, [f64; 2])>) {
        let mut fonts = Fonts::new();
        let (mut count, mut out) = (0, Vec::new());
        for c in all.filter_map(char::from_u32).map(String::from) {
            fonts.groups.clear();
            if fonts.layout(&c, 0.0).is_none() || fonts.groups.is_empty() {
                continue;
            }
            count += 1;
            for ((face, group), ways) in &fonts.groups {
                let rings = group.iter().flat_map(|(id, off)| {
                    let off = off.map(|v| f64::from(v) / 1000.0);
                    let r = &fonts.rings[&(face.clone(), *id)];
                    let one = move |r: &Vec<P>| -> Vec<P> {
                        r.iter().map(|p| [p[0] + off[0], p[1] + off[1]]).collect()
                    };
                    r.iter().map(one).collect::<Vec<_>>()
                });
                let w = middle::wrong(&rings.collect::<Vec<_>>(), ways);
                if w[0] > 0.02 || w[1] > 0.01 {
                    out.push((c.clone(), w.map(|v| (v * 1000.0).round() / 10.0)));
                }
            }
        }
        (count, out)
    }

    /// With the fonts of this computer, a part of all that there are. `ALL=1` takes more of them. With `EVERY_SCRIPT` a
    /// script that has no font is an error, so that nobody takes it for checked.
    #[test]
    fn strokes_are_where_the_letters_are() {
        let step = if std::env::var("ALL").is_ok() { 1 } else { 9 };
        let sets: [(&str, u32, u32, usize); 16] = [
            ("Chinese", 0x4e00, 0x6a00, 8 * step),
            ("more Chinese", 0x6a01, 0x8600, 8 * step),
            ("even more", 0x8601, 0x9fa5, 8 * step),
            ("Korean", 0xac00, 0xd7a3, 11 * step),
            ("Kana", 0x3041, 0x30fa, 1),
            ("Vietnamese", 0x1ea0, 0x1ef9, 1),
            ("Greek", 0x386, 0x3ce, 1),
            ("Arabic", 0x621, 0x64a, 1),
            ("Persian", 0x671, 0x6d3, 1),
            ("Hebrew", 0x5d0, 0x5ea, 1),
            ("Hindi", 0x905, 0x939, 1),
            ("Bengali", 0x985, 0x9b9, 1),
            ("Tamil", 0xb85, 0xbb9, 1),
            ("Thai", 0xe01, 0xe2e, 1),
            ("Georgian", 0x10d0, 0x10f0, 1),
            ("Kazakh and others", 0x490, 0x4e9, 1),
        ];
        let found = std::thread::scope(|s| {
            let one =
                |(name, from, to, step)| s.spawn(move || (name, faults((from..=to).step_by(step))));
            let all: Vec<_> = sets.map(one).into_iter().collect();
            all.into_iter()
                .map(|t| t.join().unwrap())
                .collect::<Vec<_>>()
        });
        for (name, (count, bad)) in &found {
            println!("{name}: {count}, {bad:?}");
        }
        if std::env::var("EVERY_SCRIPT").is_ok() {
            let none: Vec<_> = found.iter().filter(|f| f.1.0 == 0).map(|f| f.0).collect();
            assert!(none.is_empty(), "no font for {none:?}");
        }
        for (name, (count, bad)) in &found {
            // Whoever has no font for it has nothing to compare.
            let few = bad.iter().filter(|b| b.1[0] > 12.0 || b.1[1] > 6.0).count();
            assert!(
                few == 0 && bad.len() * 10 <= (*count).max(30),
                "{name}: {bad:?}"
            );
        }
    }

    /// Fonts of macOS that are only for looking and printing are not what these scripts get.
    #[cfg(target_os = "macos")]
    #[test]
    fn freer_fonts_are_taken() {
        for ((_, name), text) in FREER.iter().zip(["سلام", "नमस्ते", "বাংলা", "தமிழ்", "తెలుగు"])
        {
            let mut fonts = Fonts::new();
            let laid = fonts.system.layout_rich_with(
                text,
                &[],
                TextStyle::new(SIZE, 400.0),
                TIMES,
                None,
                RichLayoutOptions::new(),
            );
            let mut runs = 0;
            for run in laid.lines().flat_map(|l| l.glyph_runs()) {
                let face = run.font();
                let font = FontRef::from_index(face.blob.as_ref(), face.index).unwrap();
                let got = font.name().ok().and_then(|n| n.family_name()).unwrap();
                assert!(
                    got.trim_start_matches('.').starts_with(name),
                    "{text}: {got}"
                );
                runs += 1;
            }
            assert!(runs > 0, "{text}");
        }
    }

    #[test]
    fn pictures() {
        picture(
            "own",
            &[
                "Съешь ещё этих мягких французских",
                "булок, да выпей чаю. Её люблю, Львів, дім",
                "абвгґдеёєжзиіїйклмнопрстуфхцчшщъыьэюя",
                "АБВГҐДЕЁЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯ",
                "љњџђћ ЉЊЏЂЋ Ту Та То Ат Ау Гд Уд",
                "To AV We Ty fox. LT P. Ka vow \"Yo\" 1171",
                "Łódź Ägypten gepard quick brown fox",
            ],
            0.0,
        );
        picture(
            "foreign",
            &[
                "Hello 你好 こんにちは 漢字 안녕하세요 道葱書",
                "مرحبا بالعالم العربية ab 12",
                "שלום Hi עולם, 123 בבית",
                "नमस्ते दुनिया हिन्दी বাংলা தமிழ்",
                "สวัสดีชาวโลก ខ្មែរ ქართული հայերեն",
                "Tiếng Việt Γειά σου қазақ ґанок 😀 你😀",
            ],
            0.0,
        );
        picture("hard", &["ảỈủΜΦӍ", "ڱڴػ לנ ช", "蓁萁숀ঞ葱るꙮ"], 0.0);
        picture(
            "wrapped",
            &[
                "我们在无限的画布上思考。今天下雨，我们去博物馆看展览。",
                "مرحبا بالعالم العربية هذا نص طويل جدا",
                "Über 你好 we go\n\nשלום\n",
            ],
            8.0,
        );
    }
}

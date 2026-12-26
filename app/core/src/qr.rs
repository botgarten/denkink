//! A code that the camera of a phone can read, with some text in it. As in ISO/IEC 18004, only as much of it as an
//! invitation needs: bytes, and the two lower levels of correction.

use rune::Pixels;
use std::cell::RefCell;

/// Of each size, from the smallest on: how many bytes correct each block, and how many blocks there are.
const LOW: [(u8, u8); 20] = [
    (7, 1),
    (10, 1),
    (15, 1),
    (20, 1),
    (26, 1),
    (18, 2),
    (20, 2),
    (24, 2),
    (30, 2),
    (18, 4),
    (20, 4),
    (24, 4),
    (26, 4),
    (30, 4),
    (22, 6),
    (24, 6),
    (28, 6),
    (30, 6),
    (28, 7),
    (28, 8),
];
const MIDDLE: [(u8, u8); 20] = [
    (10, 1),
    (16, 1),
    (26, 1),
    (18, 2),
    (24, 2),
    (16, 4),
    (18, 4),
    (22, 4),
    (22, 5),
    (26, 5),
    (30, 5),
    (22, 8),
    (22, 9),
    (24, 9),
    (24, 10),
    (28, 10),
    (28, 11),
    (26, 13),
    (26, 14),
    (26, 16),
];

/// A square, row by row. True: dark.
pub struct Code {
    pub side: usize,
    dark: Vec<bool>,
}

impl Code {
    /// None: the text is too long.
    pub fn new(text: &str) -> Option<Self> {
        let fits = |table: &[(u8, u8); 20]| {
            (1..=20).find(|&v| text.len() * 8 + head(v) <= room(v, table[v - 1]) * 8)
        };
        let low = fits(&LOW)?;
        // Better correction if that does not make it larger.
        let (table, level) = match fits(&MIDDLE) == Some(low) {
            true => (&MIDDLE, 0),
            false => (&LOW, 1),
        };
        let bytes = with_correction(text.as_bytes(), low, table[low - 1]);
        let plain = Drawn::new(low);
        let all = (0..8).map(|mask| {
            let mut d = plain.clone();
            d.write(&bytes, mask);
            d.format(level, mask);
            d
        });
        // The one that a camera is least likely to mistake for something else.
        let best = all.min_by_key(Drawn::trouble)?;
        Some(Self {
            side: best.side,
            dark: best.dark,
        })
    }

    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        self.dark[y * self.side + x]
    }

    /// As a picture with the light edge that belongs to it: how wide it is, and its pixels.
    pub fn picture(&self, scale: usize) -> (u32, Vec<u8>) {
        const EDGE: usize = 4;
        let side = (self.side + 2 * EDGE) * scale;
        let mut px = vec![255; side * side * 4];
        for (i, p) in px.chunks_exact_mut(4).enumerate() {
            let [x, y] = [i % side, i / side].map(|v| (v / scale).wrapping_sub(EDGE));
            if x < self.side && y < self.side && self.is_dark(x, y) {
                p[..3].fill(0);
            }
        }
        (side as u32, px)
    }
}

/// As a picture for the window. It is made once, as long as the text is the same.
pub fn pixels(text: &str) -> Option<Pixels> {
    thread_local!(static LAST: RefCell<Option<(String, Pixels)>> = const { RefCell::new(None) });
    LAST.with_borrow_mut(|last| {
        if last.as_ref().is_none_or(|l| l.0 != text) {
            let (side, px) = Code::new(text)?.picture(8);
            *last = Some((text.into(), Pixels::from_rgba(side, side, px)));
        }
        last.as_ref().map(|l| l.1.clone())
    })
}

/// Bits before the text: what it is, and how long.
fn head(version: usize) -> usize {
    4 + if version < 10 { 8 } else { 16 }
}

/// Bytes for everything, with the correction.
fn all_bytes(v: usize) -> usize {
    let mut bits = (16 * v + 128) * v + 64;
    if v >= 2 {
        let n = v / 7 + 2;
        bits -= (25 * n - 10) * n - 55;
        if v >= 7 {
            bits -= 36;
        }
    }
    bits / 8
}

fn room(v: usize, (fix, blocks): (u8, u8)) -> usize {
    all_bytes(v) - usize::from(fix) * usize::from(blocks)
}

/// The product of two bytes, as this code counts.
fn times(a: u8, b: u8) -> u8 {
    let mut out = 0u8;
    for i in (0..8).rev() {
        out = (out << 1) ^ ((out >> 7) * 0x1d);
        out ^= (b >> i & 1) * a;
    }
    out
}

fn with_correction(text: &[u8], v: usize, (fix, blocks): (u8, u8)) -> Vec<u8> {
    let (fix, blocks) = (usize::from(fix), usize::from(blocks));
    let room = all_bytes(v) - fix * blocks;
    let mut bits: Vec<bool> = Vec::with_capacity(room * 8);
    let mut put = |v: usize, n: usize| bits.extend((0..n).rev().map(|i| v >> i & 1 != 0));
    put(4, 4);
    put(text.len(), head(v) - 4);
    text.iter().for_each(|b| put(usize::from(*b), 8));
    let end = (bits.len() + 4).min(room * 8).next_multiple_of(8);
    bits.resize(end, false);
    let byte = |b: &[bool]| b.iter().fold(0u8, |v, b| v << 1 | u8::from(*b));
    let mut data: Vec<u8> = bits.chunks(8).map(byte).collect();
    let fill = [0xec, 0x11].into_iter().cycle().take(room - data.len());
    data.extend(fill);
    // What the correction is divided by.
    let mut by = vec![0u8; fix];
    by[fix - 1] = 1;
    let mut root = 1;
    for _ in 0..fix {
        for i in 0..fix {
            by[i] = times(by[i], root) ^ by.get(i + 1).copied().unwrap_or(0);
        }
        root = times(root, 2);
    }
    let correct = |block: &[u8]| {
        let mut rest = vec![0u8; fix];
        for b in block {
            let f = b ^ rest.remove(0);
            rest.push(0);
            rest.iter_mut()
                .zip(&by)
                .for_each(|(r, d)| *r ^= times(*d, f));
        }
        rest
    };
    // The last ones are longer by one byte.
    let (short, longer) = (room / blocks, room % blocks);
    let mut rest = &data[..];
    let mut parts = Vec::new();
    for i in 0..blocks {
        let (block, next) = rest.split_at(short + usize::from(i >= blocks - longer));
        parts.push((block, correct(block)));
        rest = next;
    }
    let mut out = Vec::with_capacity(all_bytes(v));
    (0..=short).for_each(|i| out.extend(parts.iter().filter_map(|p| p.0.get(i))));
    (0..fix).for_each(|i| out.extend(parts.iter().map(|p| p.1[i])));
    out
}

#[derive(Clone)]
struct Drawn {
    version: usize,
    side: usize,
    dark: Vec<bool>,
    /// Not for the text.
    taken: Vec<bool>,
}

impl Drawn {
    /// Everything that is the same for each text.
    fn new(version: usize) -> Self {
        let side = version * 4 + 17;
        let mut d = Self {
            version,
            side,
            dark: vec![false; side * side],
            taken: vec![false; side * side],
        };
        for i in 0..side {
            d.set(6, i, i % 2 == 0);
            d.set(i, 6, i % 2 == 0);
        }
        // The three corners, with a light edge.
        for (cx, cy) in [(3, 3), (side as i32 - 4, 3), (3, side as i32 - 4)] {
            for (dx, dy) in (-4..=4).flat_map(|y| (-4..=4).map(move |x| (x, y))) {
                let far = i32::max(dx, -dx).max(i32::max(dy, -dy));
                let (x, y) = (cx + dx, cy + dy);
                if (0..side as i32).contains(&x) && (0..side as i32).contains(&y) {
                    d.set(x as usize, y as usize, far != 2 && far != 4);
                }
            }
        }
        let at = d.small_squares();
        let last = at.len().saturating_sub(1);
        for (i, &x) in at.iter().enumerate() {
            for (j, &y) in at.iter().enumerate() {
                // There are the corners.
                if (i, j) == (0, 0) || (i, j) == (0, last) || (i, j) == (last, 0) {
                    continue;
                }
                for (dx, dy) in (0..5).flat_map(|a| (0..5).map(move |b| (a, b))) {
                    let far = usize::abs_diff(dx, 2).max(usize::abs_diff(dy, 2));
                    d.set(x + dx - 2, y + dy - 2, far != 1);
                }
            }
        }
        d.format(0, 0);
        if version >= 7 {
            let mut rest = version;
            for _ in 0..12 {
                rest = (rest << 1) ^ ((rest >> 11) * 0x1f25);
            }
            let bits = version << 12 | rest;
            for i in 0..18 {
                let (a, b) = (side - 11 + i % 3, i / 3);
                d.set(a, b, bits >> i & 1 != 0);
                d.set(b, a, bits >> i & 1 != 0);
            }
        }
        d
    }

    fn small_squares(&self) -> Vec<usize> {
        if self.version == 1 {
            return Vec::new();
        }
        let n = self.version / 7 + 2;
        let step = (self.version * 8 + n * 3 + 5) / (n * 4 - 4) * 2;
        let mut all: Vec<usize> = (0..n - 1).map(|i| self.side - 7 - i * step).collect();
        all.push(6);
        all.reverse();
        all
    }

    fn set(&mut self, x: usize, y: usize, dark: bool) {
        let i = y * self.side + x;
        (self.dark[i], self.taken[i]) = (dark, true);
    }

    /// How well it is corrected, and which mask it has. It is there twice.
    fn format(&mut self, level: usize, mask: usize) {
        let what = level << 3 | mask;
        let mut rest = what;
        for _ in 0..10 {
            rest = (rest << 1) ^ ((rest >> 9) * 0x537);
        }
        let bits = (what << 10 | rest) ^ 0x5412;
        let bit = |i: usize| bits >> i & 1 != 0;
        for i in 0..6 {
            self.set(8, i, bit(i));
            self.set(5 - i, 8, bit(9 + i));
        }
        self.set(8, 7, bit(6));
        self.set(8, 8, bit(7));
        self.set(7, 8, bit(8));
        let side = self.side;
        (0..8).for_each(|i| self.set(side - 1 - i, 8, bit(i)));
        (8..15).for_each(|i| self.set(8, side - 15 + i, bit(i)));
        self.set(8, side - 8, true);
    }

    /// Up and down in pairs of columns, from the right.
    fn write(&mut self, bytes: &[u8], mask: usize) {
        let mut bits = bytes
            .iter()
            .flat_map(|b| (0..8).rev().map(move |i| b >> i & 1 != 0));
        let mut up = true;
        let mut right = self.side - 1;
        loop {
            for i in 0..self.side {
                let y = if up { self.side - 1 - i } else { i };
                for x in [right, right - 1] {
                    let at = y * self.side + x;
                    if !self.taken[at] {
                        self.dark[at] = bits.next().unwrap_or(false) ^ masked(mask, x, y);
                    }
                }
            }
            up = !up;
            right = match right {
                1 => return,
                // This column is only a ruler.
                8 => 5,
                r => r - 2,
            };
        }
    }

    /// How easily it is misread: long lines, squares, what looks like a corner, and too much of one color.
    fn trouble(&self) -> usize {
        let side = self.side;
        let at = |x: usize, y: usize| self.dark[y * side + x];
        let mut sum = 0;
        for turned in [false, true] {
            for y in 0..side {
                let line: Vec<bool> = (0..side)
                    .map(|x| if turned { at(y, x) } else { at(x, y) })
                    .collect();
                for run in line.chunk_by(|a, b| a == b) {
                    sum += if run.len() >= 5 { run.len() - 2 } else { 0 };
                }
                const CORNER: [bool; 7] = [true, false, true, true, true, false, true];
                for x in 0..=side - 7 {
                    let light =
                        |a: usize, b: usize| (a..b).all(|i| !line.get(i).is_some_and(|v| *v));
                    let alone = light(x.saturating_sub(4), x) || light(x + 7, x + 11);
                    sum += if line[x..x + 7] == CORNER && alone {
                        40
                    } else {
                        0
                    };
                }
            }
        }
        for (x, y) in (0..side - 1).flat_map(|y| (0..side - 1).map(move |x| (x, y))) {
            let same = [at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
            sum += if same == [at(x, y); 3] { 3 } else { 0 };
        }
        let dark = self.dark.iter().filter(|d| **d).count();
        sum + (dark * 20).abs_diff(side * side * 10) / (side * side) * 10
    }
}

fn masked(mask: usize, x: usize, y: usize) -> bool {
    match mask {
        0 => (x + y) % 2 == 0,
        1 => y % 2 == 0,
        2 => x % 3 == 0,
        3 => (x + y) % 3 == 0,
        4 => (x / 3 + y / 2) % 2 == 0,
        5 => x * y % 2 + x * y % 3 == 0,
        6 => (x * y % 2 + x * y % 3) % 2 == 0,
        _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// That it can be read is tried with another app, see below. Here only what every code has.
    #[test]
    fn a_code_has_the_right_form() {
        let long = "x".repeat(400);
        for text in ["a", "denkink://join/abc", &long] {
            let c = Code::new(text).unwrap();
            assert_eq!((c.side - 17) % 4, 0);
            for (x, y) in [(0, 0), (c.side - 7, 0), (0, c.side - 7)] {
                assert!(c.is_dark(x, y) && !c.is_dark(x + 1, y + 1) && c.is_dark(x + 3, y + 3));
            }
            let (side, px) = c.picture(3);
            assert_eq!(side as usize, (c.side + 8) * 3);
            assert_eq!(px.len(), (side * side * 4) as usize);
            assert_eq!(px[0], 255);
        }
        assert!(Code::new(&"x".repeat(2000)).is_none());
    }

    /// For other apps to read: `QR_OUT=FOLDER`.
    #[test]
    #[ignore = "writes pictures"]
    fn write_codes() {
        let folder = std::path::PathBuf::from(std::env::var("QR_OUT").unwrap());
        for n in (1..=640).step_by(7) {
            let text: String = (0..n)
                .map(|i| char::from(33 + (i * 7 + n) as u8 % 90))
                .collect();
            let c = Code::new(&text).unwrap();
            let (side, px) = c.picture(4);
            let mut out = format!("P5 {side} {side} 255\n").into_bytes();
            out.extend(px.chunks(4).map(|p| p[0]));
            std::fs::write(folder.join(format!("{n}.pgm")), out).unwrap();
            std::fs::write(folder.join(format!("{n}.txt")), text).unwrap();
        }
    }
}

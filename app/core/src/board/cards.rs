//! What a card looks like, whoever writes it: a frame with a fill, and in it an image, a title, a text and where it
//! is from, on top of each other.

use super::P;
use super::writing::Block;
use crate::brand::PENS;
use crate::font::Layout;
use crate::shapes::{self, Shape};
use bench_core::{Card, Fill, Id, Image, ImageData, Stroke};
use std::sync::Arc;

/// All of this is in points of the card.
pub const WIDE: f64 = 220.0;
pub const ROOM: f64 = 13.0;
pub const LARGE: f64 = 16.0;
pub const SMALL: f64 = 12.0;
pub const TINY: f64 = 9.5;
/// How thick the line around a card is.
pub const FRAME_WIDE: f64 = 1.5;
/// An image is not higher than this.
const HIGH: f64 = 170.0;
/// Between its parts.
const BETWEEN: f64 = 7.0;
pub const INK: [u8; 4] = [PENS[0][0], PENS[0][1], PENS[0][2], 255];
pub const GRAY: [u8; 4] = [104, 111, 134, 255];

/// The parts of a card. What is typed has the first two.
pub const TITLE: usize = 0;
pub const TEXT: usize = 1;
pub const SOURCE: usize = 2;
pub const FRAME: usize = 3;
pub const IMAGE: usize = 4;

/// Where a card lies: its upper left corner, and one point of it to the right. It can be turned.
#[derive(Clone, Copy, Debug)]
pub struct Form {
    pub corner: P,
    pub unit: P,
}

impl Form {
    pub fn flat(corner: P, pt: f64) -> Self {
        let unit = [pt, 0.0];
        Self { corner, unit }
    }

    pub fn at(&self, x: f64, y: f64) -> P {
        let [a, b] = self.unit;
        [
            self.corner[0] + a * x - b * y,
            self.corner[1] + b * x + a * y,
        ]
    }

    /// From the canvas to the points of the card.
    pub fn back(&self, p: P) -> P {
        let [a, b] = self.unit;
        let q = [p[0] - self.corner[0], p[1] - self.corner[1]];
        let long = a * a + b * b;
        [(q[0] * a + q[1] * b) / long, (q[1] * a - q[0] * b) / long]
    }

    pub fn pt(&self) -> f64 {
        self.unit[0].hypot(self.unit[1])
    }
}

/// The parts of a card on top of each other, in points.
pub struct Sizes {
    title: Option<Layout>,
    text: Option<Layout>,
    source: String,
    image: P,
    pub size: P,
}

impl Sizes {
    /// `open`: whether there is a line for the title and the text, also if nothing stands there.
    pub fn new(
        [title, text]: [&str; 2],
        source: &str,
        image: Option<&ImageData>,
        open: [bool; 2],
    ) -> Self {
        let inner = WIDE - 2.0 * ROOM;
        let laid = |s: &str, em: f64, open: bool| {
            (open || !s.is_empty()).then(|| {
                let mut l = Layout::new(s, inner / em);
                l.to_edge(inner / em);
                l
            })
        };
        let (title, text) = (laid(title, LARGE, open[0]), laid(text, SMALL, open[1]));
        let source = shown_source(source);
        let image = image.map_or([0.0; 2], |i| {
            let px = [i.width, i.height].map(f64::from);
            let by = (inner / px[0]).min(HIGH / px[1]);
            px.map(|v| v * by)
        });
        let parts = [
            (image[1] > 0.0).then_some(image[1]),
            title.as_ref().map(|l| high(l, LARGE)),
            text.as_ref().map(|l| high(l, SMALL)),
            (!source.is_empty()).then_some(1.08 * TINY),
        ];
        let count = parts.iter().flatten().count();
        let all: f64 = parts.iter().flatten().sum();
        let between = BETWEEN * count.saturating_sub(1) as f64;
        Self {
            title,
            text,
            source,
            image,
            size: [WIDE, all + between + 2.0 * ROOM],
        }
    }

    /// What is written on it. `starts`: with which byte of what is typed the title and the text begin.
    pub fn blocks(&self, form: &Form, [title, text]: [&str; 2], starts: [usize; 2]) -> Vec<Block> {
        let mut y = ROOM;
        if self.image[1] > 0.0 {
            y += self.image[1] + BETWEEN;
        }
        let mut all = Vec::new();
        let mut add = |part, start, em: f64, color, text: &str, layout: Layout| {
            let down = high(&layout, em);
            all.push(Block {
                part,
                start,
                at: form.at(ROOM, y + 0.82 * em),
                em: form.unit.map(|v| v * em),
                wrap: match part {
                    SOURCE => 0.0,
                    _ => (WIDE - 2.0 * ROOM) / em,
                },
                color,
                inks: super::inks::Inks::default(),
                text: text.into(),
                layout: layout.into(),
                form: None,
            });
            y += down + BETWEEN;
        };
        if let Some(l) = &self.title {
            add(TITLE, starts[0], LARGE, INK, title, l.clone());
        }
        if let Some(l) = &self.text {
            add(TEXT, starts[1], SMALL, INK, text, l.clone());
        }
        if !self.source.is_empty() {
            let l = Layout::new(&self.source, 0.0);
            add(SOURCE, 0, TINY, GRAY, &self.source, l);
        }
        all
    }

    /// Its frame, which knows what a card has besides what one sees.
    pub fn frame(&self, form: &Form, id: Id, color: [u8; 4], card: Card) -> Stroke {
        let [w, h] = self.size;
        let corners = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h], [0.0, 0.0]];
        let around = corners.iter().map(|&[x, y]| form.at(x, y)).collect();
        let mut s = Stroke {
            points: Vec::new(),
            width: (FRAME_WIDE * form.pt()) as f32,
            color,
            pressure: Vec::new(),
            curve: true,
            handles: Vec::new(),
            id,
            extra: None,
        };
        shapes::put(&Shape::Lines(around), &mut s);
        s.tidy();
        s.set_extra(|e| {
            e.fill = Some(Fill {
                hatch: false,
                color: None,
            });
            e.card = Some(Arc::new(card));
        });
        s
    }

    pub fn picture(&self, form: &Form, id: Id, data: Arc<ImageData>) -> Stroke {
        let [w, h] = self.image;
        let left = (WIDE - w) / 2.0;
        let corners = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]];
        let mut s = Stroke {
            points: corners
                .iter()
                .map(|[x, y]| form.at(left + x, ROOM + y).map(|v| v as f32))
                .collect(),
            width: 0.0,
            color: [0, 0, 0, 255],
            pressure: Vec::new(),
            curve: false,
            handles: Vec::new(),
            id,
            extra: None,
        };
        let uv = [0.0, 0.0, 1.0, 1.0];
        s.set_extra(|e| e.image = Some(Image { data, uv }));
        s
    }
}

/// Of an address, what tells most.
pub fn shown_source(s: &str) -> String {
    let s = s.trim();
    let s = s.split_once("://").map_or(s, |s| s.1);
    let s = s.split(['?', '#']).next().unwrap_or(s);
    let s = s.trim_start_matches("www.").trim_end_matches('/');
    if s.chars().count() <= 38 {
        return s.into();
    }
    let start: String = s.chars().take(37).collect();
    format!("{start}…")
}

/// How high a text is, in units: from the top of its first line to below its last one.
pub fn high(l: &Layout, em: f64) -> f64 {
    (l.size[1] + 1.08) * em
}

//! What a stroke can be besides a line: an image, a part of a text, an arrow that holds on to
//! something, a member of a group. Nearly all strokes have none of it.

use crate::{Id, Stroke, area::Area};
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extra {
    /// Strokes of the same one are chosen and moved together.
    pub group: Id,
    /// Cannot be chosen, moved or erased.
    pub locked: bool,
    pub layer: Id,
    pub image: Option<Image>,
    pub text: Option<Text>,
    pub arrow: Option<Arrow>,
    /// What is inside of the line.
    pub fill: Option<Fill>,
    /// Light around the line, `HALO` times as wide.
    pub glow: bool,
    /// It is the frame of a card. What is written on it is in the texts of its group.
    pub card: Option<Arc<Card>>,
    /// Only in copies for other depths, see `deep`: what this one shows instead of a line.
    pub part: Option<Part>,
}

/// What a card has besides what one sees.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Card {
    /// The name of whoever wrote it.
    pub author: String,
    /// Not a person.
    pub agent: bool,
    /// Where it was found: an address, or empty.
    pub source: String,
    /// The card it comments on, if it is a comment.
    pub on: Id,
}

/// How wide the light around a glowing line is, in widths of the line.
pub const HALO: f32 = 5.0;
/// How far beside the real one a line may be that light is drawn with, as a part of its radius. It is soft, so nobody
/// sees that. With all lines, each of them would cover the same pixels once more: with thousands of points, a single
/// stroke took 70 ms.
pub const HALO_BESIDE: f64 = 0.015;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fill {
    /// Drawn as lines beside each other, not as a plain face.
    pub hatch: bool,
    /// None: like the line.
    pub color: Option<[u8; 3]>,
}

impl Fill {
    /// RGBA, straight alpha. One can see through it, so that a box around a text does not hide it.
    pub fn shown(&self, line: [u8; 4]) -> [u8; 4] {
        let [r, g, b, a] = line;
        let [r, g, b] = self.color.unwrap_or([r, g, b]);
        let part = if self.hatch { 0.62 } else { 0.22 };
        // What can be seen through already becomes no paler than half of this.
        let a = if a == 0 {
            part
        } else {
            (f32::from(a) / 255.0).max(0.5) * part
        };
        [r, g, b, (a * 255.0).round() as u8]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    /// The light around the line, without the line.
    Halo,
    /// What is inside of it.
    Area(Arc<Area>),
}

/// The points of the stroke are the corners: upper left, upper right, lower right, lower left.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub data: Arc<ImageData>,
    /// The part that is shown: left, upper, right and lower edge from 0 to 1.
    pub uv: [f32; 4],
}

pub struct ImageData {
    pub width: u32,
    pub height: u32,
    /// Straight alpha, row by row.
    pub rgba: Vec<u8>,
    /// As it came: PNG, JPEG or whatever the system can read.
    pub file: Vec<u8>,
}

impl PartialEq for ImageData {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other) || self.file == other.file
    }
}

impl std::fmt::Debug for ImageData {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} x {}", self.width, self.height)
    }
}

/// The text that a stroke is a part of. All strokes of a text have the same one, and one group.
#[derive(Clone, Debug)]
pub struct Text {
    pub content: Arc<str>,
    /// Where its first line begins, and the way from there along the line that is as long as the
    /// letters are high. Moves and turns with the strokes.
    pub at: [f32; 2],
    pub em: [f32; 2],
    /// Lines are broken at this many times the height of the letters. 0: never.
    pub wrap: f32,
    /// How many strokes all of it has, if other computers or older versions may count another number. 0: as many as
    /// everybody counts.
    pub strokes: u32,
    /// How it is bent. None: not at all.
    pub form: Option<Arc<Form>>,
}

impl PartialEq for Text {
    fn eq(&self, o: &Self) -> bool {
        // All letters of a text have the same form, which can be a long line. Nobody has to look at it for each of them.
        let form = match (&self.form, &o.form) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
            (a, b) => a.is_none() && b.is_none(),
        };
        let same = self.content == o.content
            && self.wrap == o.wrap
            && self.strokes == o.strokes
            && form;
        // The letters of a spiral are at many depths, and each has its place from there.
        let deep = matches!(self.form.as_deref(), Some(Form::Spiral(_)));
        same && (deep || self.at == o.at && self.em == o.em)
    }
}

/// What a text is bent along. All numbers are in heights of its letters, as seen from where it begins: x goes along `em`,
/// and y down from there.
#[derive(Clone, Debug, PartialEq)]
pub enum Form {
    /// A block, which the text fills: four curved edges. Its corners are 0, 3, 6 and 9, from the upper left one on to the
    /// right, and between them is where the edges are led to.
    Block([[f32; 2]; 12]),
    /// A line that the letters stand on: a smooth one through these points.
    Line(Vec<[f32; 2]>),
    Spiral(Spiral),
}

/// Around the place where the text begins, which is its middle, letters become smaller with each turn. There is no end to
/// that.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spiral {
    /// How far the first letter is from the middle, and in which direction.
    pub radius: f32,
    pub angle: f32,
    /// How large a letter is one turn later. Less than 1.
    pub shrink: f32,
    /// It goes around to the left.
    pub left: bool,
}

/// The groups that the ends of an arrow hold on to, if any. Its points are the start, the tip, one
/// barb, the tip and the other barb.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Arrow {
    pub from: Id,
    pub to: Id,
}

static NOTHING: Extra = Extra {
    group: Id::NONE,
    locked: false,
    layer: Id::NONE,
    image: None,
    text: None,
    arrow: None,
    fill: None,
    glow: false,
    card: None,
    part: None,
};

impl Stroke {
    pub fn extra(&self) -> &Extra {
        self.extra.as_deref().unwrap_or(&NOTHING)
    }

    pub fn set_extra(&mut self, f: impl FnOnce(&mut Extra)) {
        let mut e = self.extra().clone();
        f(&mut e);
        self.extra = (e != NOTHING).then(|| Arc::new(e));
    }

    /// How far it can be seen from the middle of its line, in halves of its width.
    pub fn spread(&self) -> f32 {
        let Some(e) = &self.extra else { return 1.0 };
        if e.glow || e.part == Some(Part::Halo) {
            HALO
        } else {
            1.0
        }
    }

    pub fn image(&self) -> Option<&Image> {
        self.extra.as_ref()?.image.as_ref()
    }

    /// Whether a point lies on the image.
    pub fn image_holds(&self, p: [f64; 2]) -> bool {
        let [a, b, _, d] = self.points[..] else {
            return false;
        };
        let way = |to: [f32; 2]| [0, 1].map(|i| f64::from(to[i]) - f64::from(a[i]));
        let (x, y) = (way(b), way(d));
        let q = [0, 1].map(|i| p[i] - f64::from(a[i]));
        let part = |e: [f64; 2]| (q[0] * e[0] + q[1] * e[1]) / (e[0] * e[0] + e[1] * e[1]);
        self.image().is_some() && [part(x), part(y)].iter().all(|v| (0.0..=1.0).contains(v))
    }
}

//! Somebody who thinks along while others draw, for those who only see it: what it says and draws, what is told of it in a
//! session, and how that looks. Phones have no program for it and know just this. What it does is in `crew::along`.
//!
//! What is told can come from anybody, so whatever does not fit is refused.

use crate::board::{Beside, SHADOW, SHADOW_COLOR, Window};
use crate::busy;
use crate::merge::{Reader, list, put};
use crate::settings::By;
use crate::skin::Skin;
use anyhow::{bail, ensure};
use rune::tok::type_;
use rune::{Color, El, VectorScene, VectorShape, VectorStroke, canvas_vector, el, row, text};
use std::fmt::Write as _;

/// Small drawings are made in a field with sides of this length.
pub const FIELD: f64 = 100.0;
/// How wide it is at most what somebody says that they do.
pub const DOES: f32 = 280.0;
/// So many small drawings at once.
pub const BLOCKS: usize = 8;

/// Lines in a field of `FIELD` by `FIELD`.
pub type Drawing = Vec<Vec<[f64; 2]>>;

/// What the person has probably not thought of.
#[derive(Clone, Debug, PartialEq)]
pub struct Thought {
    pub question: String,
    /// Where it belongs, as parts of the picture's sides.
    pub at: [f64; 2],
    pub drawing: Drawing,
}

/// Something to copy.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub name: String,
    pub drawing: Drawing,
}

/// What everybody sees.
#[derive(Clone, Debug)]
pub struct State {
    pub by: By,
    pub blocks: Vec<Block>,
    /// What has been said, and where it is.
    pub thought: Option<(Thought, Beside)>,
    /// Somebody thinks, draws blocks, or does what was wished for, and which block that is.
    pub busy: [bool; 3],
    pub drawn: Option<String>,
    /// Where that is done, and how large that is, in points.
    pub spot: Option<(Beside, [f32; 2])>,
    /// What it looks for there, in words.
    pub does: Option<String>,
    /// The model and how hard it thinks, once that is known.
    pub how: Option<How>,
}

/// Which model thinks along, and how hard. Not every model has something to choose there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct How {
    pub model: String,
    pub effort: String,
}

#[derive(Clone, Debug)]
pub enum Wish {
    /// Another thought.
    More,
    /// This thought is a good point.
    Keep(String),
    /// A block of this name.
    Block(String),
    /// What was written on the card, what the person sees, and what they point at.
    Tell(String, Window, Option<Beside>),
    /// They want to have it.
    Take,
    /// Another block instead of the one of this name.
    Other(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// They can have it, or not.
    Yes,
    No,
    Say(String),
    /// It was not done. The words, and why.
    Back(String, String),
}

/// Of words on a card, and of all others.
const LONG: usize = 600;
const SHORT: usize = 200;
/// So many lines and points one drawing can have.
const LINES: u64 = 60;
const POINTS: u64 = 6000;
/// Points are told as whole numbers of this size.
const STEP: f64 = 0.02;

fn put_drawing(out: &mut Vec<u8>, d: &Drawing) {
    put(out, d.len() as u64);
    for l in d {
        put(out, l.len() as u64);
        for v in l.iter().flatten() {
            let v = (v / STEP).round().clamp(-32768.0, 32767.0);
            out.extend((v as i16).to_le_bytes());
        }
    }
}

fn drawing(r: &mut Reader) -> anyhow::Result<Drawing> {
    let lines = r.whole()?;
    ensure!(lines <= LINES, "a drawing has too many lines");
    let mut left = POINTS;
    let mut out = Drawing::new();
    for _ in 0..lines {
        let n = r.whole()?;
        ensure!(n <= left, "a drawing has too many points");
        left -= n;
        let mut one = || Ok::<_, anyhow::Error>(f64::from(i16::from_le_bytes(r.array()?)) * STEP);
        let mut line = Vec::new();
        for _ in 0..n {
            line.push([one()?, one()?]);
        }
        if line.len() > 1 {
            out.push(line);
        }
    }
    Ok(out)
}

fn flag(r: &mut Reader) -> anyhow::Result<bool> {
    let [b] = r.array()?;
    Ok(b != 0)
}

fn put_text(out: &mut Vec<u8>, t: &str) {
    list(out, t.as_bytes());
}

impl State {
    pub fn encode(&self) -> Vec<u8> {
        let by = By::ALL.iter().position(|b| *b == self.by).unwrap_or(0);
        let mut out = vec![by as u8];
        put(&mut out, self.blocks.len() as u64);
        for b in &self.blocks {
            put_text(&mut out, &b.name);
            put_drawing(&mut out, &b.drawing);
        }
        out.push(self.thought.is_some().into());
        if let Some((t, spot)) = &self.thought {
            put_text(&mut out, &t.question);
            put_drawing(&mut out, &t.drawing);
            spot.put(&mut out);
        }
        out.extend(self.busy.map(u8::from));
        out.push(self.drawn.is_some().into());
        put_text(&mut out, self.drawn.as_deref().unwrap_or(""));
        out.push(self.spot.is_some().into());
        if let Some((spot, size)) = &self.spot {
            spot.put(&mut out);
            size.iter().for_each(|v| out.extend(v.to_le_bytes()));
        }
        // Older versions do not read on here.
        if self.does.is_some() || self.how.is_some() {
            put_text(&mut out, self.does.as_deref().unwrap_or(""));
        }
        if let Some(how) = &self.how {
            put_text(&mut out, &how.model);
            put_text(&mut out, &how.effort);
        }
        out
    }

    pub fn decode(m: &[u8]) -> anyhow::Result<Self> {
        let mut r = Reader(m);
        let [by] = r.array()?;
        let count = r.whole()?;
        ensure!(count <= BLOCKS as u64, "too many blocks");
        let mut blocks = Vec::new();
        for _ in 0..count {
            blocks.push(Block {
                name: r.text(SHORT)?,
                drawing: drawing(&mut r)?,
            });
        }
        let mut thought = None;
        if flag(&mut r)? {
            let t = Thought {
                question: r.text(SHORT)?,
                at: [0.0; 2],
                drawing: drawing(&mut r)?,
            };
            thought = Some((t, Beside::read(&mut r)?));
        }
        let busy = [flag(&mut r)?, flag(&mut r)?, flag(&mut r)?];
        let is_drawn = flag(&mut r)?;
        let drawn = Some(r.text(SHORT)?).filter(|_| is_drawn);
        let mut spot = None;
        if flag(&mut r)? {
            let at = Beside::read(&mut r)?;
            let size = [
                f32::from_le_bytes(r.array()?),
                f32::from_le_bytes(r.array()?),
            ];
            ensure!(
                size.iter().all(|v| (0.0..1e5).contains(v)),
                "a strange size"
            );
            spot = Some((at, size));
        }
        // Older versions do not say it.
        let does = match r.0.is_empty() {
            true => None,
            false => Some(r.text(SHORT)?).filter(|t| !t.is_empty()),
        };
        let how = match r.0.is_empty() {
            true => None,
            false => Some(How {
                model: r.text(SHORT)?,
                effort: r.text(SHORT)?,
            }),
        };
        Ok(Self {
            by: By::ALL.get(usize::from(by)).copied().unwrap_or_default(),
            blocks,
            thought,
            busy,
            drawn,
            spot,
            does,
            how,
        })
    }
}

impl Wish {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            Self::More => out.push(1),
            Self::Keep(t) => {
                out.push(2);
                put_text(&mut out, t);
            }
            Self::Block(t) => {
                out.push(3);
                put_text(&mut out, t);
            }
            Self::Tell(t, window, aim) => {
                out.push(4);
                put_text(&mut out, t);
                window.put(&mut out);
                out.push(aim.is_some().into());
                aim.iter().for_each(|a| a.put(&mut out));
            }
            Self::Take => out.push(5),
            Self::Other(t) => {
                out.push(6);
                put_text(&mut out, t);
            }
        }
        out
    }

    pub fn decode(m: &[u8]) -> anyhow::Result<Self> {
        let mut r = Reader(m);
        let [what] = r.array()?;
        Ok(match what {
            1 => Self::More,
            2 => Self::Keep(r.text(SHORT)?),
            3 => Self::Block(r.text(60)?),
            4 => {
                let words = r.text(LONG)?;
                let window = Window::read(&mut r)?;
                let aim = if flag(&mut r)? {
                    Some(Beside::read(&mut r)?)
                } else {
                    None
                };
                Self::Tell(words, window, aim)
            }
            5 => Self::Take,
            6 => Self::Other(r.text(60)?),
            _ => bail!("an unknown wish"),
        })
    }
}

impl Answer {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            Self::Yes => out.push(1),
            Self::No => out.push(2),
            Self::Say(t) => {
                out.push(3);
                put_text(&mut out, t);
            }
            Self::Back(words, why) => {
                out.push(4);
                put_text(&mut out, words);
                put_text(&mut out, why);
            }
        }
        out
    }

    pub fn decode(m: &[u8]) -> anyhow::Result<Self> {
        let mut r = Reader(m);
        let [what] = r.array()?;
        Ok(match what {
            1 => Self::Yes,
            2 => Self::No,
            3 => Self::Say(r.text(SHORT)?),
            4 => Self::Back(r.text(LONG)?, r.text(SHORT)?),
            _ => bail!("an unknown answer"),
        })
    }
}

// --- How it looks ---

/// What lies between these two parts of the whole length, which go from 0 to 1.
pub fn part(d: &Drawing, [from, to]: [f64; 2]) -> Drawing {
    if from <= 0.0 && to >= 1.0 {
        return d.clone();
    }
    let far = |w: &[[f64; 2]]| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
    let all: f64 = d.iter().flat_map(|l| l.windows(2)).map(far).sum();
    let (from, to) = (from * all, to * all);
    let mut at = 0.0;
    let mut out = Vec::new();
    for l in d {
        let mut line: Vec<[f64; 2]> = Vec::new();
        for w in l.windows(2) {
            let long = far(w);
            let (a, b) = ((from - at).max(0.0), (to - at).min(long));
            at += long;
            if a < b {
                let on = |v: f64| [0, 1].map(|i| w[0][i] + (w[1][i] - w[0][i]) * v / long);
                if line.is_empty() {
                    line.push(on(a));
                }
                line.push(on(b));
            }
        }
        if line.len() > 1 {
            out.push(line);
        }
    }
    out
}

/// The dots while somebody thinks, and what it looks for if that takes longer.
pub fn waiting(does: Option<&str>, skin: Skin) -> El {
    let dots = busy::dots(skin.accent());
    let Some(does) = does else { return dots };
    let words = text(does.to_string())
        .font(type_::LABEL)
        .color(skin.ink())
        .max_lines(1);
    row()
        .gap(8.0)
        .items_center()
        .px(10.0)
        .h(26.0)
        .max_w(DOES)
        .radius(13.0)
        .fill(skin.fill())
        .border(1.0, skin.edge())
        .child(dots)
        .child(words.shrink().min_w(0.0))
}

pub fn sketch(d: &Drawing, size: [f32; 2], color: Color, width: f32) -> El {
    let side = size[0].min(size[1]);
    let by = f64::from(side) / FIELD;
    let [r, g, b, a] = SHADOW_COLOR;
    let off = SHADOW as f32 * side;
    let shadow = ink(
        d,
        by,
        [side, side],
        Color::srgba_u8(r, g, b, a),
        width * 1.15,
    );
    let lines = ink(d, by, [side, side], color, width);
    let both = el()
        .size(side, side)
        .child(shadow.absolute(off, off))
        .child(lines.absolute(0.0, 0.0));
    el().size(size[0], size[1]).center().child(both)
}

/// Lines, so many times larger, on a sheet of this size.
pub fn ink(d: &Drawing, by: f64, size: [f32; 2], color: Color, width: f32) -> El {
    let mut path = String::new();
    for l in d {
        for (i, p) in l.iter().enumerate() {
            let what = if i == 0 { 'M' } else { 'L' };
            let _ = write!(path, "{what}{:.1} {:.1} ", p[0] * by, p[1] * by);
        }
    }
    let line = VectorShape::svg(&path).stroke(VectorStroke::new(color, width));
    let scene = VectorScene::new(size[0], size[1]).shape(line);
    canvas_vector(&scene, 0.0).size(size[0], size[1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Board;
    use bench_core::camera::Camera;

    fn board() -> (Board, backend_capsule::TileRenderer) {
        let b = Board::new(Camera {
            center: [10.0, 20.0],
            zoom: 2.0,
        });
        let r = backend_capsule::TileRenderer::new(512, [std::time::Duration::ZERO; 2], 1 << 20);
        (b, r)
    }

    fn state() -> State {
        let (b, r) = board();
        let line: Drawing = vec![
            vec![[4.0, 5.5], [96.02, 50.0]],
            vec![[0.0, 1.0], [2.0, 3.0]],
        ];
        State {
            by: By::OpenCode,
            blocks: ["Zelt", "Grill"]
                .map(|n| Block {
                    name: n.into(),
                    drawing: line.clone(),
                })
                .to_vec(),
            thought: Some((
                Thought {
                    question: "Und bei Regen?".into(),
                    at: [0.0; 2],
                    drawing: line,
                },
                b.beside([3.0, 4.0], &r),
            )),
            busy: [true, false, true],
            drawn: Some("Hüpfburg".into()),
            spot: Some((b.beside([1.0, 2.0], &r), [30.0, 40.0])),
            does: Some("searches for “Grill”".into()),
            how: Some(How {
                model: "Sonnet".into(),
                effort: "low".into(),
            }),
        }
    }

    #[test]
    fn what_is_told_is_understood() {
        let s = state();
        let m = s.encode();
        let back = State::decode(&m).unwrap();
        assert_eq!(back.blocks, s.blocks);
        assert_eq!((back.by, back.busy, back.drawn), (s.by, s.busy, s.drawn));
        assert_eq!(back.thought.unwrap().0, s.thought.unwrap().0);
        assert_eq!(back.spot.unwrap().1, [30.0, 40.0]);
        assert_eq!((&back.does, &back.how), (&s.does, &s.how));
        // While it looks for nothing.
        let rests = State {
            does: None,
            ..state()
        };
        let back = State::decode(&rests.encode()).unwrap();
        assert_eq!((back.does, back.how), (None, s.how));
        // From a version that does not say it.
        let older = State {
            does: None,
            how: None,
            ..state()
        }
        .encode();
        let older = State::decode(&older).unwrap();
        assert_eq!((older.does, older.how), (None, None));
        let (b, r) = board();
        let mut b = b;
        b.size = [800.0, 600.0];
        let aim = b.beside([5.0, 5.0], &r);
        let tell = Wish::Tell("Sortier alles".into(), b.window(&r), Some(aim));
        let Wish::Tell(words, w, Some(_)) = Wish::decode(&tell.encode()).unwrap() else {
            panic!()
        };
        assert_eq!((&words[..], w.points()), ("Sortier alles", [800.0, 600.0]));
        let named = [Wish::Block("Zelt".into()), Wish::Other("Zelt".into())];
        for w in [Wish::More, Wish::Take].into_iter().chain(named) {
            let back = Wish::decode(&w.encode()).unwrap();
            assert_eq!(format!("{back:?}"), format!("{w:?}"));
        }
        let back = Answer::Back("Sortier".into(), "Zu viel".into());
        for a in [Answer::Yes, Answer::No, Answer::Say("Fertig".into()), back] {
            assert_eq!(Answer::decode(&a.encode()).unwrap(), a);
        }
    }

    #[test]
    fn damaged_messages_do_no_harm() {
        let m = state().encode();
        let mut seed = 7u64;
        let mut below = |n: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        for i in 0..20_000 {
            let mut m = m.clone();
            for _ in 0..=below(3) {
                let at = below(m.len());
                match below(3) {
                    0 => m.truncate(at.max(1)),
                    1 => m[at] ^= 1 << below(8),
                    _ => m[at] = 255,
                }
            }
            let _ = (State::decode(&m), Answer::decode(&m));
            m[0] = (i % 7) as u8;
            let _ = Wish::decode(&m);
        }
    }
}

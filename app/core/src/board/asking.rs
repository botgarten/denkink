//! Questions to agents: a field of its own beside texts and cards. Its letters are on the canvas like those of any text,
//! and the window draws the box around them. Only what is sent with Return is heard. What was left before that waits as
//! a draft, and one button takes either away.

use super::writing::{Block, Typing};
use super::{Board, P, table};
use backend_capsule::TileRenderer;
use bench_core::Id;

/// How high its letters are, in points, and after how many times that a line ends.
const LETTERS: [f64; 2] = [15.0, 23.0];
/// The same on a phone, so that there is still paper beside it.
const SMALL: [f64; 2] = [13.0, 20.0];
/// The box is at least so wide, in the same measure.
const LEAST: f64 = 19.0;
/// Around the letters, in points: at the sides, above for the names, and below for what comes of it.
pub const SIDE: f32 = 16.0;
pub const HEAD: f32 = 36.0;
pub const FOOT: f32 = 32.0;

/// What is known of one that was written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Asked {
    /// Of all lines, in heights of a letter.
    size: P,
    pub sent: bool,
}

/// What the window shows of a question.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub group: Id,
    /// Points, with everything around the letters.
    pub area: [f32; 4],
    /// Whom it is for, with their colors.
    pub to: Vec<(String, usize)>,
    pub typing: bool,
    pub sent: bool,
    /// Who has heard it, in words, and whether that is everybody.
    pub state: String,
    pub heard: bool,
    /// Somebody still has to hear it, or works on the answer.
    pub works: bool,
}

impl Asked {
    pub fn new(b: &Block, sent: bool) -> Self {
        let size = b.layout.size;
        Self { size, sent }
    }

    /// Of somebody at another computer.
    pub fn told(size: P, sent: bool) -> Self {
        Self { size, sent }
    }

    pub fn size(&self) -> P {
        self.size
    }
}

impl Board {
    fn question_letters(&self) -> [f64; 2] {
        if self.asks_below { SMALL } else { LETTERS }
    }

    /// Where a question begins that is asked here, with all of its box in the window.
    fn fit_question(&self, at: P) -> P {
        let pt = self.pt();
        let [letters, wrap] = self.question_letters();
        let em = letters * pt;
        let (low, high) = (self.world([0.0; 2]), self.world(self.size));
        let long = [wrap * em, 2.0 * em];
        let room = [
            [f64::from(SIDE) + 8.0, f64::from(HEAD) + 8.0 + letters],
            [f64::from(SIDE) + 8.0, f64::from(FOOT) + 90.0],
        ];
        let at = [at[0], at[1] + em * 0.3];
        [0, 1].map(|i| {
            let last = high[i] - room[1][i] * pt - long[i];
            at[i].min(last).max(low[i] + room[0][i] * pt)
        })
    }

    /// A new question. If there is only one agent, it is for that one.
    pub(super) fn new_question(&mut self, at: P) -> Typing {
        let [letters, wrap] = self.question_letters();
        let mut t = self.new_text(at);
        t.question = true;
        let b = &mut t.blocks[0];
        (b.at, b.em, b.wrap) = (at, [letters * self.pt(), 0.0], wrap);
        b.color = super::cards::INK;
        let names = self.table_names();
        if let [name] = &names[..] {
            t.text = format!("@{name} ");
        }
        t
    }

    pub(super) fn begin_question(&mut self, at: P) -> Typing {
        let at = self.fit_question(at);
        self.new_question(at)
    }

    /// The next question belongs where the pointer is. It is written in a field of the window.
    pub(super) fn point_question(&mut self, r: &TileRenderer) {
        let at = self.fit_question(self.world(self.pointer));
        self.ask_at = Some((r.place().clone(), at));
    }

    /// That place in points, for the window to show it.
    pub(super) fn question_pt(&self, r: &TileRenderer) -> Option<[f32; 2]> {
        let (place, at) = self.ask_at.as_ref()?;
        let at = place.to(r.place()).at(*at);
        let pt = |i: usize| (at[i] - self.cam.center[i]) * self.cam.zoom + self.size[i] / 2.0;
        Some([0, 1].map(|i| (pt(i) / self.scale) as f32))
    }

    /// Where nothing lies yet in the upper part of the window, from above, or else in the middle.
    fn free_question(&self, r: &mut TileRenderer) -> P {
        let (pt, [w, h]) = (self.pt(), self.size.map(|v| v / self.scale));
        let [letters, wrap] = self.question_letters();
        let (wide, side) = (letters * wrap, f64::from(SIDE));
        let (head, foot) = (f64::from(HEAD), f64::from(FOOT) + 3.0 * letters);
        let others = self.questions(r);
        let left = (w - wide) / 2.0;
        let mut free = |y: &f64| {
            let [x0, x1] = [left - side, left + wide + side];
            let [y0, y1] = [y - head, y + foot];
            let beside = |[x, y, w, h]: [f64; 4]| x > x1 || x + w < x0 || y > y1 || y + h < y0;
            let [a, b] = [[x0, y0], [x1, y1]].map(|p| self.world(p.map(|v| v * self.scale)));
            others.iter().all(|q| beside(q.area.map(f64::from)))
                && r.look(&[a[0], a[1], b[0], b[1]]).is_empty()
        };
        let steps = (0..).map(|i| 110.0 + 20.0 * f64::from(i));
        let mut steps = steps.take_while(|y| *y < h * 0.6);
        match steps.find(&mut free) {
            Some(y) => self.world([left, y].map(|v| v * self.scale)),
            None => {
                let [x, y] = self.world(self.size.map(|v| v / 2.0));
                self.fit_question([x - wide / 2.0 * pt, y])
            }
        }
    }

    /// A question that was written in a field of the window. It is sent at once, if it names somebody.
    pub(super) fn ask_agents(&mut self, text: &str, r: &mut TileRenderer) -> anyhow::Result<()> {
        self.end_typing(r)?;
        self.land(r);
        self.travel(r);
        if !table::says(text, &self.table_names()) {
            return Ok(());
        }
        self.show_active(r);
        let at = match self.ask_at.take() {
            Some((place, at)) => place.to(r.place()).at(at),
            None => self.free_question(r),
        };
        let mut t = self.new_question(at);
        t.text = text.trim().into();
        self.typing = Some(t);
        self.lay(true, r)?;
        self.send_question(r)
    }

    /// The question whose box is at a place, if there is one.
    pub(super) fn question_at(&self, r: &TileRenderer) -> Option<Id> {
        let p = self.pointer.map(|v| (v / self.scale) as f32);
        let holds =
            |[x, y, w, h]: [f32; 4]| p[0] >= x && p[0] <= x + w && p[1] >= y && p[1] <= y + h;
        let all = self.questions(r);
        let found = all.into_iter().rev().find(|q| !q.typing && holds(q.area));
        found.map(|q| q.group)
    }

    /// The box around the letters of a question, in points.
    fn box_around(&self, at: P, em: P, size: P, r: &TileRenderer) -> [f32; 4] {
        let long = [size[0].max(LEAST), size[1] + 1.08];
        let to = |x: f64, y: f64| [at[0] + em[0] * x - em[1] * y, at[1] + em[1] * x + em[0] * y];
        let top = -0.82;
        let all = [
            [0.0, top],
            [long[0], top],
            [0.0, top + long[1]],
            [long[0], top + long[1]],
        ];
        let all = all.map(|[x, y]| to(x, y));
        let edge = |i: usize, f: fn(f64, f64) -> f64| all.iter().map(|p| p[i]).reduce(f);
        let least = [0, 1].map(|i| edge(i, f64::min).expect("four"));
        let most = [0, 1].map(|i| edge(i, f64::max).expect("four"));
        let [x, y, w, h] = self.on_screen(&[least[0], least[1], most[0], most[1]], r.place(), r);
        [x - SIDE, y - HEAD, w + 2.0 * SIDE, h + HEAD + FOOT]
    }

    /// All questions that can be seen, the one that is being typed last.
    pub(super) fn questions(&self, r: &TileRenderer) -> Vec<Question> {
        let open = self.typing.as_ref().filter(|t| t.question);
        let mut all = Vec::new();
        for (group, typed) in &self.typed {
            let Some(asked) = typed
                .question
                .filter(|_| open.is_none_or(|t| t.group() != *group))
            else {
                continue;
            };
            let first = typed.ids.first().and_then(|i| self.find_shown(*i, r));
            let Some(d) = first else { continue };
            let Some(t) = d.stroke().extra().text.as_ref() else {
                continue;
            };
            if *t.content != *typed.begins {
                continue;
            }
            let map = d.place.to(r.place());
            let mut at = map.at(t.at.map(f64::from));
            let mut em = t.em.map(|v| f64::from(v) * map.scale);
            // It is in the hand, alone or with the table.
            if let Some(m) = self
                .select
                .moving()
                .filter(|_| self.select.keys.contains(&d.key))
            {
                (at, em) = (m.at(at), m.turn(em));
            }
            let area = self.box_around(at, em, asked.size, r);
            let (state, heard) = self.heard_by(*group, typed);
            let (state, heard) = match () {
                () if !asked.sent => ("Not sent yet".into(), false),
                () if !self.any_table() => ("The table is closed".into(), false),
                () if state.is_empty() => ("Nobody is here for this".into(), false),
                () => (state, heard),
            };
            let works = asked.sent && self.any_table() && self.works_on(*group, typed);
            all.push(Question {
                group: *group,
                works,
                area,
                to: self.asked_in(&typed.text),
                typing: false,
                sent: asked.sent,
                state,
                heard,
            });
        }
        // The order of a map is a new one every time.
        all.sort_by_key(|q| q.group);
        if let Some(t) = open {
            let b = &t.blocks[0];
            all.push(Question {
                group: t.group(),
                area: self.box_around(b.at, b.em, b.layout.size, r),
                to: self.asked_in(&t.text),
                typing: true,
                sent: false,
                state: String::new(),
                heard: false,
                works: false,
            });
        }
        all
    }

    /// The agents at the table that are named in a text, with their colors.
    fn asked_in(&self, text: &str) -> Vec<(String, usize)> {
        let names = self.table_names().into_iter();
        let own = names.filter(|n| table::is_told(text, std::slice::from_ref(n)));
        let all: Vec<String> = own.collect();
        let color = |n: String| {
            let color = self.color_at_table(&n);
            (n, color)
        };
        all.into_iter().map(color).collect()
    }

    /// Return: what is typed is a question, and it is done.
    pub(super) fn send_question(&mut self, r: &mut TileRenderer) -> anyhow::Result<()> {
        let names = self.table_names();
        let asks = |t: &Typing| t.question && table::says(&t.text, &names);
        if !self.typing.as_ref().is_some_and(asks) {
            return Ok(());
        }
        self.sends = true;
        let done = self.end_typing(r);
        self.sends = false;
        done
    }

    /// A question of nothing but names is none, so nothing is left of it.
    pub(super) fn tidy_question(&mut self) {
        let names = self.table_names();
        if let Some(t) = self.typing.as_mut().filter(|t| t.question) {
            let nothing = table::without_names(&t.text, &names).is_empty();
            t.text = if nothing { "" } else { t.text.trim() }.into();
        }
    }
}

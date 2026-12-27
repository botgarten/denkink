//! Input as the window delivers it, and recordings of it. The real pointer and a recording go
//! through the same queue and the same code.

use crate::settings::Nib;
use rune::{PointerButton, WheelDelta, WindowEvent};
use std::fmt::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

/// What a press on the canvas does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Brush,
    Select,
    Eraser,
    Text,
    Arrow,
    /// Takes the color of what it touches, then goes back to the tool before it.
    Pipette,
    /// Takes hold of things and moves or bends them. Beside them it moves the canvas.
    Hand,
    /// Writes a card.
    Card,
    /// Asks agents at the table.
    Ask,
}

impl Tool {
    const ALL: [Self; 9] = [
        Self::Brush,
        Self::Select,
        Self::Eraser,
        Self::Text,
        Self::Arrow,
        Self::Pipette,
        Self::Hand,
        Self::Card,
        Self::Ask,
    ];
}

/// Where the view goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// So that everything is seen, or what is chosen.
    All,
    /// One pixel of the canvas on one of the screen.
    Full,
}

/// What is inside of a shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inside {
    Nothing,
    Color,
    Hatching,
    /// The next one of these.
    Next,
}

impl Inside {
    const ALL: [Self; 4] = [Self::Nothing, Self::Color, Self::Hatching, Self::Next];
}

/// What a choice does with the one before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Also {
    #[default]
    No,
    Add,
    Remove,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    /// px from the window's upper left corner.
    Move([f64; 2]),
    /// Draws.
    Primary(bool),
    /// Takes back what has been drawn since the press.
    Cancel,
    /// Takes back the last stroke, or brings it back.
    Undo,
    Redo,
    Use(Tool),
    /// Chooses nothing any more, and without a choice goes back to the brush.
    Leave,
    /// Of the chosen strokes, or the brush.
    Color(u8),
    /// One step thicker or thinner.
    Width(bool),
    /// Of the pen, the marker, the letters or the eraser: which of its widths.
    Size(u8),
    /// Any color, as RGBA in one number.
    Ink(u32),
    /// What the brush draws with.
    Nib(Nib),
    /// What is inside of the chosen shapes, or of the one at the pointer.
    Fill(Inside),
    /// Arrows have gaps in their line: those that are chosen, or else those that come.
    Dashed(bool),
    /// One of the colors for it.
    FillColor(u8),
    /// The line follows how hard is pressed.
    UsePressure(bool),
    /// How hard is pressed from now on, 0 to 1.
    Pressure(f32),
    /// The eraser takes only what it touches, not whole strokes.
    Parts(bool),
    Go(View),
    Group(bool),
    Lock(bool),
    /// In front of or behind everything else in the layer.
    Front(bool),
    Delete,
    Copy,
    Cut,
    /// At the pointer, or in the middle of the window.
    Paste(bool),
    /// Chooses everything.
    All,
    Also(Also),
    /// Moves what is chosen by so many points.
    Nudge([f64; 2]),
    /// Moves the canvas: right or middle button.
    Pan(bool),
    /// Trackpad, in points.
    Scroll([f64; 2]),
    /// Mouse wheel in notches, or a scroll with the command key: zooms.
    Wheel(f64),
    /// Relative change of size.
    Pinch(f64),
}

/// Points of scrolling that count as one notch when they zoom.
const POINTS_PER_NOTCH: f64 = 40.0;

impl Input {
    pub fn from_window(e: &WindowEvent) -> Option<Self> {
        Some(match e {
            WindowEvent::PointerMoved {
                physical_x,
                physical_y,
                ..
            } => Self::Move([*physical_x, *physical_y]),
            WindowEvent::PointerButton {
                button, pressed, ..
            } => match button {
                PointerButton::Primary => Self::Primary(*pressed),
                PointerButton::Secondary | PointerButton::Middle => Self::Pan(*pressed),
                _ => return None,
            },
            WindowEvent::Wheel { delta, mods, .. } => match *delta {
                WheelDelta::Lines { dy, .. } => Self::Wheel(dy.into()),
                WheelDelta::Points { dy, .. } if mods.cmd || mods.ctrl => {
                    Self::Wheel(f64::from(dy) / POINTS_PER_NOTCH)
                }
                WheelDelta::Points { dx, dy } => Self::Scroll([dx.into(), dy.into()]),
                _ => return None,
            },
            WindowEvent::PinchGesture { delta, .. } => Self::Pinch(*delta),
            _ => return None,
        })
    }

    fn write(self) -> String {
        match self {
            Self::Move([x, y]) => format!("move,{x:.3},{y:.3}"),
            Self::Primary(on) => format!("primary,{},0", u8::from(on)),
            Self::Cancel => "cancel,0,0".into(),
            Self::Undo => "undo,0,0".into(),
            Self::Redo => "redo,0,0".into(),
            Self::Use(tool) => format!("select,{},0", tool as u8),
            Self::Leave => "leave,0,0".into(),
            Self::Color(i) => format!("color,{i},0"),
            Self::Width(up) => format!("width,{},0", u8::from(up)),
            Self::Size(i) => format!("size,{i},0"),
            Self::Ink(c) => format!("ink,{c},0"),
            Self::Nib(n) => format!("marker,{},0", n as u8),
            Self::Fill(f) => format!("fill,{},0", f as u8),
            Self::FillColor(i) => format!("fill-color,{i},0"),
            Self::Dashed(on) => format!("dashed,{},0", u8::from(on)),
            Self::UsePressure(on) => format!("use-pressure,{},0", u8::from(on)),
            Self::Pressure(p) => format!("pressure,{p:.3},0"),
            Self::Parts(on) => format!("parts,{},0", u8::from(on)),
            Self::Go(v) => format!("go,{},0", u8::from(v == View::Full)),
            Self::Group(on) => format!("group,{},0", u8::from(on)),
            Self::Lock(on) => format!("lock,{},0", u8::from(on)),
            Self::Front(on) => format!("front,{},0", u8::from(on)),
            Self::Delete => "delete,0,0".into(),
            Self::Copy => "copy,0,0".into(),
            Self::Cut => "cut,0,0".into(),
            Self::Paste(here) => format!("paste,{},0", u8::from(here)),
            Self::All => "all,0,0".into(),
            Self::Also(a) => format!("also,{},0", a as u8),
            Self::Nudge([x, y]) => format!("nudge,{x:.3},{y:.3}"),
            Self::Pan(on) => format!("pan,{},0", u8::from(on)),
            Self::Scroll([x, y]) => format!("scroll,{x:.3},{y:.3}"),
            Self::Wheel(n) => format!("wheel,{n:.4},0"),
            Self::Pinch(d) => format!("pinch,{d:.6},0"),
        }
    }

    fn parse(kind: &str, a: f64, b: f64) -> Option<Self> {
        Some(match kind {
            "move" => Self::Move([a, b]),
            "primary" => Self::Primary(a != 0.0),
            "cancel" => Self::Cancel,
            "undo" => Self::Undo,
            "redo" => Self::Redo,
            "select" => Self::Use(*Tool::ALL.get(a as usize)?),
            "ink" => Self::Ink(a as u32),
            "marker" => Self::Nib(*Nib::ALL.get(a as usize)?),
            "fill" => Self::Fill(*Inside::ALL.get(a as usize)?),
            "fill-color" => Self::FillColor(a as u8),
            "dashed" => Self::Dashed(a != 0.0),
            "use-pressure" => Self::UsePressure(a != 0.0),
            "pressure" => Self::Pressure(a as f32),
            "parts" => Self::Parts(a != 0.0),
            "go" => Self::Go(if a == 0.0 { View::All } else { View::Full }),
            "group" => Self::Group(a != 0.0),
            "lock" => Self::Lock(a != 0.0),
            "front" => Self::Front(a != 0.0),
            "leave" => Self::Leave,
            "color" => Self::Color(a as u8),
            "width" => Self::Width(a != 0.0),
            "size" => Self::Size(a as u8),
            "delete" => Self::Delete,
            "copy" => Self::Copy,
            "cut" => Self::Cut,
            "paste" => Self::Paste(a != 0.0),
            "all" => Self::All,
            "also" => Self::Also(*[Also::No, Also::Add, Also::Remove].get(a as usize)?),
            "nudge" => Self::Nudge([a, b]),
            "pan" => Self::Pan(a != 0.0),
            "scroll" => Self::Scroll([a, b]),
            "wheel" => Self::Wheel(a),
            "pinch" => Self::Pinch(a),
            _ => return None,
        })
    }
}

/// Events with the time since the recording's start.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trace(pub Vec<(Duration, Input)>);

impl Trace {
    /// Where most events lie between two frames of the display they were recorded on. The pointer
    /// moves in step with the display, but the first event can come at any time.
    pub fn offset(&self, step: Duration) -> Duration {
        let turn = std::f64::consts::TAU / step.as_secs_f64();
        let (y, x) = self.0.iter().fold((0.0, 0.0), |(y, x), (t, _)| {
            let (sin, cos) = (t.as_secs_f64() * turn).sin_cos();
            (y + sin, x + cos)
        });
        Duration::from_secs_f64(y.atan2(x).rem_euclid(std::f64::consts::TAU) / turn)
    }

    pub fn load(path: &Path) -> anyhow::Result<Self> {
        Self::parse(&std::fs::read_to_string(path)?)
    }

    fn parse(text: &str) -> anyhow::Result<Self> {
        let line = |l: &str| {
            let mut f = l.split(',');
            let at = Duration::from_micros(f.next()?.parse().ok()?);
            let kind = f.next()?;
            let (a, b) = (f.next()?.parse().ok()?, f.next()?.parse().ok()?);
            Some((at, Input::parse(kind, a, b)?))
        };
        text.lines()
            .skip(1)
            .map(|l| line(l).ok_or_else(|| anyhow::anyhow!("not a recorded event: {l}")))
            .collect::<anyhow::Result<_>>()
            .map(Self)
    }

    fn text(&self) -> String {
        let mut s = String::from("us,kind,a,b\n");
        for (at, e) in &self.0 {
            let _ = writeln!(s, "{},{}", at.as_micros(), e.write());
        }
        s
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Ok(std::fs::write(path, self.text())?)
    }
}

/// Records from the first press on.
pub struct Recorder {
    pub length: Duration,
    start: Option<Instant>,
    trace: Trace,
    last_move: Option<Input>,
}

impl Recorder {
    pub fn new(length: Duration) -> Self {
        Self {
            length,
            start: None,
            trace: Trace::default(),
            last_move: None,
        }
    }

    pub fn note(&mut self, at: Instant, e: Input) {
        if self.start.is_none() {
            if e != Input::Primary(true) {
                self.last_move = Some(e).filter(|e| matches!(e, Input::Move(_)));
                return;
            }
            self.start = Some(at);
            // The press itself has no position.
            let first = self.last_move.map(|m| (Duration::ZERO, m));
            self.trace.0.extend(first);
        }
        let t = at.duration_since(self.start.expect("set above"));
        self.trace.0.push((t, e));
    }

    /// The recording once its time is over. A stroke that is still being drawn ends there.
    pub fn take_if_done(&mut self) -> Option<Trace> {
        self.start.filter(|s| s.elapsed() >= self.length)?;
        let mut trace = std::mem::take(&mut self.trace);
        trace.0.retain(|(t, _)| *t < self.length);
        trace.0.push((self.length, Input::Primary(false)));
        Some(trace)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_is_where_most_events_lie() {
        let ms = |t: f64| (Duration::from_secs_f64(t / 1e3), Input::Pan(true));
        let trace = Trace(
            [0.0]
                .into_iter()
                .chain((1..50).map(|k| f64::from(k) * 8.0 + 6.0))
                .map(ms)
                .collect(),
        );
        let offset = trace.offset(Duration::from_millis(8)).as_secs_f64() * 1e3;
        assert!((offset - 6.0).abs() < 0.2, "{offset}");
    }

    #[test]
    fn a_trace_survives_the_file() {
        let ms = Duration::from_millis;
        let t = Trace(vec![
            (ms(0), Input::Move([1.5, 2.25])),
            (ms(0), Input::Primary(true)),
            (ms(3), Input::Scroll([-1.0, 4.5])),
            (ms(4), Input::Wheel(-0.25)),
            (ms(5), Input::Pinch(0.0125)),
            (ms(6), Input::Pan(false)),
            (ms(6), Input::Cancel),
            (ms(6), Input::Undo),
            (ms(6), Input::Redo),
            (ms(6), Input::Use(Tool::Select)),
            (ms(6), Input::Use(Tool::Eraser)),
            (ms(6), Input::Use(Tool::Brush)),
            (ms(6), Input::Leave),
            (ms(6), Input::Nib(Nib::Glow)),
            (ms(6), Input::Fill(Inside::Hatching)),
            (ms(6), Input::FillColor(2)),
            (ms(6), Input::Color(3)),
            (ms(6), Input::Width(false)),
            (ms(6), Input::Size(4)),
            (ms(6), Input::Delete),
            (ms(7), Input::Primary(false)),
        ]);
        assert_eq!(Trace::parse(&t.text()).unwrap(), t);
        assert!(Trace::parse("us,kind,a,b\n1,jump,0,0\n").is_err());
    }

    #[test]
    fn records_from_the_first_press() {
        let mut r = Recorder::new(Duration::ZERO);
        let now = Instant::now();
        r.note(now, Input::Move([1.0, 1.0]));
        r.note(now, Input::Move([2.0, 2.0]));
        assert!(r.take_if_done().is_none());
        r.length = Duration::from_millis(5);
        r.note(now, Input::Primary(true));
        r.note(now + Duration::from_millis(2), Input::Move([3.0, 3.0]));
        r.note(now + Duration::from_millis(9), Input::Move([4.0, 4.0]));
        std::thread::sleep(Duration::from_millis(6));
        let t = r.take_if_done().unwrap();
        let moves: Vec<_> = t.0.iter().map(|e| e.1).collect();
        assert_eq!(
            moves,
            [
                Input::Move([2.0, 2.0]),
                Input::Primary(true),
                Input::Move([3.0, 3.0]),
                Input::Primary(false)
            ]
        );
    }
}

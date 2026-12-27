//! The wheel for any color: a ring with every hue, and in it a field from gray to strong and from dark to bright.
//! It is the same on the Mac and on the phone. Only its size and who gets the ink are up to them.

use crate::board::Look;
use crate::icons;
use crate::input::{Input, Tool};
use crate::skin::Skin;
use rune::{Color, Cursor, Drag, El, Phase, Pixels, el, icon};
use std::cell::RefCell;
use std::sync::OnceLock;

/// How thick the ring is, and what is left free between it and the field, as shares of the size.
const RING: f64 = 0.125;
const FREE: f64 = 0.03;
/// So many pixels has the picture of the ring, and the field.
const RING_PX: u32 = 640;
const FIELD_PX: u32 = 64;

/// A color as the wheel shows it, everything from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hue {
    pub hue: f64,
    pub strong: f64,
    pub bright: f64,
}

/// What a color becomes if somebody wants another hue of one that has nearly none.
const LIVELY: Hue = Hue {
    hue: 0.6,
    strong: 0.82,
    bright: 0.94,
};

impl Hue {
    /// Black and grays have no hue, and keep that of `last`.
    pub fn of([r, g, b, _]: [u8; 4], last: Option<Self>) -> Self {
        let [r, g, b] = [r, g, b].map(|v| f64::from(v) / 255.0);
        let (high, low) = (r.max(g).max(b), r.min(g).min(b));
        let wide = high - low;
        let hue = if wide <= 0.0 {
            last.unwrap_or(LIVELY).hue
        } else if high == r {
            ((g - b) / wide).rem_euclid(6.0) / 6.0
        } else if high == g {
            ((b - r) / wide + 2.0) / 6.0
        } else {
            ((r - g) / wide + 4.0) / 6.0
        };
        Self {
            hue,
            strong: if high > 0.0 { wide / high } else { 0.0 },
            bright: high,
        }
    }

    pub fn color(self) -> [u8; 4] {
        let [r, g, b] = [0.0, 4.0, 2.0].map(|k| {
            let part = ((self.hue * 6.0 + k).rem_euclid(6.0) - 3.0).abs() - 1.0;
            let v = self.bright * (1.0 - self.strong * (1.0 - part.clamp(0.0, 1.0)));
            (v * 255.0).round() as u8
        });
        [r, g, b, 255]
    }

    /// Another hue of it would look the same.
    fn is_dull(self) -> bool {
        self.strong < 0.2 || self.bright < 0.35
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Ring,
    Field,
}

/// Where things are in a wheel of this size: the middle of the ring's line, and half a side of the field.
fn measures(size: f64) -> (f64, f64) {
    let ring = size * (0.5 - RING / 2.0);
    let field = size * (0.5 - RING - FREE) / std::f64::consts::SQRT_2;
    (ring, field)
}

/// What somebody does with the wheel, and what it was set to last. A color alone does not say that: black has no hue.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wheel {
    last: Option<Hue>,
    holds: Option<Part>,
}

impl Wheel {
    /// Somebody is turning it.
    pub fn is_held(&self) -> bool {
        self.holds.is_some()
    }

    /// Where its handles are. None: what is chosen has several colors.
    pub fn shows(&self, look: &Look) -> Option<Hue> {
        if self.is_held() {
            return self.last;
        }
        // On dark paper it shows what one sees there.
        let c = look.meant(look.current()?);
        match self.last {
            Some(h) if h.color()[..3] == c[..3] => Some(h),
            last => Some(Hue::of(c, last)),
        }
    }

    /// Of a wheel as wide as what is dragged on. Gives the ink if it is another one now.
    pub fn drag(&mut self, look: &Look, d: &Drag) -> Option<Input> {
        let size = f64::from(d.w);
        let [x, y] = [d.x, d.y].map(|v| f64::from(v) - size / 2.0);
        let (_, half) = measures(size);
        let mut was = self.last.filter(|_| self.is_held());
        if d.phase == Phase::Down {
            // A little beside the field still means it: its corners are black, white and the full color.
            let near = half + size * FREE / 2.0;
            let part = match x.abs().max(y.abs()) <= near {
                true => Part::Field,
                false if x.hypot(y) <= size * 0.54 => Part::Ring,
                false => return None,
            };
            let mut from = self.shows(look).unwrap_or(LIVELY);
            // Ink is nearly black. If only its hue turned, nothing would seem to happen.
            if part == Part::Ring && from.is_dull() && self.last != Some(from) {
                from = LIVELY;
            }
            (self.last, self.holds) = (Some(from), Some(part));
            was = None;
        }
        let (part, mut now) = (self.holds?, self.last?);
        if d.phase == Phase::Up {
            self.holds = None;
        }
        // Whatever took the pointer away has moved it, too.
        if d.cancelled {
            return None;
        }
        match part {
            // Red is above, and it goes on as the hand of a clock.
            Part::Ring if x != 0.0 || y != 0.0 => {
                now.hue = (x.atan2(-y) / std::f64::consts::TAU).rem_euclid(1.0);
            }
            Part::Ring => {}
            Part::Field => {
                let share = |v: f64| ((v / half + 1.0) / 2.0).clamp(0.0, 1.0);
                (now.strong, now.bright) = (share(x), 1.0 - share(y));
            }
        }
        self.last = Some(now);
        let c = now.color();
        let new = was.is_none_or(|w| w.color() != c);
        new.then(|| Input::Ink(u32::from_be_bytes(look.meant(c))))
    }
}

/// There is something that can have any color.
pub fn is_for(look: &Look) -> bool {
    if look.asks {
        return false;
    }
    let paints = matches!(
        look.tool,
        Tool::Brush | Tool::Arrow | Tool::Text | Tool::Card
    );
    match look.chosen {
        true => !look.folded && !look.locked,
        false => look.typing || paints,
    }
}

/// The color that is in use, if it is none of those beside the wheel.
pub fn own(look: &Look) -> Option<[u8; 4]> {
    let c = look.current()?;
    let there = look.palette().iter().any(|p| p[..3] == c[..3]);
    (!there).then_some([c[0], c[1], c[2], 255])
}

/// What is on the button that opens it: all hues, and in the middle the color that is not beside it.
pub fn sign(look: &Look, size: f32) -> El {
    let dot = own(look).map(|c| {
        let wide = (size * 0.36).round();
        let at = (size - wide) / 2.0;
        disc(wide, look.shown(c)).absolute(at, at)
    });
    el().size(size, size)
        .child(icon(&icons::COLORS, size))
        .children(dot)
}

fn disc(size: f32, [r, g, b, a]: [u8; 4]) -> El {
    el().size(size, size)
        .radius(size / 2.0)
        .fill(Color::srgba_u8(r, g, b, a))
}

/// The wheel. Whoever shows it has to give it `on_drag`.
pub fn view(wheel: &Wheel, look: &Look, size: f32, skin: Skin) -> El {
    let shown = wheel.shows(look);
    let full = f64::from(size);
    let (ring, half) = measures(full);
    let wide = (full * RING) as f32;
    let handle = |x: f64, y: f64, wide: f32, held: bool, c: [u8; 4]| {
        // Larger below a finger, or one would not see it.
        let wide = if held { wide * 1.35 } else { wide };
        let at = |v: f64| (full / 2.0 + v) as f32 - wide / 2.0;
        disc(wide, c)
            .border(3.0, Color::WHITE)
            .shadow(1.0, 5.0, skin.shade().alpha(0.45))
            .absolute(at(x), at(y))
    };
    let handles = shown.map(|h| {
        let turn = h.hue * std::f64::consts::TAU;
        let pure = Hue {
            strong: 1.0,
            bright: 1.0,
            ..h
        };
        let on = |p| wheel.holds == Some(p);
        let of = |v: f64| (2.0 * v - 1.0) * half;
        [
            handle(
                ring * turn.sin(),
                -ring * turn.cos(),
                wide,
                on(Part::Ring),
                pure.color(),
            ),
            handle(
                of(h.strong),
                of(1.0 - h.bright),
                wide * 0.85,
                on(Part::Field),
                h.color(),
            ),
        ]
    });
    let side = 2.0 * half as f32;
    let field = el()
        .size(side, side)
        .radius(size * 0.035)
        .pixels(&field_px(shown.unwrap_or(LIVELY).hue))
        .absolute((size - side) / 2.0, (size - side) / 2.0);
    el().key("wheel")
        .role("slider")
        .label("Any color")
        .size(size, size)
        .cursor(Cursor::Crosshair)
        .child(el().size(size, size).pixels(ring_px()).absolute(0.0, 0.0))
        .child(field)
        .children(handles.into_iter().flatten())
}

fn ring_px() -> &'static Pixels {
    static PX: OnceLock<Pixels> = OnceLock::new();
    PX.get_or_init(|| {
        let full = f64::from(RING_PX);
        let (ring, thick) = (measures(full).0, full * RING);
        let one = |x: u32, y: u32| {
            let [x, y] = [x, y].map(|v| f64::from(v) + 0.5 - full / 2.0);
            let hue = (x.atan2(-y) / std::f64::consts::TAU).rem_euclid(1.0);
            let [r, g, b, _] = Hue {
                hue,
                strong: 1.0,
                bright: 1.0,
            }
            .color();
            // Its edges are as wide as a pixel on the screen, and are smooth.
            let inside = thick / 2.0 - 1.0 - (x.hypot(y) - ring).abs();
            let a = (inside / 1.5 + 0.5).clamp(0.0, 1.0);
            [r, g, b, (a * 255.0).round() as u8]
        };
        let all = (0..RING_PX).flat_map(|y| (0..RING_PX).flat_map(move |x| one(x, y)));
        Pixels::from_rgba(RING_PX, RING_PX, all.collect())
    })
}

/// The field for a hue. It is made anew only when that turns.
fn field_px(hue: f64) -> Pixels {
    thread_local! {
        static PX: RefCell<Option<(f64, Pixels)>> = const { RefCell::new(None) };
    }
    PX.with_borrow_mut(|had| {
        if let Some((_, px)) = had.as_ref().filter(|(h, _)| *h == hue) {
            return px.clone();
        }
        let last = f64::from(FIELD_PX - 1);
        let one = |x: u32, y: u32| {
            Hue {
                hue,
                strong: f64::from(x) / last,
                bright: 1.0 - f64::from(y) / last,
            }
            .color()
        };
        let all = (0..FIELD_PX).flat_map(|y| (0..FIELD_PX).flat_map(move |x| one(x, y)));
        let px = Pixels::from_rgba(FIELD_PX, FIELD_PX, all.collect());
        *had = Some((hue, px.clone()));
        px
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_stays_what_it_is() {
        for r in (0..=255).step_by(15) {
            for g in (0..=255).step_by(15) {
                for b in (0..=255).step_by(15) {
                    let c = [r as u8, g as u8, b as u8, 255];
                    assert_eq!(Hue::of(c, None).color(), c);
                }
            }
        }
        // Black remembers where the ring was.
        let green = Hue::of([0, 200, 60, 255], None);
        assert_eq!(Hue::of([0, 0, 0, 255], Some(green)).hue, green.hue);
    }

    #[test]
    fn the_field_lies_within_the_ring() {
        for size in [150.0, 224.0, 252.0] {
            let (ring, half) = measures(size);
            let inner = ring - size * RING / 2.0;
            assert!(half * std::f64::consts::SQRT_2 < inner);
            assert!(ring + size * RING / 2.0 <= size / 2.0 + 1e-9);
        }
    }
}

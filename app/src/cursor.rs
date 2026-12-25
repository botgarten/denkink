//! The pointer over the canvas: a small ring whose middle is where a stroke begins.

use crate::board::{Grip, Look};
use crate::brand;
use crate::input::Tool;
use rune::{Cursor, CursorImage, El};
use std::cell::RefCell;
use std::collections::HashMap;

/// Pixels per point of the image.
const SCALE: f32 = 2.0;
/// Half the width of the ring's line, and how far the light edge outside it reaches, which shows it
/// on dark strokes. Pixels.
const LINE: f64 = 1.0;
const EDGE: f64 = 2.0;
/// The brush's widths in points: the inside of the ring, so the stroke fills it.
pub const WIDTHS_PT: [f64; 6] = [2.0, 4.0, 7.0, 12.0, 20.0, 34.0];
pub const COLORS: [[u8; 4]; 6] = [
    solid(brand::PENS[0]),
    solid(brand::PENS[1]),
    solid(brand::PENS[2]),
    solid(brand::PENS[3]),
    solid(brand::PENS[4]),
    solid(brand::PENS[5]),
];
/// What they were before the app had colors of its own.
pub const OLD_COLORS: [[u8; 4]; 6] = [
    [24, 24, 32, 255],
    [214, 48, 49, 255],
    [236, 138, 30, 255],
    [32, 148, 84, 255],
    [36, 104, 214, 255],
    [128, 72, 190, 255],
];

const fn solid([r, g, b]: [u8; 3]) -> [u8; 4] {
    [r, g, b, 255]
}

/// The marker's: what is below them can still be read.
pub const MARKERS_PT: [f64; 6] = [9.0, 13.0, 18.0, 26.0, 38.0, 54.0];
pub const MARKERS: [[u8; 4]; 6] = [
    [255, 214, 10, 115],
    [90, 210, 80, 105],
    [70, 170, 255, 105],
    [255, 90, 160, 100],
    [255, 140, 40, 110],
    [170, 110, 255, 100],
];
/// Of the pen that glows: as bright on dark paper as on white.
pub const GLOWS: [[u8; 4]; 6] = [
    [250, 184, 0, 255],
    [0, 196, 98, 255],
    [0, 150, 255, 255],
    [250, 10, 125, 255],
    [255, 92, 0, 255],
    [122, 36, 240, 255],
];
/// How high letters are.
pub const LETTERS_PT: [f64; 6] = [13.0, 17.0, 24.0, 34.0, 50.0, 76.0];
/// Everything inside is erased.
pub const ERASERS_PT: [f64; 3] = [8.0, 16.0, 34.0];
pub const ERASER: [u8; 4] = [120, 120, 130, 255];

/// Of the middle of the line, in pixels.
fn radius(width_pt: f64) -> f64 {
    width_pt * f64::from(SCALE) / 2.0 + LINE
}

/// Always even, so that the middle lies between pixels.
fn side(width_pt: f64) -> u32 {
    2 * (radius(width_pt) + EDGE + 2.0).ceil() as u32
}

/// Straight-alpha RGBA, `side` x `side`.
fn pixels(width_pt: f64, color: [u8; 4]) -> Vec<u8> {
    let (side, radius) = (side(width_pt), radius(width_pt));
    let c = f64::from(side) / 2.0;
    let mut out = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            // Outward from the middle of the line. Coverage with one pixel of smoothing.
            let d = (f64::from(x) + 0.5 - c).hypot(f64::from(y) + 0.5 - c) - radius;
            let cover = |v: f64| (v + 0.5).clamp(0.0, 1.0);
            let dark = cover(LINE - d.abs());
            // Only outside: inside, the ring lies on the stroke being drawn.
            let light = cover(EDGE - d) * cover(d + LINE) * 0.85;
            let alpha = light.max(dark);
            let rgb = [0, 1, 2].map(|i| {
                if alpha == 0.0 {
                    0.0
                } else {
                    (f64::from(color[i]) * dark + 255.0 * (alpha - dark)) / alpha
                }
            });
            out.extend(rgb.map(|v| v.round() as u8));
            out.push((alpha * 255.0).round() as u8);
        }
    }
    out
}

/// The ring in the size and color of what the brush draws, a gray one for the eraser, or a cross.
pub fn of(look: Look) -> Cursor {
    if let Some((grip, held)) = look.grip {
        return match grip {
            Grip::Move if held => Cursor::Grabbing,
            Grip::Move => Cursor::Grab,
            Grip::Pull([0, _]) => Cursor::ResizeNs,
            Grip::Pull([_, 0]) => Cursor::ResizeEw,
            Grip::Pull([a, b]) if a == b => Cursor::ResizeNwse,
            Grip::Pull(_) => Cursor::ResizeNesw,
        };
    }
    let (width, color) = match look.tool {
        Tool::Select | Tool::Arrow | Tool::Pipette => return Cursor::Crosshair,
        Tool::Text | Tool::Card | Tool::Ask => return Cursor::Text,
        Tool::Hand if look.holding => return Cursor::Grabbing,
        Tool::Hand => return Cursor::Grab,
        Tool::Eraser => (ERASERS_PT[look.eraser], ERASER),
        Tool::Brush => (look.width_pt(), look.shown(look.color)),
    };
    thread_local! {
        static RINGS: RefCell<HashMap<(u64, [u8; 4]), Option<CursorImage>>> = RefCell::default();
    }
    let color = [color[0], color[1], color[2], 255];
    let image = RINGS.with_borrow_mut(|rings| {
        // Free colors can be many.
        if rings.len() > 200 {
            rings.clear();
        }
        *rings.entry((width.to_bits(), color)).or_insert_with(|| {
            let side = side(width);
            CursorImage::rgba(side, side, &pixels(width, color), [side / 2; 2], SCALE)
        })
    });
    image.map_or(Cursor::Crosshair, Cursor::Image)
}

/// The canvas, drawn by the compositor at `slot`, with the pointer over it.
pub fn canvas(slot: u32, look: Look) -> El {
    rune::effect(slot)
        .key("canvas")
        .w_full()
        .h_full()
        .hit()
        .cursor(of(look))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_is_shown_over_the_canvas() {
        use rune::{Cx, Env, Runtime, el};
        fn view(_: &(), _: &mut Cx<()>) -> El {
            el().size(200.0, 200.0).child(canvas(1, Look::default()))
        }
        let mut rt = Runtime::new((), view, (200.0, 200.0), Env::new(true, 2.0));
        rt.frame(0.0);
        rt.pointer_move(100.0, 50.0);
        assert_eq!(rt.cursor(), of(Look::default()));
        rt.pointer_down(100.0, 50.0);
        rt.pointer_move(120.0, 60.0);
        assert_eq!(rt.cursor(), of(Look::default()), "while drawing");
    }

    #[test]
    fn the_ring_is_open_in_the_middle_and_closed_around() {
        for w in WIDTHS_PT {
            let p = pixels(w, COLORS[0]);
            let side = side(w);
            let alpha = |x: u32, y: u32| p[((y * side + x) * 4 + 3) as usize];
            let c = side / 2;
            assert_eq!(alpha(c, c), 0);
            // Inside the line nothing covers the stroke.
            let inner = (w * f64::from(SCALE)) as u32 / 2;
            assert!(
                alpha(c + inner - 1, c) < 70,
                "only smoothing at the inner edge"
            );
            assert!(alpha(c + inner, c) > 180);
            assert_eq!(alpha(0, 0), 0);
        }
    }
}

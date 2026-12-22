//! The pointer over the canvas: a small ring whose middle is where a stroke begins.

use crate::board::Look;
use crate::input::Tool;
use rune::{Cursor, CursorImage, El};
use std::sync::OnceLock;

/// Pixels per point of the image.
const SCALE: f32 = 2.0;
/// Half the width of the ring's line, and how far the light edge outside it reaches, which shows it
/// on dark strokes. Pixels.
const LINE: f64 = 1.0;
const EDGE: f64 = 2.0;
/// The brush's widths in points: the inside of the ring, so the stroke fills it.
pub const WIDTHS_PT: [f64; 6] = [2.0, 4.0, 7.0, 12.0, 20.0, 34.0];
pub const COLORS: [[u8; 4]; 6] = [
    [24, 24, 32, 255],
    [214, 48, 49, 255],
    [236, 138, 30, 255],
    [32, 148, 84, 255],
    [36, 104, 214, 255],
    [128, 72, 190, 255],
];

/// Everything inside is erased.
pub const ERASER_PT: f64 = 16.0;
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

/// The ring in the size and color of what the brush draws, a gray one for the eraser, or a cross for
/// choosing strokes.
pub fn of(look: Look) -> Cursor {
    let image = |w: f64, c: [u8; 4]| {
        let side = side(w);
        CursorImage::rgba(side, side, &pixels(w, c), [side / 2; 2], SCALE)
    };
    match look.tool {
        Tool::Select => return Cursor::Crosshair,
        Tool::Eraser => {
            static RING: OnceLock<Option<CursorImage>> = OnceLock::new();
            let ring = *RING.get_or_init(|| image(ERASER_PT, ERASER));
            return ring.map_or(Cursor::Crosshair, Cursor::Image);
        }
        Tool::Brush => {}
    }
    static RINGS: OnceLock<Vec<Option<CursorImage>>> = OnceLock::new();
    let rings = RINGS.get_or_init(|| {
        let all = WIDTHS_PT
            .iter()
            .flat_map(|&w| COLORS.iter().map(move |&c| (w, c)));
        all.map(|(w, c)| image(w, c)).collect()
    });
    let image = rings[look.width * COLORS.len() + look.color];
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

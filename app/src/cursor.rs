//! The pointer over the canvas: a small ring whose middle is where a stroke begins.

use rune::{Cursor, CursorImage, El};
use std::sync::OnceLock;

/// Pixels per point of the image.
const SCALE: f32 = 2.0;
/// Side of the image and radius of the ring, in pixels.
const SIDE: u32 = 24;
const RADIUS: f64 = 8.0;
/// Half the width of the dark line, and how far the light edge outside it reaches, which shows it
/// on dark strokes.
const LINE: f64 = 1.0;
const EDGE: f64 = 2.0;
/// The brush's width in points: the inside of the ring, so the stroke fills it.
pub const BRUSH_PT: f64 = 2.0 * (RADIUS - LINE) / SCALE as f64;
const DARK: [f64; 3] = [40.0, 40.0, 48.0];

/// Straight-alpha RGBA, `SIDE` x `SIDE`.
fn pixels() -> Vec<u8> {
    let c = f64::from(SIDE) / 2.0;
    let mut out = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            // Outward from the middle of the line. Coverage with one pixel of smoothing.
            let d = (f64::from(x) + 0.5 - c).hypot(f64::from(y) + 0.5 - c) - RADIUS;
            let cover = |v: f64| (v + 0.5).clamp(0.0, 1.0);
            let dark = cover(LINE - d.abs());
            // Only outside: inside, the ring lies on the stroke being drawn.
            let light = cover(EDGE - d) * cover(d + LINE) * 0.85;
            let alpha = light.max(dark);
            let rgb = DARK.map(|v| {
                if alpha == 0.0 {
                    0.0
                } else {
                    (v * dark + 255.0 * (alpha - dark)) / alpha
                }
            });
            out.extend(rgb.map(|v| v.round() as u8));
            out.push((alpha * 255.0).round() as u8);
        }
    }
    out
}

pub fn ring() -> Cursor {
    static RING: OnceLock<Option<CursorImage>> = OnceLock::new();
    let image = RING.get_or_init(|| {
        let half = SIDE / 2;
        CursorImage::rgba(SIDE, SIDE, &pixels(), [half, half], SCALE)
    });
    image.map_or(Cursor::Crosshair, Cursor::Image)
}

/// The canvas, drawn by the compositor at `slot`, with the ring over it.
pub fn canvas(slot: u32) -> El {
    rune::effect(slot)
        .key("canvas")
        .w_full()
        .h_full()
        .hit()
        .cursor(ring())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_is_shown_over_the_canvas() {
        use rune::{Cx, Env, Runtime, el};
        fn view(_: &(), _: &mut Cx<()>) -> El {
            el().size(200.0, 200.0).child(canvas(1))
        }
        let mut rt = Runtime::new((), view, (200.0, 200.0), Env::new(true, 2.0));
        rt.frame(0.0);
        rt.pointer_move(100.0, 50.0);
        assert_eq!(rt.cursor(), ring());
        rt.pointer_down(100.0, 50.0);
        rt.pointer_move(120.0, 60.0);
        assert_eq!(rt.cursor(), ring(), "while drawing");
    }

    #[test]
    fn the_ring_is_open_in_the_middle_and_closed_around() {
        let p = pixels();
        let alpha = |x: u32, y: u32| p[((y * SIDE + x) * 4 + 3) as usize];
        let c = SIDE / 2;
        assert_eq!(alpha(c, c), 0);
        // Inside the line nothing covers the stroke.
        let inner = (BRUSH_PT * f64::from(SCALE)) as u32 / 2;
        assert_eq!(alpha(c + inner - 2, c), 0);
        assert!(
            alpha(c + inner - 1, c) < 16,
            "only smoothing at the inner edge"
        );
        assert!(alpha(c + inner, c) > 200);
        assert_eq!(alpha(0, 0), 0);
        let r = RADIUS as u32;
        for (x, y) in [(c + r, c), (c - r - 1, c), (c, c + r), (c, c - r - 1)] {
            assert!(alpha(x, y) > 200, "{x} {y}: {}", alpha(x, y));
        }
    }
}

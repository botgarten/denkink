//! What Denkink looks like everywhere: its colors, as in the film. The logo and the name belong to each window.

use rune::Color;

type Rgb = [u8; 3];

pub const INK: Rgb = [0x1f, 0x2a, 0x4a];
pub const PAPER: Rgb = [0xfa, 0xfa, 0xf7];
/// As `PAPER` in theme.wgsl.
pub const NIGHT: Rgb = [17, 19, 28];
pub const BLUE: Rgb = [0x26, 0x76, 0xff];
/// The pens have the film's colors, a little deeper: this way they can be read on white paper and also
/// on dark paper, where light and dark change places.
pub const PENS: [Rgb; 6] = [
    [22, 29, 52],
    [236, 44, 124],
    [247, 127, 20],
    [18, 176, 106],
    [28, 104, 240],
    [134, 70, 206],
];

pub fn color([r, g, b]: Rgb) -> Color {
    Color::srgba_u8(r, g, b, 255)
}

pub fn clear([r, g, b]: Rgb, alpha: f32) -> Color {
    Color::srgba_u8(r, g, b, (alpha * 255.0).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pen_can_be_read_on_both_papers() {
        fn light(c: [u8; 3]) -> f64 {
            let [r, g, b] = c.map(|v| (f64::from(v) / 255.0).powf(2.2));
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        }
        let look = crate::board::Look {
            dark: true,
            dusk: 1.0,
            ..Default::default()
        };
        assert_eq!(look.shown([255; 4])[..3], NIGHT);
        for c in crate::cursor::COLORS {
            let [r, g, b, _] = look.shown(c);
            let white = light([255; 3]) / light([c[0], c[1], c[2]]);
            let dark = light([r, g, b]) / light(NIGHT);
            assert!(white > 2.4 && dark > 2.9, "{c:?}: {white:.1} {dark:.1}");
        }
    }
}

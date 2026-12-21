//! Strokes far larger or longer than the benchmarks' ones. They must be accepted and look the same
//! whether they were loaded or drawn, and whether they come from tiles or not.

use backend_capsule::TileRenderer;
use bench_core::{Stroke, camera::Camera, workload};
use std::time::Duration;

const SIZE: [u32; 2] = [1280, 800];

fn stroke(points: Vec<[f32; 2]>, width: f32) -> Stroke {
    Stroke {
        points,
        width,
        color: [0, 0, 0, 255],
        pressure: Vec::new(),
        curve: true,
    }
}

/// A wave over `size` world units around the middle of the world.
fn wave(n: usize, size: f32, turns: f32, width: f32) -> Stroke {
    let at = |i: usize| {
        let t = i as f32 / (n - 1) as f32;
        let y = (t * turns * std::f32::consts::TAU).sin() * 0.3;
        [1280.0 + (t - 0.5) * size, 800.0 + y * size]
    };
    stroke((0..n).map(at).collect(), width)
}

fn renderer(strokes: &[Stroke]) -> TileRenderer {
    let ms = Duration::from_millis;
    let mut r = TileRenderer::new(512, [ms(4), ms(7)], 128 << 20);
    r.init(SIZE[0], SIZE[1]).unwrap();
    r.load(strokes);
    r
}

fn picture(r: &mut TileRenderer, zoom: f64, cached: bool) -> Vec<u8> {
    r.cached = cached;
    let cam = Camera {
        center: [1280.0, 800.0],
        zoom,
    };
    for _ in 0..500 {
        let sharp = r.frame(cam).unwrap().sharp;
        r.finish();
        if sharp {
            return r.read_pixels().unwrap();
        }
    }
    panic!("never sharp at {zoom}x");
}

/// Pixels that differ by more than anti-aliasing does, and pixels that are not white.
fn compare(a: &[u8], b: &[u8]) -> (usize, usize) {
    let off = |a: &[u8], b: &[u8]| a[0].abs_diff(b[0]) > 64;
    (
        a.chunks_exact(4)
            .zip(b.chunks_exact(4))
            .filter(|(a, b)| off(a, b))
            .count(),
        a.chunks_exact(4).filter(|p| p[0] < 128).count(),
    )
}

#[test]
fn huge_strokes_look_the_same_drawn_and_loaded() {
    let base = workload::generate(200, 42, false);
    for (size, width) in [(2_400.0, 5.0), (20_000.0, 40.0), (160_000.0, 320.0)] {
        let s = wave(300, size, 3.0, width);
        let mut drawn = renderer(&base);
        // Before the stroke comes, all levels exist in the format for small ones.
        for zoom in [0.25, 1.0, 3.0] {
            picture(&mut drawn, zoom, true);
        }
        drawn.finish_live(s.clone()).unwrap();
        let mut all = base.clone();
        all.push(s);
        let mut loaded = renderer(&all);
        for zoom in [1280.0 / f64::from(size), 0.3, 1.0, 3.0, 20.0] {
            let direct = picture(&mut drawn, zoom, false);
            let tiles = picture(&mut drawn, zoom, true);
            let other = picture(&mut loaded, zoom, false);
            let (wrong, visible) = compare(&direct, &tiles);
            assert!(visible > 1000, "{size} at {zoom}x: {visible} pixels");
            assert!(wrong <= 8, "{size} at {zoom}x: {wrong} differ in tiles");
            let (wrong, _) = compare(&direct, &other);
            assert!(wrong <= 8, "{size} at {zoom}x: {wrong} differ if loaded");
        }
    }
}

#[test]
fn a_coarse_level_of_a_huge_stroke_is_close_to_the_fine_one() {
    // Just below and above the zoom where the coarse levels end. The steps of the compact format
    // are the largest compared to a pixel there.
    let mut r = renderer(&[]);
    r.finish_live(wave(300, 20_000.0, 3.0, 40.0)).unwrap();
    let coarse = picture(&mut r, 0.499_999, false);
    let fine = picture(&mut r, 0.500_001, false);
    let (wrong, visible) = compare(&coarse, &fine);
    assert!(visible > 1000);
    assert!(wrong <= 60, "{wrong} of {visible}");
}

#[test]
fn a_stroke_may_have_very_many_points() {
    let mut r = renderer(&workload::generate(50, 42, false));
    // Sharp turns that no level can simplify away.
    let zigzag = |n: usize| {
        let at = |i: usize| {
            let (x, y) = (i % 400, i / 400);
            // Irregular, like a hand. Pixels exactly between two lines may go either way.
            let shift = |k: usize| (i * k % 97) as f32 / 97.0 * 2.0;
            [
                100.0 + x as f32 * 6.0 + shift(31),
                60.0 + y as f32 * 9.0 + (x % 2) as f32 * 7.0 + shift(57),
            ]
        };
        stroke((0..n).map(at).collect(), 1.5)
    };
    r.finish_live(zigzag(60_000)).unwrap();
    for zoom in [0.2, 0.5, 1.0, 2.0, 5.0] {
        let direct = picture(&mut r, zoom, false);
        let tiles = picture(&mut r, zoom, true);
        let (wrong, visible) = compare(&direct, &tiles);
        assert!(visible > 1000, "{zoom}x: {visible} pixels");
        assert!(wrong <= 40, "{zoom}x: {wrong} differ");
    }
}

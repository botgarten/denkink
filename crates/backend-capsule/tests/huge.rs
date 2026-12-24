//! Strokes far larger or longer than the benchmarks' ones. They must be accepted and look the same
//! whether they were loaded or drawn, and whether they come from tiles or not.

use backend_capsule::TileRenderer;
use bench_core::{Id, Stroke, camera::Camera, workload};
use std::time::Duration;

const SIZE: [u32; 2] = [1280, 800];

fn stroke(points: Vec<[f32; 2]>, width: f32) -> Stroke {
    Stroke {
        points,
        width,
        color: [0, 0, 0, 255],
        pressure: Vec::new(),
        curve: true,
        handles: Vec::new(),
        id: Id::NONE,
        extra: None,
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

/// Strokes from the app's recordings, seen from 1x to the app's deepest zoom.
#[test]
fn recorded_strokes_at_any_zoom() {
    let mut strokes = Vec::new();
    for name in ["handwriting", "sketching", "circles"] {
        let path = format!("{}/../../app/traces/{name}.csv", env!("CARGO_MANIFEST_DIR"));
        let (mut at, mut live) = ([0f32; 2], None::<Vec<[f32; 2]>>);
        for line in std::fs::read_to_string(path).unwrap().lines().skip(1) {
            let f: Vec<&str> = line.split(',').collect();
            let num = |i: usize| f.get(i).and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let (a, b) = (num(2), num(3));
            match f[1] {
                "move" => {
                    at = [a, b];
                    if let Some(s) = &mut live
                        && s.last() != Some(&at)
                    {
                        s.push(at);
                    }
                }
                "primary" if a != 0.0 => live = Some(vec![at]),
                "primary" => {
                    if let Some(s) = live.take().filter(|s| s.len() > 1) {
                        strokes.push(stroke(s, 2.5));
                    }
                }
                _ => {}
            }
        }
    }
    let mut r = renderer(&strokes);
    for s in &strokes {
        let mid = s.points[s.points.len() / 2].map(f64::from);
        for zoom in [1.0, 64.0, 1024.0, 4096.0] {
            r.cached = true;
            let cam = Camera { center: mid, zoom };
            for _ in 0..500 {
                let sharp = r.frame(cam).unwrap().sharp;
                r.finish();
                if sharp {
                    break;
                }
            }
        }
    }
}

/// A quick zigzag drawn while zoomed far out, then seen from very close: one piece of it would need
/// more points than a block holds.
#[test]
fn a_stroke_drawn_far_out_seen_from_close() {
    let points = (0..40)
        .map(|i| [1280.0 + i as f32 * 3000.0, 800.0 + (i % 2) as f32 * 3000.0])
        .collect();
    let mut r = renderer(&[]);
    r.finish_live(stroke(points, 100.0)).unwrap();
    for zoom in [1.0 / 64.0, 1.0, 64.0, 4096.0] {
        r.cached = true;
        let cam = Camera {
            center: [1280.0 + 1500.0, 800.0 + 1500.0],
            zoom,
        };
        for _ in 0..300 {
            let sharp = r.frame(cam).unwrap().sharp;
            r.finish();
            if sharp {
                break;
            }
        }
    }
}

/// Tiles from very close are still cached when a stroke drawn far out is finished. Only cached
/// tiles may be looked at, not every place for one that the stroke touches at that zoom.
#[test]
fn a_large_stroke_finished_after_looking_from_close() {
    let mut r = renderer(&[]);
    r.cached = true;
    for zoom in [4096.0, 1.0 / 64.0] {
        let cam = Camera {
            center: [1280.0, 800.0],
            zoom,
        };
        for _ in 0..50 {
            let sharp = r.frame(cam).unwrap().sharp;
            r.finish();
            if sharp {
                break;
            }
        }
    }
    let start = std::time::Instant::now();
    let points = (0..40)
        .map(|i| [1280.0 + i as f32 * 3000.0, 800.0 + (i % 2) as f32 * 3000.0])
        .collect();
    r.finish_live(stroke(points, 300.0)).unwrap();
    let cam = Camera {
        center: [1280.0, 800.0],
        zoom: 1.0 / 64.0,
    };
    for _ in 0..50 {
        let sharp = r.frame(cam).unwrap().sharp;
        r.finish();
        if sharp {
            break;
        }
    }
    let ms = start.elapsed().as_secs_f64() * 1e3;
    assert!(ms < 2000.0, "{ms:.0} ms");
}

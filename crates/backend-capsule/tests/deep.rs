//! Strokes at different depths of the zoom: drawn, seen and changed from one another.

use backend_capsule::TileRenderer;
use bench_core::{Stroke, camera::Camera, workload};
use std::time::Duration;

const SIZE: [u32; 2] = [1280, 800];
const HOME: Camera = Camera {
    center: [1280.0, 800.0],
    zoom: 1.0,
};

fn renderer(strokes: &[Stroke]) -> TileRenderer {
    let ms = Duration::from_millis;
    let mut r = TileRenderer::new(512, [ms(4), ms(7)], 128 << 20);
    r.init(SIZE[0], SIZE[1]).unwrap();
    r.load(strokes);
    r
}

fn picture(r: &mut TileRenderer, cam: Camera) -> Vec<u8> {
    for _ in 0..500 {
        let sharp = r.frame(cam).unwrap().sharp;
        r.finish();
        if sharp {
            return r.read_pixels().unwrap();
        }
    }
    panic!("never sharp at {cam:?}");
}

/// Pixels that differ by more than half of the range.
fn differ(a: &[u8], b: &[u8]) -> usize {
    let far = |(a, b): (&[u8], &[u8])| (0..3).any(|c| a[c].abs_diff(b[c]) > 128);
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .filter(|&p| far(p))
        .count()
}

fn go(r: &mut TileRenderer, cam: &mut Camera, doublings: i32) {
    for _ in 0..doublings.abs() {
        cam.zoom *= f64::from(doublings.signum()).exp2();
        r.travel(cam);
    }
}

/// Back to 1x at depth 0.
fn home(r: &mut TileRenderer, cam: &mut Camera) {
    let doublings = cam.zoom.log2().round() as i32 + 10 * r.depth();
    go(r, cam, -doublings);
}

/// Strokes that fill the view.
fn around(cam: Camera, n: usize, seed: u64) -> Vec<Stroke> {
    let mut strokes = workload::generate(n, seed, false);
    for s in &mut strokes {
        for p in &mut s.points {
            *p = [0, 1].map(|i| {
                (cam.center[i] + (f64::from(p[i]) - HOME.center[i]) / 2.0 / cam.zoom) as f32
            });
        }
        s.width /= 2.0 * cam.zoom as f32;
    }
    strokes
}

fn draw(r: &mut TileRenderer, strokes: Vec<Stroke>) {
    for s in strokes {
        r.finish_live(s).unwrap();
    }
}

fn all(r: &mut TileRenderer) -> Vec<u32> {
    let mut ids = Vec::new();
    r.query(&[-1e5, -1e5, 1e5, 1e5], &mut ids);
    ids
}

#[test]
fn what_is_deleted_below_leaves_nothing_above() {
    let mut r = renderer(&workload::generate(200, 1, false));
    let mut cam = HOME;
    let before = picture(&mut r, cam);
    let mut below = Vec::new();
    for _ in 0..4 {
        go(&mut r, &mut cam, 10);
        below.push(picture(&mut r, cam));
        let strokes = around(cam, 50, 2);
        let old = r.stroke_count() as u32;
        draw(&mut r, strokes);
        assert!(differ(&picture(&mut r, cam), below.last().unwrap()) > 1_000);
        r.delete(&(old..r.stroke_count() as u32).collect::<Vec<_>>());
    }
    assert_eq!(r.depth(), 4);
    for b in below.iter().rev() {
        assert_eq!(differ(&picture(&mut r, cam), b), 0, "depth {}", r.depth());
        go(&mut r, &mut cam, -10);
    }
    home(&mut r, &mut cam);
    assert_eq!(r.depth(), 0);
    assert_eq!(differ(&picture(&mut r, HOME), &before), 0);
}

#[test]
fn both_sides_of_a_change_show_the_same() {
    let mut r = renderer(&workload::generate(200, 1, false));
    let mut cam = HOME;
    go(&mut r, &mut cam, 10);
    let strokes = around(cam, 100, 3);
    draw(&mut r, strokes);
    // Deep in this world, where the one above still reaches.
    let below = picture(&mut r, Camera { zoom: 0.25, ..cam });
    let mut up = Camera { zoom: 0.1, ..cam };
    assert!(r.travel(&mut up));
    up.zoom = 256.0;
    let above = picture(&mut r, up);
    assert_eq!(r.depth(), 0);
    assert!(differ(&below, &above) < 20, "{}", differ(&below, &above));
    // Delete them from up here: they are gone below, too.
    let own = r.stroke_count();
    let ids: Vec<u32> = all(&mut r).into_iter().filter(|&i| i >= 200).collect();
    assert_eq!(ids.len(), 100, "of {own}");
    r.delete(&ids);
    let bare = picture(&mut r, up);
    let gone = differ(&bare, &above);
    assert!(gone > 500, "{gone}");
    let mut down = Camera { zoom: 257.0, ..up };
    assert!(r.travel(&mut down));
    let below = picture(&mut r, Camera { zoom: 0.25, ..down });
    assert!(differ(&bare, &below) < 20);
}

#[test]
fn a_stroke_deleted_from_below_is_gone_above() {
    let strokes = workload::generate(200, 1, false);
    let mut r = renderer(&strokes);
    // Onto the topmost stroke.
    let mut cam = Camera {
        center: strokes[199].points[20].map(f64::from),
        zoom: 1.0,
    };
    go(&mut r, &mut cam, 25);
    assert_eq!(r.depth(), 2);
    let top = *all(&mut r).last().unwrap();
    // It is not from here, so it cannot be moved, only deleted.
    r.select(vec![top]);
    r.drop_selection(false).unwrap();
    r.delete(&[top]);
    home(&mut r, &mut cam);
    assert_eq!(r.depth(), 0);
    let mut without = renderer(&strokes[..199]);
    assert_eq!(
        differ(&picture(&mut r, HOME), &picture(&mut without, HOME)),
        0
    );
}

#[test]
fn a_moved_stroke_is_moved_at_other_depths() {
    let mut r = renderer(&[]);
    let mut cam = HOME;
    go(&mut r, &mut cam, 10);
    let line = Stroke {
        points: vec![[-300.0, 0.0], [300.0, 0.0]]
            .iter()
            .map(|p: &[f32; 2]| [0, 1].map(|i| p[i] + cam.center[i] as f32))
            .collect(),
        width: 60.0,
        color: [0, 0, 0, 255],
        pressure: Vec::new(),
        curve: true,
        handles: Vec::new(),
    };
    r.finish_live(line).unwrap();
    // Both neighbours know the old place already.
    let mut up = Camera { zoom: 0.1, ..cam };
    r.travel(&mut up);
    let ink = |p: &[u8]| -> Vec<bool> { p.chunks_exact(4).map(|p| p[0] < 128).collect() };
    let old = ink(&picture(&mut r, up));
    let mut down = Camera { zoom: 300.0, ..up };
    r.travel(&mut down);
    picture(&mut r, down);
    let id = *all(&mut r).last().unwrap();
    r.select(vec![id]);
    assert_eq!(r.document().len(), 1);
    r.transform(0.0, 1.0, [0.0, 200.0]);
    r.drop_selection(false).unwrap();
    picture(&mut r, down);
    r.travel(&mut Camera { zoom: 0.1, ..down });
    let new = ink(&picture(&mut r, up));
    // 200 units there are 200 / 1024 here.
    let shift = (200.0 / 1024.0 * up.zoom).round() as usize * SIZE[0] as usize;
    let count = |v: &[bool]| v.iter().filter(|&&b| b).count();
    assert!(count(&old) > 150);
    let moved = old
        .iter()
        .zip(&new[shift..])
        .filter(|(a, b)| a != b)
        .count();
    assert!(moved < count(&old) / 10, "{moved} of {}", count(&old));
}

#[test]
fn far_out_and_back() {
    let strokes = workload::generate(300, 5, false);
    let mut r = renderer(&strokes);
    let before = picture(&mut r, HOME);
    let mut cam = HOME;
    go(&mut r, &mut cam, -7);
    assert_eq!(r.depth(), -1);
    let seen = picture(&mut r, cam);
    assert!(seen.chunks_exact(4).any(|p| p[0] < 200));
    // A frame around all of it, too large for the world below.
    let mut wide = strokes[0].clone();
    let c = cam.center.map(|v| v as f32);
    wide.points = vec![[c[0] - 50.0, c[1]], [c[0] + 50.0, c[1]]];
    wide.width = 5.0;
    r.finish_live(wide).unwrap();
    go(&mut r, &mut cam, 25);
    home(&mut r, &mut cam);
    assert_eq!(r.depth(), 0);
    let after = picture(&mut r, HOME);
    // 5 units up there are 5,120 here: it covers everything.
    let first = &after[..4];
    assert!(after.chunks_exact(4).all(|p| p == first));
    assert!(differ(&after, &before) > 1_000);
}

/// Draws at several depths, going back and forth. Returns the ids.
fn scribble(r: &mut TileRenderer, cam: &mut Camera) -> Vec<u32> {
    let mut ids = Vec::new();
    for (seed, step) in [(1, 10), (2, 10), (3, -20), (4, 10), (5, 0)] {
        for s in around(*cam, 30, seed) {
            ids.push(r.finish_live(s).unwrap());
        }
        go(r, cam, step);
    }
    ids
}

/// Pictures at 1x at three depths, starting from any place.
fn pictures(r: &mut TileRenderer, cam: &mut Camera) -> Vec<Vec<u8>> {
    home(r, cam);
    *cam = HOME;
    let mut all = vec![picture(r, *cam)];
    for _ in 0..2 {
        go(r, cam, 10);
        all.push(picture(r, *cam));
    }
    all
}

#[test]
fn undo_and_redo_from_any_depth() {
    let mut r = renderer(&[]);
    let mut cam = HOME;
    let blank = pictures(&mut r, &mut cam);
    home(&mut r, &mut cam);
    let ids = scribble(&mut r, &mut cam);
    let full = pictures(&mut r, &mut cam);
    assert!(full.iter().zip(&blank).all(|(a, b)| differ(a, b) > 500));
    // Two levels below the start, all of it backwards, some right after another without a frame.
    let mut gone = Vec::new();
    for (n, &id) in ids.iter().rev().enumerate() {
        gone.push(r.drawn(id));
        r.delete(&[id]);
        if n % 7 == 0 {
            r.frame(cam).unwrap();
            r.finish();
        }
    }
    assert!(r.document().is_empty());
    for (a, b) in pictures(&mut r, &mut cam).iter().zip(&blank) {
        assert_eq!(differ(a, b), 0);
    }
    for (n, s) in gone.iter().rev().enumerate() {
        r.restore(s).unwrap();
        if n % 7 == 0 {
            r.frame(cam).unwrap();
            r.finish();
        }
    }
    assert_eq!(r.document().len(), ids.len());
    for (a, b) in pictures(&mut r, &mut cam).iter().zip(&full) {
        assert_eq!(differ(a, b), 0);
    }
}

#[test]
fn a_stroke_undone_at_once_leaves_nothing() {
    let mut r = renderer(&workload::generate(50, 1, false));
    let before = picture(&mut r, HOME);
    for s in around(HOME, 20, 9) {
        let id = r.finish_live(s).unwrap();
        r.delete(&[id]);
    }
    assert_eq!(differ(&picture(&mut r, HOME), &before), 0);
}

#[test]
fn an_opened_document_looks_the_same() {
    let mut r = renderer(&[]);
    let mut cam = HOME;
    let ids = scribble(&mut r, &mut cam);
    r.delete(&ids[40..50]);
    let full = pictures(&mut r, &mut cam);
    let parts = |r: &mut TileRenderer| -> Vec<_> {
        r.document()
            .into_iter()
            .map(|d| (d.place.clone(), d.stroke().clone()))
            .collect()
    };
    let saved = parts(&mut r);
    let at = r.place().clone();
    let mut other = renderer(&workload::generate(50, 7, false));
    other.open(saved.clone(), &at).unwrap();
    assert_eq!(other.depth(), 2);
    assert_eq!(parts(&mut other), saved);
    let mut there = cam;
    for (a, b) in pictures(&mut other, &mut there).iter().zip(&full) {
        assert_eq!(differ(a, b), 0);
    }
}

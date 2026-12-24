//! Strokes at different depths of the zoom: drawn, seen and changed from one another.

use backend_capsule::{Motion, PaperLook, Pattern, TileRenderer};
use bench_core::{Id, Image, ImageData, Stroke, camera::Camera, workload};
use std::sync::Arc;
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

/// Of the stroke that was loaded as this one.
fn key(r: &TileRenderer, i: usize) -> u64 {
    r.key_of(i as u32)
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
        id: Id::NONE,
        extra: None,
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
    assert_eq!(r.document().len(), 0);
    r.transform(0.0, 1.0, [0.0, 200.0]);
    r.drop_selection(false).unwrap();
    assert_eq!(r.document().len(), 1);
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
fn scribble(r: &mut TileRenderer, cam: &mut Camera) -> Vec<u64> {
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
        gone.push(r.drawn(id).unwrap());
        r.replace(&[id], &[]).unwrap();
        assert!(r.drawn(id).is_none());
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
        r.replace(&[], std::slice::from_ref(s)).unwrap();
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
        let key = r.finish_live(s).unwrap();
        r.replace(&[key], &[]).unwrap();
    }
    assert_eq!(differ(&picture(&mut r, HOME), &before), 0);
}

#[test]
fn an_opened_document_looks_the_same() {
    let mut r = renderer(&[]);
    let mut cam = HOME;
    let ids = scribble(&mut r, &mut cam);
    r.replace(&ids[40..50], &[]).unwrap();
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

const STILL: Motion = Motion {
    pivot: [0.0; 2],
    rotation: 0.0,
    scale: 1.0,
    shift: [0.0; 2],
};

/// Deleted and brought back, strokes are below what was above them, at every depth.
#[test]
fn the_draw_order_survives_changes() {
    let mut r = renderer(&[]);
    let mut cam = HOME;
    let ids = scribble(&mut r, &mut cam);
    let full = pictures(&mut r, &mut cam);
    let some: Vec<u64> = ids.iter().copied().step_by(3).collect();
    let old: Vec<_> = some.iter().map(|&k| r.drawn(k).unwrap()).collect();
    r.replace(&some, &[]).unwrap();
    pictures(&mut r, &mut cam);
    r.replace(&[], &old).unwrap();
    // One after another, too, and a second time.
    for d in old.iter().rev() {
        r.replace(&[d.key], std::slice::from_ref(d)).unwrap();
    }
    let keys: Vec<u64> = r.document().iter().map(|d| d.key).collect();
    assert_eq!(keys, ids);
    for (a, b) in pictures(&mut r, &mut cam).iter().zip(&full) {
        assert_eq!(differ(a, b), 0);
    }
}

/// What is moved on top of the tiles must look like what is dropped, whatever depth it is from,
/// and moving back must give the old picture.
#[test]
fn strokes_from_every_depth_move_together() {
    let mut r = renderer(&[]);
    let mut cam = HOME;
    let mut ids = Vec::new();
    // Drawn at 1x, 1,024x and 1/1,024x, and of similar size on the screen that they are moved on.
    for (step, zoom) in [(8, 1.0), (4, 0.3), (-4, 1.0)] {
        go(&mut r, &mut cam, step);
        for s in around(
            Camera {
                zoom: cam.zoom * zoom,
                ..cam
            },
            20,
            3 + ids.len() as u64,
        ) {
            ids.push(r.finish_live(s).unwrap());
        }
    }
    assert_eq!(r.depth(), 1);
    let mut homes: Vec<i32> = r.document().iter().map(|d| d.place.depth).collect();
    homes.dedup();
    assert_eq!(homes, [0, 1]);
    let before = picture(&mut r, cam);
    let b = r.bounds(&ids).unwrap();
    let pivot = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    let old: Vec<_> = ids.iter().map(|&k| r.drawn(k).unwrap()).collect();

    r.pick(&ids, &[], pivot);
    assert_eq!(
        r.document().len(),
        ids.len(),
        "a picked stroke is still saved"
    );
    assert_eq!(differ(&picture(&mut r, cam), &before), 0);
    let (rotation, scale, shift) = (0.4, 0.7, [90.0 / cam.zoom, -40.0 / cam.zoom]);
    r.transform(rotation, scale, shift);
    let shown = picture(&mut r, cam);
    assert!(differ(&shown, &before) > 1_000);
    let new = r.moved(
        &ids,
        &Motion {
            pivot,
            rotation,
            scale,
            shift,
        },
    );
    r.replace(&ids, &new).unwrap();
    let dropped = picture(&mut r, cam);
    assert!(
        differ(&dropped, &shown) < 60,
        "{}",
        differ(&dropped, &shown)
    );
    let fresh = |r: &mut TileRenderer, cam: Camera| {
        r.clear_cache();
        picture(r, cam)
    };
    assert_eq!(differ(&fresh(&mut r, cam), &dropped), 0);

    r.replace(&ids, &old).unwrap();
    assert_eq!(differ(&picture(&mut r, cam), &before), 0);
    // Picked up and let go.
    r.pick(&ids, &[], pivot);
    r.transform(1.0, 1.0, [0.0; 2]);
    r.frame(cam).unwrap();
    r.unpick();
    assert_eq!(differ(&picture(&mut r, cam), &before), 0);
}

/// What was copied looks the same wherever it is pasted: far in, far out and in another document,
/// also its details.
#[test]
fn a_copy_looks_the_same_at_any_depth() {
    let mut r = renderer(&[]);
    let mut cam = HOME;
    for (step, zoom) in [(8, 1.0), (4, 0.3), (-4, 1.0)] {
        go(&mut r, &mut cam, step);
        let at = Camera {
            zoom: cam.zoom * zoom,
            ..cam
        };
        draw(&mut r, around(at, 20, 3 + step as u64));
    }
    let keys: Vec<u64> = r.document().iter().map(|d| d.key).collect();
    let [middle, _] = r.box_around(&keys, 0.0).unwrap();
    // At rest the view snaps to whole pixels. Everything lies in the same way between them.
    let snap = |c: &mut Camera| c.center = c.center.map(|v| (v * c.zoom).round() / c.zoom);
    cam.center = middle;
    snap(&mut cam);
    let part = [0, 1].map(|i| (middle[i] - cam.center[i]) * cam.zoom);
    let (seen, clip) = (picture(&mut r, cam), r.copy(&keys, cam.zoom).unwrap());
    go(&mut r, &mut cam, 6);
    let detail = picture(&mut r, cam);
    for doublings in [-45, -12, -3, 0, 5, 11, 23, 45] {
        let mut r = renderer(&workload::generate(3, 9, false));
        r.delete(&[0, 1, 2]);
        let mut cam = HOME;
        go(&mut r, &mut cam, doublings);
        snap(&mut cam);
        let to = [0, 1].map(|i| cam.center[i] + part[i] / cam.zoom);
        let new = r.paste(&clip, to, cam.zoom, |_| {}).unwrap();
        assert_eq!(new.len(), 60);
        let off = differ(&picture(&mut r, cam), &seen);
        assert_eq!(off, 0, "{doublings} doublings");
        let near = |d: &&backend_capsule::Drawn| d.place.depth != 0;
        for d in new.iter().filter(near) {
            let points = d.stroke().points.iter().flatten();
            assert!(points.into_iter().all(|v| v.abs() < 1e5));
        }
        // Above what is there, in the same order, and with keys of their own.
        let now: Vec<u64> = r.document().iter().map(|d| d.key).collect();
        assert_eq!(now, new.iter().map(|d| d.key).collect::<Vec<_>>());
        go(&mut r, &mut cam, 6);
        let off = differ(&picture(&mut r, cam), &detail);
        assert_eq!(off, 0, "{doublings} doublings, detail");
        r.replace(&now, &[]).unwrap();
        r.replace(&[], &new).unwrap();
        assert_eq!(r.document().len(), 60);
    }
}

/// Details far below stay where they are in what is moved around them.
#[test]
fn details_far_below_come_along() {
    let mut r = renderer(&[]);
    let mut cam = HOME;
    go(&mut r, &mut cam, 30);
    assert_eq!(r.depth(), 3);
    let strokes = around(cam, 30, 8);
    draw(&mut r, strokes);
    let ids: Vec<u64> = r.document().iter().map(|d| d.key).collect();
    let there = picture(&mut r, cam);
    let mut up = cam;
    home(&mut r, &mut up);
    let shift = [300.0, -20_000.0];
    let new = r.moved(&ids, &Motion { shift, ..STILL });
    r.replace(&ids, &new).unwrap();
    up.center = [0, 1].map(|i| up.center[i] + shift[i]);
    go(&mut r, &mut up, 30);
    // The view is at the same place to within a pixel, which 53 bits cannot promise down here.
    let ink = |p: &[u8]| p.chunks_exact(4).filter(|p| p[0] < 128).count() as f64;
    let (a, b) = (ink(&there), ink(&picture(&mut r, up)));
    assert!(a > 1_000.0 && (a / b - 1.0).abs() < 0.05, "{a} {b}");
}

/// New tiles wait behind the old picture until all are there. A change in that time counts for
/// them, too, also right after a zoom, when no others of their size exist.
#[test]
fn undo_reaches_tiles_that_are_not_shown_yet() {
    let near = Camera { zoom: 3.0, ..HOME };
    let strokes = workload::generate(2_000, 4, false);
    // The view must rest for some frames before it gets tiles of its own size.
    for resting in 0..8 {
        // So little time that a frame finishes one tile at most.
        let mut r = TileRenderer::new(512, [Duration::from_micros(300); 2], 128 << 20);
        r.init(SIZE[0], SIZE[1]).unwrap();
        r.load(&strokes);
        picture(&mut r, HOME);
        let keys: Vec<u64> = (0..500).map(|i| key(&r, i * 3)).collect();
        let old: Vec<_> = keys.iter().map(|&k| r.drawn(k).unwrap()).collect();
        for _ in 0..=resting {
            r.frame(near).unwrap();
        }
        r.replace(&keys, &[]).unwrap();
        let first = (0..500).find_map(|_| {
            r.finish();
            let info = r.frame(near).unwrap();
            (info.tiles_rendered > 0).then_some(info)
        });
        let first = first.expect("a tile");
        assert!(first.tiles_rendered < first.visible, "{first:?}");
        r.replace(&[], &old).unwrap();
        let after = picture(&mut r, near);
        r.clear_cache();
        let wrong = differ(&after, &picture(&mut r, near));
        assert_eq!(wrong, 0, "after resting for {resting} frames");
    }
}

/// A sweep erases something in every frame, also from tiles that are just being rendered.
#[test]
fn erasing_in_every_frame_ends_with_the_right_picture() {
    let strokes = workload::generate(2_000, 4, false);
    let mut r = TileRenderer::new(512, [Duration::from_micros(300); 2], 128 << 20);
    r.init(SIZE[0], SIZE[1]).unwrap();
    r.load(&strokes);
    picture(&mut r, HOME);
    let keys: Vec<u64> = (0..600).map(|i| key(&r, i * 3)).collect();
    let mut rendered = 0;
    for some in keys.chunks(10) {
        r.erase(some, &[]).unwrap();
        r.finish();
        rendered += r.frame(HOME).unwrap().tiles_rendered;
    }
    // Not only after the last one.
    assert!(rendered > 0);
    let after = picture(&mut r, HOME);
    assert_eq!(all(&mut r).len(), 1_400);
    r.clear_cache();
    assert_eq!(differ(&after, &picture(&mut r, HOME)), 0);
}

/// Shortly before the next world is entered, its strokes are prepared on other threads. What
/// changes after that must be in it, too.
#[test]
fn a_world_prepared_ahead_shows_later_changes() {
    let strokes = workload::generate(3_000, 4, false);
    let center = strokes[7].points[3].map(f64::from);
    let show = |ahead: bool| {
        let mut r = renderer(&strokes);
        let mut cam = Camera {
            center,
            zoom: 200.0,
        };
        if ahead {
            // Starts the threads.
            r.travel(&mut cam);
        }
        let gone: Vec<u64> = (0..3_000).step_by(3).map(|i| key(&r, i)).collect();
        r.replace(&gone, &[]).unwrap();
        draw(
            &mut r,
            around(
                Camera {
                    center,
                    zoom: 200.0,
                },
                40,
                9,
            ),
        );
        cam.zoom = 300.0;
        assert!(r.travel(&mut cam));
        (picture(&mut r, cam), r.stroke_count())
    };
    let ((ahead, n), (at_once, m)) = (show(true), show(false));
    assert_eq!(n, m);
    assert_eq!(differ(&ahead, &at_once), 0);
}

/// Four colors, so that its place and direction can be seen, around the middle of the view.
fn photo(cam: Camera, px: [f64; 2]) -> Stroke {
    let (w, h) = (64u32, 32u32);
    let color = |x: u32, y: u32| match (x < w / 2, y < h / 2) {
        (true, true) => [220, 30, 30, 255],
        (false, true) => [30, 180, 30, 255],
        (true, false) => [30, 30, 220, 255],
        (false, false) => [240, 200, 20, 255],
    };
    let rgba = (0..h).flat_map(|y| (0..w).flat_map(move |x| color(x, y)));
    let data = Arc::new(ImageData {
        width: w,
        height: h,
        rgba: rgba.collect(),
        file: vec![1],
    });
    let half = px.map(|v| v / 2.0 / cam.zoom);
    let corner = |x: f64, y: f64| {
        [cam.center[0] + x * half[0], cam.center[1] + y * half[1]].map(|v| v as f32)
    };
    let mut s = Stroke {
        points: vec![
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
            corner(-1.0, 1.0),
        ],
        width: 0.0,
        color: [0, 0, 0, 255],
        pressure: vec![],
        curve: false,
        handles: vec![],
        id: Id::NONE,
        extra: None,
    };
    s.set_extra(|e| {
        e.image = Some(Image {
            data,
            uv: [0.0, 0.0, 1.0, 1.0],
        });
    });
    s
}

fn at(px: &[u8], x: u32, y: u32) -> [u8; 3] {
    let i = ((y * SIZE[0] + x) * 4) as usize;
    [px[i], px[i + 1], px[i + 2]]
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 6)
}

#[test]
fn an_image_lies_between_strokes_at_every_depth() {
    for start in [-13, 0, 7, 24] {
        let mut r = renderer(&[]);
        let mut cam = HOME;
        go(&mut r, &mut cam, start);
        let line = |y: f64, color: [u8; 4]| Stroke {
            points: [-600.0, 600.0]
                .map(|x| [cam.center[0] + x / cam.zoom, cam.center[1] + y / cam.zoom])
                .map(|p| p.map(|v| v as f32))
                .to_vec(),
            width: (20.0 / cam.zoom) as f32,
            color,
            pressure: vec![],
            curve: false,
            handles: vec![],
            id: Id::NONE,
            extra: None,
        };
        r.finish_live(line(-100.0, [0, 0, 0, 255])).unwrap();
        r.finish_live(photo(cam, [800.0, 400.0])).unwrap();
        r.finish_live(line(100.0, [0, 0, 0, 255])).unwrap();
        // A marker, which the image shines through.
        r.finish_live(line(0.0, [255, 255, 0, 128])).unwrap();
        let px = picture(&mut r, cam);
        assert!(
            near(at(&px, 400, 330), [220, 30, 30]),
            "{start}: {:?}",
            at(&px, 400, 330)
        );
        assert!(near(at(&px, 900, 330), [30, 180, 30]));
        assert!(near(at(&px, 400, 450), [30, 30, 220]));
        // Below the image, and beside it.
        assert!(near(at(&px, 400, 300), [220, 30, 30]));
        assert!(near(at(&px, 100, 300), [0, 0, 0]));
        assert!(near(at(&px, 400, 500), [0, 0, 0]));
        assert!(
            near(at(&px, 900, 392), [142, 218, 15]),
            "{:?}",
            at(&px, 900, 392)
        );
        // Without tiles it is the same.
        r.cached = false;
        assert_eq!(differ(&picture(&mut r, cam), &px), 0);
        r.cached = true;
        // From above, a quarter as large, and from far below, where one color fills everything.
        let mut up = cam;
        go(&mut r, &mut up, -2);
        let small = picture(&mut r, up);
        assert!(near(at(&small, 580, 380), [220, 30, 30]), "{start} up");
        assert!(near(at(&small, 720, 420), [240, 200, 20]));
        assert!(near(at(&small, 500, 380), [255, 255, 255]));
        up.center[0] += 60.0 / up.zoom;
        up.center[1] += 30.0 / up.zoom;
        // From far out it would be farther from the middle of depth 0 than anything reaches.
        let down = if start < 0 { 9 } else { 26 };
        go(&mut r, &mut up, down);
        let deep = picture(&mut r, up);
        let wrong = deep
            .chunks_exact(4)
            .filter(|p| !near([p[0], p[1], p[2]], [240, 200, 20]));
        let wrong: Vec<_> = wrong.collect();
        assert!(wrong.is_empty(), "{start}: {} {:?}", wrong.len(), wrong[0]);
        // Moved from down there, and back at the top.
        let keys: Vec<u64> = r.document().iter().map(|d| d.key).collect();
        go(&mut r, &mut up, -down);
        let shift = [50.0 / up.zoom, 0.0];
        let turn = Motion {
            pivot: [up.center[0] - 60.0 / up.zoom, up.center[1] - 30.0 / up.zoom],
            rotation: std::f64::consts::PI,
            scale: 1.0,
            shift,
        };
        let new = r.moved(&keys[1..2], &turn);
        r.replace(&keys[1..2], &new).unwrap();
        up.center = turn.pivot;
        let px = picture(&mut r, up);
        assert!(
            near(at(&px, 760, 420), [220, 30, 30]),
            "{start}: {:?}",
            at(&px, 760, 420)
        );
    }
}

#[test]
fn layers_keep_their_order() {
    let mut r = renderer(&[]);
    let mut cam = HOME;
    let bar = |color: u8| {
        let mut s = around(HOME, 1, 1).remove(0);
        s.points = vec![[1000.0, 800.0], [1500.0, 800.0]];
        s.width = 50.0;
        s.color = [color, 0, 0, 255];
        s
    };
    let seen = |r: &mut TileRenderer, cam: Camera| at(&picture(r, cam), 640, 400)[0];
    r.finish_live(bar(10)).unwrap();
    r.use_layer(1);
    let above = r.finish_live(bar(20)).unwrap();
    assert_eq!(seen(&mut r, cam), 20);
    // Drawn later, but in the layer below.
    r.use_layer(0);
    let below = r.finish_live(bar(30)).unwrap();
    assert_eq!(seen(&mut r, cam), 20);
    assert!(below < above);
    // Behind everything in its layer, and in front again.
    let mut d = r.drawn(below).unwrap();
    d.key = r.keys_at_end(1, 0, false)[0];
    r.replace(&[below], &[d.clone()]).unwrap();
    r.replace(&[above], &[]).unwrap();
    assert_eq!(seen(&mut r, cam), 10);
    let old = d.key;
    d.key = r.keys_at_end(1, 0, true)[0];
    r.replace(&[old], &[d.clone()]).unwrap();
    assert_eq!(seen(&mut r, cam), 30);
    // The same at another depth, and in an opened document.
    go(&mut r, &mut cam, 12);
    r.use_layer(3);
    let mut over = bar(40);
    over.points = [-1e3, 1e3]
        .map(|x| [cam.center[0] as f32 + x, cam.center[1] as f32])
        .to_vec();
    over.width = 500.0 / cam.zoom as f32;
    r.finish_live(over).unwrap();
    r.use_layer(2);
    r.finish_live(bar(50)).unwrap();
    assert_eq!(seen(&mut r, cam), 40);
    let all = r.document();
    let colors: Vec<u8> = all.iter().map(|d| d.stroke().color[0]).collect();
    assert_eq!(colors, [10, 30, 50, 40]);
    let place = r.place().clone();
    let strokes = all.iter().map(|d| (d.place.clone(), d.stroke().clone()));
    let mut r = renderer(&[]);
    let rank = |s: &Stroke| match s.color[0] {
        40 => 3,
        50 => 2,
        _ => 0,
    };
    r.open_layers(strokes.collect(), &place, rank).unwrap();
    assert_eq!(seen(&mut r, cam), 40);
    r.use_layer(2);
    let mut under = r.document()[3].stroke().clone();
    under.color[0] = 60;
    r.finish_live(under).unwrap();
    assert_eq!(seen(&mut r, cam), 40);
}

#[test]
fn dark_paper_changes_ink_but_not_images() {
    let mut r = renderer(&[]);
    let line = |y: f32, color: [u8; 4]| Stroke {
        points: vec![[700.0, y], [1860.0, y]],
        width: 30.0,
        color,
        pressure: vec![],
        curve: false,
        handles: vec![],
        id: Id::NONE,
        extra: None,
    };
    r.finish_live(photo(HOME, [800.0, 400.0])).unwrap();
    r.finish_live(line(1100.0, [0, 0, 0, 255])).unwrap();
    r.finish_live(line(520.0, [250, 230, 60, 110])).unwrap();
    let white = picture(&mut r, HOME);
    let look = PaperLook {
        dark: true,
        pattern: Pattern::None,
        scale: 2.0,
    };
    r.set_paper(look);
    let dark = picture(&mut r, HOME);
    assert!(near(at(&white, 5, 5), [255; 3]));
    assert!(near(at(&dark, 5, 5), [17, 19, 28]), "{:?}", at(&dark, 5, 5));
    assert!(
        near(at(&dark, 640, 700), [246; 3]),
        "{:?}",
        at(&dark, 640, 700)
    );
    // The image as it is, apart from what is darker than the paper.
    let photo = at(&dark, 400, 330);
    assert!(near(photo, [220, 30, 32]), "{photo:?}");
    // Drawn directly, a moving stroke looks like in the tiles.
    let keys: Vec<u64> = r.document().iter().map(|d| d.key).collect();
    r.pick(&keys, &[], HOME.center);
    r.transform(0.0, 1.0, [0.0; 2]);
    let off = differ(&picture(&mut r, HOME), &dark);
    assert_eq!(off, 0);
    r.unpick();
    // A pattern shows on empty paper only.
    r.set_paper(PaperLook {
        pattern: Pattern::Squares,
        dark: false,
        ..look
    });
    let squares = picture(&mut r, HOME);
    let changed = |x0: u32, y0: u32| {
        let all = (0..60).flat_map(|y| (0..60).map(move |x| (x0 + x, y0 + y)));
        all.filter(|&(x, y)| at(&squares, x, y) != at(&white, x, y))
            .count()
    };
    assert!(changed(10, 100) > 60);
    assert_eq!(changed(300, 250), 0);
}

/// Pieces of a stroke that was cut are where it was in the order, however often it is cut.
#[test]
fn pieces_stay_between_their_neighbours() {
    let mut r = renderer(&workload::generate(3, 9, false));
    let keys: Vec<u64> = (0..3).map(|i| key(&r, i)).collect();
    let mut old = r.drawn(keys[1]).unwrap();
    for _ in 0..3 {
        let new: Vec<_> = r.keys_of_pieces(old.key, 2);
        let pieces = new.iter().map(|&key| {
            let mut d = old.clone();
            d.key = key;
            d
        });
        let pieces: Vec<_> = pieces.collect();
        r.erase(&[old.key], &pieces).unwrap();
        assert!(r.drawn(old.key).is_none());
        let now: Vec<u64> = r.document().iter().map(|d| d.key).collect();
        assert_eq!((now[0], *now.last().unwrap()), (keys[0], keys[2]));
        assert!(now.is_sorted());
        old = pieces[1].clone();
    }
    assert_eq!(r.document().len(), 6);
}

//! Phase 4: zoom far beyond what one coordinate system can hold.

use crate::DeepArgs;
use crate::tiles::{Pace, SIZE, ms, renderer, step};
use anyhow::ensure;
use backend_capsule::TileRenderer;
use bench_core::{Stroke, WORLD_H, WORLD_W, camera::Camera, stats::summarize, workload};
use serde_json::json;
use std::{
    collections::HashMap,
    fs::{self, File},
    io::Write as _,
    path::Path,
    time::Instant,
};

const MID: [f64; 2] = [WORLD_W / 2.0, WORLD_H / 2.0];

fn sharp(r: &mut TileRenderer, cam: Camera) -> anyhow::Result<Vec<u8>> {
    let mut pace = Pace::new(0.0);
    for _ in 0..3000 {
        if step(r, &mut pace, cam)?.1.sharp {
            return r.read_pixels();
        }
    }
    anyhow::bail!("never became sharp at {cam:?}")
}

/// Zooms in by this many doublings, along a path that no world's middle lies on.
fn descend(r: &mut TileRenderer, cam: &mut Camera, doublings: u32) {
    for i in 0..doublings {
        cam.zoom *= 2.0;
        cam.center[0] += 77.7 / cam.zoom * f64::from(i % 5);
        cam.center[1] -= 55.5 / cam.zoom * f64::from(i % 3);
        r.travel(cam);
    }
}

fn save(path: &Path, rgba: &[u8]) -> anyhow::Result<()> {
    crate::check::png(path, rgba)
}

/// The same strokes at three depths must give the same picture, byte for byte.
pub fn check(out: &Path, n: usize) -> anyhow::Result<()> {
    fs::create_dir_all(out)?;
    let mut strokes = workload::generate(n, 42, false);
    strokes.iter_mut().for_each(|s| s.curve = true);
    let mut first: Vec<Vec<u8>> = Vec::new();
    let views = [
        ([0.0, 0.0], 1.0),
        ([300.5, -200.25], 3.7),
        ([-411.0, 97.0], 41.0),
        ([0.0, 0.0], 0.3),
    ];
    let mut same = true;
    for depth in [0, 50, 100] {
        let mut r = renderer(512, 4.0)?;
        r.load(&[]);
        let mut cam = Camera {
            center: MID,
            zoom: 1.0,
        };
        descend(&mut r, &mut cam, depth);
        ensure!(cam.zoom == 1.0, "2^{depth} is not 1x of a world");
        for s in &strokes {
            r.finish_live(s.clone())?;
        }
        for (i, (shift, zoom)) in views.into_iter().enumerate() {
            let cam = Camera {
                center: [MID[0] + shift[0], MID[1] + shift[1]],
                zoom,
            };
            let picture = sharp(&mut r, cam)?;
            let ink = picture
                .chunks_exact(4)
                .filter(|p| p[0] < 250 || p[1] < 250)
                .count();
            ensure!(ink > 1_000, "nearly empty at {zoom}x");
            match first.get(i) {
                None => {
                    save(&out.join(format!("depth-{zoom}x.png")), &picture)?;
                    first.push(picture);
                }
                Some(f) => {
                    let off = f
                        .chunks_exact(4)
                        .zip(picture.chunks_exact(4))
                        .filter(|(a, b)| a != b)
                        .count();
                    println!(
                        "2^{depth} at {zoom}x: {off} pixels differ from depth 1x, {ink} are drawn on"
                    );
                    same &= off == 0;
                }
            }
        }
    }
    let crossings = crossings(out, &strokes)?;
    ensure!(same, "the pictures differ between depths");
    ensure!(crossings, "a change of worlds is visible");
    Ok(())
}

/// Single pixels unlike all eight around them, which are all alike.
fn holes(rgba: &[u8]) -> Vec<[usize; 2]> {
    let w = SIZE.0 as usize;
    let at = |x: usize, y: usize| &rgba[(y * w + x) * 4..][..3];
    let mut out = Vec::new();
    for y in 1..SIZE.1 as usize - 1 {
        for x in 1..w - 1 {
            let (p, n) = (at(x, y), at(x - 1, y));
            if p != n
                && (y - 1..=y + 1)
                    .all(|v| (x - 1..=x + 1).all(|u| (u, v) == (x, y) || at(u, v) == n))
            {
                out.push([x, y]);
            }
        }
    }
    out
}

/// Compares the last view in one world with the same view in the next one, ever deeper towards
/// points on the edge of strokes.
fn crossings(out: &Path, strokes: &[Stroke]) -> anyhow::Result<bool> {
    let mut good = true;
    let mut worst = 0;
    let mut seen = [0usize; 2];
    for (k, s) in strokes.iter().step_by(strokes.len() / 12).enumerate() {
        let mut r = renderer(512, 4.0)?;
        r.load(strokes);
        // Beside a control point by the radius: the edge runs through the view.
        let i = s.points.len() / 2;
        let (a, b) = (
            s.points[i - 1].map(f64::from),
            s.points[i + 1].map(f64::from),
        );
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = d[0].hypot(d[1]).max(1e-9);
        let side = f64::from(s.width) / 2.0 * [1.0, 0.7, -1.0][k % 3] / l;
        let p = s.points[i].map(f64::from);
        let mut cam = Camera {
            center: [p[0] - d[1] * side, p[1] + d[0] * side],
            zoom: 256.0,
        };
        for level in 1..=8 {
            // On whole pixels, as tiles are placed on them: otherwise the two pictures may be
            // rounded to different sides, half a pixel each, as with any movement of the view.
            cam.center = cam.center.map(|c| (c * 256.0).round() / 256.0);
            let before = sharp(&mut r, cam)?;
            // Something new at every level, so that there is always something to see.
            let mut deeper = Camera { zoom: 257.0, ..cam };
            ensure!(r.travel(&mut deeper), "still in the same world");
            deeper.zoom = 0.25;
            ensure!(!r.travel(&mut deeper), "left it again");
            let after = sharp(&mut r, deeper)?;
            let (h0, h1) = (holes(&before), holes(&after));
            if !h0.is_empty() || !h1.is_empty() {
                println!(
                    "target {k} level {level}: holes {} before, {} after: {:?} {:?}",
                    h0.len(),
                    h1.len(),
                    &h0[..h0.len().min(3)],
                    &h1[..h1.len().min(3)]
                );
            }
            let mut far = 0;
            for (a, b) in before.chunks_exact(4).zip(after.chunks_exact(4)) {
                let off = (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap_or(0);
                worst = worst.max(off);
                far += usize::from(off > 64);
            }
            let ink = after
                .chunks_exact(4)
                .filter(|p| p[0] < 250 || p[1] < 250)
                .count();
            seen[usize::from(ink > 1000 && ink < before.len() / 4 - 1000)] += 1;
            if far > 0 {
                println!("target {k} level {level}: {far} pixels differ by more than 64");
                save(
                    &out.join(format!("crossing-{k}-{level}-before.png")),
                    &before,
                )?;
                save(&out.join(format!("crossing-{k}-{level}-after.png")), &after)?;
                good = false;
            }
            for s in workload::generate(40, (k * 10 + level) as u64, false) {
                r.finish_live(Stroke {
                    points: s
                        .points
                        .iter()
                        .map(|p| {
                            [0, 1].map(|c| {
                                (deeper.center[c] + (f64::from(p[c]) - MID[c]) * 0.02) as f32
                            })
                        })
                        .collect(),
                    width: s.width * 0.02,
                    curve: true,
                    ..s
                })?;
            }
            cam = Camera {
                zoom: 256.0,
                ..deeper
            };
            // Towards the edge of the newest strokes.
            let n = workload::generate(40, (k * 10 + level) as u64, false).swap_remove(level);
            let p = n.points[n.points.len() / 2].map(f64::from);
            cam.center = [0, 1].map(|c| deeper.center[c] + (p[c] - MID[c]) * 0.02);
        }
    }
    println!(
        "crossings: largest difference {worst} of 255; {} views with an edge, {} without",
        seen[1], seen[0]
    );
    Ok(good)
}

/// What the first and the second visit of a world cost in a large document.
fn visits(n: usize) -> anyhow::Result<serde_json::Value> {
    let mut r = renderer(512, 4.0)?;
    r.load(&workload::generate(n, 42, false));
    let mut out = Vec::new();
    for (name, there, back) in [("in", 257.0, 0.1), ("out", 1.0 / 65.0, 257.0)] {
        for visit in ["first", "second"] {
            let mut cam = Camera {
                center: MID,
                zoom: there,
            };
            let old = r.stroke_count();
            let t = Instant::now();
            ensure!(r.travel(&mut cam), "stayed");
            let travel = ms(t.elapsed());
            let (frame, _) = step(&mut r, &mut Pace::new(0.0), cam)?;
            let t = Instant::now();
            sharp(&mut r, cam)?;
            out.push(
                json!({"to": name, "visit": visit, "travel_ms": travel, "frame_ms": frame,
                "sharp_ms": ms(t.elapsed()), "copies": r.stroke_count() - old}),
            );
            cam.zoom = back;
            ensure!(r.travel(&mut cam) && r.depth() == 0, "not back");
        }
    }
    Ok(json!({"strokes": n, "visits": out}))
}

pub fn deep(args: &DeepArgs) -> anyhow::Result<()> {
    fs::create_dir_all(&args.out)?;
    let mut log = File::options()
        .create(true)
        .append(true)
        .open(args.out.join("deep.jsonl"))?;
    for run in 1..=args.runs {
        let mut r = renderer(512, 4.0)?;
        r.load(&[]);
        // First the document: a group at every tenth doubling around the point that the camera will
        // go to. What it went through is kept, because no f64 could hold the whole way.
        let mut cam = Camera {
            center: MID,
            zoom: 1.0,
        };
        let mut aims = HashMap::from([(0, MID)]);
        let mut copying: Vec<f64> = Vec::new();
        // The same group everywhere, so that only the depth can make a difference.
        for group in 0..=args.doublings / 10 {
            for s in workload::generate(1000, 42, false) {
                r.finish_live(Stroke {
                    points: s
                        .points
                        .iter()
                        .map(|p| [0, 1].map(|c| (f64::from(p[c]) - MID[c] + cam.center[c]) as f32))
                        .collect(),
                    curve: true,
                    ..s
                })?;
            }
            sharp(&mut r, cam)?;
            for _ in 0..10 {
                if group < args.doublings / 10 {
                    cam.zoom *= 2.0;
                    if r.travel(&mut cam) {
                        aims.insert(r.depth(), cam.center);
                    }
                }
            }
        }
        // Back to the start. The worlds stay, as they do when someone looks around in a document.
        while r.depth() > 0 || cam.zoom > 1.0 {
            cam.zoom /= 2.0;
            r.travel(&mut cam);
        }
        cam = Camera {
            center: MID,
            zoom: 1.0,
        };
        r.clear_cache();
        sharp(&mut r, cam)?;
        crate::tiles::slow();
        let mut pace = Pace::new(120.0);
        let frames = args.doublings as usize * args.frames;
        let factor = (1.0 / args.frames as f64).exp2();
        let (mut times, mut math, mut missing) = (
            vec![Vec::new(); args.doublings as usize / 10],
            Vec::new(),
            0,
        );
        let mut crossing = Vec::new();
        for f in 0..frames {
            let doubling = f / args.frames;
            let t = Instant::now();
            // Whole doublings exactly, so that errors do not add up.
            cam.zoom = if f % args.frames == 0 {
                cam.zoom.log2().round().exp2()
            } else {
                cam.zoom * factor
            };
            let changed = r.travel(&mut cam);
            let spent = ms(t.elapsed());
            if changed {
                cam.center = aims[&r.depth()];
                copying.push(spent);
            } else {
                math.push(spent);
            }
            let (t, info) = step(&mut r, &mut pace, cam)?;
            times[doubling / 10].push(t + spent);
            missing += usize::from(info.missing > 0);
            if changed {
                crossing.push(t + spent);
            }
        }
        let p95: Vec<f64> = times.iter().map(|v| summarize(v).p95).collect();
        let median = summarize(&p95).p50;
        let line = json!({
            "run": run, "worlds": r.world_count(), "strokes_and_copies": r.stroke_count(),
            "p95_per_10_doublings": p95,
            "p50_per_10_doublings": times.iter().map(|v| summarize(v).p50).collect::<Vec<_>>(),
            "max_per_10_doublings": times.iter().map(|v| summarize(v).max).collect::<Vec<_>>(),
            "largest_deviation": p95.iter().map(|v| (v / median - 1.0).abs()).fold(0.0, f64::max),
            "camera_math_ms": {"p50": summarize(&math).p50, "p95": summarize(&math).p95, "max": summarize(&math).max},
            "travel_with_change_ms": copying, "frame_with_change_ms": crossing,
            "missing_share": missing as f64 / frames as f64,
        });
        println!("{line}");
        writeln!(log, "{line}")?;
        let mut slow = File::create(args.out.join(format!("slow-{run}.jsonl")))?;
        for l in crate::tiles::slow() {
            writeln!(slow, "{l}")?;
        }
    }
    for n in [10_000, 100_000] {
        let line = visits(n)?;
        println!("{line}");
        writeln!(log, "{line}")?;
    }
    Ok(())
}

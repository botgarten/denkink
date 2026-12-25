//! Phase 2, items 4 and 5: the tile cache, and selections on top of it.

use crate::{SelectArgs, SparseArgs, TilesArgs};
use backend_capsule::{FrameInfo, TileRenderer};
use bench_core::{
    Id, Stroke, WORLD_H, WORLD_W,
    camera::{Camera, Cameras, Scenario},
    cull,
    lasso::Lasso,
    stats::summarize,
    workload,
};
use objc2::rc::autoreleasepool;
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    fs::{self, File},
    io::Write as _,
    path::Path,
    thread::sleep,
    time::{Duration, Instant},
};
use wgpu_target::trace;

pub const SIZE: (u32, u32) = (2560, 1600);
const MID: [f64; 2] = [WORLD_W / 2.0, WORLD_H / 2.0];
const HOME: Camera = Camera {
    center: MID,
    zoom: 1.0,
};
/// A frame that takes this many frames to become sharp counts as a failure.
const GIVE_UP: usize = 2_000;

/// Starts a frame every 1/120 s, or as soon as possible.
pub struct Pace {
    step: Option<Duration>,
    next: Instant,
}

impl Pace {
    pub fn new(hz: f64) -> Self {
        Self {
            step: (hz > 0.0).then(|| Duration::from_secs_f64(1.0 / hz)),
            next: Instant::now(),
        }
    }

    pub fn wait(&mut self) {
        let Some(step) = self.step else { return };
        let now = Instant::now();
        if self.next > now {
            // Sleeping overshoots, so the last part is a busy wait.
            sleep((self.next - now).saturating_sub(Duration::from_micros(1500)));
            while Instant::now() < self.next {
                std::hint::spin_loop();
            }
            self.next += step;
        } else {
            // Missed: the next possible time on the grid.
            while self.next <= now {
                self.next += step;
            }
        }
    }
}

pub fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

thread_local! {
    /// Frames above 8.3 ms since the last result line.
    static SLOW: RefCell<Vec<Value>> = const { RefCell::new(Vec::new()) };
}

/// What is known about the slow frames since the last call.
pub fn slow() -> Vec<Value> {
    SLOW.take()
}

fn note_slow(t: f64, cam: Camera, info: &FrameInfo) {
    let f = trace::take();
    if t <= 8.3 && std::env::var_os("ALL_FRAMES").is_none() {
        return;
    }
    let map = |v: Vec<(&'static str, f64)>| -> Value {
        v.into_iter()
            .map(|(k, v)| (k.to_string(), json!(v)))
            .collect::<serde_json::Map<_, _>>()
            .into()
    };
    let line = json!({"ms": t, "cpu_ms": f.phases.iter().map(|p| p.2).sum::<f64>(), "zoom": cam.zoom, "center": cam.center, "running": map(f.phases.iter().map(|p| (p.0, p.2)).collect()),
        "phases": map(f.phases.iter().map(|p| (p.0, p.1)).collect()), "notes": map(f.notes),
        "created": f.created, "uploads": f.uploads, "uploaded_bytes": f.uploaded,
        "tiles_rendered": info.tiles_rendered, "missing": info.missing, "visible": info.visible});
    SLOW.with_borrow_mut(|s| s.push(line));
}

/// One paced frame. The time is that of the frame, without the wait before it.
pub fn step(
    r: &mut TileRenderer,
    pace: &mut Pace,
    cam: Camera,
) -> anyhow::Result<(f64, FrameInfo)> {
    pace.wait();
    autoreleasepool(|_| {
        let t = Instant::now();
        trace::start();
        let info = r.frame(cam)?;
        r.finish();
        let t = ms(t.elapsed());
        note_slow(t, cam, &info);
        Ok((t, info))
    })
}

/// Repeats the frame until everything is sharp. Returns the frame times and the wall time.
fn settle(
    r: &mut TileRenderer,
    pace: &mut Pace,
    cam: Camera,
    since: Instant,
) -> anyhow::Result<(Vec<f64>, f64, FrameInfo)> {
    let mut frames = Vec::new();
    loop {
        let (t, info) = step(r, pace, cam)?;
        frames.push(t);
        if info.sharp {
            return Ok((frames, ms(since.elapsed()), info));
        }
        anyhow::ensure!(frames.len() < GIVE_UP, "never became sharp at {cam:?}");
    }
}

pub fn renderer(tile: u32, budget_ms: f64) -> anyhow::Result<TileRenderer> {
    // More time while nothing moves, but not less than asked for.
    let budget = [budget_ms, budget_ms.max(7.0)].map(|b| Duration::from_secs_f64(b / 1e3));
    let mut r = TileRenderer::new(tile, budget, 512 << 20);
    r.init(SIZE.0, SIZE.1)?;
    Ok(r)
}

/// Keeps the GPU busy for half a second, so that it does not start at a low clock.
fn warm(r: &mut TileRenderer, cam: Camera) -> anyhow::Result<()> {
    let (start, mut pace) = (Instant::now(), Pace::new(0.0));
    while start.elapsed() < Duration::from_millis(500) {
        r.clear_cache();
        step(r, &mut pace, cam)?;
    }
    settle(r, &mut pace, cam, Instant::now())?;
    SLOW.take();
    Ok(())
}

fn quantiles(v: &[f64]) -> Value {
    let s = summarize(v);
    json!({"p50": s.p50, "p95": s.p95, "p99": s.p99, "max": s.max})
}

/// The `n` strokes whose boxes lie closest to a point.
fn nearest(strokes: &[Stroke], at: [f64; 2], n: usize) -> Vec<u32> {
    let mut v: Vec<(f64, u32)> = strokes
        .iter()
        .zip(0..)
        .map(|(s, i)| {
            let b = cull::bbox(s).map(f64::from);
            (
                ((b[0] + b[2]) / 2.0 - at[0]).hypot((b[1] + b[3]) / 2.0 - at[1]),
                i,
            )
        })
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v.truncate(n);
    v.into_iter().map(|(_, i)| i).collect()
}

struct Log {
    file: File,
}

impl Log {
    fn new(dir: &Path, name: &str) -> anyhow::Result<Self> {
        fs::create_dir_all(dir)?;
        Ok(Self {
            file: File::options()
                .create(true)
                .append(true)
                .open(dir.join(name))?,
        })
    }

    fn line(&mut self, v: &Value) -> anyhow::Result<()> {
        println!("{v}");
        writeln!(self.file, "{v}")?;
        Ok(())
    }
}

pub fn tiles(args: &TilesArgs) -> anyhow::Result<()> {
    let mut log = Log::new(&args.out, "tiles.jsonl")?;
    let mut slow = Log::new(&args.out, "slow.jsonl")?;
    if args.hz > 0.0 && !args.no_deadline {
        let period = Duration::from_secs_f64(1.0 / args.hz);
        backend_capsule::set_frame_deadline(period, period / 2);
    }
    let cams = Cameras::new(SIZE.0, SIZE.1);
    for run in 1..=args.runs {
        for &tile in &args.tile {
            let mut r = renderer(tile, args.budget)?;
            r.limit_tiles(args.cache_mb << 20);
            for scenario in &args.scenario {
                for &n in &args.strokes {
                    let mut strokes = workload::generate(n, args.seed, args.alpha);
                    if args.taper {
                        workload::taper(&mut strokes);
                    }
                    r.load(&strokes);
                    let head = json!({"run": run, "scenario": scenario, "tile_px": tile, "strokes": n, "hz": args.hz, "budget_ms": args.budget, "alpha": args.alpha, "taper": args.taper});
                    let mut out = |extra: Value| {
                        for f in SLOW.take() {
                            let mut line = head.clone();
                            line.as_object_mut()
                                .expect("object")
                                .extend(f.as_object().expect("object").clone());
                            writeln!(slow.file, "{line}")?;
                        }
                        let mut line = head.clone();
                        line.as_object_mut()
                            .expect("object")
                            .extend(extra.as_object().expect("object").clone());
                        log.line(&line)
                    };
                    let mut pace = Pace::new(args.hz);
                    match scenario.as_str() {
                        "append" => {
                            warm(&mut r, HOME)?;
                            let (frames, held) = append(&mut r, &mut pace, args.seed)?;
                            out(json!({"frame_ms": quantiles(&frames), "held_mb": held}))?;
                        }
                        "pan" => {
                            warm(&mut r, cams.at(Scenario::Pan, 0))?;
                            let (mut t, mut done, mut missing) = (Vec::new(), Vec::new(), 0);
                            let (mut held, mut tiles) = (0, 0);
                            for f in 0..Scenario::Pan.frames() {
                                let (ms, info) =
                                    step(&mut r, &mut pace, cams.at(Scenario::Pan, f))?;
                                t.push(ms);
                                done.push(f64::from(info.tiles_rendered));
                                missing += usize::from(info.missing > 0);
                                held = info.held_bytes;
                                tiles = tiles.max(info.tile_bytes);
                            }
                            out(
                                json!({"frame_ms": quantiles(&t), "tiles_rendered": done.iter().sum::<f64>(),
                                "tiles_per_frame_max": summarize(&done).max,
                                "missing_share": missing as f64 / t.len() as f64, "held_mb": held as f64 / 1e6, "tiles_mb": tiles as f64 / 1e6}),
                            )?;
                        }
                        // The cached picture at rest: hardly any work, so long frames come from the system.
                        "control" => {
                            warm(&mut r, HOME)?;
                            let mut t = Vec::new();
                            for _ in 0..1200 {
                                t.push(step(&mut r, &mut pace, HOME)?.0);
                            }
                            out(json!({"frame_ms": quantiles(&t)}))?;
                        }
                        "pan-jump" => {
                            // At 1x the whole world fits on the screen, so the jump comes from outside.
                            warm(&mut r, HOME)?;
                            for _ in 0..3 {
                                r.clear_cache();
                                let away = Camera {
                                    center: [MID[0] + 1e5, MID[1]],
                                    zoom: 1.0,
                                };
                                for _ in 0..12 {
                                    step(&mut r, &mut pace, away)?;
                                }
                                let (t, total, info) =
                                    settle(&mut r, &mut pace, HOME, Instant::now())?;
                                out(
                                    json!({"frame_ms": quantiles(&t), "time_to_sharp_ms": total, "frames": t.len(),
                                    "held_mb": info.held_bytes as f64 / 1e6, "visible_tiles": info.visible}),
                                )?;
                            }
                        }
                        "zoom" => {
                            warm(&mut r, cams.at(Scenario::Zoom, 0))?;
                            let (mut t, mut missing, mut tiles) = (Vec::new(), 0, 0);
                            for f in 0..Scenario::Zoom.frames() {
                                let cam = cams.at(Scenario::Zoom, f);
                                let (ms, info) = step(&mut r, &mut pace, cam)?;
                                t.push(ms);
                                missing += usize::from(info.missing > 0);
                                tiles = tiles.max(info.tile_bytes);
                                // Stops in the middle of an octave, on the way in and out.
                                if f % 60 == 30 {
                                    let (s, total, _) =
                                        settle(&mut r, &mut pace, cam, Instant::now())?;
                                    out(
                                        json!({"part": "stop", "zoom": cam.zoom, "inwards": f < 600,
                                        "time_to_sharp_ms": total, "frame_ms": quantiles(&s)}),
                                    )?;
                                }
                            }
                            out(
                                json!({"part": "move", "frame_ms": quantiles(&t), "missing_share": missing as f64 / t.len() as f64, "tiles_mb": tiles as f64 / 1e6}),
                            )?;
                        }
                        "invalidate" => {
                            warm(&mut r, HOME)?;
                            for (i, at) in [[640.0, 400.0], [1280.0, 800.0], [1900.0, 1200.0]]
                                .into_iter()
                                .enumerate()
                            {
                                let ids = nearest(&strokes, at, 1000);
                                pace.wait();
                                let since = Instant::now();
                                r.delete(&ids);
                                let delete = ms(since.elapsed());
                                let (t, total, _) = settle(&mut r, &mut pace, HOME, since)?;
                                out(
                                    json!({"region": i, "delete_ms": delete, "time_to_sharp_ms": total, "frame_ms": quantiles(&t)}),
                                )?;
                                r.load(&strokes);
                                settle(&mut r, &mut Pace::new(0.0), HOME, Instant::now())?;
                                SLOW.take();
                            }
                        }
                        other => anyhow::bail!("unknown scenario {other}"),
                    }
                }
            }
        }
        if args.crossover {
            let mut r = renderer(args.tile[0], args.budget)?;
            for n in [4_100, 16_500, 41_000, 165_000] {
                let strokes = workload::generate(n, args.seed, args.alpha);
                r.load(&strokes);
                for cached in [true, false, false, true] {
                    r.cached = cached;
                    warm(&mut r, cams.at(Scenario::Pan, 0))?;
                    let (mut t, mut visible, mut ids) = (Vec::new(), Vec::new(), Vec::new());
                    let mut pace = Pace::new(args.hz);
                    for f in 0..Scenario::Pan.frames() {
                        let cam = cams.at(Scenario::Pan, f);
                        t.push(step(&mut r, &mut pace, cam)?.0);
                        r.query(&cam.view(SIZE.0, SIZE.1), &mut ids);
                        visible.push(ids.len() as f64);
                    }
                    log.line(&json!({"run": run, "scenario": "crossover", "tile_px": args.tile[0], "strokes": n, "hz": args.hz, "budget_ms": args.budget,
                        "cached": cached, "visible": summarize(&visible).p50, "frame_ms": quantiles(&t)}))?;
                }
                r.cached = true;
            }
        }
    }
    Ok(())
}

/// XL-sparse: import, memory, and views of a document that is much larger than the screen.
pub fn sparse(args: &SparseArgs) -> anyhow::Result<()> {
    let mut log = Log::new(&args.out, "sparse.jsonl")?;
    let mut slow = Log::new(&args.out, "slow.jsonl")?;
    let n = args.screens;
    let screen = [f64::from(SIZE.0), f64::from(SIZE.1)];
    let mut strokes = Vec::with_capacity(n * n * 10_000);
    for i in 0..n * n {
        let shift = [i % n, i / n].map(|v| v as f32);
        let shift = [shift[0] * screen[0] as f32, shift[1] * screen[1] as f32];
        strokes.extend(
            workload::generate(10_000, 42 + i as u64, false)
                .into_iter()
                .map(|mut s| {
                    for p in &mut s.points {
                        *p = [p[0] + shift[0], p[1] + shift[1]];
                    }
                    s
                }),
        );
    }
    let mut r = renderer(512, 4.0)?;
    let before = crate::sys::memory().footprint;
    for run in 1..=args.runs {
        let start = Instant::now();
        r.load(&strokes);
        let import = ms(start.elapsed());
        let at = |x: f64, y: f64, zoom: f64| Camera {
            center: [x * n as f64 * screen[0], y * n as f64 * screen[1]],
            zoom,
        };
        let mut pace = Pace::new(120.0);
        let (_, first, _) = settle(&mut r, &mut pace, at(0.5, 0.5, 1.0), start)?;
        let held = crate::sys::memory().footprint.saturating_sub(before) as f64 / 1e6;
        log.line(
            &json!({"run": run, "scenario": "import", "strokes": strokes.len(), "import_ms": import,
            "first_picture_ms": first, "footprint_mb": held}),
        )?;
        // As fast as the normal pan, 20 px per frame, straight across the sheet.
        for zoom in [4.0, 1.0, 0.25] {
            let from = at(0.3, 0.3, zoom);
            warm(&mut r, from)?;
            let (mut t, mut missing) = (Vec::new(), 0);
            for f in 0..600 {
                let d = 20.0 / zoom * f64::from(f) * std::f64::consts::FRAC_1_SQRT_2;
                let center = [from.center[0] + d, from.center[1] + d * 0.6];
                let (ms, info) = step(&mut r, &mut pace, Camera { center, zoom })?;
                t.push(ms);
                missing += usize::from(info.missing > 0);
            }
            write_slow(&mut slow, run, "pan", (zoom * 100.0) as usize)?;
            log.line(
                &json!({"run": run, "scenario": "pan", "zoom": zoom, "frame_ms": quantiles(&t),
                "missing_share": missing as f64 / t.len() as f64}),
            )?;
        }
        // To places that were not on the screen before, and at last the whole sheet.
        let jumps = [(0.15, 0.85), (0.85, 0.15), (0.75, 0.75), (0.05, 0.45)];
        let jumps = jumps.map(|(x, y)| at(x, y, 1.0));
        for cam in jumps.into_iter().chain([at(0.5, 0.5, 1.0 / n as f64)]) {
            let (t, total, info) = settle(&mut r, &mut pace, cam, Instant::now())?;
            write_slow(&mut slow, run, "jump", (cam.zoom * 100.0) as usize)?;
            log.line(
                &json!({"run": run, "scenario": "jump", "zoom": cam.zoom, "time_to_sharp_ms": total,
                "frame_ms": quantiles(&t), "visible_tiles": info.visible}),
            )?;
        }
    }
    Ok(())
}

/// The append scenario of phase 1 on top of the cache: one more point per frame.
fn append(r: &mut TileRenderer, pace: &mut Pace, seed: u64) -> anyhow::Result<(Vec<f64>, f64)> {
    let frames = Scenario::Append.frames();
    let new = workload::generate_append(workload::append_state(frames).0, seed);
    let (mut t, mut held, mut active) = (Vec::new(), 0, 0);
    for f in 0..frames {
        pace.wait();
        let (count, points) = workload::append_state(f);
        let start = Instant::now();
        let mut info = FrameInfo::default();
        trace::start();
        autoreleasepool(|_| -> anyhow::Result<()> {
            if count - 1 > active {
                r.finish_live(new[active].clone())?;
                active = count - 1;
            }
            let s = &new[active];
            let live = Stroke {
                points: s.points[..points].to_vec(),
                pressure: Vec::new(),
                handles: Vec::new(),
                id: Id::NONE,
                extra: None,
                ..*s
            };
            r.draw_live(&live, points - 1);
            trace::phase("live");
            info = r.frame(HOME)?;
            held = info.held_bytes;
            r.finish();
            Ok(())
        })?;
        let time = ms(start.elapsed());
        note_slow(time, HOME, &info);
        t.push(time);
    }
    Ok((t, held as f64 / 1e6))
}

/// Compares the cached picture with direct drawing after each kind of change.
pub fn check(
    out: &Path,
    strokes: usize,
    alpha: bool,
    taper: [bool; 2],
    limit_mb: Option<usize>,
) -> anyhow::Result<()> {
    let mut base = workload::generate(strokes, 42, alpha);
    if taper[0] {
        workload::taper(&mut base);
    }
    let mut r = renderer(512, 4.0)?;
    r.load(&base);
    if let Some(mb) = limit_mb {
        r.limit_levels(mb << 20);
    }
    let mut extra = workload::generate_append(6, 42);
    if taper[1] {
        workload::taper(&mut extra);
    }
    let mut free = Pace::new(0.0);
    let mut failed = false;
    let mut compare = |r: &mut TileRenderer, label: &str, cam: Camera| -> anyhow::Result<()> {
        settle(r, &mut Pace::new(0.0), cam, Instant::now())?;
        // Once more, now without what is only shown until the tiles are ready.
        step(r, &mut Pace::new(0.0), cam)?;
        let a = r.read_pixels()?;
        r.cached = false;
        settle(r, &mut Pace::new(0.0), cam, Instant::now())?;
        let b = r.read_pixels()?;
        r.cached = true;
        r.frame(cam)?;
        r.finish();
        anyhow::ensure!(
            b.chunks_exact(4).any(|p| p[..3] != [255; 3]),
            "{label}: nothing drawn"
        );
        let d: Vec<u8> = a
            .chunks_exact(4)
            .zip(b.chunks_exact(4))
            .map(|(a, b)| (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap_or(0))
            .collect();
        let off = d.iter().filter(|v| **v > 8).count();
        let max = d.iter().max().copied().unwrap_or(0);
        failed |= off > d.len() / 100_000;
        println!("{label}: largest difference {max}, {off} pixels off by more than 8");
        if off > 0 {
            crate::check::png(&out.join(format!("{label}-tiles.png")), &a)?;
            crate::check::png(&out.join(format!("{label}-direct.png")), &b)?;
        }
        Ok(())
    };
    // From a change until everything is ready, the picture must stay as it was: never a mixture.
    let mut mixed = 0;
    let mut keeps = |r: &mut TileRenderer, label: &str, before: &[u8]| -> anyhow::Result<()> {
        let mut frames = 0;
        loop {
            if step(r, &mut Pace::new(0.0), HOME)?.1.sharp {
                break;
            }
            frames += 1;
            anyhow::ensure!(frames < GIVE_UP, "{label}: never became sharp");
            let now = r.read_pixels()?;
            let off = before
                .chunks_exact(4)
                .zip(now.chunks_exact(4))
                .filter(|(a, b)| (0..3).any(|c| a[c].abs_diff(b[c]) > 8))
                .count();
            if off > 0 {
                mixed += 1;
                println!("{label}: frame {frames} differs from the old picture in {off} pixels");
            }
        }
        println!("{label}: the old picture stayed for {frames} frames");
        Ok(())
    };
    fs::create_dir_all(out)?;
    compare(&mut r, "1x", HOME)?;
    compare(
        &mut r,
        "0.37x",
        Camera {
            center: MID,
            zoom: 0.37,
        },
    )?;
    let off = Camera {
        center: [701.3, 612.7],
        zoom: 4.0,
    };
    compare(&mut r, "4x", off)?;
    // Level 1, the finest one that is not cut into pieces.
    compare(&mut r, "1.7x", Camera { zoom: 1.7, ..off })?;
    compare(
        &mut r,
        "13.7x",
        Camera {
            center: [701.3, 612.7],
            zoom: 13.7,
        },
    )?;
    compare(&mut r, "1x-again", HOME)?;
    for s in &extra {
        for n in [2, 60, 61, 200] {
            r.draw_live(
                &Stroke {
                    points: s.points[..n].to_vec(),
                    pressure: s.pressure.get(..n).map_or(Vec::new(), <[f32]>::to_vec),
                    handles: Vec::new(),
                    id: Id::NONE,
                    extra: None,
                    ..*s
                },
                if n == 61 { 60 } else { 0 },
            );
            step(&mut r, &mut free, HOME)?;
        }
        r.finish_live(s.clone())?;
        step(&mut r, &mut free, HOME)?;
    }
    compare(&mut r, "appended", HOME)?;
    // Tapped while zoomed out, so that a tile and a worker both build this level of the stroke.
    // Only its two ends are visible, and each of them must be there.
    let far = Camera { zoom: 0.27, ..HOME };
    step(&mut r, &mut free, far)?;
    r.finish_live(Stroke {
        points: vec![[1200.0, 700.0], [1200.4, 700.0]],
        width: 40.0,
        color: [0, 0, 0, 255],
        pressure: Vec::new(),
        curve: true,
        handles: Vec::new(),
        id: Id::NONE,
        extra: None,
    })?;
    step(&mut r, &mut free, far)?;
    compare(&mut r, "tapped-0.27x", far)?;
    r.delete(&nearest(&base, MID, strokes / 100));
    compare(&mut r, "deleted", HOME)?;
    compare(&mut r, "deleted-4x", off)?;
    let ids = nearest(&base, [600.0, 500.0], strokes / 100);
    let picture = |r: &mut TileRenderer| {
        settle(r, &mut Pace::new(0.0), HOME, Instant::now())?;
        r.read_pixels()
    };
    let before = picture(&mut r)?;
    r.select(ids);
    r.transform(0.6, 1.3, [200.0, 90.0]);
    keeps(&mut r, "lift", &before)?;
    compare(&mut r, "selected", HOME)?;
    let before = picture(&mut r)?;
    r.drop_selection(false)?;
    keeps(&mut r, "drop in place", &before)?;
    compare(&mut r, "dropped", HOME)?;
    // Dropped again before the lift was complete.
    let before = picture(&mut r)?;
    r.select(nearest(&base, [1900.0, 500.0], strokes / 100));
    r.transform(-0.4, 0.8, [-300.0, 20.0]);
    step(&mut r, &mut free, HOME)?;
    // With few strokes the lift may be complete already.
    let before = if r.selection_shown() {
        r.read_pixels()?
    } else {
        before
    };
    r.drop_selection(true)?;
    keeps(&mut r, "lift and drop at once", &before)?;
    compare(&mut r, "raised", HOME)?;
    // A second selection is lifted while the first one still arrives, and a stroke is finished.
    r.select(nearest(&base, [900.0, 900.0], strokes / 100));
    r.transform(0.3, 1.1, [-100.0, 50.0]);
    let before = picture(&mut r)?;
    r.drop_selection(true)?;
    keeps(&mut r, "drop on top", &before)?;
    r.select(nearest(&base, [1200.0, 400.0], strokes / 100));
    r.transform(0.3, 0.9, [100.0, 50.0]);
    picture(&mut r)?;
    r.drop_selection(false)?;
    step(&mut r, &mut free, HOME)?;
    r.select(nearest(&base, [1700.0, 1100.0], strokes / 100));
    r.transform(0.1, 1.2, [0.0, -50.0]);
    step(&mut r, &mut free, HOME)?;
    r.finish_live(extra[0].clone())?;
    step(&mut r, &mut free, HOME)?;
    r.drop_selection(false)?;
    compare(&mut r, "overlapping", HOME)?;
    // The view moves while the tiles are not ready.
    r.select(nearest(&base, [1500.0, 800.0], strokes / 100));
    step(&mut r, &mut free, HOME)?;
    r.transform(0.2, 1.2, [30.0, -50.0]);
    r.drop_selection(true)?;
    step(&mut r, &mut free, HOME)?;
    compare(&mut r, "raised-4x", off)?;
    failed |= mixed > 0;
    println!("strokes in tiles at a coarser level: {}", r.coarse_in_tiles);
    failed |= r.coarse_in_tiles > 0;
    anyhow::ensure!(
        !failed,
        "tiles differ from direct drawing, see {}",
        out.display()
    );
    Ok(())
}

/// A wobbly loop with 200 corners around the middle of the world.
fn loop_around(radius: f64) -> Lasso {
    let corner = |i: u32| {
        let a = f64::from(i) / 200.0 * std::f64::consts::TAU;
        let r = radius * (1.0 + 0.15 * (5.0 * a).sin() + 0.05 * (17.0 * a).cos());
        [MID[0] + r * a.cos(), MID[1] + r * a.sin()]
    };
    Lasso::new((0..200).map(corner).collect())
}

/// Notes the long frames of a scenario.
fn write_slow(log: &mut Log, run: usize, scenario: &str, selected: usize) -> anyhow::Result<()> {
    for f in SLOW.take() {
        log.line(&json!({"run": run, "scenario": scenario, "selected": selected, "frame": f}))?;
    }
    Ok(())
}

pub fn select(args: &SelectArgs) -> anyhow::Result<()> {
    let mut log = Log::new(&args.out, "select.jsonl")?;
    let mut slow = Log::new(&args.out, "slow.jsonl")?;
    let strokes = workload::generate(args.strokes, 42, false);
    let mut r = renderer(args.tile, 4.0)?;
    for run in 1..=args.runs {
        r.load(&strokes);
        // Radii that select about 1, 10 and 50 % of the strokes.
        for radius in [45.0, 260.0, 700.0] {
            let lasso = loop_around(radius);
            let mut candidates = Vec::new();
            let mut times = Vec::new();
            let mut hits = 0;
            for _ in 0..10 {
                let t = Instant::now();
                r.query(&lasso.bbox, &mut candidates);
                hits = lasso.select(&strokes, &candidates).len();
                times.push(ms(t.elapsed()));
            }
            log.line(&json!({"run": run, "scenario": "lasso", "strokes": args.strokes, "candidates": candidates.len(),
                "selected": hits, "share": hits as f64 / strokes.len() as f64, "hit_test_ms": quantiles(&times)}))?;
        }
        for n in [1_000usize, 10_000] {
            let ids = nearest(&strokes, MID, n);
            // The selection on an empty canvas, against the same strokes at rest.
            let own: Vec<Stroke> = ids.iter().map(|&i| strokes[i as usize].clone()).collect();
            r.load(&own);
            r.cached = false;
            for dragged in [false, true, true, false] {
                r.load(&own);
                let all: Vec<u32> = (0..n as u32).collect();
                if dragged {
                    r.select(all);
                }
                let mut free = Pace::new(0.0);
                let start = Instant::now();
                while start.elapsed() < Duration::from_millis(600) {
                    step(&mut r, &mut free, HOME)?;
                }
                let mut t = Vec::new();
                for f in 0..120 {
                    if dragged {
                        let k = f64::from(f);
                        let scale = 1.0 + 0.25 * (k / 120.0 * std::f64::consts::TAU).sin();
                        r.transform(k.to_radians(), scale, [0.0; 2]);
                    }
                    t.push(step(&mut r, &mut free, HOME)?.0);
                }
                log.line(&json!({"run": run, "scenario": "drag", "selected": n, "dragged": dragged, "frame_ms": quantiles(&t)}))?;
            }
            r.cached = true;
            for raise in [false, true] {
                r.load(&strokes);
                warm(&mut r, HOME)?;
                let mut pace = Pace::new(120.0);
                pace.wait();
                let since = Instant::now();
                r.select(ids.clone());
                let (t, total, _) = settle(&mut r, &mut pace, HOME, since)?;
                write_slow(&mut slow, run, "pick-up", n)?;
                log.line(&json!({"run": run, "scenario": "pick-up", "selected": n, "time_to_sharp_ms": total, "frame_ms": quantiles(&t)}))?;
                r.transform(0.2, 1.05, [40.0, 25.0]);
                let mut t = Vec::new();
                for _ in 0..30 {
                    t.push(step(&mut r, &mut pace, HOME)?.0);
                }
                write_slow(&mut slow, run, "after pick-up", n)?;
                log.line(&json!({"run": run, "scenario": "after pick-up", "selected": n, "frame_ms": quantiles(&t)}))?;
                pace.wait();
                let since = Instant::now();
                r.drop_selection(raise)?;
                let commit = ms(since.elapsed());
                // The commit happens within the first frame.
                let mut first = Pace::new(0.0);
                let (t0, info) = step(&mut r, &mut first, HOME)?;
                let mut t = vec![commit + t0];
                let mut total = ms(since.elapsed());
                if !info.sharp {
                    let (more, all, _) = settle(&mut r, &mut pace, HOME, since)?;
                    t.extend(more);
                    total = all;
                }
                write_slow(
                    &mut slow,
                    run,
                    if raise {
                        "drop on top"
                    } else {
                        "drop in place"
                    },
                    n,
                )?;
                log.line(&json!({"run": run, "scenario": "drop", "selected": n, "raise": raise, "commit_ms": commit,
                    "time_to_sharp_ms": total, "frame_ms": quantiles(&t)}))?;
            }
        }
    }
    Ok(())
}

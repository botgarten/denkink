use crate::{RunArgs, backend, env, sys};
use anyhow::Context as _;
use bench_core::{
    Frame, Mode, Renderer, Stroke,
    camera::{Cameras, Scenario},
    cull::Grid,
    stats::{Summary, summarize},
    workload,
};
use objc2::rc::autoreleasepool;
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::Write as _,
    thread::sleep,
    time::{Duration, Instant},
};

const WARMUP: usize = 30;
/// After a pause the GPU runs at a low clock for up to 0.2 s of light load, and frames of 1 ms
/// take 2.7 ms. Fast backends therefore warm up for at least this long.
const WARMUP_TIME: Duration = Duration::from_millis(500);

struct Slot {
    r: Box<dyn Renderer>,
    load_ms: f64,
    load_mb: f64,
    /// Retained state beyond the base dataset is left over from `append`.
    stale: bool,
}

/// Dataset, camera and culling: everything a frame index maps to.
struct Scene {
    strokes: Vec<Stroke>,
    base: usize,
    append: Vec<Stroke>,
    grid: Grid,
    cams: Cameras,
    size: (u32, u32),
    visible: Vec<u32>,
    cull_ms: Vec<f64>,
}

#[derive(Default)]
struct Samples {
    index: Vec<usize>,
    frame: Vec<f64>,
    encode: Vec<f64>,
    submit: Vec<f64>,
    wait: Vec<f64>,
    gpu: Vec<f64>,
    batches: u32,
    visible: Option<(usize, usize)>,
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

impl Scene {
    fn new(n: usize, seed: u64, alpha: bool, taper: bool, size: (u32, u32)) -> Self {
        let mut strokes = workload::generate(n, seed, alpha);
        if taper {
            workload::taper(&mut strokes);
        }
        let last = workload::append_state(Scenario::Append.frames()).0;
        Self {
            grid: Grid::new(&strokes),
            base: strokes.len(),
            append: workload::generate_append(last, seed),
            strokes,
            cams: Cameras::new(size.0, size.1),
            size,
            visible: Vec::new(),
            cull_ms: Vec::new(),
        }
    }

    /// Sets the strokes and the visible set for a frame, outside of any timing.
    fn prepare(&mut self, scenario: Scenario, frame: usize) -> [f64; 6] {
        let (w, h) = self.size;
        let cam = self.cams.at(scenario, frame);
        let t = Instant::now();
        self.grid.query(&cam.view(w, h), &mut self.visible);
        self.cull_ms.push(ms(t.elapsed()));
        self.strokes.truncate(self.base);
        if scenario == Scenario::Append {
            let (count, points) = workload::append_state(frame);
            for (i, s) in self.append[..count].iter().enumerate() {
                let mut s = s.clone();
                if i + 1 == count {
                    s.points.truncate(points);
                }
                self.visible.push(self.strokes.len() as u32);
                self.strokes.push(s);
            }
        }
        cam.world_to_px(w, h)
    }
}

/// Renders the given frames. Timing covers `render()` start to `finish()` return.
fn pass(
    slot: &mut Slot,
    scene: &mut Scene,
    scenario: Scenario,
    frames: impl Iterator<Item = usize>,
    limit: Option<(Duration, usize)>,
    out: &mut Samples,
) -> anyhow::Result<()> {
    let mut last_active: Option<usize> = None;
    let start = Instant::now();
    for (k, f) in frames.enumerate() {
        if let Some((max, min)) = limit
            && k >= min
            && start.elapsed() > max
        {
            break;
        }
        let world_to_px = scene.prepare(scenario, f);
        let changed_from = if scenario == Scenario::Append {
            // Finished strokes stay as they are; only the active one and newer ones changed.
            let active = workload::append_state(f).0 - 1;
            let from = last_active.filter(|&l| l <= active).unwrap_or(0);
            last_active = Some(active);
            slot.stale = true;
            Some((scene.base + from) as u32)
        } else {
            std::mem::take(&mut slot.stale).then_some(scene.base as u32)
        };
        let frame = Frame {
            strokes: &scene.strokes,
            visible: &scene.visible,
            world_to_px,
            changed_from,
        };
        let (stats, total) = autoreleasepool(|_| {
            let t = Instant::now();
            let stats = slot.r.render(&frame);
            slot.r.finish();
            (stats, t.elapsed())
        });
        let stats = stats?;
        out.index.push(f);
        out.frame.push(ms(total));
        out.encode.push(ms(stats.cpu_encode));
        out.submit.push(ms(stats.cpu_submit));
        out.wait
            .push(ms(total.saturating_sub(stats.cpu_encode + stats.cpu_submit)));
        out.gpu.extend(stats.gpu.map(ms));
        out.batches = out.batches.max(stats.batches);
        let v = frame.visible.len();
        let (lo, hi) = out.visible.unwrap_or((v, v));
        out.visible = Some((lo.min(v), hi.max(v)));
    }
    Ok(())
}

/// Largest channel difference between retained state that was updated through `changed_from`
/// and a fresh load: once in the middle of `append`, once back on the base dataset.
pub fn append_state_error(name: &str, strokes: usize, seed: u64) -> anyhow::Result<u8> {
    const SIZE: (u32, u32) = (2560, 1600);
    let mut scene = Scene::new(strokes, seed, false, false, SIZE);
    let mut slot = Slot {
        r: backend(name)?,
        load_ms: 0.0,
        load_mb: 0.0,
        stale: false,
    };
    slot.r.init(SIZE.0, SIZE.1)?;
    slot.r.load(&scene.strokes, Mode::Retained);
    let mut worst = 0;
    let steps: [(Scenario, &[usize]); 2] = [
        (Scenario::Append, &[0, 1, 150, 198, 199, 200, 450]),
        (Scenario::Static, &[0]),
    ];
    for (scenario, frames) in steps {
        pass(
            &mut slot,
            &mut scene,
            scenario,
            frames.iter().copied(),
            None,
            &mut Samples::default(),
        )?;
        let updated = slot.r.read_pixels()?;
        let mut fresh = backend(name)?;
        fresh.init(SIZE.0, SIZE.1)?;
        fresh.load(&scene.strokes, Mode::Retained);
        let world_to_px = scene.cams.at(scenario, 0).world_to_px(SIZE.0, SIZE.1);
        let frame = Frame {
            strokes: &scene.strokes,
            visible: &scene.visible,
            world_to_px,
            changed_from: None,
        };
        autoreleasepool(|_| fresh.render(&frame))?;
        fresh.finish();
        let fresh = fresh.read_pixels()?;
        worst = updated
            .iter()
            .zip(&fresh)
            .map(|(a, b)| a.abs_diff(*b))
            .fold(worst, u8::max);
    }
    Ok(worst)
}

/// `n` indices spread evenly over `range`.
fn spread(range: std::ops::Range<usize>, n: usize) -> impl Iterator<Item = usize> {
    let len = range.len();
    let n = n.min(len);
    (0..n).map(move |i| range.start + i * len / n)
}

fn short(s: Summary) -> Value {
    json!({"p50": s.p50, "p95": s.p95})
}

pub fn run(args: &RunArgs) -> anyhow::Result<()> {
    let mut slots = Vec::new();
    for name in &args.backend {
        let mut r = backend(name)?;
        r.init(args.size.0, args.size.1)
            .with_context(|| format!("init {name}"))?;
        slots.push(Slot {
            r,
            load_ms: 0.0,
            load_mb: 0.0,
            stale: false,
        });
    }

    let stamp = sys::cmd("date", &["-u", "+%Y%m%dT%H%M%SZ"]);
    let dir = args.append_to.clone().unwrap_or_else(|| {
        args.out
            .join(format!("{stamp}-{}", sys::cmd("hostname", &["-s"])))
    });
    fs::create_dir_all(&dir)?;
    let env = {
        let rs: Vec<_> = std::mem::take(&mut slots);
        let (loads, rs): (Vec<_>, Vec<_>) = rs
            .into_iter()
            .map(|s| ((s.load_ms, s.load_mb), s.r))
            .unzip();
        let env = env::describe(args, &rs);
        slots = rs
            .into_iter()
            .zip(loads)
            .map(|(r, (load_ms, load_mb))| Slot {
                r,
                load_ms,
                load_mb,
                stale: false,
            })
            .collect();
        env
    };
    // An appended run keeps the first env.json and stores its own beside it.
    let suffix = if dir.join("env.json").exists() {
        format!("-{stamp}")
    } else {
        String::new()
    };
    fs::write(
        dir.join(format!("env{suffix}.json")),
        serde_json::to_string_pretty(&env)?,
    )?;
    let open = |name: &str| {
        File::options()
            .create(true)
            .append(true)
            .open(dir.join(name))
    };
    let mut raw = open("raw.jsonl")?;
    let mut series = open("frames.jsonl")?;
    println!("{}", dir.display());

    let t0 = Instant::now();
    for run in 1..=args.runs {
        for &n in &args.strokes {
            let mut scene = Scene::new(n, args.seed, args.alpha, args.taper, args.size);
            for &mode in &args.mode {
                for s in &mut slots {
                    let before = sys::memory().footprint;
                    let t = Instant::now();
                    s.r.load(&scene.strokes[..scene.base], mode);
                    s.load_ms = ms(t.elapsed());
                    s.load_mb = sys::memory().footprint.saturating_sub(before) as f64 / 1e6;
                    s.stale = false;
                }
                for &scenario in &args.scenario {
                    if scenario == Scenario::Append && mode == Mode::Immediate {
                        continue; // Equals `static`.
                    }
                    cell(
                        args,
                        run,
                        n,
                        mode,
                        scenario,
                        &mut slots,
                        &mut scene,
                        &mut raw,
                        &mut series,
                    )?;
                    println!(
                        "[{:>5.0} s] run {run} {n:>6} {:<9} {}",
                        t0.elapsed().as_secs_f64(),
                        mode.name(),
                        scenario.name()
                    );
                    sleep(Duration::from_secs_f64(args.idle_seconds));
                }
            }
            for s in &mut slots {
                s.r.load(&[], Mode::Immediate);
            }
        }
    }
    let end = json!({"seconds": t0.elapsed().as_secs_f64(), "thermal": sys::cmd("sh", &["-c", "pmset -g therm"]), "load_average": sys::cmd("sysctl", &["-n", "vm.loadavg"])});
    fs::write(
        dir.join(format!("end{suffix}.json")),
        serde_json::to_string_pretty(&end)?,
    )?;
    crate::report::report(&dir)
}

#[expect(clippy::too_many_arguments, reason = "one call site")]
fn cell(
    args: &RunArgs,
    run: usize,
    n: usize,
    mode: Mode,
    scenario: Scenario,
    slots: &mut [Slot],
    scene: &mut Scene,
    raw: &mut File,
    series: &mut File,
) -> anyhow::Result<()> {
    let full = scenario.frames();
    let budget = (args.pass_seconds > 0.0).then(|| Duration::from_secs_f64(args.pass_seconds));
    let mut samples: Vec<Samples> = slots.iter().map(|_| Samples::default()).collect();
    let mut errors: Vec<Option<String>> = vec![None; slots.len()];
    let mut planned = vec![full / 2; slots.len()];
    // A, B, B, A: the first half of the camera path forwards through the backends, then the
    // second half backwards.
    let k = slots.len();
    let order = (0..k).map(|i| (0, i)).chain((0..k).rev().map(|i| (1, i)));
    for (half, i) in order {
        if errors[i].is_some() {
            continue;
        }
        let slot = &mut slots[i];
        let range = if half == 0 {
            0..full / 2
        } else {
            full / 2..full
        };
        let mut warm = Samples::default();
        // The second pass finds warm caches, so one frame is enough when frames are very slow.
        let limit = budget.map(|b| (b / 4, 2 - half));
        let start = Instant::now();
        let mut result = pass(
            slot,
            scene,
            scenario,
            spread(0..full, WARMUP),
            limit,
            &mut warm,
        );
        while result.is_ok() && start.elapsed() < WARMUP_TIME && slot.r.name() != "null" {
            result = pass(
                slot,
                scene,
                scenario,
                spread(0..full, WARMUP),
                limit,
                &mut warm,
            );
        }
        if result.is_ok() {
            if let Some(b) = budget.filter(|_| half == 0) {
                // Skip the first warm-up frame: it may compile pipelines.
                let w = &warm.frame[1..];
                let mean = w.iter().sum::<f64>() / w.len() as f64;
                let min = match scenario {
                    Scenario::Pan | Scenario::Zoom => args.min_frames,
                    _ => args.min_frames_fixed,
                };
                planned[i] = ((ms(b) / mean) as usize).clamp(min.min(full / 2), full / 2);
            }
            result = pass(
                slot,
                scene,
                scenario,
                spread(range, planned[i]),
                None,
                &mut samples[i],
            );
        }
        errors[i] = result.err().map(|e| format!("{e:#}"));
    }
    let cull = summarize(&std::mem::take(&mut scene.cull_ms)).p50;
    for (i, slot) in slots.iter().enumerate() {
        let s = &samples[i];
        let mut line = json!({
            "run": run, "backend": slot.r.name(), "scenario": scenario.name(), "mode": mode.name(),
            "geometry": "stroke", "strokes": n, "alpha": args.alpha, "taper": args.taper,
        });
        let o = line.as_object_mut().expect("object");
        if let Some(e) = &errors[i] {
            eprintln!("{} {} {n}: {e}", slot.r.name(), scenario.name());
            o.insert("error".into(), json!(e));
        } else {
            let (lo, hi) = s.visible.unwrap_or((0, 0));
            let f = summarize(&s.frame);
            let extra = json!({
                "visible_min": lo, "visible_max": hi, "frames": s.frame.len(), "frames_full": full,
                "batches_max": s.batches,
                "frame_ms": {"p50": f.p50, "p95": f.p95, "p99": f.p99, "max": f.max},
                "cpu_encode_ms": short(summarize(&s.encode)),
                "cpu_submit_ms": short(summarize(&s.submit)),
                "wait_ms": short(summarize(&s.wait)),
                "gpu_ms": if s.gpu.is_empty() { Value::Null } else { short(summarize(&s.gpu)) },
                "cull_ms_p50": cull,
                "load_ms": slot.load_ms, "load_footprint_mb": slot.load_mb,
                "gpu_mem_mb": slot.r.gpu_memory_bytes().map(|b| b as f64 / 1e6),
            });
            o.extend(extra.as_object().expect("object").clone());
            let pts: Vec<(usize, f64)> = s
                .index
                .iter()
                .copied()
                .zip(s.frame.iter().map(|v| (v * 1e3).round() / 1e3))
                .collect();
            writeln!(
                series,
                "{}",
                json!({
                    "run": run, "backend": slot.r.name(), "scenario": scenario.name(),
                    "mode": mode.name(), "strokes": n, "frames": pts,
                })
            )?;
        }
        writeln!(raw, "{line}")?;
    }
    Ok(())
}

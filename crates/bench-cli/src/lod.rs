//! Level of detail. Every frame of a path in order, because what is on the GPU depends on the
//! frames before. Each path runs twice after a fresh load: `cold` builds levels on the way,
//! `warm` finds the kept ones. The difference is what building costs a frame.

use crate::{LodArgs, backend};
use bench_core::{
    Frame, Mode, Renderer,
    camera::{Camera, Cameras, Scenario},
    cull::Grid,
    stats::summarize,
    workload,
};
use objc2::rc::autoreleasepool;
use serde_json::json;
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    io::Write as _,
    time::{Duration, Instant},
};

const SIZE: (u32, u32) = (2560, 1600);

struct Row {
    ms: f64,
    zoom: f64,
    metrics: BTreeMap<&'static str, f64>,
}

fn frame(r: &mut dyn Renderer, frame: &Frame) -> anyhow::Result<f64> {
    autoreleasepool(|_| {
        let t = Instant::now();
        r.render(frame)?;
        r.finish();
        Ok(t.elapsed().as_secs_f64() * 1e3)
    })
}

fn median(v: impl Iterator<Item = f64>) -> f64 {
    summarize(&v.collect::<Vec<_>>()).p50
}

/// Median over the runs, per frame.
fn typical(runs: &[Vec<Row>]) -> Vec<f64> {
    (0..runs[0].len())
        .map(|f| median(runs.iter().map(|r| r[f].ms)))
        .collect()
}

pub fn lod(args: &LodArgs) -> anyhow::Result<()> {
    fs::create_dir_all(&args.out)?;
    let mut strokes = workload::generate(args.strokes, args.seed, args.alpha);
    if args.taper {
        workload::taper(&mut strokes);
    }
    strokes.iter_mut().for_each(|s| s.curve = true);
    let control_mb = strokes.iter().map(|s| s.points.len() * 8).sum::<usize>() as f64 / 1e6;
    let mut grid = Grid::new(&strokes);
    let cams = Cameras::new(SIZE.0, SIZE.1);
    let mut raw = fs::File::create(args.out.join("lod.jsonl"))?;
    let mut md = format!(
        "# Level of detail\n\n{} strokes, {} runs, control points {control_mb:.1} MB.\n",
        args.strokes, args.runs
    );
    let mut visible = Vec::new();
    for &scenario in &args.scenario {
        for name in &args.backend {
            let passes: &[&str] = if name == "lod-keep" {
                &["cold", "warm"]
            } else {
                &["cold"]
            };
            let mut all: Vec<Vec<Vec<Row>>> = passes.iter().map(|_| Vec::new()).collect();
            for run in 0..args.runs {
                let mut r = backend(name)?;
                r.init(SIZE.0, SIZE.1)?;
                let before = crate::sys::memory().footprint;
                let t = Instant::now();
                r.load(&strokes, Mode::Retained);
                println!(
                    "{name} load {:.0} ms, {:.0} MB",
                    t.elapsed().as_secs_f64() * 1e3,
                    crate::sys::memory().footprint.saturating_sub(before) as f64 / 1e6
                );
                // Raises the GPU clock at 1x, where every backend has its first level.
                let cam = Camera {
                    center: cams.at(Scenario::Static, 0).center,
                    zoom: 1.0,
                };
                grid.query(&cam.view(SIZE.0, SIZE.1), &mut visible);
                let start = Instant::now();
                while start.elapsed() < Duration::from_millis(600) {
                    let world_to_px = cam.world_to_px(SIZE.0, SIZE.1);
                    frame(
                        &mut *r,
                        &Frame {
                            strokes: &strokes,
                            visible: &visible,
                            world_to_px,
                            changed_from: None,
                        },
                    )?;
                }
                for (pass, out) in passes.iter().zip(&mut all) {
                    let mut rows = Vec::new();
                    for f in 0..scenario.frames().min(args.max_frames) {
                        let cam = cams.at(scenario, f);
                        grid.query(&cam.view(SIZE.0, SIZE.1), &mut visible);
                        let world_to_px = cam.world_to_px(SIZE.0, SIZE.1);
                        let ms = frame(
                            &mut *r,
                            &Frame {
                                strokes: &strokes,
                                visible: &visible,
                                world_to_px,
                                changed_from: None,
                            },
                        )?;
                        let metrics: BTreeMap<_, _> = r.metrics().into_iter().collect();
                        writeln!(
                            raw,
                            "{}",
                            json!({
                                "backend": name, "scenario": scenario.name(), "pass": pass, "run": run + 1,
                                "strokes": args.strokes, "frame": f, "zoom": cam.zoom, "ms": ms,
                                "visible": visible.len(), "metrics": metrics,
                            })
                        )?;
                        rows.push(Row {
                            ms,
                            zoom: cam.zoom,
                            metrics,
                        });
                    }
                    out.push(rows);
                }
            }
            write!(md, "\n## {} {name}\n\n", scenario.name())?;
            for (pass, runs) in passes.iter().zip(&all) {
                let p50 = median(runs.iter().map(|r| median(r.iter().map(|x| x.ms))));
                let p95 = runs
                    .iter()
                    .map(|r| summarize(&r.iter().map(|x| x.ms).collect::<Vec<_>>()).p95)
                    .fold(0.0, f64::max);
                let max = typical(runs).into_iter().fold(0.0, f64::max);
                let held = runs
                    .iter()
                    .flatten()
                    .filter_map(|x| x.metrics.get("held_bytes"))
                    .fold(0.0, |a: f64, b| a.max(*b))
                    / 1e6;
                writeln!(
                    md,
                    "- {pass}: median {p50:.2} ms, p95 {p95:.2} ms, slowest frame {max:.2} ms, levels at most {held:.0} MB"
                )?;
            }
            // What building adds: against the warm pass, or against the frames around it.
            let cold = typical(&all[0]);
            let base: Vec<f64> = match all.get(1) {
                Some(warm) => typical(warm),
                None => (0..cold.len())
                    .map(|i| {
                        median((i.saturating_sub(4)..(i + 5).min(cold.len())).map(|j| cold[j]))
                    })
                    .collect(),
            };
            let (at, extra) = cold
                .iter()
                .zip(&base)
                .map(|(c, w)| c - w)
                .enumerate()
                .fold((0, f64::MIN), |a, b| if b.1 > a.1 { b } else { a });
            let over = cold
                .iter()
                .zip(&base)
                .filter(|(c, w)| *c - *w > 4.0)
                .count();
            writeln!(
                md,
                "- building adds at most {extra:.2} ms to a frame (frame {at}); {over} of {} frames gain more than 4 ms",
                cold.len()
            )?;
            md += "\n| Zoom | Segments | Median ms | p95 ms | Build CPU ms | Uploaded MB | Held MB | Draws |\n|---|---:|---:|---:|---:|---:|---:|---:|\n";
            let mut octaves: BTreeMap<i32, Vec<usize>> = BTreeMap::new();
            for (f, row) in all[0][0].iter().enumerate() {
                octaves
                    .entry((row.zoom.log2() - 1e-9).ceil() as i32)
                    .or_default()
                    .push(f);
            }
            for (o, frames) in octaves {
                let get = |k: &str| -> Vec<f64> {
                    frames
                        .iter()
                        .map(|&f| {
                            median(
                                all[0]
                                    .iter()
                                    .map(|r| r[f].metrics.get(k).copied().unwrap_or(0.0)),
                            )
                        })
                        .collect()
                };
                let s = summarize(&frames.iter().map(|&f| cold[f]).collect::<Vec<_>>());
                writeln!(
                    md,
                    "| up to {}x | {:.0} | {:.2} | {:.2} | {:.1} | {:.1} | {:.0} | {:.0} |",
                    f64::from(o).exp2(),
                    summarize(&get("segments_drawn")).p50,
                    s.p50,
                    s.p95,
                    get("level_build_ms").iter().sum::<f64>(),
                    get("uploaded_bytes").iter().sum::<f64>() / 1e6,
                    get("held_bytes").iter().copied().fold(0.0, f64::max) / 1e6,
                    summarize(&get("draws")).p50
                )?;
            }
            println!("{} {name} done", scenario.name());
        }
    }
    fs::write(args.out.join("lod.md"), &md)?;
    println!("{md}");
    Ok(())
}

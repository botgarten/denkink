use crate::{ColdArgs, ColdChildArgs, backend, sys};
use anyhow::Context as _;
use bench_core::{
    Frame,
    camera::{Cameras, Scenario},
    cull::Grid,
    workload,
};
use objc2::rc::autoreleasepool;
use serde_json::{Value, json};
use std::{fs::OpenOptions, io::Write as _, process::Command, time::Instant};

const SIZE: (u32, u32) = (2560, 1600);

pub fn cold(args: &ColdArgs) -> anyhow::Result<()> {
    let exe = std::env::current_exe()?;
    let mut out = OpenOptions::new()
        .create(true)
        .append(true)
        .open(args.out.join("cold.jsonl"))?;
    for launch in 0..args.launches {
        let mut order = args.backend.clone();
        if launch % 2 == 1 {
            order.reverse();
        }
        for b in &order {
            let o = Command::new(&exe)
                .args(["cold-child", "--backend", b, "--mode", args.mode.name()])
                .args(["--strokes", &args.strokes.to_string()])
                .output()?;
            anyhow::ensure!(
                o.status.success(),
                "{b}: {}",
                String::from_utf8_lossy(&o.stderr)
            );
            let mut v: Value = serde_json::from_slice(&o.stdout).context("child output")?;
            v["launch"] = json!(launch + 1);
            writeln!(out, "{v}")?;
            println!("{v}");
        }
    }
    Ok(())
}

/// Process start to first finished frame, then two more frames for the memory peak.
pub fn child(args: &ColdChildArgs) -> anyhow::Result<()> {
    let main_ms = sys::ms_since_process_start();
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1e3;
    let t = Instant::now();
    let strokes = workload::generate(args.strokes, 42, false);
    let mut grid = Grid::new(&strokes);
    let generate_ms = ms(t);
    let base_mb = sys::memory().footprint as f64 / 1e6;

    let t = Instant::now();
    let mut r = backend(&args.backend)?;
    r.init(SIZE.0, SIZE.1)?;
    let init_ms = ms(t);
    let t = Instant::now();
    r.load(&strokes, args.mode);
    let load_ms = ms(t);

    let cam = Cameras::new(SIZE.0, SIZE.1).at(Scenario::Static, 0);
    let mut visible = Vec::new();
    grid.query(&cam.view(SIZE.0, SIZE.1), &mut visible);
    let frame = Frame {
        strokes: &strokes,
        visible: &visible,
        world_to_px: cam.world_to_px(SIZE.0, SIZE.1),
        changed_from: None,
    };
    let mut draw = || {
        autoreleasepool(|_| {
            let t = Instant::now();
            r.render(&frame)?;
            r.finish();
            anyhow::Ok(ms(t))
        })
    };
    let first_frame_ms = draw()?;
    let total_ms = sys::ms_since_process_start();
    for _ in 0..2 {
        draw()?;
    }
    let m = sys::memory();
    println!(
        "{}",
        json!({
            "backend": args.backend, "strokes": args.strokes, "mode": args.mode.name(),
            "total_ms": total_ms, "main_ms": main_ms, "generate_ms": generate_ms, "init_ms": init_ms,
            "load_ms": load_ms, "first_frame_ms": first_frame_ms,
            "dataset_mb": base_mb, "footprint_peak_mb": m.footprint_peak as f64 / 1e6,
            "rss_peak_mb": m.rss_peak as f64 / 1e6,
        })
    );
    Ok(())
}

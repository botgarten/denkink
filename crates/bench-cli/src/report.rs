use bench_core::{
    camera::{Cameras, Scenario},
    stats::median,
};
use serde_json::Value;
use std::{collections::BTreeMap, fmt::Write as _, fs, path::Path};

const HZ60: f64 = 16.7;
const HZ120: f64 = 8.3;

#[derive(Clone, Default)]
struct Cell {
    p50: Vec<f64>,
    p95: Vec<f64>,
    p99: Vec<f64>,
    max: Vec<f64>,
    encode: Vec<f64>,
    submit: Vec<f64>,
    wait: Vec<f64>,
    load: Vec<f64>,
    load_mb: Vec<f64>,
    frames: (u64, u64),
    visible: (u64, u64),
    batches: u64,
    error: Option<String>,
}

impl Cell {
    /// Median of the medians.
    fn mid(&self) -> f64 {
        median(&self.p50)
    }
    /// Worst 95th percentile.
    fn tail(&self) -> f64 {
        self.p95.iter().copied().fold(f64::NAN, f64::max)
    }
    fn unstable(&self) -> bool {
        let lo = self.p50.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = self.p50.iter().copied().fold(0.0, f64::max);
        hi - lo > 0.1 * self.mid()
    }
}

/// (scenario, strokes, mode, backend)
type Cells = BTreeMap<(String, u64, String, String), Cell>;

fn jsonl(path: &Path) -> anyhow::Result<Vec<Value>> {
    Ok(fs::read_to_string(path)?
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?)
}

pub fn num(v: f64) -> String {
    match v {
        v if v.is_nan() => "–".into(),
        v if v >= 100.0 => format!("{v:.0}"),
        v if v >= 10.0 => format!("{v:.1}"),
        v => format!("{v:.2}"),
    }
}

/// The decision table of the spec. Its rows overlap, so the order is fixed here, before the
/// first full run: both too slow, then an absolute or relative pass, then the middle band.
fn decide(vello: f64, skia: f64) -> &'static str {
    let ratio = vello / skia;
    if vello > HZ60 && skia > HZ60 {
        "Both above 16.7 ms: neither renderer carries this scene alone. Tile caching is needed either way; choose by `append`, `cold` and build complexity."
    } else if vello <= HZ120 || ratio <= 1.2 {
        "Start with `vello_gpu`."
    } else if ratio <= 2.0 && vello <= HZ60 {
        "Start with `vello_gpu` behind the `Renderer` trait and plan tile caching early."
    } else {
        "Prototype a custom `wgpu` stroke renderer as a third backend; `skia-safe` is the fallback."
    }
}

/// Median frame time of the `zoom` scenario per zoom range, largest dataset, retained mode.
fn by_zoom(dir: &Path, backends: &[String]) -> anyhow::Result<String> {
    let cams = Cameras::new(2560, 1600);
    let lines: Vec<Value> = jsonl(&dir.join("frames.jsonl"))?
        .into_iter()
        .filter(|l| l["scenario"] == "zoom" && l["mode"] == "retained")
        .collect();
    let Some(n) = lines.iter().filter_map(|l| l["strokes"].as_u64()).max() else {
        return Ok(String::new());
    };
    let mut buckets: BTreeMap<(i32, &str), Vec<f64>> = BTreeMap::new();
    for l in lines.iter().filter(|l| l["strokes"] == n) {
        for f in l["frames"].as_array().into_iter().flatten() {
            let zoom = cams
                .at(Scenario::Zoom, f[0].as_u64().unwrap_or(0) as usize)
                .zoom;
            let octave = (zoom.log2().floor() as i32).min(5);
            let ms = f[1].as_f64().unwrap_or(f64::NAN);
            buckets
                .entry((octave, l["backend"].as_str().unwrap_or("")))
                .or_default()
                .push(ms);
        }
    }
    let shown: Vec<&String> = backends.iter().filter(|b| *b != "null").collect();
    let mut md = format!(
        "\n## zoom by scale\n\n{n} strokes, retained, median frame time in ms.\n\n| Zoom |"
    );
    for b in &shown {
        write!(md, " {b} |")?;
    }
    md += &format!("\n|---|{}\n", "---:|".repeat(shown.len()));
    let label = |o: i32| {
        if o < 0 {
            format!("1/{}", 1 << -o)
        } else {
            (1 << o).to_string()
        }
    };
    for o in -4..=5 {
        write!(md, "| {}–{}× |", label(o), label(o + 1))?;
        for b in &shown {
            write!(
                md,
                " {} |",
                buckets
                    .get(&(o, b.as_str()))
                    .map_or("–".into(), |v| num(median(v)))
            )?;
        }
        md.push('\n');
    }
    Ok(md)
}

pub fn report(dir: &Path) -> anyhow::Result<()> {
    let env: Value = serde_json::from_str(&fs::read_to_string(dir.join("env.json"))?)?;
    let mut cells = Cells::new();
    let mut backends: Vec<String> = Vec::new();
    for l in jsonl(&dir.join("raw.jsonl"))? {
        let s = |k: &str| l[k].as_str().unwrap_or_default().to_string();
        let b = s("backend");
        if !backends.contains(&b) {
            backends.push(b.clone());
        }
        let n = l["strokes"].as_u64().unwrap_or(0);
        let c = cells.entry((s("scenario"), n, s("mode"), b)).or_default();
        if let Some(e) = l["error"].as_str() {
            c.error = Some(e.into());
            continue;
        }
        let f = |a: &str, b: &str| l[a][b].as_f64().unwrap_or(f64::NAN);
        c.p50.push(f("frame_ms", "p50"));
        c.p95.push(f("frame_ms", "p95"));
        c.p99.push(f("frame_ms", "p99"));
        c.max.push(f("frame_ms", "max"));
        c.encode.push(f("cpu_encode_ms", "p50"));
        c.submit.push(f("cpu_submit_ms", "p50"));
        c.wait.push(f("wait_ms", "p50"));
        c.load.push(l["load_ms"].as_f64().unwrap_or(f64::NAN));
        c.load_mb
            .push(l["load_footprint_mb"].as_f64().unwrap_or(f64::NAN));
        let u = |k: &str| l[k].as_u64().unwrap_or(0);
        c.frames = (u("frames"), u("frames_full"));
        c.visible = (u("visible_min"), u("visible_max"));
        c.batches = c.batches.max(u("batches_max"));
    }

    let mut md = String::from("# Stroke rendering benchmark\n\n");
    writeln!(
        md,
        "{} ({}, {} GPU cores, {} GB), {}, git `{}`{}. {} run(s), {} × {} px, seed {}.\n",
        env["machine"].as_str().unwrap_or("?"),
        env["cpu"].as_str().unwrap_or("?"),
        env["gpu_cores"].as_str().unwrap_or("?"),
        env["ram_gb"],
        env["os"].as_str().unwrap_or("?"),
        env["git_revision"]
            .as_str()
            .unwrap_or("")
            .get(..10)
            .unwrap_or("none"),
        if env["git_dirty"] == true {
            " + uncommitted changes"
        } else {
            ""
        },
        env["args"]["runs"],
        env["args"]["size"][0],
        env["args"]["size"][1],
        env["args"]["seed"],
    )?;
    for b in env["backends"].as_array().into_iter().flatten() {
        writeln!(
            md,
            "- `{}`: {}",
            b["name"].as_str().unwrap_or("?"),
            b["version"].as_str().unwrap_or("?")
        )?;
    }
    md += "\nEach cell: median / 95th percentile frame time in ms (median of the runs' medians, worst of the runs' 95th percentiles). \
           Reference: 16.7 ms = 60 Hz, 8.3 ms = 120 Hz. ⚠ = the runs' medians differ by more than 10 %. ";
    let with_ratio = ["skia", "vello"]
        .iter()
        .all(|b| backends.iter().any(|x| x == b));
    if with_ratio {
        md += "Ratio = vello / skia, below 1 means Vello is faster.";
    }
    md.push('\n');

    for sc in ["static", "pan", "zoom", "zoomed-out", "append"] {
        let rows: Vec<(u64, String)> = {
            let mut r: Vec<_> = cells
                .keys()
                .filter(|k| k.0 == sc)
                .map(|k| (k.1, k.2.clone()))
                .collect();
            r.dedup();
            r
        };
        if rows.is_empty() {
            continue;
        }
        write!(md, "\n## {sc}\n\n| Strokes | Mode | Visible |")?;
        for b in &backends {
            write!(md, " {b} |")?;
        }
        if with_ratio {
            md += " Ratio median | Ratio p95 |";
        }
        md += " Frames |\n|---:|---|---:|";
        md += &"---:|".repeat(backends.len() + if with_ratio { 3 } else { 1 });
        md.push('\n');
        for (n, mode) in rows {
            let get = |b: &str| cells.get(&(sc.to_string(), n, mode.clone(), b.to_string()));
            let any = backends
                .iter()
                .find_map(|b| get(b).filter(|c| c.error.is_none()));
            let vis = any.map_or((0, 0), |c| c.visible);
            let vis = if vis.0 == vis.1 {
                vis.0.to_string()
            } else {
                format!("{}–{}", vis.0, vis.1)
            };
            write!(md, "| {n} | {mode} | {vis} |")?;
            for b in &backends {
                match get(b) {
                    Some(Cell { error: Some(_), .. }) => md += " error |",
                    Some(c) => write!(
                        md,
                        " {} / {}{} |",
                        num(c.mid()),
                        num(c.tail()),
                        if c.unstable() { " ⚠" } else { "" }
                    )?,
                    None => md += " – |",
                }
            }
            let ratio = |f: fn(&Cell) -> f64| match (get("vello"), get("skia")) {
                (Some(v), Some(s)) => num(f(v) / f(s)),
                _ => "–".into(),
            };
            let frames: Vec<String> = backends
                .iter()
                .filter_map(|b| get(b))
                .map(|c| {
                    if c.frames.0 == c.frames.1 {
                        "all".into()
                    } else {
                        c.frames.0.to_string()
                    }
                })
                .collect();
            if with_ratio {
                write!(md, " {} | {} |", ratio(Cell::mid), ratio(Cell::tail))?;
            }
            writeln!(md, " {} |", frames.join(" / "))?;
        }
    }

    md += &by_zoom(dir, &backends)?;

    md += "\n## Where the time goes\n\nMedians in ms: CPU encode / CPU submit / waiting for the GPU. Scenes = most scenes one frame had to be split into.\n\n| Scenario | Strokes | Mode | Backend | Encode | Submit | Wait | Scenes | p99 | Max |\n|---|---:|---|---|---:|---:|---:|---:|---:|---:|\n";
    for ((sc, n, mode, b), c) in cells
        .iter()
        .filter(|(k, c)| k.3 != "null" && c.error.is_none())
    {
        let worst = |v: &[f64]| num(v.iter().copied().fold(f64::NAN, f64::max));
        writeln!(
            md,
            "| {sc} | {n} | {mode} | {b} | {} | {} | {} | {} | {} | {} |",
            num(median(&c.encode)),
            num(median(&c.submit)),
            num(median(&c.wait)),
            c.batches,
            worst(&c.p99),
            worst(&c.max)
        )?;
    }

    md += "\n## Loading in retained mode\n\nMemory growth is the largest of the runs: later runs reuse memory the first one freed, so they show almost none.\n\n| Strokes | Backend | load() ms | Memory growth MB |\n|---:|---|---:|---:|\n";
    let mut seen = Vec::new();
    for ((_, n, mode, b), c) in cells.iter().filter(|(k, _)| k.3 != "null") {
        if mode == "retained" && !seen.contains(&(*n, b.clone())) && c.error.is_none() {
            seen.push((*n, b.clone()));
            writeln!(
                md,
                "| {n} | {b} | {} | {} |",
                num(median(&c.load)),
                num(c.load_mb.iter().copied().fold(f64::NAN, f64::max))
            )?;
        }
    }

    let cold = dir.join("cold.jsonl");
    if cold.exists() {
        md += "\n## cold\n\nProcess start to first finished frame, `static`. Medians in ms, worst launch in brackets. Peak memory after 3 frames; the footprint includes GPU allocations.\n\n| Strokes | Mode | Backend | Launches | Total | of which dataset | init() | load() | First frame | Peak footprint MB | Peak RSS MB |\n|---:|---|---|---:|---:|---:|---:|---:|---:|---:|---:|\n";
        let mut groups: BTreeMap<(u64, String, String), Vec<Value>> = BTreeMap::new();
        for l in jsonl(&cold)? {
            let s = |k: &str| l[k].as_str().unwrap_or_default().to_string();
            groups
                .entry((l["strokes"].as_u64().unwrap_or(0), s("mode"), s("backend")))
                .or_default()
                .push(l.clone());
        }
        for ((n, mode, b), ls) in groups {
            let v = |k: &str| ls.iter().filter_map(|l| l[k].as_f64()).collect::<Vec<_>>();
            let m = |k: &str| num(median(&v(k)));
            writeln!(
                md,
                "| {n} | {mode} | {b} | {} | {} ({}) | {} | {} | {} | {} | {} | {} |",
                ls.len(),
                m("total_ms"),
                num(v("total_ms").into_iter().fold(0.0, f64::max)),
                m("generate_ms"),
                m("init_ms"),
                m("load_ms"),
                m("first_frame_ms"),
                m("footprint_peak_mb"),
                m("rss_peak_mb")
            )?;
        }
    }

    md += "\n## Decision\n\n";
    let worst = |b: &str| {
        ["pan", "zoom"]
            .iter()
            .map(|sc| {
                cells
                    .get(&((*sc).into(), 100_000, "retained".into(), b.into()))
                    .map(Cell::tail)
            })
            .collect::<Option<Vec<_>>>()
            .map(|v| v.into_iter().fold(f64::NAN, f64::max))
    };
    md += "Worse 95th percentile of `pan` and `zoom`, 100,000 strokes, retained:\n\n| Backend | ms | Times over 16.7 ms |\n|---|---:|---:|\n";
    for b in backends.iter().filter(|b| *b != "null") {
        if let Some(v) = worst(b) {
            writeln!(md, "| {b} | {} | {} |", num(v), num(v / HZ60))?;
        }
    }
    if let (Some(v), Some(s)) = (worst("vello"), worst("skia")) {
        writeln!(
            md,
            "\nVello / Skia ratio {}. **{}**",
            num(v / s),
            decide(v, s)
        )?;
    }
    let errors: Vec<String> = cells
        .iter()
        .filter_map(|(k, c)| {
            c.error
                .as_ref()
                .map(|e| format!("- {} {} {} {}: {e}\n", k.3, k.0, k.1, k.2))
        })
        .collect();
    if !errors.is_empty() {
        md += &format!("\n## Errors\n\n{}", errors.concat());
    }
    // Hand-written findings, kept apart so that regenerating the report does not lose them.
    let notes = dir.join("notes.md");
    if notes.exists() {
        md += &format!("\n{}", fs::read_to_string(notes)?);
    }
    fs::write(dir.join("report.md"), &md)?;
    println!("{}", dir.join("report.md").display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::decide;

    #[test]
    fn decision_rows() {
        assert!(decide(20.0, 18.0).starts_with("Both above"));
        assert!(decide(8.0, 3.0).starts_with("Start with `vello_gpu`."));
        assert!(decide(12.0, 11.0).starts_with("Start with `vello_gpu`."));
        assert!(decide(15.0, 10.0).contains("behind the `Renderer` trait"));
        assert!(decide(16.0, 7.0).starts_with("Prototype"));
        assert!(decide(30.0, 10.0).starts_with("Prototype"));
    }
}

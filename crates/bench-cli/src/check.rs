use crate::{CheckArgs, backend};
use anyhow::Context as _;
use bench_core::{Frame, Mode, WORLD_H, WORLD_W, camera::Camera, cull::Grid, workload};
use objc2::rc::autoreleasepool;
use std::{fs, io::BufWriter, path::Path};

const SIZE: (u32, u32) = (2560, 1600);
const MAX_MEAN: f64 = 2.0;
const MAX_OUTLIERS: f64 = 1.0;
/// A missing, shifted or too wide stroke changes whole pixels: on white, every palette color
/// differs by more than 128 in some channel. Edge anti-aliasing alone stays below that.
const STRUCTURAL: usize = 128;
const MAX_STRUCTURAL: f64 = 0.01;

/// Differences above this inside flat areas of the reference are not anti-aliasing: a
/// translucent stroke that blends twice, a seam, or a missing piece.
const FLAT_DIFF: u8 = 12;
/// Share of the flat colored pixels that may be off.
const MAX_FLAT: f64 = 0.02;
/// Always allowed: zoomed out, strokes are so thin that only a few hundred pixels are flat, and one of
/// them would already be above the share. A seam or a missing piece changes far more.
const FLAT_PIXELS: u64 = 10;

const BLOCK: u32 = 40;

/// Middle of the block with the most wrong flat pixels, or of the image.
fn worst_spot(blocks: &[u32]) -> (usize, usize) {
    let (i, n) = blocks
        .iter()
        .enumerate()
        .max_by_key(|(_, n)| **n)
        .unwrap_or((0, &0));
    if *n == 0 {
        return (SIZE.0 as usize / 2, SIZE.1 as usize / 2);
    }
    let (cols, b) = ((SIZE.0 / BLOCK) as usize, BLOCK as usize);
    (i % cols * b + b / 2, i / cols * b + b / 2)
}

/// Pixels whose 3 x 3 neighborhood has one color, other than the white background.
fn flat_pixels(px: &[u8]) -> Vec<bool> {
    let (w, h) = (SIZE.0 as usize, SIZE.1 as usize);
    let at = |x: usize, y: usize| &px[(y * w + x) * 4..][..3];
    let mut out = vec![false; w * h];
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let c = at(x, y);
            out[y * w + x] = c != [255; 3]
                && (y - 1..=y + 1).all(|v| {
                    (x - 1..=x + 1)
                        .all(|u| at(u, v).iter().zip(c).all(|(a, b)| a.abs_diff(*b) <= 2))
                });
        }
    }
    out
}

pub fn png(path: &Path, rgba: &[u8]) -> anyhow::Result<()> {
    let mut e = png::Encoder::new(BufWriter::new(fs::File::create(path)?), SIZE.0, SIZE.1);
    e.set_color(png::ColorType::Rgba);
    e.write_header()?.write_image_data(rgba)?;
    Ok(())
}

/// Reference, backend and difference side by side, 120 x 150 px around `center` enlarged 8 times.
fn magnify(path: &Path, images: &[&[u8]], center: (usize, usize)) -> anyhow::Result<()> {
    const W: usize = 120;
    const H: usize = 150;
    const S: usize = 8;
    let x0 = center.0.saturating_sub(W / 2).min(SIZE.0 as usize - W);
    let y0 = center.1.saturating_sub(H / 2).min(SIZE.1 as usize - H);
    let mut out = Vec::with_capacity(W * S * images.len() * H * S * 4);
    for y in 0..H * S {
        for img in images {
            for x in 0..W * S {
                let i = ((y0 + y / S) * SIZE.0 as usize + x0 + x / S) * 4;
                out.extend_from_slice(&img[i..i + 4]);
            }
        }
    }
    let file = BufWriter::new(fs::File::create(path)?);
    let mut e = png::Encoder::new(file, (W * S * images.len()) as u32, (H * S) as u32);
    e.set_color(png::ColorType::Rgba);
    e.write_header()?.write_image_data(&out)?;
    Ok(())
}

pub fn check(args: &CheckArgs) -> anyhow::Result<()> {
    fs::create_dir_all(&args.out)?;
    let mut strokes = workload::generate(args.strokes, args.seed, args.alpha);
    if args.taper {
        workload::taper(&mut strokes);
    }
    strokes.iter_mut().for_each(|s| s.curve = args.curves);
    let mut grid = Grid::new(&strokes);
    let mut rs = Vec::new();
    for b in &args.backend {
        let mut r = backend(b)?;
        r.init(SIZE.0, SIZE.1)?;
        rs.push(r);
    }
    let mut md = String::from(
        "| View | Mode | Backend | Mean abs. difference (max 2) | Pixels off by > 32 (max 1 %) | Flat pixels off by > 12 (max 0.02 %) | Result |\n|---|---|---|---|---|---|---|\n",
    );
    let mut ok = true;
    let mut detail = String::from("\nDistribution of the differences:\n\n");
    for &zoom in &args.zoom {
        let label = if zoom < 1.0 {
            format!("1-{}x", 1.0 / zoom)
        } else {
            format!("{zoom}x")
        };
        let cam = Camera {
            center: [WORLD_W / 2.0, WORLD_H / 2.0],
            zoom,
        };
        let mut visible = Vec::new();
        grid.query(&cam.view(SIZE.0, SIZE.1), &mut visible);
        for mode in [Mode::Immediate, Mode::Retained] {
            let mut reference: Vec<u8> = Vec::new();
            let mut flat: Vec<bool> = Vec::new();
            for r in &mut rs {
                r.load(&strokes, mode);
                let frame = Frame {
                    strokes: &strokes,
                    visible: &visible,
                    world_to_px: cam.world_to_px(SIZE.0, SIZE.1),
                    changed_from: None,
                };
                let px = autoreleasepool(|_| {
                    // Twice, so cached state of the second frame is checked too.
                    let mut n = 0;
                    while n < 2 || r.busy() {
                        r.render(&frame)?;
                        r.finish();
                        n += 1;
                    }
                    r.render(&frame)?;
                    r.finish();
                    r.read_pixels()
                })
                .with_context(|| format!("{} at {label}", r.name()))?;
                let file = |kind: &str| {
                    args.out
                        .join(format!("{label}-{}-{}{kind}.png", mode.name(), r.name()))
                };
                png(&file(""), &px)?;
                if reference.is_empty() {
                    anyhow::ensure!(
                        px.iter().any(|&v| v != 255),
                        "{} drew nothing at {label}",
                        r.name()
                    );
                    flat = flat_pixels(&px);
                    reference = px;
                    continue;
                }
                let mut diff = vec![255u8; px.len()];
                let (mut sum, mut outliers, mut darker, mut flat_off) = (0u64, 0u64, 0u64, 0u64);
                let mut hist = [0u64; 256];
                let mut blocks = vec![0u32; (SIZE.0 * SIZE.1 / (BLOCK * BLOCK)) as usize];
                for (i, (((a, b), d), flat)) in reference
                    .chunks_exact(4)
                    .zip(px.chunks_exact(4))
                    .zip(diff.chunks_exact_mut(4))
                    .zip(&flat)
                    .enumerate()
                {
                    let mut worst = 0;
                    for c in 0..3 {
                        let v = a[c].abs_diff(b[c]);
                        sum += u64::from(v);
                        worst = worst.max(v);
                        d[c] = 255 - v;
                    }
                    hist[worst as usize] += 1;
                    if *flat && worst > FLAT_DIFF {
                        flat_off += 1;
                        let (x, y) = (i as u32 % SIZE.0, i as u32 / SIZE.0);
                        blocks[(y / BLOCK * (SIZE.0 / BLOCK) + x / BLOCK) as usize] += 1;
                    }
                    if worst > 32 {
                        outliers += 1;
                        let lum = |p: &[u8]| p[..3].iter().map(|&v| u32::from(v)).sum::<u32>();
                        darker += u64::from(lum(b) < lum(a));
                    }
                }
                png(&file("-diff"), &diff)?;
                magnify(
                    &file("-detail"),
                    &[&reference, &px, &diff],
                    worst_spot(&blocks),
                )?;
                let above = |t: usize| {
                    hist[t + 1..].iter().sum::<u64>() as f64 / (px.len() / 4) as f64 * 100.0
                };
                detail += &format!(
                    "- {label} {} {}: {:.3} % of pixels off by > 8, {:.3} % > 16, {:.3} % > 48, {:.3} % > 64, {:.3} % > 128; {:.0} % of the outliers are darker than the reference\n",
                    mode.name(),
                    r.name(),
                    above(8),
                    above(16),
                    above(48),
                    above(64),
                    above(128),
                    darker as f64 / outliers.max(1) as f64 * 100.0
                );
                let n = (px.len() / 4) as f64;
                let mean = sum as f64 / (n * 3.0);
                let pct = outliers as f64 / n * 100.0;
                let flats = flat.iter().filter(|f| **f).count().max(1);
                let flat_pct = flat_off as f64 / flats as f64 * 100.0;
                let result = if flat_pct > MAX_FLAT && flat_off > FLAT_PIXELS {
                    ok = false;
                    "FAIL, wrong inside strokes"
                } else if mean <= MAX_MEAN && pct <= MAX_OUTLIERS {
                    "pass"
                } else if above(STRUCTURAL) <= MAX_STRUCTURAL {
                    "over the limit, anti-aliasing only"
                } else {
                    ok = false;
                    "FAIL"
                };
                md += &format!(
                    "| {label} | {} | {} vs {} | {mean:.3} | {pct:.3} % | {flat_pct:.4} % ({flat_off} of {flats}) | {} |\n",
                    mode.name(),
                    r.name(),
                    args.backend[0],
                    result
                );
            }
        }
    }
    // The lod backends cannot change strokes after loading.
    let updatable = args
        .backend
        .iter()
        .filter(|b| !b.starts_with("lod") && !args.curves);
    md += "\nRetained state updated by `append` against a fresh load:\n\n";
    for b in updatable {
        // vello's compute stages add up coverage in no fixed order, so repeated frames can round
        // differently.
        let worst = crate::run::append_state_error(b, args.strokes, args.seed)?;
        ok &= worst <= 2;
        md += &format!(
            "- {b}: {}\n",
            match worst {
                0 => "pixel-identical".to_string(),
                1..=2 => format!("identical up to rounding ({worst} of 255)"),
                _ => format!("FAIL, off by up to {worst} of 255"),
            }
        );
    }
    md += &detail;
    fs::write(args.out.join("check.md"), &md)?;
    println!("{md}");
    anyhow::ensure!(ok, "correctness check failed, see {}", args.out.display());
    Ok(())
}

//! Makes the film about Denkink.
//!
//!     promo film [out.mp4]      everything
//!     promo music               only target/music.wav
//!     promo still 12.5 …        pictures at these seconds, target/still-*.png
//!     promo title             the picture above the README, target/title.png
//!     promo sheet FROM TO N     one picture with many small ones, target/sheet.png
//!     promo jumps               whether anything in the single shot is suddenly somewhere else

#[path = "../../app/core/src/body.rs"]
#[allow(dead_code)]
mod body;
mod cards;
mod carol;
mod draw;
mod film;
#[path = "../../app/core/src/font.rs"]
#[allow(dead_code)]
mod font;
mod gpu;
#[path = "../../app/core/src/letters.rs"]
#[allow(dead_code)]
mod letters;
#[path = "../../app/core/src/middle.rs"]
#[allow(dead_code)]
mod middle;
mod music;
#[path = "../../app/core/src/photo.rs"]
#[allow(dead_code)]
mod photo;
mod score;
#[path = "../../app/core/src/shapes.rs"]
#[allow(dead_code)]
mod shapes;
mod sketch;
mod title;
mod world;

use anyhow::Context as _;
use gpu::{ATLAS, Gpu, H, W};
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

// The system draws the emojis.
#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

const FPS: u64 = 60;

fn save_png(path: &Path, rgba: &[u8], w: u32, h: u32) -> anyhow::Result<()> {
    let mut e = png::Encoder::new(std::fs::File::create(path)?, w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()?.write_image_data(rgba)?;
    Ok(())
}

/// Emojis beside each other in one large picture.
fn atlas() -> anyhow::Result<(Vec<u8>, draw::Atlas)> {
    let mut px = vec![0u8; (ATLAS * ATLAS * 4) as usize];
    let mut all = draw::Atlas::new();
    let (mut x, mut y, mut row) = (4u32, 4u32, 0u32);
    let mut put = |name: &str, w: u32, h: u32, rgba: &[u8]| -> anyhow::Result<()> {
        if x + w + 4 > ATLAS {
            (x, y, row) = (4, y + row + 8, 0);
        }
        anyhow::ensure!(y + h + 4 <= ATLAS, "the atlas is full");
        for r in 0..h {
            let from = (r * w * 4) as usize;
            let to = (((y + r) * ATLAS + x) * 4) as usize;
            px[to..to + (w * 4) as usize].copy_from_slice(&rgba[from..from + (w * 4) as usize]);
        }
        let a = ATLAS as f32;
        let uv = [
            x as f32 / a,
            y as f32 / a,
            (x + w) as f32 / a,
            (y + h) as f32 / a,
        ];
        all.insert(name.into(), (uv, [f64::from(w), f64::from(h)]));
        (x, row) = (x + w + 8, row.max(h));
        Ok(())
    };
    for e in ["☀️"] {
        let d = photo::emoji(e).context("an emoji")?;
        put(e, d.width, d.height, &d.rgba)?;
    }
    Ok((px, all))
}

fn picture(gpu: &Gpu, atlas: &draw::Atlas, frame: u64, open: usize) -> anyhow::Result<Vec<u8>> {
    let t = frame as f64 / FPS as f64;
    // The shutter is open for half of each picture's time.
    let moments: Vec<gpu::Moment> = (0..open)
        .map(|k| film::moment(t + k as f64 / open as f64 * 0.5 / FPS as f64, atlas))
        .collect();
    let look = film::look(t, moments[0].back, frame);
    gpu.picture(&moments, &look)
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    let wav = target.join("music.wav");
    if let [what, events, out] = &args[..]
        && what == "carol"
    {
        return music::save(
            &carol::make(&std::fs::read_to_string(events)?)?,
            Path::new(out),
        );
    }
    let what = args.first().map_or("film", String::as_str);
    let start = std::time::Instant::now();
    if matches!(what, "film" | "music") {
        music::save(&music::make(), &wav)?;
        println!("music in {:.1} s", start.elapsed().as_secs_f64());
    }
    if what == "music" {
        return Ok(());
    }
    if what == "jumps" {
        let bad = world::jumps();
        anyhow::ensure!(bad.is_empty(), "{}", bad.join("\n"));
        println!("nothing jumps");
        return Ok(());
    }
    let (px, places) = atlas()?;
    let gpu = Gpu::new(&px)?;
    let number = |i: usize| -> anyhow::Result<f64> {
        Ok(args.get(i).context("a number is missing")?.parse()?)
    };
    match what {
        "still" => {
            for a in &args[1..] {
                let t: f64 = a.parse()?;
                let p = picture(
                    &gpu,
                    &places,
                    (t * FPS as f64).round() as u64,
                    film::moments(t),
                )?;
                save_png(&target.join(format!("still-{a}.png")), &p, W, H)?;
            }
        }
        "title" => {
            let p = gpu.picture(&[title::moment(&places)], &title::LOOK)?;
            // Only the middle of its height is used.
            let row = (W * 4) as usize;
            let from = ((H - title::HIGH) / 2) as usize * row;
            let p = &p[from..from + title::HIGH as usize * row];
            save_png(&target.join("title.png"), p, W, title::HIGH)?;
        }
        "sheet" => {
            let (from, to, n) = (number(1)?, number(2)?, number(3)? as u32);
            let across = 5;
            let (w, h) = (W / 5, H / 5);
            let down = n.div_ceil(across);
            let mut all = vec![0u8; (w * across * h * down * 4) as usize];
            for i in 0..n {
                let t = from + (to - from) * f64::from(i) / f64::from(n);
                let p = picture(&gpu, &places, (t * FPS as f64).round() as u64, 4)?;
                for y in 0..h {
                    for x in 0..w {
                        for c in 0..4 {
                            // The mean of a block.
                            let mut sum = 0u32;
                            for (dx, dy) in [
                                (0, 0),
                                (2, 0),
                                (4, 0),
                                (0, 2),
                                (2, 2),
                                (4, 2),
                                (0, 4),
                                (2, 4),
                                (4, 4),
                            ] {
                                sum += u32::from(
                                    p[(((y * 5 + dy) * W + x * 5 + dx) * 4 + c) as usize],
                                );
                            }
                            let to = (((i / across) * h + y) * w * across + (i % across) * w + x)
                                * 4
                                + c;
                            all[to as usize] = (sum / 9) as u8;
                        }
                    }
                }
            }
            save_png(&target.join("sheet.png"), &all, w * across, h * down)?;
        }
        _ => {
            let out = args
                .get(1)
                .map_or_else(|| target.join("denkink-promo.mp4"), Into::into);
            let n = (score::END * FPS as f64) as u64;
            let mut ffmpeg = Command::new("ffmpeg")
                .args([
                    "-y",
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgba",
                ])
                .args([
                    "-s",
                    &format!("{W}x{H}"),
                    "-r",
                    &FPS.to_string(),
                    "-i",
                    "-",
                    "-i",
                ])
                .arg(&wav)
                .args([
                    "-vf",
                    "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
                ])
                .args([
                    "-c:v",
                    "libx264",
                    "-preset",
                    "medium",
                    "-crf",
                    "17",
                    "-tune",
                    "animation",
                ])
                .args([
                    "-colorspace",
                    "bt709",
                    "-color_primaries",
                    "bt709",
                    "-color_trc",
                    "bt709",
                ])
                .args([
                    "-af",
                    "volume=-1.4dB",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "256k",
                    "-shortest",
                    "-movflags",
                    "+faststart",
                ])
                .arg(&out)
                .stdin(Stdio::piped())
                .spawn()?;
            let mut to = ffmpeg.stdin.take().context("ffmpeg")?;
            for i in 0..n {
                to.write_all(&picture(
                    &gpu,
                    &places,
                    i,
                    film::moments(i as f64 / FPS as f64),
                )?)?;
                if i % 300 == 299 {
                    let left = start.elapsed().as_secs_f64() / i as f64 * (n - i) as f64;
                    println!("{} of {n}, {left:.0} s left", i + 1);
                }
            }
            drop(to);
            anyhow::ensure!(ffmpeg.wait()?.success(), "ffmpeg failed");
            println!(
                "{} in {:.0} s",
                out.display(),
                start.elapsed().as_secs_f64()
            );
        }
    }
    Ok(())
}

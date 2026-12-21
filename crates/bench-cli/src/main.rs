mod check;
mod cold;
mod env;
mod report;
mod run;
mod sys;

use bench_core::{Mode, Renderer, camera::Scenario};
use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(about = "Stroke rendering benchmark: Skia vs vello_gpu")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run the matrix. Every list argument is a dimension.
    Run(RunArgs),
    /// Process start to first finished frame, one process per launch, alternating backends.
    Cold(ColdArgs),
    /// One cold launch; prints one JSON line. Used by `cold`.
    #[command(hide = true)]
    ColdChild(ColdChildArgs),
    /// Render, read back and compare the backends; writes PNGs.
    Check(CheckArgs),
    /// Turn a run folder into Markdown tables.
    Report { dir: PathBuf },
}

#[derive(Args, Clone)]
pub struct RunArgs {
    /// skia, skia-msaa4, vello (= vello_gpu), vello-classic, capsule, null
    #[arg(long, value_delimiter = ',', default_value = "skia,vello,null")]
    pub backend: Vec<String>,
    #[arg(long, value_delimiter = ',', default_value = "static,pan,zoom,zoomed-out,append", value_parser = scenario)]
    pub scenario: Vec<Scenario>,
    #[arg(long, value_delimiter = ',', default_value = "1000,10000,100000")]
    pub strokes: Vec<usize>,
    #[arg(long, value_delimiter = ',', default_value = "immediate,retained", value_parser = mode)]
    pub mode: Vec<Mode>,
    #[arg(long, default_value = "2560x1600", value_parser = size)]
    pub size: (u32, u32),
    #[arg(long, default_value_t = 42)]
    pub seed: u64,
    #[arg(long, default_value_t = 3)]
    pub runs: usize,
    /// Make 25 % of the strokes 50 % transparent.
    #[arg(long)]
    pub alpha: bool,
    /// Time limit for one pass (half a cell) of one backend. A slower cell measures fewer
    /// frames, spread evenly over the camera path. 0 = always all frames.
    #[arg(long, default_value_t = 0.0)]
    pub pass_seconds: f64,
    /// Frames a time-limited pass measures at least when the camera moves (pan, zoom).
    #[arg(long, default_value_t = 20)]
    pub min_frames: usize,
    /// The same for a fixed camera, where all frames cost nearly the same.
    #[arg(long, default_value_t = 5)]
    pub min_frames_fixed: usize,
    /// Idle time between cells.
    #[arg(long, default_value_t = 2.0)]
    pub idle_seconds: f64,
    #[arg(long, default_value = "results")]
    pub out: PathBuf,
    /// Add the results to this existing run folder instead of creating a new one.
    #[arg(long)]
    pub append_to: Option<PathBuf>,
}

#[derive(Args)]
pub struct ColdArgs {
    #[arg(long, value_delimiter = ',', default_value = "skia,vello")]
    pub backend: Vec<String>,
    #[arg(long, default_value_t = 10_000)]
    pub strokes: usize,
    #[arg(long, default_value = "retained", value_parser = mode)]
    pub mode: Mode,
    #[arg(long, default_value_t = 10)]
    pub launches: usize,
    /// Run folder to append `cold.jsonl` to.
    #[arg(long)]
    pub out: PathBuf,
}

#[derive(Args)]
pub struct ColdChildArgs {
    #[arg(long)]
    pub backend: String,
    #[arg(long)]
    pub strokes: usize,
    #[arg(long, value_parser = mode)]
    pub mode: Mode,
}

#[derive(Args)]
pub struct CheckArgs {
    /// The first one is the reference.
    #[arg(long, value_delimiter = ',', default_value = "skia,vello")]
    pub backend: Vec<String>,
    #[arg(long, default_value_t = 1000)]
    pub strokes: usize,
    #[arg(long, default_value_t = 42)]
    pub seed: u64,
    #[arg(long)]
    pub alpha: bool,
    /// Zoom levels to compare, centered on the world.
    #[arg(long, value_delimiter = ',', default_value = "1,16,0.0625")]
    pub zoom: Vec<f64>,
    #[arg(long, default_value = "results/check")]
    pub out: PathBuf,
}

fn scenario(s: &str) -> Result<Scenario, String> {
    Scenario::parse(s).ok_or_else(|| format!("unknown scenario {s}"))
}

fn mode(s: &str) -> Result<Mode, String> {
    [Mode::Immediate, Mode::Retained]
        .into_iter()
        .find(|m| m.name() == s)
        .ok_or_else(|| format!("unknown mode {s}"))
}

fn size(s: &str) -> Result<(u32, u32), String> {
    let (w, h) = s.split_once('x').ok_or("expected WIDTHxHEIGHT")?;
    Ok((w.parse().map_err(|_| "bad width")?, h.parse().map_err(|_| "bad height")?))
}

pub fn backend(name: &str) -> anyhow::Result<Box<dyn Renderer>> {
    Ok(match name {
        "skia" => Box::new(backend_skia::SkiaRenderer::new(false)),
        "skia-msaa4" => Box::new(backend_skia::SkiaRenderer::new(true)),
        "vello" => Box::new(backend_vello::VelloRenderer::new()),
        "vello-classic" => Box::new(backend_vello_classic::ClassicRenderer::new()),
        "capsule" => Box::new(backend_capsule::CapsuleRenderer::new()),
        "null" => Box::new(backend_null::NullRenderer::default()),
        _ => anyhow::bail!("unknown backend {name}"),
    })
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().cmd {
        Cmd::Run(a) => run::run(&a),
        Cmd::Cold(a) => cold::cold(&a),
        Cmd::ColdChild(a) => cold::child(&a),
        Cmd::Check(a) => check::check(&a),
        Cmd::Report { dir } => report::report(&dir),
    }
}

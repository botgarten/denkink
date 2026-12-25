mod check;
mod cold;
mod deep;
mod env;
mod lod;
mod report;
mod run;
mod sys;
mod tiles;

use backend_capsule::{CapsuleRenderer, Keep, LodRenderer, Translucent};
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
    /// Phase 2: continuous camera moves for level of detail, which depends on earlier frames.
    Lod(LodArgs),
    /// Phase 2: the tile cache.
    Tiles(TilesArgs),
    /// Phase 2: compares tiles with direct drawing after every kind of change.
    TilesCheck {
        #[arg(long, default_value = "results/check-tiles")]
        out: PathBuf,
        #[arg(long, default_value_t = 10_000)]
        strokes: usize,
        #[arg(long)]
        alpha: bool,
        /// Strokes with thin ends.
        #[arg(long)]
        taper: bool,
        /// Only the strokes that are added later have thin ends.
        #[arg(long)]
        taper_late: bool,
        /// Memory for the levels in MB. Little of it makes the renderer drop them all the time.
        #[arg(long)]
        limit_mb: Option<usize>,
    },
    /// Phase 2: lasso, drag and drop.
    Select(SelectArgs),
    /// Phase 3: a large document that is as dense as 10,000 strokes on one screen
    Sparse(SparseArgs),
    /// Phase 4: zoom from 1x to 2^100x through 11 groups of strokes.
    Deep(DeepArgs),
    /// Phase 4: compares the same strokes at different depths, and views before and after a change
    /// of coordinates.
    DeepCheck {
        #[arg(long, default_value = "results/check-deep")]
        out: PathBuf,
        #[arg(long, default_value_t = 1_000)]
        strokes: usize,
    },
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
    /// Let the width of every stroke vary along its length.
    #[arg(long)]
    pub taper: bool,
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
pub struct LodArgs {
    #[arg(
        long,
        value_delimiter = ',',
        default_value = "capsule,lod-keep,lod-rebuild"
    )]
    pub backend: Vec<String>,
    #[arg(long, value_delimiter = ',', default_value = "zoomed-out,zoom,zoom-in-deep", value_parser = scenario)]
    pub scenario: Vec<Scenario>,
    #[arg(long, default_value_t = 100_000)]
    pub strokes: usize,
    /// Only the first frames of each path.
    #[arg(long, default_value_t = usize::MAX)]
    pub max_frames: usize,
    #[arg(long, default_value_t = 42)]
    pub seed: u64,
    #[arg(long)]
    pub alpha: bool,
    /// Strokes with thin ends.
    #[arg(long)]
    pub taper: bool,
    #[arg(long, default_value_t = 3)]
    pub runs: usize,
    #[arg(long)]
    pub out: PathBuf,
}

#[derive(Args)]
pub struct TilesArgs {
    #[arg(
        long,
        value_delimiter = ',',
        default_value = "append,pan,pan-jump,zoom,invalidate"
    )]
    pub scenario: Vec<String>,
    #[arg(long, value_delimiter = ',', default_value = "512")]
    pub tile: Vec<u32>,
    #[arg(long, value_delimiter = ',', default_value = "100000")]
    pub strokes: Vec<usize>,
    /// Frames per second to pace at. 0 = as fast as possible.
    #[arg(long, default_value_t = 120.0)]
    pub hz: f64,
    /// Do not tell the system that the paced thread has a deadline in every frame.
    #[arg(long)]
    pub no_deadline: bool,
    /// Time for rendering tiles per frame, in ms.
    #[arg(long, default_value_t = 4.0)]
    pub budget: f64,
    /// The most that tiles may take.
    #[arg(long, default_value_t = 512)]
    pub cache_mb: u64,
    #[arg(long, default_value_t = 42)]
    pub seed: u64,
    #[arg(long)]
    pub alpha: bool,
    /// Strokes with thin ends.
    #[arg(long)]
    pub taper: bool,
    #[arg(long, default_value_t = 3)]
    pub runs: usize,
    /// Also pan with the cache on and off at four stroke counts.
    #[arg(long)]
    pub crossover: bool,
    #[arg(long)]
    pub out: PathBuf,
}

#[derive(Args)]
pub struct SparseArgs {
    /// Screens in each direction, with 10,000 strokes each.
    #[arg(long, default_value_t = 10)]
    pub screens: usize,
    #[arg(long, default_value_t = 3)]
    pub runs: usize,
    #[arg(long)]
    pub out: PathBuf,
}

#[derive(Args)]
pub struct DeepArgs {
    #[arg(long, default_value_t = 100)]
    pub doublings: u32,
    /// Frames per doubling.
    #[arg(long, default_value_t = 60)]
    pub frames: usize,
    #[arg(long, default_value_t = 1)]
    pub runs: usize,
    #[arg(long)]
    pub out: PathBuf,
}

#[derive(Args)]
pub struct SelectArgs {
    #[arg(long, default_value_t = 100_000)]
    pub strokes: usize,
    #[arg(long, default_value_t = 512)]
    pub tile: u32,
    #[arg(long, default_value_t = 3)]
    pub runs: usize,
    #[arg(long)]
    pub out: PathBuf,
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
    #[arg(long)]
    pub taper: bool,
    /// Treat the points as control points of a curve. Only skia and lod-* draw that.
    #[arg(long)]
    pub curves: bool,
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
    Ok((
        w.parse().map_err(|_| "bad width")?,
        h.parse().map_err(|_| "bad height")?,
    ))
}

pub fn backend(name: &str) -> anyhow::Result<Box<dyn Renderer>> {
    Ok(match name {
        "skia" => Box::new(backend_skia::SkiaRenderer::new(false)),
        "skia-msaa4" => Box::new(backend_skia::SkiaRenderer::new(true)),
        "vello" => Box::new(backend_vello::VelloRenderer::new()),
        "vello-classic" => Box::new(backend_vello_classic::ClassicRenderer::new()),
        "capsule" => Box::new(CapsuleRenderer::new()),
        "capsule-depth" => Box::new(CapsuleRenderer::translucent(Translucent::Depth, false)),
        "capsule-depth-all" => Box::new(CapsuleRenderer::translucent(Translucent::Depth, true)),
        "capsule-coverage" => Box::new(CapsuleRenderer::translucent(Translucent::Coverage, false)),
        "capsule-coverage-all" => {
            Box::new(CapsuleRenderer::translucent(Translucent::Coverage, true))
        }
        // Curves with level of detail. `lod-off` draws every zoom 4 levels finer than needed.
        "lod-keep" => Box::new(LodRenderer::new(Keep::Levels, 0)),
        "lod-rebuild" => Box::new(LodRenderer::new(Keep::Nothing, 0)),
        "lod-off" => Box::new(LodRenderer::new(Keep::Nothing, 4)),
        "null" => Box::new(backend_null::NullRenderer::default()),
        _ => anyhow::bail!("unknown backend {name}"),
    })
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    // The phase 1 commands stay as they were measured.
    if matches!(
        cli.cmd,
        Cmd::Tiles(_) | Cmd::Select(_) | Cmd::Sparse(_) | Cmd::Lod(_) | Cmd::Deep(_)
    ) {
        backend_capsule::set_priority(true);
    }
    match cli.cmd {
        Cmd::Run(a) => run::run(&a),
        Cmd::Cold(a) => cold::cold(&a),
        Cmd::ColdChild(a) => cold::child(&a),
        Cmd::Lod(a) => lod::lod(&a),
        Cmd::Tiles(a) => tiles::tiles(&a),
        Cmd::TilesCheck {
            out,
            strokes,
            alpha,
            taper,
            taper_late,
            limit_mb,
        } => tiles::check(&out, strokes, alpha, [taper, taper || taper_late], limit_mb),
        Cmd::Select(a) => tiles::select(&a),
        Cmd::Sparse(a) => tiles::sparse(&a),
        Cmd::Deep(a) => deep::deep(&a),
        Cmd::DeepCheck { out, strokes } => deep::check(&out, strokes),
        Cmd::Check(a) => check::check(&a),
        Cmd::Report { dir } => report::report(&dir),
    }
}

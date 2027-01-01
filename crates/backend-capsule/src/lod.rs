//! Level of detail: strokes are curves, flattened per power of two of the zoom.
//!
//! Level `k` serves zoom factors up to 2^k with a tolerance of 0.25 px at 2^k. Up to level 1 a
//! stroke is flattened as a whole and loses points when zoomed out. Above that it is cut into
//! pieces of 16 control segments, so that only the visible pieces need to exist.
//!
//! The levels share two arenas of points on the GPU: a compact one (8 bytes per point) for the
//! coarse levels, which hold nearly all points, and an exact one (12 bytes) for the fine levels. `Keep::Levels` builds on worker threads and
//! draws the nearest existing level meanwhile. `Keep::Nothing` drops everything at each change of
//! level and builds the visible strokes within the frame.

use crate::areas::{Areas, LIVE_AREA};
use crate::images::{Face, Images};
use crate::kit::Kit;
use crate::tiles::Lines;
use crate::{Growing, coverage_blends, pipeline};
use anyhow::Context as _;
use bench_core::{
    Frame, FrameStats, HALO, HALO_BESIDE, Mode, Part, Renderer, Stroke, cull, curve,
    curve::Tolerance,
};
use std::sync::atomic::{AtomicU32, Ordering};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, VecDeque},
    ops::Range,
    sync::{Arc, Condvar, Mutex, RwLock, mpsc},
    thread::JoinHandle,
    time::{Duration, Instant},
};
use wgpu_target::{Target, trace};

const MIN_LEVEL: i32 = -4;
const MAX_LEVEL: i32 = 12;
const LEVELS: usize = (MAX_LEVEL - MIN_LEVEL + 1) as usize;
/// First level that is built in pieces.
const PIECES_FROM: i32 = 2;
const PIECE: usize = 16;
/// Levels below this one, coarser than 1x, are built when a stroke is added and never dropped, so
/// that every stroke has something to show.
const FINE: i32 = 0;
/// The finest level that may use the compact format.
const COMPACT_TO: i32 = 2;
/// Its coordinates are 16 bit steps from the stroke's origin, this many per pixel at the level's
/// largest zoom.
const STEPS_PER_PX: f32 = 16.0;
/// Steps that a stroke may reach from there.
const REACH: f32 = 32_000.0;
/// Added to the exponent of the steps, which is negative for the largest strokes.
const EXPONENT_BIAS: i32 = 16;
const TOLERANCE_PX: f64 = 0.25;

/// Cameras per frame: the screen, tiles, live stroke and selection.
pub(crate) const CAMERAS: u64 = 512;
const CAMERA_STRIDE: u64 = 256;

/// Segments per instance, see `lod.wgsl`. Longer ones mean fewer instances but more unused room.
const CHUNK: u32 = 32;
/// Longer runs of segments get draw calls of their own, up to what 16 bit indices reach. The GPU
/// is faster with few large instances than with many small ones.
const LONG: u32 = 1024;
const QUADS: u32 = 1 << 14;
/// Instances per buffer, 2 MiB.
const CHUNK_BUFFER: usize = 1 << 18;

const BLOCK: u32 = 1 << 14;
/// Points of a unit at most: what a block holds, without its padding.
const UNIT_POINTS: usize = BLOCK as usize - 8;
/// Blocks per buffer at most, for the 128 MiB that WebGPU guarantees: 4 or 8 bytes per point.
const MAX_PAGE_BLOCKS: [u32; 2] = [2048, 1024];
/// Points plus stroke indices, per arena.
const POINT_BYTES: [usize; 2] = [8, 12];
/// More per point if widths vary.
const WIDTH_BYTES: usize = 2;
/// A third arena, in the exact format, holds only live strokes, each in a page of its own. A piece with this
/// number is in the first page, and one with a higher number in one of those after it.
const LIVE: usize = 2;
/// So many live strokes of others there can be. They have the styles right after those of the drawing.
pub(crate) const GUESTS: usize = 16;
const COMPACT: usize = 0;
const EXACT: usize = 1;
const GHOST: u32 = 1 << 31;
const NONE: u32 = GHOST - 1;
/// Control points per job, about 0.25 ms of work.
const JOB: usize = 25_000;
/// Time for taking over finished jobs in one frame.
const UPLOAD_BUDGET: Duration = Duration::from_micros(800);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    Levels,
    Nothing,
}

/// A stroke in the levels up to 1, a piece of one above.
#[derive(Clone, Copy)]
struct Unit {
    stroke: u32,
    from: u16,
    to: u16,
}

pub(crate) struct Item {
    pub stroke: Stroke,
    /// What is drawn of it, if that is another line: one with gaps.
    gaps: Option<Box<Stroke>>,
    pub origin: [f32; 2],
    pub bbox: [f32; 4],
    /// The number that the renderer gave it last.
    id: AtomicU32,
}

impl Item {
    pub(crate) fn new(stroke: Stroke) -> Self {
        let b = cull::bbox(&stroke);
        Self {
            origin: [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0],
            bbox: b,
            gaps: stroke.is_dashed().then(|| stroke.with_gaps().into()),
            stroke,
            id: AtomicU32::new(u32::MAX),
        }
    }

    /// The line that is drawn.
    pub(crate) fn line(&self) -> &Stroke {
        self.gaps.as_deref().unwrap_or(&self.stroke)
    }

    /// The same at another place or in another size. What is drawn keeps the number of its points.
    pub(crate) fn moved(&self, moves: impl Fn(&mut Stroke)) -> Self {
        let mut s = self.stroke.clone();
        moves(&mut s);
        let mut new = Self::new(s);
        new.gaps.clone_from(&self.gaps);
        new.gaps.iter_mut().for_each(|g| moves(g));
        new
    }

    fn style(&self) -> [u32; 4] {
        let s = &self.stroke;
        let o = self.origin.map(f32::to_bits);
        [s.width.to_bits(), u32::from_le_bytes(s.color), o[0], o[1]]
    }

    fn brief(&self) -> Brief {
        Brief {
            bbox: self.bbox,
            width: self.stroke.width,
            alpha: self.stroke.color[3],
            points: self.line().points.len() as u32,
            image: self.stroke.image().is_some(),
            glow: self.stroke.extra().glow,
            part: match self.stroke.extra().part {
                None => Shows::Line,
                Some(Part::Halo) => Shows::Halo,
                Some(Part::Area(_)) => Shows::Area,
            },
            filled: self.stroke.extra().fill.is_some(),
            pale: {
                let s = &self.stroke;
                // On dark paper, this is the way to its color, too.
                let away = 255 - s.color[..3].iter().min().copied().unwrap_or(0);
                let seen = u32::from(away) * u32::from(s.color[3]) / 255;
                s.image().is_some() || seen < 32 && !matches!(s.extra().part, Some(Part::Area(_)))
            },
        }
    }

    /// The finest level whose steps reach all points of the stroke in the compact format.
    fn compact_up_to(&self) -> i32 {
        let b = &self.bbox;
        let extent = (b[2] - b[0]).max(b[3] - b[1]) / 2.0;
        (REACH / STEPS_PER_PX / extent.max(1e-3)).log2().floor() as i32
    }
}

/// The strokes as the workers see them, and the document they belong to.
type Shared = Arc<RwLock<(u64, Vec<Arc<Item>>)>>;

struct Job {
    epoch: u64,
    level: i32,
    keys: Vec<u32>,
    units: Vec<Unit>,
    compact: bool,
    tapered: bool,
}

/// What stroke drawing looks up for every stroke, side by side in memory.
#[derive(Clone, Copy)]
pub(crate) struct Brief {
    bbox: [f32; 4],
    pub width: f32,
    alpha: u8,
    pub points: u32,
    pub image: bool,
    /// There is light around the line.
    pub glow: bool,
    pub part: Shows,
    /// There is something inside of the line.
    pub filled: bool,
    /// It can look like paper. Tiles note where such a one is, so that the pattern of the paper does
    /// not show there.
    pub pale: bool,
}

impl Brief {
    /// How far it can be seen from the middle of its line, in halves of its width.
    pub fn spread(&self) -> f32 {
        if self.glow || self.part == Shows::Halo {
            HALO
        } else {
            1.0
        }
    }

    /// The level of the lines that light is drawn with.
    pub fn light_level(&self, level: i32) -> i32 {
        let enough = (TOLERANCE_PX / beside(self.width).max(1e-12)).log2().ceil();
        level.min((enough as i32).max(MIN_LEVEL))
    }

    /// Nothing but an area or an image, so there are no lines.
    pub fn is_flat(&self) -> bool {
        self.image || self.part == Shows::Area
    }
}

/// What is shown of a stroke. Copies for other depths have parts of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shows {
    Line,
    Halo,
    Area,
}

struct Built {
    epoch: u64,
    level: i32,
    compact: bool,
    keys: Vec<u32>,
    /// End of each unit in `points`.
    ends: Vec<u32>,
    points: Vec<[f32; 2]>,
    ids: Vec<u32>,
    boxes: Vec<Box<[[f32; 4]]>>,
    /// All points, then all ids, then all widths if they vary, in memory that the GPU can copy from.
    staging: Option<wgpu::Buffer>,
    cpu: Duration,
}

fn line_boxes(points: &[[f32; 2]], origin: [f32; 2], radius: f32) -> Box<[[f32; 4]]> {
    let n = BOXED as usize;
    (0..points.len() - 1)
        .step_by(n)
        .map(|i| {
            // The last line ends at the first point of the next box.
            let b = bounds(&points[i..(i + n + 1).min(points.len())], radius);
            [0, 1, 2, 3].map(|k| b[k] + origin[k % 2])
        })
        .collect()
}

/// Two unorm16 per word, the first one in the lower half.
fn pack_widths(w: &[f64]) -> Vec<u32> {
    let unorm = |v: &f64| (v * 65535.0).round() as u32;
    w.chunks(2)
        .map(|c| unorm(&c[0]) | c.get(1).map_or(0, unorm) << 16)
        .collect()
}

/// How far beside the real one a line may be that light is drawn with.
fn beside(width: f32) -> f64 {
    f64::from(width) / 2.0 * f64::from(HALO) * HALO_BESIDE
}

fn build(device: &wgpu::Device, job: Job, items: &[Arc<Item>]) -> Built {
    let t = Instant::now();
    let tol = TOLERANCE_PX / f64::from(job.level).exp2();
    let mut b = Built {
        epoch: job.epoch,
        level: job.level,
        ends: Vec::with_capacity(job.units.len()),
        points: Vec::new(),
        ids: Vec::new(),
        boxes: Vec::new(),
        staging: None,
        cpu: Duration::ZERO,
        keys: job.keys,
        compact: job.compact,
    };
    let mut widths: Vec<f64> = Vec::new();
    for (u, item) in job.units.iter().zip(items) {
        let s = item.line();
        let o = item.origin.map(f64::from);
        let local = |p: [f64; 2]| [(p[0] - o[0]) as f32, (p[1] - o[1]) as f32];
        if job.level < PIECES_FROM {
            let first = b.points.len();
            // The light of what was drawn far above can be a million times as wide as the view.
            let soft = s.extra().part == Some(Part::Halo);
            let mut tol = if soft { tol.max(beside(s.width)) } else { tol };
            loop {
                let mut emit = |p, w| {
                    b.points.push(local(p));
                    widths.push(w);
                };
                match soft {
                    true => curve::flatten_large(s, tol, &mut emit),
                    false => curve::flatten(s, tol, &mut emit),
                }
                // Only strokes of many thousand points are longer than a block. They get coarser.
                if b.points.len() - first <= UNIT_POINTS {
                    break;
                }
                b.points.truncate(first);
                widths.truncate(first);
                tol *= 2.0;
            }
            if boxed(job.level) {
                let first = b.ids.len();
                b.boxes.push(line_boxes(
                    &b.points[first..],
                    item.origin,
                    s.width / 2.0 * s.spread(),
                ));
            }
            b.ids.resize(b.points.len(), u.stroke);
        } else {
            let (from, to) = (u.from as usize, u.to as usize);
            let first = b.points.len();
            let mut tol = tol;
            loop {
                let [before, after] = curve::neighbours(s, from, to, tol);
                if let Some(p) = before {
                    b.points.push(local(p));
                    widths.push(0.0);
                    b.ids.push(u.stroke | GHOST);
                }
                curve::flatten_part(s, from, to, Tolerance::cut(tol), |p, w| {
                    b.points.push(local(p));
                    widths.push(w);
                });
                b.ids.resize(b.points.len(), u.stroke);
                if let Some(p) = after {
                    b.points.push(local(p));
                    widths.push(0.0);
                    b.ids.push(u.stroke | GHOST);
                }
                // A piece seen thousands of times larger than it was drawn: it gets coarser,
                // here alone, rather than not fitting a block.
                if b.points.len() - first <= UNIT_POINTS {
                    break;
                }
                b.points.truncate(first);
                widths.truncate(first);
                b.ids.truncate(first);
                tol *= 2.0;
            }
        }
        b.ends.push(b.ids.len() as u32);
    }
    let mut compact: Vec<u32> = Vec::new();
    if job.compact {
        compact.reserve_exact(b.points.len());
        let mut first = 0;
        for (&end, item) in b.ends.iter().zip(items) {
            // A stroke too large for this level's steps has larger ones.
            let exponent = b.level.min(item.compact_up_to()).max(-EXPONENT_BIAS);
            let scale = (exponent as f32).exp2() * STEPS_PER_PX;
            let pack = |v: f32| (v * scale + 32768.5) as u32;
            let unit = first..end as usize;
            compact.extend(
                b.points[unit.clone()]
                    .iter()
                    .map(|p| pack(p[0]) | pack(p[1]) << 16),
            );
            let tag = ((exponent + EXPONENT_BIAS) as u32) << 26;
            b.ids[unit].iter_mut().for_each(|i| *i |= tag);
            first = end as usize;
        }
    }
    let points: &[u8] = if job.compact {
        bytemuck::cast_slice(&compact)
    } else {
        bytemuck::cast_slice(&b.points)
    };
    if !points.is_empty() {
        let ids: &[u8] = bytemuck::cast_slice(&b.ids);
        let widths = if job.tapered {
            pack_widths(&widths)
        } else {
            Vec::new()
        };
        let widths: &[u8] = bytemuck::cast_slice(&widths);
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("staging"),
            size: (points.len() + ids.len() + widths.len()) as u64,
            usage: wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: true,
        });
        {
            let mut to = staging.slice(..).get_mapped_range_mut().expect("mapped");
            to.slice(..points.len()).copy_from_slice(points);
            let rest = points.len() + ids.len();
            to.slice(points.len()..rest).copy_from_slice(ids);
            to.slice(rest..).copy_from_slice(widths);
        }
        staging.unmap();
        b.staging = Some(staging);
    }
    (b.points, b.ids) = (Vec::new(), Vec::new());
    b.cpu = t.elapsed();
    b
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    stop: bool,
}

struct Workers {
    queue: Arc<(Mutex<Queue>, Condvar)>,
    results: mpsc::Receiver<Built>,
    threads: Vec<JoinHandle<()>>,
}

impl Workers {
    fn new(n: usize, shared: &Shared, device: &wgpu::Device) -> Self {
        let queue = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let (tx, results) = mpsc::channel();
        let threads = (0..n)
            .map(|_| {
                let (queue, tx, shared) = (queue.clone(), tx.clone(), shared.clone());
                let device = device.clone();
                std::thread::spawn(move || {
                    crate::set_priority(false);
                    loop {
                        let (lock, ready) = &*queue;
                        let mut q = lock.lock().expect("queue");
                        let job = loop {
                            if q.stop {
                                return;
                            }
                            if let Some(j) = q.jobs.pop_front() {
                                break j;
                            }
                            q = ready.wait(q).expect("queue");
                        };
                        drop(q);
                        let items = {
                            let s = shared.read().expect("items");
                            if s.0 == job.epoch {
                                job.units
                                    .iter()
                                    .map(|u| s.1[u.stroke as usize].clone())
                                    .collect()
                            } else {
                                // Of a document that is no longer open: gives an empty result.
                                Vec::new()
                            }
                        };
                        if tx.send(build(&device, job, &items)).is_err() {
                            return;
                        }
                    }
                })
            })
            .collect();
        Self {
            queue,
            results,
            threads,
        }
    }
}

impl Drop for Workers {
    fn drop(&mut self) {
        self.queue.0.lock().expect("queue").stop = true;
        self.queue.1.notify_all();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

const BOXED: u32 = 16;

/// Finer levels are cut into pieces, and coarser ones have few lines per stroke.
pub(crate) fn boxed(level: i32) -> bool {
    (FINE..PIECES_FROM).contains(&level)
}

/// Where a unit lies in the arena. `end` = 0: not built.
#[derive(Clone, Copy, Default)]
struct Slot {
    start: u32,
    end: u32,
    requested: bool,
}

/// Points to draw.
#[derive(Clone, Copy)]
pub(crate) struct Piece {
    arena: usize,
    start: u32,
    end: u32,
}

/// How strokes are drawn that need the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// In draw order.
    Opaque,
    /// They do not overlap each other.
    Translucent,
    /// Only the light around them. They do not overlap each other either.
    Halo,
    /// Not lines, but the image of this one.
    Image(u32),
    /// What is inside of this one.
    Area(u32),
    /// Only notes where lines are, in the alpha of the target. After everything else: until then,
    /// alpha has to be 0.
    Ink,
    /// The same for an image.
    InkImage(u32),
}

impl Kind {
    fn of(alpha: u8) -> Self {
        if alpha < 255 {
            Self::Translucent
        } else {
            Self::Opaque
        }
    }
}

pub(crate) struct Group {
    kind: Kind,
    pieces: Vec<Piece>,
}

/// Strokes in draw order, with as few changes between them as possible. A batch draws areas first, then
/// light, opaque strokes and translucent ones, each kind at once. That is right as long as what is moved
/// ahead or behind like this does not overlap anything that it passes.
#[derive(Default)]
struct Batch {
    groups: Vec<Group>,
    areas: Vec<u32>,
    halos: Vec<Piece>,
    opaque: Vec<Piece>,
    above: Vec<Piece>,
    /// Boxes of the translucent ones, and of all if there are not too many.
    seen: Vec<[f32; 4]>,
    all: Vec<[f32; 4]>,
}

impl Batch {
    const MOST: usize = 64;

    /// Before a stroke with this box is added. `below`: a part of it goes below the rest.
    fn make_room(&mut self, b: [f32; 4], translucent: bool, below: bool) {
        let hit = |c: &[f32; 4]| b[0] < c[2] && b[2] > c[0] && b[1] < c[3] && b[3] > c[1];
        if self.seen.len() == Self::MOST
            || self.seen.iter().any(hit)
            || below && (self.all.len() > Self::MOST || self.all.iter().any(hit))
        {
            self.end();
        }
        if translucent {
            self.seen.push(b);
        }
        // One more than fits says that there are too many.
        if self.all.len() <= Self::MOST {
            self.all.push(b);
        }
    }

    fn end(&mut self) {
        for i in self.areas.drain(..) {
            self.groups.push(Group {
                kind: Kind::Area(i),
                pieces: Vec::new(),
            });
        }
        for (kind, pieces) in [
            (Kind::Halo, &mut self.halos),
            (Kind::Opaque, &mut self.opaque),
            (Kind::Translucent, &mut self.above),
        ] {
            if !pieces.is_empty() {
                let pieces = std::mem::take(pieces);
                self.groups.push(Group { kind, pieces });
            }
        }
        self.seen.clear();
        self.all.clear();
    }
}

impl Group {
    pub(crate) fn segments(&self) -> u64 {
        self.pieces
            .iter()
            .map(|p| u64::from(p.end - p.start - 1))
            .sum::<u64>()
            * if self.kind == Kind::Opaque { 1 } else { 2 }
    }
}

/// What a draw shows: `linear` is the zoom times an optional rotation and scale (column-major).
pub(crate) struct LodCamera {
    pub center: [f64; 2],
    pub linear: [f64; 4],
    pub size: [f64; 2],
    pub paper: Paper,
}

/// What becomes of colors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Paper {
    #[default]
    White,
    Dark,
}

impl Paper {
    /// Its color, as in theme.wgsl, with alpha 0: see `TileRenderer::paint`.
    pub(crate) fn color(self) -> wgpu::Color {
        let [r, g, b] = match self {
            Self::White => [1.0; 3],
            Self::Dark => [0.0667, 0.0745, 0.11],
        };
        wgpu::Color { r, g, b, a: 0.0 }
    }
}

/// The level whose tolerance is 0.25 px at this zoom or finer.
pub(crate) fn level_for(zoom: f64) -> i32 {
    ((zoom.log2() - 1e-9).ceil() as i32).clamp(MIN_LEVEL, MAX_LEVEL)
}

#[derive(Default)]
struct Level {
    slots: Vec<Slot>,
    /// Boxes around every `BOXED` lines of a unit, only for the levels in `boxed`. A tile then
    /// leaves out the parts of long strokes that lie outside of it.
    boxes: Vec<Box<[[f32; 4]]>>,
    /// Free part of the last block.
    free: Range<u32>,
}

pub(crate) struct Gpu {
    pub target: Target,
    /// For constant and for variable width.
    layouts: [wgpu::BindGroupLayout; 2],
    tapered: bool,
    camera: wgpu::Buffer,
    images: Images,
    areas: Areas,
    /// Two triangles for each group of four vertices.
    quads: wgpu::Buffer,
    chunks: RefCell<Chunks>,
    styles: Growing,
    /// The id that ends a run of points.
    none: wgpu::Buffer,
    arenas: [Arena; 3],
}

/// Instances of all draw calls recorded since the last submit.
#[derive(Default)]
struct Chunks {
    data: Vec<[u32; 2]>,
    buffers: Vec<wgpu::Buffer>,
}

struct Arena {
    /// Opaque, mask, cover, and the last two for light; for constant and for variable width.
    pipelines: [[wgpu::RenderPipeline; 5]; 2],
    /// Buffers of `page_blocks` blocks each.
    pages: Vec<ArenaPage>,
    page_blocks: u32,
    free: Vec<u32>,
    blocks: Vec<Block>,
}

struct Block {
    level: i32,
    /// Units in here. Some may have been replaced since.
    keys: Vec<u32>,
    /// Last frame that drew something of it.
    used: Cell<u64>,
}

struct ArenaPage {
    points: Growing,
    ids: Growing,
    widths: Growing,
    bind: wgpu::BindGroup,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Metrics {
    segments: u64,
    pub(crate) uploaded: u64,
    build_cpu: Duration,
    update: Duration,
    fallback: u32,
    draws: u32,
}

pub struct LodRenderer {
    keep: Keep,
    /// Added to the level that the zoom asks for. Positive values are finer than needed.
    bias: i32,
    pub(crate) gpu: Option<Gpu>,
    /// Shared with other renderers.
    pub(crate) kit: Kit,
    pub(crate) items: Vec<Arc<Item>>,
    pub(crate) briefs: Vec<Brief>,
    /// What the GPU has for each stroke. Lying next to each other, they are read much faster.
    styles: Vec<[u32; 4]>,
    shared: Shared,
    /// Strokes on their way to the levels below `FINE`.
    coarse_pending: usize,
    uploads: Option<wgpu::CommandEncoder>,
    /// Counts frames, for finding the blocks that were not used for the longest time.
    clock: u64,
    /// Finest level whose points all fit the compact format.
    compact_to: i32,
    /// First piece of each stroke, plus the end.
    piece_start: Vec<u32>,
    pieces: Vec<Unit>,
    piece_boxes: Vec<[f32; 4]>,
    levels: [Level; LEVELS],
    /// Limit for both arenas together.
    pub(crate) limit: usize,
    epoch: u64,
    pub(crate) target_level: i32,
    workers: Option<Workers>,
    in_flight: usize,
    ready: VecDeque<Built>,
    pub(crate) metrics: Metrics,
    /// The own one, and then those of others.
    live: [Live; GUESTS + 1],
}

/// The live stroke on the GPU.
#[derive(Default)]
struct Live {
    id: u32,
    cut: f64,
    /// Control points in the last call.
    points: usize,
    /// Vertices before each control segment.
    starts: Vec<u32>,
    /// Width factor of each vertex.
    widths: Vec<f64>,
}

impl LodRenderer {
    pub(crate) fn init_on(&mut self, target: Target) -> anyhow::Result<()> {
        let d = &target.device;
        let kit = &self.kit;
        let (layouts, pipelines) = kit.once("lod", target.texture.format(), || {
            let shader = d.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("lod"),
                source: wgpu::ShaderSource::Wgsl(
                    concat!(
                        include_str!("capsule.wgsl"),
                        include_str!("taper.wgsl"),
                        include_str!("theme.wgsl"),
                        include_str!("lod.wgsl"),
                        include_str!("lod_taper.wgsl")
                    )
                    .into(),
                ),
            });
            let layouts = [3, 4].map(|n| crate::bind_group_layout(d, n, true));
            let format = target.texture.format();
            let (mask, cover) = coverage_blends();
            let over = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
            use wgpu::ColorWrites as W;
            let pipelines = ["vs_lod_compact", "vs_lod", "vs_lod"].map(|vs| {
                [0, 1].map(|taper| {
                    let names = [
                        ["fs", "fs_mask", "fs_cover", "fs_halo_mask", "fs_cover"],
                        [
                            "fs_taper",
                            "fs_taper_mask",
                            "fs_taper_cover",
                            "fs_halo_taper_mask",
                            "fs_taper_cover",
                        ],
                    ];
                    let end = ["", "_taper"][taper];
                    let line = format!("{vs}{end}");
                    let halo = format!("{vs}_halo{end}");
                    [
                        (over, W::COLOR, &line),
                        (mask, W::ALPHA, &line),
                        (cover, W::ALL, &line),
                        (mask, W::ALPHA, &halo),
                        (cover, W::ALL, &halo),
                    ]
                    .into_iter()
                    .zip(names[taper])
                    .map(|((blend, write, vs), fs)| {
                        let layout = &layouts[taper];
                        pipeline(d, &shader, layout, format, vs, fs, blend, write, None)
                    })
                    .collect::<Vec<_>>()
                    .try_into()
                    .expect("five pipelines")
                })
            });
            (layouts, pipelines)
        });
        let camera = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera"),
            size: CAMERAS * CAMERA_STRIDE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let quads = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("quads"),
            size: u64::from(QUADS) * 12,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let indices: Vec<u16> = (0..QUADS)
            .flat_map(|q| [0, 1, 2, 2, 1, 3].map(|c| (q * 4 + c) as u16))
            .collect();
        target
            .queue
            .write_buffer(&quads, 0, bytemuck::cast_slice(&indices));
        let styles = Growing::new(d, "styles");
        let none = Growing::new(d, "none");
        none.write_first(&target, bytemuck::bytes_of(&NONE));
        let none = none.buffer;
        let arenas = pipelines.map(|pipelines| Arena {
            pipelines,
            pages: Vec::new(),
            page_blocks: 64,
            free: Vec::new(),
            blocks: Vec::new(),
        });
        let images = Images::new(&target, &camera, kit);
        let areas = Areas::new(&target, &camera, kit);
        let mut gpu = Gpu {
            target,
            layouts,
            tapered: false,
            camera,
            images,
            areas,
            quads,
            chunks: Default::default(),
            styles,
            none,
            arenas,
        };
        gpu.add_page(LIVE);
        self.gpu = Some(gpu);
        Ok(())
    }

    pub fn new(keep: Keep, bias: i32) -> Self {
        Self {
            keep,
            bias,
            gpu: None,
            kit: Kit::default(),
            items: Vec::new(),
            briefs: Vec::new(),
            styles: Vec::new(),
            shared: Default::default(),
            coarse_pending: 0,
            uploads: None,
            clock: 1,
            compact_to: 0,
            piece_start: Vec::new(),
            pieces: Vec::new(),
            piece_boxes: Vec::new(),
            levels: Default::default(),
            limit: 0,
            epoch: 0,
            target_level: FINE,
            workers: None,
            in_flight: 0,
            ready: VecDeque::new(),
            metrics: Metrics::default(),
            live: Default::default(),
        }
    }

    fn arena(&self, level: i32) -> usize {
        if level <= self.compact_to {
            COMPACT
        } else {
            EXACT
        }
    }

    /// Cuts the newest stroke into pieces.
    fn add_pieces(&mut self, i: u32) {
        let s = self.items[i as usize].line();
        let last = s.points.len() - 1;
        for from in (0..last).step_by(PIECE) {
            let to = (from + PIECE).min(last);
            self.pieces.push(Unit {
                stroke: i,
                from: from as u16,
                to: to as u16,
            });
            self.piece_boxes.push(piece_box(s, from, to));
        }
        self.piece_start.push(self.pieces.len() as u32);
    }

    /// Adds a stroke on top of all others. Its levels are built when they are needed.
    pub(crate) fn add(&mut self, stroke: Stroke) -> anyhow::Result<u32> {
        Ok(self.add_all(vec![stroke])?.start)
    }

    /// Switches the levels that are too fine for these strokes to the exact format. They are built
    /// again when something needs them. Coarse levels stay and give such strokes larger steps.
    fn make_room_for<'a>(&mut self, items: impl Iterator<Item = &'a Item>) {
        let fits = items.map(Item::compact_up_to).min().unwrap_or(COMPACT_TO);
        for level in (fits + 1).max(FINE)..=self.compact_to {
            self.drop_level(level);
            self.levels[Self::slots(level)].free = 0..0;
        }
        self.compact_to = self.compact_to.min(fits.max(FINE - 1));
    }

    fn write_style(&mut self, i: u32, style: [u32; 4]) {
        self.write_styles(i, &[style]);
    }

    fn write_styles(&mut self, first: u32, styles: &[[u32; 4]]) {
        let g = self.gpu.as_mut().expect("init");
        if g.styles.write(
            &g.target,
            u64::from(first) * 16,
            bytemuck::cast_slice(styles),
        ) {
            g.rebind();
        }
    }

    /// Adds strokes on top. Every upload costs several µs, so there is only one for all of them.
    pub(crate) fn add_all(&mut self, strokes: Vec<Stroke>) -> anyhow::Result<std::ops::Range<u32>> {
        self.allow_widths(strokes.iter().any(|s| !s.pressure.is_empty()));
        Ok(self.add_items(in_parallel(strokes, |s| Arc::new(Item::new(s)))))
    }

    /// Takes the image, and what is inside of it, from a stroke that is never shown again. True if nobody else has this stroke,
    /// so that nobody can bring it back.
    pub(crate) fn drop_image(&mut self, id: u32) -> bool {
        let item = &mut self.items[id as usize];
        // One here, and one for the workers.
        if Arc::strong_count(item) > 2 {
            return false;
        }
        let mut plain = item.stroke.clone();
        plain.set_extra(|e| (e.image, e.fill, e.part) = (None, None, None));
        // Its points stay, because jobs may still ask for them.
        let plain = Arc::new(Item::new(plain));
        *item = plain.clone();
        self.shared.write().expect("items").1[id as usize] = plain;
        let g = self.gpu.as_mut().expect("init");
        g.images.remove(id);
        g.areas.remove(id);
        true
    }

    /// Like `add_all`, for strokes that are shared with whoever drew them.
    pub(crate) fn add_drawn(
        &mut self,
        items: Vec<Arc<Item>>,
    ) -> anyhow::Result<std::ops::Range<u32>> {
        self.allow_widths(items.iter().any(|i| !i.stroke.pressure.is_empty()));
        Ok(self.add_items(items))
    }

    /// The number of a stroke that was here before and is still ready to be drawn.
    pub(crate) fn number_of(&self, item: &Arc<Item>) -> Option<u32> {
        let id = item.id.load(Ordering::Relaxed);
        let there = self.items.get(id as usize)?;
        Arc::ptr_eq(there, item).then_some(id)
    }

    /// Like `add_all`. The strokes may only have a varying width if there was one before.
    pub(crate) fn add_items(&mut self, items: Vec<Arc<Item>>) -> std::ops::Range<u32> {
        let first = self.items.len() as u32;
        self.make_room_for(items.iter().map(|i| &**i));
        let styles: Vec<_> = items.iter().map(|i| i.style()).collect();
        self.write_styles(first, &styles);
        self.styles.extend(styles);
        let g = self.gpu.as_mut().expect("init");
        for (id, item) in (first..).zip(&items) {
            g.images.add(&g.target, id, item);
            g.areas.add(&g.target, id, item);
        }
        {
            let mut shared = self.shared.write().expect("items");
            for (id, item) in (first..).zip(items) {
                item.id.store(id, Ordering::Relaxed);
                self.briefs.push(item.brief());
                self.items.push(item.clone());
                shared.1.push(item);
            }
        }
        for i in first..self.items.len() as u32 {
            self.add_pieces(i);
        }
        for k in MIN_LEVEL..=MAX_LEVEL {
            let n = if k < PIECES_FROM {
                self.items.len()
            } else {
                self.pieces.len()
            };
            self.levels[Self::slots(k)].slots.resize(n, Slot::default());
            if boxed(k) {
                self.levels[Self::slots(k)].boxes.resize(n, Box::default());
            }
        }
        let new = first..self.items.len() as u32;
        self.request_coarse(&new.clone().collect::<Vec<_>>());
        new
    }

    fn load_as(&mut self, strokes: &[Stroke], tapered: bool) {
        self.cancel();
        self.epoch += 1;
        self.ready.clear();
        self.levels = Default::default();
        self.items = strokes
            .iter()
            .map(|s| Arc::new(Item::new(s.clone())))
            .collect();
        for (id, item) in (0..).zip(&self.items) {
            item.id.store(id, Ordering::Relaxed);
        }
        self.briefs = self.items.iter().map(|i| i.brief()).collect();
        *self.shared.write().expect("items") = (self.epoch, self.items.clone());
        self.coarse_pending = 0;
        self.piece_start.clear();
        self.piece_start.push(0);
        self.pieces.clear();
        self.piece_boxes.clear();
        for i in 0..strokes.len() {
            self.add_pieces(i as u32);
        }
        self.items.reserve(self.items.len() / 8 + 4096);
        self.pieces.reserve(self.pieces.len() / 8 + 4096);
        self.piece_boxes.reserve(self.pieces.len() / 8 + 4096);
        self.piece_start.reserve(self.items.len() / 8 + 4096);
        for k in MIN_LEVEL..=MAX_LEVEL {
            let n = if k < PIECES_FROM {
                strokes.len()
            } else {
                self.pieces.len()
            };
            // Room for new strokes, so that adding one does not copy these lists within a frame.
            let slots = &mut self.levels[Self::slots(k)].slots;
            slots.reserve_exact(n + n / 8 + 4096);
            slots.resize(n, Slot::default());
            if boxed(k) {
                let boxes = &mut self.levels[Self::slots(k)].boxes;
                boxes.clear();
                boxes.reserve_exact(n + n / 8 + 4096);
                boxes.resize(n, Box::default());
            }
        }
        let styles: Vec<[u32; 4]> = self.items.iter().map(|i| i.style()).collect();
        let fits = self.items.iter().map(|i| i.compact_up_to()).min();
        self.compact_to = fits.unwrap_or(COMPACT_TO).clamp(FINE - 1, COMPACT_TO);
        let control: usize = strokes.iter().map(|s| s.points.len()).sum();
        // What the control points themselves take: position, and a width if it varies.
        let own = 8 + if tapered { WIDTH_BYTES } else { 0 };
        self.limit = (control * own * 2).max(16 << 20);
        let g = self.gpu.as_mut().expect("init");
        g.tapered = tapered;
        g.images.clear();
        g.areas.clear();
        for (id, item) in (0..).zip(&self.items) {
            g.images.add(&g.target, id, item);
            g.areas.add(&g.target, id, item);
        }
        for a in &mut g.arenas[..LIVE] {
            a.pages.clear();
            a.free.clear();
            a.blocks.clear();
        }
        // One buffer for everything, as far as possible: switching between buffers costs a draw
        // call each time. Strokes that are added later need some more.
        for (i, share) in [(COMPACT, 1), (EXACT, 4)] {
            let blocks = self.limit * 5 / 4 / share / (BLOCK as usize * g.point_bytes(i));
            g.arenas[i].page_blocks = (blocks as u32).clamp(16, MAX_PAGE_BLOCKS[i]);
        }
        g.styles.reserve(
            &g.target,
            (styles.len() + styles.len() / 8 + 4096) as u64 * 16,
        );
        g.styles.write(&g.target, 0, bytemuck::cast_slice(&styles));
        g.rebind();
        self.styles = styles;
        self.target_level = FINE;
        self.uploads = None;
        if self.keep == Keep::Levels && !strokes.is_empty() {
            let all: Vec<u32> = (0..strokes.len() as u32).collect();
            for k in MIN_LEVEL..FINE {
                let slots = &mut self.levels[Self::slots(k)].slots;
                slots.iter_mut().for_each(|s| s.requested = true);
                self.build_now(k, &all);
            }
            // The next blocks lie in a buffer that exists already.
            let g = self.gpu.as_mut().expect("init");
            for a in [COMPACT, EXACT] {
                let used = g.arenas[a]
                    .blocks
                    .len()
                    .div_ceil(g.arenas[a].page_blocks as usize);
                while g.arenas[a].pages.len() < used.max(1) {
                    g.add_page(a);
                }
            }
            let uploads = self.take_uploads();
            self.gpu
                .as_ref()
                .expect("init")
                .target
                .queue
                .submit(uploads);
        }
    }

    /// The first stroke of variable width in a document changes how all points are stored. That
    /// takes as long as an import, but happens only once.
    fn allow_widths(&mut self, vary: bool) {
        let tapered = &mut self.gpu.as_mut().expect("init").tapered;
        if vary && !*tapered {
            *tapered = true;
            let strokes: Vec<Stroke> = self.items.iter().map(|i| i.stroke.clone()).collect();
            let old = self.gpu.as_ref().expect("init").styles.buffer.clone();
            self.load_as(&strokes, true);
            // What is live has its style behind all these, and does not come again on its own.
            let g = self.gpu.as_ref().expect("init");
            let (new, at) = (&g.styles.buffer, strokes.len() as u64 * 16);
            if new.size() > old.size() && old.size() > at {
                let mut e = g.target.device.create_command_encoder(&Default::default());
                e.copy_buffer_to_buffer(&old, at, new, at, Some(old.size() - at));
                g.target.queue.submit([e.finish()]);
            }
        }
    }

    /// Has the workers build the levels that every stroke always has, coarsest first.
    fn request_coarse(&mut self, ids: &[u32]) {
        if self.keep == Keep::Nothing {
            return;
        }
        for k in MIN_LEVEL..FINE {
            let slots = &mut self.levels[Self::slots(k)].slots;
            ids.iter().for_each(|&i| slots[i as usize].requested = true);
            self.coarse_pending += ids.len();
            self.request(k, ids);
        }
    }

    /// Lines of a stroke at a level that is there. For levels in pieces, only those near `view`.
    pub(crate) fn lines(&self, level: i32, stroke: u32, view: &[f64; 4]) -> u32 {
        let slots = &self.levels[Self::slots(level)].slots;
        let n = |k: u32| slots[k as usize].end - slots[k as usize].start;
        if level < PIECES_FROM {
            return n(stroke);
        }
        (self.piece_start[stroke as usize]..self.piece_start[stroke as usize + 1])
            .filter(|&p| overlaps(&self.piece_boxes[p as usize], view))
            .map(n)
            .sum()
    }

    /// Roughly how many lines of a stroke are in `view`, also at levels where a stroke is not cut into pieces.
    pub(crate) fn lines_near(&self, level: i32, stroke: u32, view: &[f64; 4]) -> f64 {
        let all = f64::from(self.lines(level, stroke, view));
        if level >= PIECES_FROM {
            return all;
        }
        let pieces = self.piece_start[stroke as usize]..self.piece_start[stroke as usize + 1];
        let pieces = &self.piece_boxes[pieces.start as usize..pieces.end as usize];
        let near = pieces.iter().filter(|b| overlaps(b, view)).count();
        all * near as f64 / pieces.len().max(1) as f64
    }

    /// What a stroke covers of `view` at most: the boxes of its pieces in there.
    pub(crate) fn covers(&self, stroke: u32, view: &[f64; 4]) -> f64 {
        let side = |b: &[f32; 4], i: usize| {
            (f64::from(b[i + 2]).min(view[i + 2]) - f64::from(b[i]).max(view[i])).max(0.0)
        };
        let pieces = self.piece_start[stroke as usize]..self.piece_start[stroke as usize + 1];
        let all: f64 = self.piece_boxes[pieces.start as usize..pieces.end as usize]
            .iter()
            .map(|b| side(b, 0) * side(b, 1))
            .sum();
        all.min((view[2] - view[0]) * (view[3] - view[1]))
    }

    /// Whether all strokes have this level, without looking at each one.
    pub(crate) fn has_all(&self, level: i32) -> bool {
        self.keep == Keep::Levels && level < FINE && self.coarse_pending == 0
    }

    /// Drops everything the workers are asked for. True once no result can arrive that belongs to
    /// older points. With `wait` that is always the case.
    pub(crate) fn quiet(&mut self, wait: bool) -> bool {
        self.cancel();
        while wait && self.in_flight > 0 {
            self.wait_one();
        }
        if self.in_flight == 0 {
            while let Some(mut b) = self.ready.pop_front() {
                self.store_ready(&mut b);
            }
        }
        self.in_flight == 0
    }

    /// Replaces the points of strokes, keeping their number, and forgets their old levels. The
    /// arena space is only freed together with the level.
    /// `quiet` must be true before the first ones, and `replaced` follows after the last ones.
    pub(crate) fn replace(&mut self, changed: Vec<(u32, Item)>) {
        self.make_room_for(changed.iter().map(|c| &c.1));
        for (i, item) in changed {
            let pieces = self.piece_start[i as usize]..self.piece_start[i as usize + 1];
            for p in pieces.clone() {
                let u = self.pieces[p as usize];
                self.piece_boxes[p as usize] =
                    piece_box(item.line(), u.from as usize, u.to as usize);
            }
            let g = self.gpu.as_mut().expect("init");
            g.images.add(&g.target, i, &item);
            g.areas.add(&g.target, i, &item);
            let item = Arc::new(item);
            self.briefs[i as usize] = item.brief();
            self.styles[i as usize] = item.style();
            self.items[i as usize] = item.clone();
            self.shared.write().expect("items").1[i as usize] = item;
            for k in MIN_LEVEL..=MAX_LEVEL {
                let slots = &mut self.levels[Self::slots(k)].slots;
                if k < PIECES_FROM {
                    slots[i as usize] = Slot::default();
                } else {
                    slots[pieces.start as usize..pieces.end as usize].fill(Slot::default());
                }
            }
        }
    }

    /// Puts the styles of replaced strokes on the GPU, given by their sorted numbers.
    pub(crate) fn replaced(&mut self, ids: &[u32]) {
        let (Some(&from), Some(&to)) = (ids.first(), ids.last()) else {
            return;
        };
        let styles = std::mem::take(&mut self.styles);
        self.write_styles(from, &styles[from as usize..=to as usize]);
        self.styles = styles;
        self.request_coarse(ids);
    }

    /// Puts faces, areas and lines on the GPU that lie over everything, in this order. They take the
    /// place of a live stroke. Of the first `halos` lines, only the light is shown.
    pub(crate) fn above(
        &mut self,
        faces: &[Face],
        area: Option<&Stroke>,
        halos: usize,
        lines: &[&Lines],
    ) -> Vec<Group> {
        // A live stroke has to begin from its first point again.
        self.live[0] = Live::default();
        let g = self.gpu.as_mut().expect("init");
        let faces = g.images.show(&g.target, faces);
        let mut groups: Vec<Group> = faces
            .map(|i| Group {
                kind: Kind::Image(i),
                pieces: Vec::new(),
            })
            .collect();
        if let Some(s) = area
            && g.areas.put(&g.target, LIVE_AREA, s, s.points[0])
        {
            groups.push(Group {
                kind: Kind::Area(LIVE_AREA),
                pieces: Vec::new(),
            });
        }
        // The first point stays unused, and one after every run says that it ends.
        let (mut points, mut ids) = (vec![[0f32; 2]], vec![NONE]);
        let first = (self.items.len() + GUESTS) as u32;
        for ((id, l), n) in (first..).zip(lines).zip(0..) {
            let Some(origin) = l.runs.iter().flatten().next() else {
                continue;
            };
            let origin = origin.map(|v| v as f32);
            let o = origin.map(f32::to_bits);
            let width = (l.width as f32).to_bits();
            self.write_style(id, [width, u32::from_le_bytes(l.color), o[0], o[1]]);
            let start = points.len() as u32;
            for run in &l.runs {
                let local = |p: &[f64; 2]| [0, 1].map(|k| (p[k] - f64::from(origin[k])) as f32);
                points.extend(run.iter().map(local));
                ids.resize(points.len(), id);
                points.push([0.0; 2]);
                ids.push(NONE);
            }
            groups.push(Group {
                kind: if n < halos {
                    Kind::Halo
                } else {
                    Kind::of(l.color[3])
                },
                pieces: vec![Piece {
                    arena: LIVE,
                    start,
                    end: points.len() as u32 - 1,
                }],
            });
        }
        points.extend([[0.0; 2]; 2]);
        ids.extend([NONE; 2]);
        let widths = pack_widths(&vec![1.0; points.len()]);
        let g = self.gpu.as_mut().expect("init");
        let a = &mut g.arenas[LIVE].pages[0];
        let mut grown = a.points.write(&g.target, 0, bytemuck::cast_slice(&points));
        grown |= a.ids.write(&g.target, 0, bytemuck::cast_slice(&ids));
        grown |= a.widths.write(&g.target, 0, bytemuck::cast_slice(&widths));
        if grown {
            g.rebind();
        }
        groups
    }

    /// How exact curves have to be at this zoom.
    pub(crate) fn tolerance(&self, zoom: f64) -> f64 {
        let zoom = if zoom > 0.0 { zoom } else { 1.0 };
        TOLERANCE_PX / f64::from(level_for(zoom)).exp2()
    }

    /// Puts a growing stroke on the GPU, and only the part that changed. `unchanged` control points
    /// are the same as in the last call.
    pub(crate) fn live(&mut self, s: &Stroke, unchanged: usize, zoom: f64) -> Vec<Group> {
        self.live_in(0, s, unchanged, zoom)
    }

    /// The stroke in this place has to be given again also if it is the same.
    pub(crate) fn is_stale(&self, place: usize, zoom: f64) -> bool {
        let l = &self.live[place];
        l.id != self.live_style(place) || l.cut != self.tolerance(zoom)
    }

    fn live_style(&self, place: usize) -> u32 {
        let after = if place == 0 { GUESTS } else { place - 1 };
        (self.items.len() + after) as u32
    }

    /// The same for one of several. Place 0 is that of the own stroke.
    pub(crate) fn live_in(
        &mut self,
        place: usize,
        s: &Stroke,
        unchanged: usize,
        zoom: f64,
    ) -> Vec<Group> {
        if s.is_dashed() {
            return self.live_in(place, &s.with_gaps(), 0, zoom);
        }
        self.allow_widths(!s.pressure.is_empty());
        let id = self.live_style(place);
        let cut = self.tolerance(zoom);
        let n = s.points.len();
        let new = self.is_stale(place, zoom) || unchanged == 0;
        // The curve between points i and i + 1 also depends on point i + 2.
        let from = if new {
            0
        } else {
            unchanged
                .min(self.live[place].points)
                .saturating_sub(2)
                .min(n - 1)
        };
        let origin = s.points[0];
        if new {
            let o = origin.map(f32::to_bits);
            self.write_style(
                id,
                [s.width.to_bits(), u32::from_le_bytes(s.color), o[0], o[1]],
            );
            self.live[place] = Live {
                id,
                cut,
                points: 0,
                starts: vec![1],
                widths: vec![0.0],
            };
        }
        let live = &mut self.live[place];
        live.points = n;
        live.starts.truncate(from + 1);
        let first = live.starts[from];
        live.widths.truncate(first as usize);
        let mut points: Vec<[f32; 2]> = Vec::new();
        let local = |p: [f64; 2]| [0, 1].map(|k| (p[k] - f64::from(origin[k])) as f32);
        for i in from..n - 1 {
            // Each part starts with the vertex that the previous one ended with.
            curve::flatten_part(s, i, i + 1, Tolerance::cut(cut), |p, w| {
                points.push(local(p));
                live.widths.push(w);
            });
            points.pop();
            live.widths.pop();
            live.starts.push(first + points.len() as u32);
        }
        points.push(local(s.points[n - 1].map(f64::from)));
        live.widths.push(f64::from(s.pressure_at(n - 1)));
        let widths = pack_widths(&live.widths[first as usize & !1..]);
        let mut ids = vec![id; points.len()];
        ids.extend([NONE; 2]);
        let g = self.gpu.as_mut().expect("init");
        while g.arenas[LIVE].pages.len() <= place {
            g.add_page(LIVE);
        }
        let a = &mut g.arenas[LIVE].pages[place];
        // Two points of slack: the shader looks ahead.
        let end = first + points.len() as u32;
        points.extend([[0.0; 2]; 2]);
        let mut grown = a.points.write(
            &g.target,
            u64::from(first) * 8,
            bytemuck::cast_slice(&points),
        );
        grown |= a
            .ids
            .write(&g.target, u64::from(first) * 4, bytemuck::cast_slice(&ids));
        // Also as long as nothing is of varying width: that can change before the next call.
        let at = u64::from(first) / 2 * 4;
        grown |= a.widths.write(&g.target, at, bytemuck::cast_slice(&widths));
        if first == 1 {
            grown |= a.ids.write(&g.target, 0, bytemuck::bytes_of(&NONE));
        }
        if grown {
            g.rebind();
        }
        let group = |kind| Group {
            kind,
            pieces: vec![Piece {
                arena: LIVE + place,
                start: 1,
                end,
            }],
        };
        let mut all = Vec::new();
        if place == 0 && g.areas.put(&g.target, LIVE_AREA, s, origin) {
            all.push(Group {
                kind: Kind::Area(LIVE_AREA),
                pieces: Vec::new(),
            });
        }
        if s.extra().glow {
            all.push(group(Kind::Halo));
        }
        all.push(group(Kind::of(s.color[3])));
        all
    }

    /// Builds what `level` lacks and waits for it.
    pub(crate) fn build_missing(&mut self, level: i32, visible: &[u32], view: &[f64; 4]) {
        for (level, ids) in self.at_levels(level, visible) {
            self.build_at(level, &ids, view);
        }
    }

    /// At which levels these strokes are needed: their lines, and their light.
    fn at_levels(&self, level: i32, visible: &[u32]) -> BTreeMap<i32, Vec<u32>> {
        let mut all: BTreeMap<i32, Vec<u32>> = BTreeMap::new();
        let mut lines = Vec::with_capacity(visible.len());
        for &i in visible {
            let s = &self.briefs[i as usize];
            let light = (s.spread() > 1.0).then(|| s.light_level(level));
            if s.part != Shows::Halo || light == Some(level) {
                lines.push(i);
            }
            if let Some(l) = light.filter(|l| *l != level) {
                all.entry(l).or_default().push(i);
            }
        }
        all.insert(level, lines);
        all
    }

    fn build_at(&mut self, level: i32, visible: &[u32], view: &[f64; 4]) {
        // What is there must not make room for the rest.
        if self.complete_at(level, visible, view) {
            return;
        }
        let mut keys = Vec::new();
        let slots = &mut self.levels[Self::slots(level)].slots;
        let mut need = |k: u32| {
            if slots[k as usize].end == 0 {
                slots[k as usize].requested = true;
                keys.push(k);
            }
        };
        for &i in visible {
            if level < PIECES_FROM {
                need(i);
            } else {
                (self.piece_start[i as usize]..self.piece_start[i as usize + 1])
                    .filter(|&p| overlaps(&self.piece_boxes[p as usize], view))
                    .for_each(&mut need);
            }
        }
        if !keys.is_empty() {
            self.build_now(level, &keys);
        }
    }

    fn wait_one(&mut self) {
        if let Some(b) = self.workers.as_ref().and_then(|w| w.results.recv().ok()) {
            self.in_flight -= 1;
            if b.epoch == self.epoch {
                self.ready.push_back(b);
            }
        }
    }

    fn slots(level: i32) -> usize {
        (level - MIN_LEVEL) as usize
    }

    /// The unit, and its control segments. Avoids a look at the stroke itself: this runs for
    /// thousands of units within a frame.
    fn unit(&self, level: i32, key: u32) -> (Unit, usize) {
        if level < PIECES_FROM {
            let n = self.briefs[key as usize].points - 1;
            let unit = Unit {
                stroke: key,
                from: 0,
                to: n as u16,
            };
            (unit, n as usize)
        } else {
            let u = self.pieces[key as usize];
            (u, (u.to - u.from) as usize)
        }
    }

    /// Bytes of the blocks in use.
    fn held(&self) -> usize {
        let Some(g) = &self.gpu else { return 0 };
        (0..2)
            .map(|i| {
                (g.arenas[i].blocks.len() - g.arenas[i].free.len())
                    * BLOCK as usize
                    * g.point_bytes(i)
            })
            .sum()
    }

    fn drop_level(&mut self, level: i32) {
        let arena = self.arena(level);
        let a = &self.gpu.as_ref().expect("init").arenas[arena];
        let ids: Vec<u32> = (0..a.blocks.len() as u32)
            .filter(|&id| {
                a.blocks[id as usize].level == level && !a.blocks[id as usize].keys.is_empty()
            })
            .collect();
        ids.into_iter().for_each(|id| self.drop_block(arena, id));
    }

    fn drop_block(&mut self, arena: usize, id: u32) {
        let a = &mut self.gpu.as_mut().expect("init").arenas[arena];
        let b = &mut a.blocks[id as usize];
        let keys = std::mem::take(&mut b.keys);
        let l = &mut self.levels[Self::slots(b.level)];
        let range = id * BLOCK..(id + 1) * BLOCK;
        for k in keys {
            let s = &mut l.slots[k as usize];
            if s.end != 0 && range.contains(&s.start) {
                *s = Slot::default();
                if let Some(b) = l.boxes.get_mut(k as usize) {
                    *b = Box::default();
                }
            }
        }
        if !l.free.is_empty() && range.contains(&l.free.start) {
            l.free = 0..0;
        }
        a.free.push(id);
    }

    /// A free block. Over the limit, it takes the one that was not used for the longest time.
    /// Coarse levels stay, and so does everything that this frame or the last one needed.
    fn take_block(&mut self, level: i32) -> u32 {
        let arena = self.arena(level);
        let bytes = BLOCK as usize * self.gpu.as_ref().expect("init").point_bytes(arena);
        while self.held() + bytes > self.limit {
            let g = self.gpu.as_ref().expect("init");
            let victim = (0..2)
                .flat_map(|a| {
                    (0..)
                        .zip(&g.arenas[a].blocks)
                        .map(move |(id, b)| (a, id, b))
                })
                .filter(|(_, _, b)| !b.keys.is_empty() && b.used.get() + 1 < self.clock)
                .filter(|(_, _, b)| b.level >= FINE || self.keep == Keep::Nothing)
                .min_by_key(|(_, _, b)| b.used.get())
                .map(|(a, id, _)| (a, id));
            // The visible strokes alone may need more than the limit.
            let Some((a, id)) = victim else { break };
            self.drop_block(a, id);
        }
        let new = Block {
            level,
            keys: Vec::new(),
            used: Cell::new(self.clock),
        };
        let a = &mut self.gpu.as_mut().expect("init").arenas[arena];
        if let Some(id) = a.free.pop() {
            a.blocks[id as usize] = new;
            return id;
        }
        a.blocks.push(new);
        a.blocks.len() as u32 - 1
    }

    /// Notes that the current frame needs these points.
    fn mark_used(&self, groups: &[Group]) {
        let g = self.gpu.as_ref().expect("init");
        for p in groups
            .iter()
            .flat_map(|g| &g.pieces)
            .filter(|p| p.arena < LIVE)
        {
            for id in p.start / BLOCK..=(p.end - 1) / BLOCK {
                g.arenas[p.arena].blocks[id as usize].used.set(self.clock);
            }
        }
    }

    /// Copies the workers' results into the arena.
    fn store_ready(&mut self, b: &mut Built) {
        if b.level < FINE && self.keep == Keep::Levels {
            self.coarse_pending -= b.keys.len();
        }
        if b.compact != (self.arena(b.level) == COMPACT) {
            // The level's format has changed since these were asked for.
            let slots = &mut self.levels[Self::slots(b.level)].slots;
            for &k in &b.keys {
                slots[k as usize].requested = slots[k as usize].end != 0;
            }
            return;
        }
        self.store(b);
    }

    /// Copies finished units into the arena.
    fn store(&mut self, b: &mut Built) {
        let mut first = 0;
        while first < b.keys.len() {
            let begin = if first == 0 { 0 } else { b.ends[first - 1] };
            let k = Self::slots(b.level);
            let mut room = self.levels[k].free.clone();
            // Two widths share a word, so they can only be copied to a place that is odd if
            // theirs is, and the point next to them must be an unused one.
            let tapered = self.gpu.as_ref().expect("init").tapered;
            let align = |room: &mut Range<u32>| {
                if tapered && room.start < room.end {
                    room.start += 1;
                    room.start += (room.start ^ begin) & 1;
                }
            };
            align(&mut room);
            // As many units as fit, leaving one point of padding at the end of the block.
            let fits = |room: &Range<u32>| {
                b.ends[first..]
                    .partition_point(|&e| e - begin < room.end.saturating_sub(room.start))
            };
            let mut n = fits(&room);
            if n == 0 {
                let id = self.take_block(b.level);
                // The first point of a page stays unused, see `vs_lod`.
                let first = u32::from(
                    id % self.gpu.as_ref().expect("init").arenas[self.arena(b.level)].page_blocks
                        == 0,
                );
                room = id * BLOCK + first..(id + 1) * BLOCK;
                align(&mut room);
                n = fits(&room);
                assert!(n > 0, "a unit is larger than a block");
            }
            let end = b.ends[first + n - 1];
            let l = &mut self.levels[k];
            let mut a = begin;
            for i in first..first + n {
                // It can be less than nothing. Then both of these go around once, and that is right again.
                let offset = room.start.wrapping_sub(begin);
                l.slots[b.keys[i] as usize] = Slot {
                    start: a.wrapping_add(offset),
                    end: b.ends[i].wrapping_add(offset),
                    requested: true,
                };
                a = b.ends[i];
                if let Some(boxes) = b.boxes.get_mut(i) {
                    l.boxes[b.keys[i] as usize] = std::mem::take(boxes);
                }
            }
            // The point after them stays: it says that the stroke ends.
            l.free = (room.start + end - begin + 1).min(room.end)..room.end;
            let arena = self.arena(b.level);
            let g = self.gpu.as_mut().expect("init");
            let block = &mut g.arenas[arena].blocks[(room.start / BLOCK) as usize];
            block.keys.extend(&b.keys[first..first + n]);
            block.used.set(self.clock);
            let size = g.arenas[arena].page_blocks * BLOCK;
            let at = u64::from(room.start % size);
            let page = (room.start / size) as usize;
            while g.arenas[arena].pages.len() <= page {
                g.add_page(arena);
            }
            let size = POINT_BYTES[arena] as u64 - 4;
            let (from, count) = (u64::from(begin), u64::from(end - begin));
            let ids = u64::from(*b.ends.last().expect("units")) * size;
            let staging = b.staging.as_ref().expect("points");
            let e = self
                .uploads
                .get_or_insert_with(|| g.target.device.create_command_encoder(&Default::default()));
            let to = &g.arenas[arena].pages[page];
            let copy = |e: &mut wgpu::CommandEncoder, from, to: &Growing, at, len| {
                e.copy_buffer_to_buffer(staging, from, &to.buffer, at, Some(len));
            };
            copy(e, from * size, &to.points, at * size, count * size);
            copy(e, ids + from * 4, &to.ids, at * 4, count * 4);
            // Nothing else may continue these strokes, not even another copy of the same one or
            // what a block held before.
            for i in [at - 1, at + count] {
                e.copy_buffer_to_buffer(&g.none, 0, &to.ids.buffer, i * 4, Some(4));
            }
            if g.tapered {
                let all = u64::from(*b.ends.last().expect("units")) * (size + 4);
                let words = (from + count).div_ceil(2) - from / 2;
                copy(e, all + from / 2 * 4, &to.widths, at / 2 * 4, words * 4);
            }
            trace::uploaded((count * (size + 4)) as usize);
            self.metrics.uploaded += u64::from(end - begin) * g.point_bytes(arena) as u64;
            first += n;
        }
        self.metrics.build_cpu += b.cpu;
    }

    fn jobs(&self, level: i32, keys: &[u32]) -> Vec<Job> {
        let mut out = Vec::new();
        let compact = self.arena(level) == COMPACT;
        let tapered = self.gpu.as_ref().expect("init").tapered;
        let (mut cost, mut job_keys, mut units) = (0, Vec::new(), Vec::new());
        // Finer levels cut each control segment into more lines.
        let weight = (f64::from(level) * 0.5).exp2().max(1.0) as usize;
        for &key in keys {
            let (u, segments) = self.unit(level, key);
            cost += segments * weight;
            job_keys.push(key);
            units.push(u);
            if cost >= JOB {
                out.push(Job {
                    epoch: self.epoch,
                    level,
                    keys: std::mem::take(&mut job_keys),
                    units: std::mem::take(&mut units),
                    compact,
                    tapered,
                });
                cost = 0;
            }
        }
        if !job_keys.is_empty() {
            out.push(Job {
                epoch: self.epoch,
                level,
                keys: job_keys,
                units,
                compact,
                tapered,
            });
        }
        out
    }

    /// Builds on all cores and waits.
    fn build_now(&mut self, level: i32, keys: &[u32]) {
        let items = &self.items;
        let device = &self.gpu.as_ref().expect("init").target.device;
        let run = |job: Job| {
            let of: Vec<_> = job
                .units
                .iter()
                .map(|u| items[u.stroke as usize].clone())
                .collect();
            build(device, job, &of)
        };
        let mut jobs = self.jobs(level, keys);
        if jobs.len() == 1 {
            let mut b = run(jobs.remove(0));
            self.store(&mut b);
            return;
        }
        let jobs = Mutex::new(jobs.into_iter().enumerate().collect::<VecDeque<_>>());
        let done = Mutex::new(Vec::new());
        let n = jobs.lock().expect("jobs").len().min(8);
        std::thread::scope(|s| {
            for _ in 0..n {
                s.spawn(|| {
                    loop {
                        let Some((i, j)) = jobs.lock().expect("jobs").pop_front() else {
                            return;
                        };
                        let b = run(j);
                        done.lock().expect("done").push((i, b));
                    }
                });
            }
        });
        let mut done = done.into_inner().expect("done");
        done.sort_by_key(|(i, _)| *i);
        for (_, b) in &mut done {
            self.store(b);
        }
    }

    fn request(&mut self, level: i32, keys: &[u32]) {
        let jobs = self.jobs(level, keys);
        self.in_flight += jobs.len();
        let device = &self.gpu.as_ref().expect("init").target.device;
        let w = self
            .workers
            .get_or_insert_with(|| Workers::new(6, &self.shared, device));
        let mut q = w.queue.0.lock().expect("queue");
        q.jobs.extend(jobs);
        w.queue.1.notify_all();
    }

    /// Forgets jobs that no worker has started, because the zoom has moved on.
    fn cancel(&mut self) {
        let Some(w) = &self.workers else { return };
        let mut q = w.queue.0.lock().expect("queue");
        let all = std::mem::take(&mut q.jobs);
        // The coarse levels are needed in any case.
        let stays = |j: &Job| j.epoch == self.epoch && j.level < FINE && self.keep == Keep::Levels;
        let (stay, jobs): (VecDeque<_>, VecDeque<_>) = all.into_iter().partition(stays);
        q.jobs = stay;
        drop(q);
        self.in_flight -= jobs.len();
        for j in jobs {
            if j.epoch == self.epoch {
                for k in j.keys {
                    self.levels[Self::slots(j.level)].slots[k as usize].requested = false;
                }
            }
        }
    }

    /// Takes over finished jobs, for a limited time per frame.
    pub(crate) fn receive(&mut self) {
        self.clock += 1;
        if let Some(w) = &self.workers {
            while let Ok(b) = w.results.try_recv() {
                self.in_flight -= 1;
                if b.epoch == self.epoch {
                    self.ready.push_back(b);
                }
            }
        }
        let t = Instant::now();
        while t.elapsed() < UPLOAD_BUDGET
            && let Some(mut b) = self.ready.pop_front()
        {
            self.store_ready(&mut b);
        }
    }

    /// Calls `f` with the runs of up to `BOXED` lines that touch `view`.
    fn boxed_ranges(&self, level: i32, stroke: u32, view: &[f64; 4], mut f: impl FnMut(u32, u32)) {
        let l = &self.levels[Self::slots(level)];
        let s = l.slots[stroke as usize];
        for (b, start) in l.boxes[stroke as usize]
            .iter()
            .zip((s.start..s.end - 1).step_by(BOXED as usize))
        {
            if overlaps(b, view) {
                // Lines start and end at points, so the next run shares one with this one.
                f(start, (start + BOXED + 1).min(s.end));
            }
        }
    }

    /// Adds the arena ranges of a stroke at one level to `out`, or nothing if a part is missing.
    fn ranges(&self, level: i32, stroke: u32, view: &[f64; 4], out: &mut Vec<Piece>) -> bool {
        let arena = self.arena(level);
        let l = &self.levels[Self::slots(level)];
        let before = out.len();
        if level < PIECES_FROM {
            let s = l.slots[stroke as usize];
            if s.end != 0 && boxed(level) && !contains(view, &self.briefs[stroke as usize].bbox) {
                self.boxed_ranges(level, stroke, view, |start, end| match out.last_mut() {
                    Some(r) if r.arena == arena && r.end == start + 1 => r.end = end,
                    _ => out.push(Piece { arena, start, end }),
                });
                return true;
            }
            match out.last_mut() {
                _ if s.end == 0 => return false,
                Some(r) if r.arena == arena && r.end == s.start => r.end = s.end,
                _ => out.push(Piece {
                    arena,
                    start: s.start,
                    end: s.end,
                }),
            }
            return true;
        }
        for p in self.piece_start[stroke as usize]..self.piece_start[stroke as usize + 1] {
            if overlaps(&self.piece_boxes[p as usize], view) {
                let s = l.slots[p as usize];
                if s.end == 0 {
                    out.truncate(before);
                    return false;
                }
                match out[before..].last_mut() {
                    Some(r) if r.arena == arena && r.end == s.start => r.end = s.end,
                    _ => out.push(Piece {
                        arena,
                        start: s.start,
                        end: s.end,
                    }),
                }
            }
        }
        true
    }

    /// The strokes in draw order, each at `level` or the nearest one that exists. Opaque neighbours
    /// share draws. Also returns how many strokes are not at `level`.
    pub(crate) fn groups(
        &self,
        level: i32,
        zoom: f64,
        visible: &[u32],
        view: &[f64; 4],
    ) -> (Vec<Group>, u32) {
        let mut fallback = 0;
        let mut batch = Batch::default();
        let areas = &self.gpu.as_ref().expect("init").areas;
        let px = (1.0 / zoom) as f32;
        for &i in visible {
            let s = &self.briefs[i as usize];
            let b = s.bbox;
            let b = [b[0] - px, b[1] - px, b[2] + px, b[3] + px];
            if s.image {
                batch.end();
                batch.groups.push(Group {
                    kind: Kind::Image(i),
                    pieces: Vec::new(),
                });
                continue;
            }
            // Below one pixel of width, a stroke that blends over itself is not visible, and
            // thousands of pipeline changes would cost more than everything else.
            let wide = f64::from(s.width) * zoom;
            let translucent = s.alpha < 255 && wide >= 1.0;
            let halo = s.spread() > 1.0 && wide * f64::from(HALO) >= 2.0;
            let area = (s.filled || s.part == Shows::Area) && areas.has(i);
            batch.make_room(b, translucent, halo || area);
            if area {
                batch.areas.push(i);
            }
            if s.part == Shows::Area || s.part == Shows::Halo && !halo {
                continue;
            }
            let to = if translucent {
                &mut batch.above
            } else {
                &mut batch.opaque
            };
            let mut all_there = true;
            let mut add = |level: i32, out: &mut Vec<Piece>| {
                if !self.ranges(level, i, view, out) {
                    all_there = false;
                    let _drawn = (1..LEVELS as i32)
                        .flat_map(|d| [level + d, level - d])
                        .filter(|k| (MIN_LEVEL..=MAX_LEVEL).contains(k))
                        .any(|k| self.ranges(k, i, view, out));
                }
            };
            if s.part != Shows::Halo {
                add(level, to);
            }
            if halo {
                add(s.light_level(level), &mut batch.halos);
            }
            fallback += u32::from(!all_there);
        }
        batch.end();
        let groups = batch.groups;
        self.mark_used(&groups);
        (groups, fallback)
    }

    /// Of these strokes, those that can look like paper.
    pub(crate) fn pale(&self, ids: &[u32]) -> Vec<u32> {
        let pale = |i: &u32| self.briefs[*i as usize].pale;
        ids.iter().copied().filter(pale).collect()
    }

    /// Something of these uses the alpha of the target, which has to be 0 before.
    pub(crate) fn mixes(&self, ids: &[u32]) -> bool {
        let mut all = ids.iter().map(|&i| &self.briefs[i as usize]);
        all.any(|b| b.alpha < 255 || b.spread() > 1.0)
    }

    /// What only notes where strokes are.
    pub(crate) fn ink(&self, level: i32, zoom: f64, ids: &[u32], view: &[f64; 4]) -> Vec<Group> {
        if ids.is_empty() {
            return Vec::new();
        }
        Self::as_ink(&self.groups(level, zoom, ids, view).0)
    }

    /// The same for what is drawn like this.
    pub(crate) fn as_ink(groups: &[Group]) -> Vec<Group> {
        let ink = |g: &Group| {
            let kind = match g.kind {
                Kind::Opaque | Kind::Translucent => Kind::Ink,
                Kind::Image(i) => Kind::InkImage(i),
                _ => return None,
            };
            let pieces = g.pieces.clone();
            Some(Group { kind, pieces })
        };
        groups.iter().filter_map(ink).collect()
    }

    pub(crate) fn write_camera(&self, slot: u64, c: &LodCamera) {
        let hi = c.center.map(|v| v as f32);
        let lo = [0, 1].map(|i| (c.center[i] - f64::from(hi[i])) as f32);
        let m = c.linear.map(|v| v as f32);
        let data = [
            m[0],
            m[1],
            m[2],
            m[3],
            hi[0],
            hi[1],
            lo[0],
            lo[1],
            c.size[0] as f32,
            c.size[1] as f32,
            0.0,
            0.0,
            // Bits of whole numbers.
            f32::from_bits(u32::from(c.paper == Paper::Dark)),
            0.0,
            0.0,
            0.0,
        ];
        let g = self.gpu.as_ref().expect("init");
        g.target
            .queue
            .write_buffer(&g.camera, slot * CAMERA_STRIDE, bytemuck::cast_slice(&data));
        trace::uploaded(64);
    }

    /// Returns the number of draw calls.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass, camera: u64, groups: &[Group]) -> u32 {
        let g = self.gpu.as_ref().expect("init");
        let mut chunks = g.chunks.borrow_mut();
        let Chunks { data, buffers } = &mut *chunks;
        let mut draws = 0;
        pass.set_index_buffer(g.quads.slice(..), wgpu::IndexFormat::Uint16);
        let steps = groups.iter().flat_map(|group| {
            let (steps, other) = match group.kind {
                Kind::Opaque => (0..1, None),
                Kind::Translucent => (1..3, None),
                Kind::Halo => (3..5, None),
                Kind::Ink => (1..2, None),
                Kind::Image(_) | Kind::Area(_) | Kind::InkImage(_) => (0..0, Some(group.kind)),
            };
            let pieces = steps.flat_map(move |p| group.pieces.iter().map(move |r| (p, Ok(r))));
            pieces.chain(other.map(|k| (0, Err(k))))
        });
        // One draw call per run of pieces with the same pipeline and buffers.
        let mut current = (usize::MAX, 0, 0);
        let mut begin = data.len();
        let mut bound = usize::MAX;
        let rebind = Cell::new(false);
        let mut flush = |pass: &mut wgpu::RenderPass, from: usize, to: usize, quads: u32| {
            let mut at = from;
            while at < to {
                let b = at / CHUNK_BUFFER;
                let end = to.min((b + 1) * CHUNK_BUFFER);
                while buffers.len() <= b {
                    trace::created("buffer", "chunks", CHUNK_BUFFER as u64 * 8);
                    buffers.push(g.target.device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("chunks"),
                        size: CHUNK_BUFFER as u64 * 8,
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    }));
                }
                if bound != b || rebind.take() {
                    pass.set_vertex_buffer(0, buffers[b].slice(..));
                    bound = b;
                }
                let first = b * CHUNK_BUFFER;
                pass.draw_indexed(0..quads * 6, 0, (at - first) as u32..(end - first) as u32);
                draws += 1;
                at = end;
            }
        };
        for (p, r) in steps {
            let r = match r {
                Ok(r) => r,
                Err(other) => {
                    flush(pass, begin, data.len(), CHUNK);
                    begin = data.len();
                    let camera = (camera * CAMERA_STRIDE) as u32;
                    match other {
                        Kind::Area(i) => g.areas.draw(pass, camera, i),
                        Kind::Image(i) => g.images.draw(pass, camera, i, false),
                        Kind::InkImage(i) => g.images.draw(pass, camera, i, true),
                        _ => {}
                    }
                    // It has its own of everything.
                    current = (usize::MAX, 0, 0);
                    pass.set_index_buffer(g.quads.slice(..), wgpu::IndexFormat::Uint16);
                    rebind.set(true);
                    continue;
                }
            };
            // What is live lies in a buffer of its own that grows.
            let (arena, page, size) = if r.arena >= LIVE {
                (LIVE, r.arena - LIVE, u32::MAX)
            } else {
                let size = g.arenas[r.arena].page_blocks * BLOCK;
                (r.arena, (r.start / size) as usize, size)
            };
            if (arena, page, p) != current {
                flush(pass, begin, data.len(), CHUNK);
                begin = data.len();
                let a = &g.arenas[arena];
                if (arena, p) != (current.0, current.2) {
                    pass.set_pipeline(&a.pipelines[usize::from(g.tapered)][p]);
                }
                if (arena, page) != (current.0, current.1) {
                    let camera = (camera * CAMERA_STRIDE) as u32;
                    pass.set_bind_group(0, &a.pages[page].bind, &[camera]);
                }
                current = (arena, page, p);
            }
            // One segment fewer than points.
            let start = r.start % size;
            let end = start + (r.end - r.start - 1);
            if end - start >= LONG {
                flush(pass, begin, data.len(), CHUNK);
                for at in (start..end).step_by(QUADS as usize) {
                    let n = (end - at).min(QUADS);
                    data.push([at, n]);
                    flush(pass, data.len() - 1, data.len(), n);
                }
                begin = data.len();
                continue;
            }
            let chunk = |at: u32| [at, (end - at).min(CHUNK)];
            data.extend((start..end).step_by(CHUNK as usize).map(chunk));
        }
        flush(pass, begin, data.len(), CHUNK);
        draws
    }

    /// Everything that must reach the GPU before the recorded passes run.
    /// The buffers whose size depends on the document.
    pub(crate) fn large_buffers(&self) -> Vec<wgpu::Buffer> {
        let g = self.gpu.as_ref().expect("init");
        let pages = g.arenas[..LIVE].iter().flat_map(|a| &a.pages);
        pages
            .flat_map(|p| [&p.points, &p.ids, &p.widths])
            .chain([&g.styles])
            .map(|b| b.buffer.clone())
            .collect()
    }

    /// Records into the commands that run before the frame.
    pub(crate) fn before_frame(&mut self) -> &mut wgpu::CommandEncoder {
        let device = &self.gpu.as_ref().expect("init").target.device;
        self.uploads
            .get_or_insert_with(|| device.create_command_encoder(&Default::default()))
    }

    pub(crate) fn take_uploads(&mut self) -> Option<wgpu::CommandBuffer> {
        let g = self.gpu.as_ref().expect("init");
        let mut chunks = g.chunks.borrow_mut();
        let Chunks { data, buffers } = &mut *chunks;
        for (part, buffer) in data.chunks(CHUNK_BUFFER).zip(buffers.iter()) {
            let bytes = bytemuck::cast_slice(part);
            trace::uploaded(bytes.len());
            g.target.queue.write_buffer(buffer, 0, bytes);
        }
        data.clear();
        self.uploads.take().map(|e| e.finish())
    }

    /// Asks the workers for everything `level` lacks.
    pub(crate) fn want(&mut self, level: i32, visible: &[u32], view: &[f64; 4]) {
        for (level, ids) in self.at_levels(level, visible) {
            let missing = self.missing(level, &ids, view);
            if !missing.is_empty() {
                self.request(level, &missing);
            }
        }
    }

    /// Whether all of it is there. What is there counts as used, so that it stays until the rest has
    /// arrived.
    pub(crate) fn complete(&self, level: i32, visible: &[u32], view: &[f64; 4]) -> bool {
        // All of them, because it also notes that they are used.
        let each = self.at_levels(level, visible).into_iter();
        each.fold(true, |all, (level, ids)| {
            self.complete_at(level, &ids, view) && all
        })
    }

    fn complete_at(&self, level: i32, visible: &[u32], view: &[f64; 4]) -> bool {
        let slots = &self.levels[Self::slots(level)].slots;
        let blocks = &self.gpu.as_ref().expect("init").arenas[self.arena(level)].blocks;
        let mut all = true;
        let mut look = |k: u32| {
            let s = slots[k as usize];
            if s.end == 0 {
                all = false;
            } else {
                // A unit never crosses blocks.
                blocks[(s.start / BLOCK) as usize].used.set(self.clock);
            }
        };
        for &i in visible {
            if level < PIECES_FROM {
                look(i);
            } else {
                (self.piece_start[i as usize]..self.piece_start[i as usize + 1])
                    .filter(|&p| overlaps(&self.piece_boxes[p as usize], view))
                    .for_each(&mut look);
            }
        }
        all
    }

    fn missing(&mut self, level: i32, visible: &[u32], view: &[f64; 4]) -> Vec<u32> {
        let mut keys = Vec::new();
        let slots = &mut self.levels[Self::slots(level)].slots;
        let mut want = |k: u32| {
            let s = &mut slots[k as usize];
            if !s.requested {
                s.requested = true;
                keys.push(k);
            }
        };
        for &i in visible {
            if level < PIECES_FROM {
                want(i);
            } else {
                (self.piece_start[i as usize]..self.piece_start[i as usize + 1])
                    .filter(|&p| overlaps(&self.piece_boxes[p as usize], view))
                    .for_each(&mut want);
            }
        }
        keys
    }
}

/// The curve leaves the hull of its control points by less than their spacing / 6.
/// Applies `f` to every element, on up to 8 threads if there are many.
/// On several threads if it is worth it.
pub fn in_parallel<T: Send, R: Send>(items: Vec<T>, f: impl Fn(T) -> R + Sync) -> Vec<R> {
    let threads = (items.len() / 250).clamp(1, 8);
    if threads == 1 {
        return items.into_iter().map(f).collect();
    }
    let size = items.len().div_ceil(threads);
    let mut items = items.into_iter();
    std::thread::scope(|s| {
        let f = &f;
        let parts: Vec<_> = (0..threads)
            .map(|_| items.by_ref().take(size).collect::<Vec<_>>())
            .map(|part| s.spawn(move || part.into_iter().map(f).collect::<Vec<_>>()))
            .collect();
        parts
            .into_iter()
            .flat_map(|t| t.join().expect("worker thread"))
            .collect()
    })
}

fn piece_box(s: &Stroke, from: usize, to: usize) -> [f32; 4] {
    cull::bbox_part(s, from, to)
}

/// Whether `b` lies completely within `v`.
fn contains(v: &[f64; 4], b: &[f32; 4]) -> bool {
    f64::from(b[0]) >= v[0]
        && f64::from(b[1]) >= v[1]
        && f64::from(b[2]) <= v[2]
        && f64::from(b[3]) <= v[3]
}

fn overlaps(b: &[f32; 4], v: &[f64; 4]) -> bool {
    f64::from(b[0]) <= v[2]
        && f64::from(b[2]) >= v[0]
        && f64::from(b[1]) <= v[3]
        && f64::from(b[3]) >= v[1]
}

fn bounds(points: &[[f32; 2]], r: f32) -> [f32; 4] {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for &[x, y] in points {
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    }
    [b[0] - r, b[1] - r, b[2] + r, b[3] + r]
}

impl Gpu {
    fn point_bytes(&self, arena: usize) -> usize {
        POINT_BYTES[arena] + if self.tapered { WIDTH_BYTES } else { 0 }
    }

    fn page_bind(&self, points: &Growing, ids: &Growing, widths: &Growing) -> wgpu::BindGroup {
        let buffers = [
            &self.camera,
            &points.buffer,
            &ids.buffer,
            &self.styles.buffer,
            &widths.buffer,
        ];
        let n = if self.tapered { 5 } else { 4 };
        let layout = &self.layouts[usize::from(self.tapered)];
        crate::bind_camera(&self.target.device, layout, &buffers[..n])
    }

    /// Adds a buffer of full size. Growing it later would copy it within a frame.
    fn add_page(&mut self, arena: usize) {
        let d = &self.target.device;
        let (mut points, mut ids) = (Growing::new(d, "points"), Growing::new(d, "ids"));
        let mut widths = Growing::new(d, "widths");
        if arena != LIVE {
            let n = u64::from(self.arenas[arena].page_blocks * BLOCK);
            points.reserve(&self.target, n * (POINT_BYTES[arena] as u64 - 4));
            ids.reserve(&self.target, n * 4);
            if self.tapered {
                widths.reserve(&self.target, n * WIDTH_BYTES as u64);
            }
        } else if self.arenas[LIVE].pages.is_empty() {
            // Enough for a stroke of any practical length. Those of others begin small.
            points.reserve(&self.target, 1 << 20);
            ids.reserve(&self.target, 1 << 19);
            widths.reserve(&self.target, 1 << 18);
        }
        // wgpu would fill them with zeros in the frame that first uses them.
        let mut e = self
            .target
            .device
            .create_command_encoder(&Default::default());
        e.clear_buffer(&points.buffer, 0, None);
        e.clear_buffer(&ids.buffer, 0, None);
        e.clear_buffer(&widths.buffer, 0, None);
        self.target.queue.submit([e.finish()]);
        let bind = self.page_bind(&points, &ids, &widths);
        self.arenas[arena].pages.push(ArenaPage {
            points,
            ids,
            widths,
            bind,
        });
    }

    fn rebind(&mut self) {
        for i in 0..self.arenas.len() {
            for j in 0..self.arenas[i].pages.len() {
                let p = &self.arenas[i].pages[j];
                let bind = self.page_bind(&p.points, &p.ids, &p.widths);
                self.arenas[i].pages[j].bind = bind;
            }
        }
    }
}

impl Renderer for LodRenderer {
    fn name(&self) -> &'static str {
        match (self.keep, self.bias) {
            (Keep::Levels, 0) => "lod-keep",
            (Keep::Nothing, 0) => "lod-rebuild",
            _ => "lod-off",
        }
    }

    fn version(&self) -> String {
        "capsule renderer with flattened curves, wgpu 30.0.2/Metal".into()
    }

    fn options(&self) -> Vec<(String, String)> {
        vec![
            (
                "tolerance".into(),
                format!("{TOLERANCE_PX} px, {} levels finer", self.bias),
            ),
            ("levels".into(), format!("{:?}", self.keep)),
            (
                "threads".into(),
                "6 workers (kept levels) or 8 (rebuild)".into(),
            ),
        ]
    }

    fn init(&mut self, width: u32, height: u32) -> anyhow::Result<()> {
        // Only what every WebGPU device has.
        let limits = Some(wgpu::Limits::default());
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        self.init_on(Target::with_limits(width, height, usage, limits)?)
    }
    fn load(&mut self, strokes: &[Stroke], _: Mode) {
        self.load_as(strokes, strokes.iter().any(|s| !s.pressure.is_empty()));
    }

    fn render(&mut self, frame: &Frame) -> anyhow::Result<FrameStats> {
        let t0 = Instant::now();
        self.metrics = Metrics::default();
        let m = frame.world_to_px;
        let zoom = m[0];
        let g = self.gpu.as_ref().context("init not called")?;
        let size = [f64::from(g.target.width), f64::from(g.target.height)];
        let center = [(size[0] / 2.0 - m[4]) / zoom, (size[1] / 2.0 - m[5]) / zoom];
        let half = [size[0] / 2.0 / zoom, size[1] / 2.0 / zoom];
        let view = [
            center[0] - half[0],
            center[1] - half[1],
            center[0] + half[0],
            center[1] + half[1],
        ];
        let level = ((zoom.log2() - 1e-9).ceil() as i32 + self.bias).clamp(MIN_LEVEL, MAX_LEVEL);
        if level != self.target_level {
            self.cancel();
            self.target_level = level;
            if self.keep == Keep::Nothing {
                (MIN_LEVEL..=MAX_LEVEL)
                    .filter(|&k| k != level)
                    .for_each(|k| self.drop_level(k));
            }
        }
        self.receive();
        let missing = self.missing(level, frame.visible, &view);
        if !missing.is_empty() {
            match self.keep {
                Keep::Levels => self.request(level, &missing),
                Keep::Nothing => self.build_now(level, &missing),
            }
        }
        self.metrics.update = t0.elapsed();

        let (draws, fallback) = self.groups(level, zoom, frame.visible, &view);
        self.metrics.fallback = fallback;
        self.write_camera(
            0,
            &LodCamera {
                center,
                linear: [zoom, 0.0, 0.0, zoom],
                size,
                paper: Paper::White,
            },
        );
        let g = self.gpu.as_ref().context("init not called")?;
        let mut encoder = g.target.device.create_command_encoder(&Default::default());
        {
            let mut pass = crate::begin(&mut encoder, &g.target.view, 0.0, None);
            self.metrics.draws = self.draw(&mut pass, 0, &draws);
        }
        self.metrics.segments = draws.iter().map(Group::segments).sum();
        let t1 = Instant::now();
        let frame = encoder.finish();
        let uploads = self.take_uploads();
        let g = self.gpu.as_ref().context("init not called")?;
        g.target.queue.submit(uploads.into_iter().chain([frame]));
        Ok(FrameStats {
            cpu_encode: t1 - t0,
            cpu_submit: t1.elapsed(),
            gpu: None,
            batches: 1,
        })
    }

    fn finish(&mut self) {
        if let Some(g) = &self.gpu {
            g.target.finish();
        }
    }

    fn read_pixels(&mut self) -> anyhow::Result<Vec<u8>> {
        crate::opaque_pixels(&self.gpu.as_ref().context("init not called")?.target)
    }

    fn gpu_memory_bytes(&self) -> Option<u64> {
        self.gpu.as_ref()?.target.gpu_memory_bytes()
    }

    fn metrics(&self) -> Vec<(&'static str, f64)> {
        let m = &self.metrics;
        vec![
            ("segments_drawn", m.segments as f64),
            ("uploaded_bytes", m.uploaded as f64),
            ("level_build_ms", m.build_cpu.as_secs_f64() * 1e3),
            ("update_ms", m.update.as_secs_f64() * 1e3),
            ("held_bytes", self.held() as f64),
            ("fallback_strokes", f64::from(m.fallback)),
            ("draws", f64::from(m.draws)),
            ("level", f64::from(self.target_level)),
        ]
    }

    fn busy(&self) -> bool {
        self.in_flight > 0 || !self.ready.is_empty()
    }
}

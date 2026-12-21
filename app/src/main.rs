//! One window, one canvas, one brush.
//!
//! Draw with the left button. Move the canvas with two fingers or the right button, zoom by
//! pinching or with the wheel.
//!
//! stroke-app [--strokes N] [--taper] [--log out.csv]
//!   --record FILE     records 20 s of input from the first press on, then ends
//!   --replay FILE     plays a recording with its original timing, then ends
//!   --run SCENARIO    pan, zoom, append or idle at the display's own pace, then ends
//!   --frames N        length of `--run`
//!   --queue N         pictures that may wait for the display, 1 or 2
//!   --check           compares the last picture with the same strokes drawn directly

mod board;
mod input;
mod log;

use anyhow::Context as _;
use backend_capsule::TileRenderer;
use bench_core::camera::{Camera, Cameras, Scenario};
use bench_core::{Stroke, WORLD_H, WORLD_W, workload};
use board::Board;
use input::{Input, Recorder, Trace};
use log::{GpuClock, Log, Row};
use rune::compose::{Compositor, Frame};
use rune::{App, AppSpec, Color, Cx, El, Tx, WindowEvent, el};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

const SLOT: u32 = 1;
/// The window in points: 2560x1600 px on the built-in display, like the benchmarks.
const WINDOW: (f32, f32) = (1280.0, 800.0);
const RECORDING: Duration = Duration::from_secs(20);
/// Frames before `--run` moves anything, so that the first tiles are done and the clock is up.
const WARM_UP: usize = 120;
/// Frames after the last measured one, until its time on the screen is known.
const TAIL: usize = 12;

#[derive(Default)]
struct Args {
    strokes: usize,
    taper: bool,
    check: bool,
    frames: Option<usize>,
    queue: Option<u32>,
    log: Option<PathBuf>,
    record: Option<PathBuf>,
    replay: Option<PathBuf>,
    run: Option<Scenario>,
}

impl Args {
    fn parse() -> anyhow::Result<Self> {
        let mut a = Self::default();
        let mut it = std::env::args().skip(1);
        while let Some(name) = it.next() {
            let mut value = || it.next().with_context(|| format!("{name} needs a value"));
            match name.as_str() {
                "--strokes" => a.strokes = value()?.parse()?,
                "--frames" => a.frames = Some(value()?.parse()?),
                "--queue" => a.queue = Some(value()?.parse()?),
                "--log" => a.log = Some(value()?.into()),
                "--record" => a.record = Some(value()?.into()),
                "--replay" => a.replay = Some(value()?.into()),
                "--run" => {
                    let v = value()?;
                    let v = if v == "idle" { "static" } else { &v };
                    a.run = Some(Scenario::parse(v).context("unknown scenario")?);
                }
                "--taper" => a.taper = true,
                "--check" => a.check = true,
                _ => anyhow::bail!("unknown option {name}"),
            }
        }
        Ok(a)
    }
}

/// What the window's callbacks share.
#[derive(Default)]
struct Shared {
    queue: Vec<(Instant, Input)>,
    log: Log,
}

type Link = Rc<RefCell<Shared>>;

struct State(Link);

thread_local! {
    /// The window makes its state with a plain function, which can only find it here.
    static SHARED: Link = Link::default();
}

fn state() -> State {
    State(SHARED.with(Link::clone))
}

fn view(_: &State, _: &mut Cx<State>) -> El {
    el().w_full()
        .h_full()
        .fill(Color::WHITE)
        .child(rune::effect(SLOT).key("canvas").w_full().h_full())
}

fn on_event(state: &mut State, e: &WindowEvent, tx: &mut Tx) -> bool {
    let Some(input) = Input::from_window(e) else {
        return false;
    };
    state.0.borrow_mut().queue.push((Instant::now(), input));
    tx.live_only();
    true
}

/// Something that plays on its own and ends the app.
enum Script {
    None,
    Replay {
        trace: Trace,
        next: usize,
        start: Option<Instant>,
    },
    Run {
        scenario: Scenario,
        cams: Cameras,
        frames: usize,
        new: Vec<Stroke>,
        active: usize,
    },
}

struct Canvas {
    args: Args,
    shared: Link,
    r: Option<TileRenderer>,
    board: Board,
    script: Script,
    recorder: Option<Recorder>,
    clock: GpuClock,
    /// When the GPU finished the latest frame that it has finished.
    free_at: Option<Instant>,
    /// Submit time of each frame.
    submitted: Vec<Instant>,
    /// Frames since the script ended.
    tail: usize,
    sharp: bool,
    busy: bool,
}

impl Canvas {
    fn new(args: Args, shared: Link) -> anyhow::Result<Self> {
        let script = match (&args.replay, args.run) {
            (Some(path), _) => Script::Replay {
                trace: Trace::load(path)?,
                next: 0,
                start: None,
            },
            (_, Some(scenario)) => {
                let frames = args.frames.unwrap_or(scenario.frames());
                let count = match scenario {
                    Scenario::Append => workload::append_state(frames).0,
                    _ => 0,
                };
                Script::Run {
                    scenario,
                    cams: Cameras::new(WINDOW.0 as u32 * 2, WINDOW.1 as u32 * 2),
                    frames,
                    new: workload::generate_append(count, 43),
                    active: 0,
                }
            }
            _ => Script::None,
        };
        Ok(Self {
            recorder: args.record.is_some().then(|| Recorder::new(RECORDING)),
            args,
            shared,
            r: None,
            board: Board::new(Camera {
                center: [WORLD_W / 2.0, WORLD_H / 2.0],
                zoom: 1.0,
            }),
            script,
            clock: GpuClock::new(),
            free_at: None,
            submitted: Vec::new(),
            tail: 0,
            sharp: false,
            busy: true,
        })
    }

    fn renderer(&self, f: &Frame<'_, State>) -> anyhow::Result<TileRenderer> {
        rune::gpu::register_wgsl_compiler();
        let ms = Duration::from_millis;
        let mut r = TileRenderer::new(512, [ms(4), ms(7)], 512 << 20);
        let texture = texture(f.device, f.format, f.size);
        r.init_on(wgpu_target::Target {
            device: f.device.clone(),
            queue: f.queue.clone(),
            view: texture.create_view(&Default::default()),
            texture,
            adapter: String::new(),
            width: f.size.0,
            height: f.size.1,
        })?;
        let mut strokes = workload::generate(self.args.strokes, 42, false);
        if self.args.taper {
            workload::taper(&mut strokes);
        }
        r.load(&strokes);
        Ok(r)
    }

    /// Plays the script's next step. Returns the events that are due.
    fn step(
        &mut self,
        frame: usize,
        r: &mut TileRenderer,
    ) -> anyhow::Result<Vec<(Instant, Input)>> {
        let mut due = Vec::new();
        let ended = match &mut self.script {
            Script::None => false,
            Script::Replay { trace, next, start } => {
                // Like in the hand of a person, nothing starts before the first picture is up.
                if self.sharp || start.is_some() {
                    let start = *start.get_or_insert_with(Instant::now);
                    let now = start.elapsed();
                    while let Some((t, e)) = trace.0.get(*next).filter(|(t, _)| *t <= now) {
                        due.push((start + *t, *e));
                        *next += 1;
                    }
                }
                *next == trace.0.len()
            }
            Script::Run {
                scenario,
                cams,
                frames,
                new,
                active,
            } => {
                let at = frame.saturating_sub(WARM_UP);
                if *scenario == Scenario::Append {
                    if frame >= WARM_UP && at < *frames {
                        let (count, points) = workload::append_state(at);
                        if count - 1 > *active {
                            r.finish_live(new[*active].clone())?;
                            *active = count - 1;
                        }
                        let s = &new[*active];
                        let live = Stroke {
                            points: s.points[..points].to_vec(),
                            pressure: Vec::new(),
                            ..*s
                        };
                        r.draw_live(&live, points - 1);
                    }
                } else {
                    self.board.cam = cams.at(*scenario, at.min(*frames - 1) % scenario.frames());
                }
                at >= *frames
            }
        };
        self.tail += usize::from(ended);
        Ok(due)
    }

    fn draw(&mut self, f: &mut Frame<'_, State>) -> anyhow::Result<()> {
        let mut row = Row::new(Instant::now());
        let mut r = match self.r.take() {
            Some(r) => r,
            None => self.renderer(f)?,
        };
        let size = [f.size.0, f.size.1].map(f64::from);
        if self.board.size != size {
            r.resize(f.size.0, f.size.1);
            self.board.size = size;
        }
        self.board.scale = f.rt.env().scale.into();

        let shared = self.shared.clone();
        let mut shared = shared.borrow_mut();
        for (k, at) in self.clock.finished() {
            let i = k as usize - 1;
            let done = &mut shared.log.rows[i];
            done.finished = Some(at);
            // The GPU works on one frame after the other.
            let began = self
                .free_at
                .map_or(self.submitted[i], |t| t.max(self.submitted[i]));
            r.learn(
                done.estimate,
                at.saturating_duration_since(began).as_secs_f64(),
            );
            self.free_at = Some(at);
        }

        // Every event since the last frame, not only the latest position.
        let frame = shared.log.rows.len();
        let mut events = std::mem::take(&mut shared.queue);
        if let Some(rec) = &mut self.recorder {
            events.iter().for_each(|(at, e)| rec.note(*at, *e));
        }
        if !matches!(self.script, Script::None) {
            // A script is not disturbed by the real pointer.
            events = self.step(frame, &mut r)?;
        }
        row.events = events.len();
        row.first_event = events.first().map(|e| e.0);
        row.last_event = events.last().map(|e| e.0);
        for (_, e) in events {
            self.board.handle(e, &mut r)?;
        }
        self.board.show_live(&mut r);

        let mut encoder = f.device.create_command_encoder(&Default::default());
        let info = r.prepare(self.board.cam, &mut encoder)?;
        self.clock.watch(f.encoder, frame as u64 + 1);
        let clear = f.rt.clear_color();
        f.prepare_ui();
        f.ui.draw_with(f.encoder, f.target, clear, &mut |pass, site| {
            if site.mark == SLOT {
                r.paint(pass);
            }
        });
        // Before the window's own commands, which show what these prepare.
        let own = r.uploads().into_iter().chain([encoder.finish()]);
        f.queue.submit(own);

        self.sharp = info.sharp;
        self.busy = !info.sharp
            || self.board.drawing()
            || self.recorder.is_some()
            || !matches!(self.script, Script::None);
        self.submitted.push(Instant::now());
        row.estimate = r.estimate();
        row.missing = info.missing;
        row.sharp = info.sharp;
        row.zoom = self.board.cam.zoom;
        row.points = self.board.live_points();
        row.update_ms = f.update_ms;
        row.cpu = row.start.elapsed();
        shared.log.rows.push(row);

        let recorded = self.recorder.as_mut().and_then(Recorder::take_if_done);
        if let (Some(trace), Some(path)) = (&recorded, &self.args.record) {
            trace.save(path)?;
            println!("recorded {} events in {}", trace.0.len(), path.display());
        }
        if recorded.is_some() || self.tail > TAIL {
            if let Some(path) = &self.args.log {
                shared.log.save(path)?;
            }
            if self.args.check {
                self.check(f, &mut r)?;
            }
            std::process::exit(0);
        }
        self.r = Some(r);
        Ok(())
    }

    /// The cached picture must be the one that the strokes give when they are all drawn directly.
    fn check(&self, f: &Frame<'_, State>, r: &mut TileRenderer) -> anyhow::Result<()> {
        let mut picture = |cached: bool| -> anyhow::Result<Vec<u8>> {
            r.cached = cached;
            r.draw_into(texture(f.device, f.format, f.size));
            for _ in 0..1000 {
                let mut encoder = f.device.create_command_encoder(&Default::default());
                let sharp = r.prepare(self.board.cam, &mut encoder)?.sharp;
                let view = r.target().context("target")?.view.clone();
                r.paint(&mut encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                a: 0.0,
                                ..wgpu::Color::WHITE
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                }));
                f.queue
                    .submit(r.uploads().into_iter().chain([encoder.finish()]));
                r.target().context("target")?.finish();
                // Drawn directly, too, a stroke is coarser until its level has been built.
                if sharp {
                    return r.read_pixels();
                }
            }
            anyhow::bail!("the picture never became sharp")
        };
        let (tiles, direct) = (picture(true)?, picture(false)?);
        let pixels = || tiles.chunks_exact(4).zip(direct.chunks_exact(4));
        let off = |a: &[u8], b: &[u8]| (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0);
        let visible = pixels().filter(|(a, _)| a[..3] != [255; 3]).count();
        let wrong = pixels().filter(|(a, b)| off(a, b) > 8).count();
        // The first few, to find the cause.
        let places = pixels().enumerate().filter(|(_, (a, b))| off(a, b) > 100);
        for (i, (a, b)) in places.take(5) {
            let w = f.size.0 as usize;
            println!("  at {},{}: tiles {a:?}, direct {b:?}", i % w, i / w);
        }
        println!(
            "check at {:.3}x: {} strokes, {visible} pixels drawn, largest difference {}, {wrong} above 8",
            self.board.cam.zoom,
            r.stroke_count(),
            pixels().map(|(a, b)| off(a, b)).max().unwrap_or(0),
        );
        Ok(())
    }
}

fn texture(d: &wgpu::Device, format: wgpu::TextureFormat, size: (u32, u32)) -> wgpu::Texture {
    d.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

impl Compositor<State> for Canvas {
    fn render(&mut self, f: &mut Frame<'_, State>) {
        if let Err(e) = self.draw(f) {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
    }

    fn animating(&self) -> bool {
        self.busy
    }
}

/// By default macOS merges the moves of a fast mouse that arrive while a frame is being made.
fn deliver_every_move() {
    // SAFETY: a class method of NSEvent that takes a BOOL and returns nothing. This is the main
    // thread, and AppKit is loaded because the app links it.
    unsafe {
        let _: () = objc2::msg_send![objc2::class!(NSEvent), setMouseCoalescingEnabled: false];
    }
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse()?;
    deliver_every_move();
    let shared = state().0;
    let title = match &args.record {
        Some(p) => format!("Recording {}: 20 s from the first press", p.display()),
        None => "Strokes".into(),
    };
    let (encoded, presented) = (shared.clone(), shared.clone());
    let queue = args.queue.unwrap_or(2);
    let canvas = Canvas::new(args, shared)?;
    let spec = AppSpec::new(title, WINDOW, state, view);
    App::new(spec)
        .frame_latency(queue)
        .on_window_event(on_event)
        .on_frame_encoded(move |f| encoded.borrow_mut().log.encoded(f))
        .on_frame_presented(move |p| presented.borrow_mut().log.presented(p))
        .compositor(canvas)
        .run();
    Ok(())
}

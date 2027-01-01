//! Custom stroke renderer: one instanced quad per segment, shaped and anti-aliased in the
//! fragment shader (see `capsule.wgsl`). Retained mode keeps the points in GPU buffers, so a
//! camera move only changes a uniform and the list of draws.

mod areas;
mod fade;
mod images;
mod kit;
mod lod;
mod picture;
mod resident;
mod tiles;
mod warp;
mod worlds;

pub use images::Face;
pub use kit::Kit;
pub use lod::{Keep, LodRenderer, in_parallel};
pub use picture::{Shot, around};
pub use resident::Resident;
pub use tiles::{
    Clip, Drawn, FrameInfo, Growth, Lines, Motion, Moving, PaperLook, Pattern, TileRenderer,
};

use anyhow::Context as _;
use bench_core::{Frame, FrameStats, Mode, Renderer, Stroke};
use std::time::Instant;
use wgpu_target::{Target, trace};

/// Tells macOS how urgent this thread is. The main thread of an app is user-interactive by
/// itself; that of a command line tool is not, and gets paused for several ms now and then.
pub fn set_priority(interactive: bool) {
    #[cfg(target_os = "macos")]
    {
        const USER_INTERACTIVE: u32 = 0x21;
        const USER_INITIATED: u32 = 0x19;
        unsafe extern "C" {
            fn pthread_set_qos_class_self_np(class: u32, relative_priority: i32) -> i32;
        }
        // SAFETY: only changes the scheduling class of the calling thread.
        unsafe {
            pthread_set_qos_class_self_np(
                if interactive {
                    USER_INTERACTIVE
                } else {
                    USER_INITIATED
                },
                0,
            );
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = interactive;
}

/// Tells macOS that this thread has to finish some work in every period, as audio and display
/// threads do. Without it, a thread that sleeps between frames is sometimes woken 10 to 20 ms late.
pub fn set_frame_deadline(period: std::time::Duration, work: std::time::Duration) {
    #[cfg(target_os = "macos")]
    {
        const TIME_CONSTRAINT: u32 = 2;
        #[repr(C)]
        struct Timebase {
            numer: u32,
            denom: u32,
        }
        #[repr(C)]
        struct Policy {
            period: u32,
            computation: u32,
            constraint: u32,
            preemptible: u32,
        }
        unsafe extern "C" {
            fn mach_timebase_info(info: *mut Timebase) -> i32;
            fn pthread_self() -> *mut std::ffi::c_void;
            fn pthread_mach_thread_np(thread: *mut std::ffi::c_void) -> u32;
            fn thread_policy_set(
                thread: u32,
                flavor: u32,
                policy: *const Policy,
                count: u32,
            ) -> i32;
        }
        // SAFETY: only changes the scheduling of the calling thread; all pointers are to locals.
        unsafe {
            let mut t = Timebase { numer: 1, denom: 1 };
            mach_timebase_info(&mut t);
            let ticks = |d: std::time::Duration| {
                (d.as_nanos() as u64 * u64::from(t.denom) / u64::from(t.numer)) as u32
            };
            let policy = Policy {
                period: ticks(period),
                computation: ticks(work),
                constraint: ticks(period),
                preemptible: 1,
            };
            let err = thread_policy_set(
                pthread_mach_thread_np(pthread_self()),
                TIME_CONSTRAINT,
                &policy,
                4,
            );
            if err != 0 {
                eprintln!("no frame deadline: error {err}");
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (period, work);
}

/// `stroke_of` value past the last point. The vertex shader looks up to two points ahead.
const NONE: u32 = u32::MAX;

/// Marks the second draw of a stroke for `fs_depth`.
const EDGE_PASS: u32 = 1 << 31;

/// How strokes with alpha below 1 are kept from blending over themselves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Translucent {
    /// Like opaque strokes: only joints of neighbouring segments are handled.
    #[default]
    Plain,
    /// One depth value per stroke; the depth test rejects its second fragment.
    Depth,
    /// Maximum coverage in the target's alpha channel, then one blend per stroke.
    Coverage,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Opaque,
    Depth,
    Coverage,
}

struct Draw {
    kind: Kind,
    points: std::ops::Range<u32>,
}

/// A storage buffer that grows, keeping its content.
struct Growing {
    buffer: wgpu::Buffer,
    label: &'static str,
}

impl Growing {
    fn make(device: &wgpu::Device, label: &'static str, size: u64) -> wgpu::Buffer {
        trace::created("buffer", label, size);
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        })
    }
    fn new(device: &wgpu::Device, label: &'static str) -> Self {
        Self {
            buffer: Self::make(device, label, 1024),
            label,
        }
    }
    fn write_first(&self, t: &Target, data: &[u8]) {
        t.queue.write_buffer(&self.buffer, 0, data);
    }
    /// Makes room for `size` bytes, without keeping the content.
    fn reserve(&mut self, t: &Target, size: u64) {
        if size > self.buffer.size() {
            self.buffer = Self::make(&t.device, self.label, size);
        }
    }
    /// Writes `data` at `offset`. Returns whether the buffer was replaced by a larger one.
    fn write(&mut self, t: &Target, offset: u64, data: &[u8]) -> bool {
        let need = offset + data.len() as u64;
        let grow = need > self.buffer.size();
        if grow {
            let new = Self::make(
                &t.device,
                self.label,
                (need + need / 4).next_multiple_of(16),
            );
            // Everything before `offset`, as far as it was ever allocated.
            let keep = offset.min(self.buffer.size());
            if keep > 0 {
                let mut e = t.device.create_command_encoder(&Default::default());
                e.copy_buffer_to_buffer(&self.buffer, 0, &new, 0, Some(keep));
                t.queue.submit([e.finish()]);
            }
            self.buffer = new;
        }
        if !data.is_empty() {
            trace::uploaded(data.len());
            t.queue.write_buffer(&self.buffer, offset, data);
        }
        grow
    }
}

struct State {
    target: Target,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    /// Extra pipelines of the depth or the coverage variant, and the depth buffer.
    extra: Vec<wgpu::RenderPipeline>,
    depth: Option<wgpu::TextureView>,
    camera: wgpu::Buffer,
    points: Growing,
    stroke_of: Growing,
    styles: Growing,
    pressure: Growing,
    /// Pipelines for strokes of varying width: plain, mask, cover.
    taper: Vec<wgpu::RenderPipeline>,
    bind: wgpu::BindGroup,
}

/// A uniform buffer at binding 0 and `storages` storage buffers after it, for the vertex stage.
/// `dynamic`: the uniform buffer holds several cameras, chosen by a dynamic offset.
fn bind_group_layout(d: &wgpu::Device, storages: u32, dynamic: bool) -> wgpu::BindGroupLayout {
    let entries: Vec<_> = (0..=storages)
        .map(|binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: if binding == 0 {
                    wgpu::BufferBindingType::Uniform
                } else {
                    wgpu::BufferBindingType::Storage { read_only: true }
                },
                has_dynamic_offset: dynamic && binding == 0,
                min_binding_size: None,
            },
            count: None,
        })
        .collect();
    d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &entries,
    })
}

fn bind(
    d: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    buffers: &[&wgpu::Buffer],
) -> wgpu::BindGroup {
    let entries: Vec<_> = (0..)
        .zip(buffers)
        .map(|(binding, b)| wgpu::BindGroupEntry {
            binding,
            resource: b.as_entire_binding(),
        })
        .collect();
    trace::created("bind group", "", 0);
    d.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &entries,
    })
}

/// Like `bind`, with a window of one camera into the uniform buffer.
fn bind_camera(
    d: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    buffers: &[&wgpu::Buffer],
) -> wgpu::BindGroup {
    let entries: Vec<_> = (0..)
        .zip(buffers)
        .map(|(binding, buffer)| wgpu::BindGroupEntry {
            binding,
            resource: if binding == 0 {
                wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer,
                    offset: 0,
                    size: std::num::NonZeroU64::new(64),
                })
            } else {
                buffer.as_entire_binding()
            },
        })
        .collect();
    trace::created("bind group", "", 0);
    d.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &entries,
    })
}

/// Blend states of the coverage variant: largest coverage into the target's alpha channel, then
/// the color weighted by it, which resets it to 0.
fn coverage_blends() -> (wgpu::BlendState, wgpu::BlendState) {
    use wgpu::{BlendComponent, BlendFactor as F, BlendOperation as O};
    let c = |src_factor, dst_factor, operation| BlendComponent {
        src_factor,
        dst_factor,
        operation,
    };
    let max = c(F::One, F::One, O::Max);
    (
        wgpu::BlendState {
            color: max,
            alpha: max,
        },
        wgpu::BlendState {
            color: c(F::DstAlpha, F::OneMinusDstAlpha, O::Add),
            alpha: c(F::Zero, F::Zero, O::Add),
        },
    )
}

/// `depth`: attach a depth buffer, and whether to test and write it.
#[expect(
    clippy::too_many_arguments,
    reason = "all of them differ between the callers"
)]
/// First point and number of segments, per instance of `lod.wgsl`.
const CHUNKS: wgpu::VertexBufferLayout = wgpu::VertexBufferLayout {
    array_stride: 8,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &wgpu::vertex_attr_array![0 => Uint32x2],
};

fn pipeline(
    d: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    vs: &str,
    fs: &str,
    blend: wgpu::BlendState,
    write_mask: wgpu::ColorWrites,
    depth: Option<bool>,
) -> wgpu::RenderPipeline {
    let layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fs),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vs),
            compilation_options: Default::default(),
            buffers: if vs.starts_with("vs_lod") {
                &[Some(CHUNKS)]
            } else {
                &[]
            },
        },
        primitive: wgpu::PrimitiveState {
            topology: if vs.starts_with("vs_lod") {
                wgpu::PrimitiveTopology::TriangleList
            } else {
                wgpu::PrimitiveTopology::TriangleStrip
            },
            ..Default::default()
        },
        depth_stencil: depth.map(|test| wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(test),
            depth_compare: Some(if test {
                wgpu::CompareFunction::Greater
            } else {
                wgpu::CompareFunction::Always
            }),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(blend),
                write_mask,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Starts a pass on a white canvas with the given alpha.
fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    alpha: f64,
    depth: Option<&wgpu::TextureView>,
) -> wgpu::RenderPass<'a> {
    let white = wgpu::Color {
        a: alpha,
        ..wgpu::Color::WHITE
    };
    begin_on(encoder, view, white, depth)
}

fn begin_on<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    paper: wgpu::Color,
    depth: Option<&wgpu::TextureView>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(paper),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: depth.map(|view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(0.0),
                store: wgpu::StoreOp::Discard,
            }),
            stencil_ops: None,
        }),
        ..Default::default()
    })
}

/// Continues drawing on what is already there.
fn resume<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}

/// The canvas is opaque; its alpha channel only holds coverage while drawing.
fn opaque_pixels(target: &Target) -> anyhow::Result<Vec<u8>> {
    let mut px = target.read_pixels()?;
    px.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
    Ok(px)
}

#[derive(Default)]
pub struct CapsuleRenderer {
    state: Option<State>,
    retained: bool,
    /// First point of each stroke in the GPU buffers, plus the end.
    starts: Vec<u32>,
    points: Vec<[f32; 2]>,
    stroke_of: Vec<u32>,
    styles: Vec<[u32; 2]>,
    pressure: Vec<u16>,
    /// Some stroke has a varying width, so all go through the taper pipelines.
    tapered: bool,
    /// Alpha below 1, per stroke in the GPU buffers.
    translucent: Vec<bool>,
    variant: Translucent,
    /// Sends opaque strokes through the translucent path too.
    no_split: bool,
}

impl CapsuleRenderer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn translucent(variant: Translucent, no_split: bool) -> Self {
        Self {
            variant,
            no_split,
            ..Self::default()
        }
    }

    fn kind(&self, slot: usize) -> Kind {
        match self.variant {
            Translucent::Depth if self.no_split || self.translucent[slot] => Kind::Depth,
            Translucent::Coverage if self.no_split || self.translucent[slot] => Kind::Coverage,
            _ => Kind::Opaque,
        }
    }

    /// Adds a stroke. Opaque strokes that follow each other in the buffers share a draw.
    fn push(&self, draws: &mut Vec<Draw>, slot: usize) {
        let (a, b) = (self.starts[slot], self.starts[slot + 1]);
        let kind = self.kind(slot);
        match draws.last_mut() {
            Some(d) if kind == Kind::Opaque && d.kind == kind && d.points.end == a => {
                d.points.end = b;
            }
            _ => draws.push(Draw { kind, points: a..b }),
        }
    }

    /// Replaces the strokes from index `from` on, in the GPU buffers and in `starts`.
    fn upload<'a>(&mut self, from: usize, strokes: impl Iterator<Item = &'a Stroke>) {
        let Some(st) = &mut self.state else { return };
        self.starts.truncate(from + 1);
        self.translucent.truncate(from);
        if self.starts.is_empty() {
            self.starts.push(0);
        }
        let first = self.starts[from];
        self.points.clear();
        self.stroke_of.clear();
        self.styles.clear();
        self.pressure.clear();
        for (i, s) in strokes.enumerate() {
            self.points.extend_from_slice(&s.points);
            if self.tapered {
                let unorm = |i| (s.pressure_at(i) * 65535.0).round() as u16;
                self.pressure.extend((0..s.points.len()).map(unorm));
            }
            self.stroke_of.resize(self.points.len(), (from + i) as u32);
            self.translucent.push(s.color[3] < 255);
            self.styles
                .push([s.width.to_bits(), u32::from_le_bytes(s.color)]);
            self.starts.push(first + self.points.len() as u32);
        }
        self.points.extend([[0.0; 2]; 2]);
        self.stroke_of.extend([NONE; 2]);
        let first = u64::from(first);
        let mut grown = st
            .points
            .write(&st.target, first * 8, bytemuck::cast_slice(&self.points));
        grown |= st
            .stroke_of
            .write(&st.target, first * 4, bytemuck::cast_slice(&self.stroke_of));
        grown |= st.styles.write(
            &st.target,
            from as u64 * 8,
            bytemuck::cast_slice(&self.styles),
        );
        if self.tapered {
            // Two values share a word. The one before an odd start is not at hand, so tapered
            // strokes always upload from the beginning.
            self.pressure
                .resize(self.pressure.len().next_multiple_of(2) + 2, 0);
            grown |= st
                .pressure
                .write(&st.target, 0, bytemuck::cast_slice(&self.pressure));
        }
        if grown {
            st.bind = bind(
                &st.target.device,
                &st.layout,
                &[
                    &st.camera,
                    &st.points.buffer,
                    &st.stroke_of.buffer,
                    &st.styles.buffer,
                    &st.pressure.buffer,
                ],
            );
        }
    }
}

impl Renderer for CapsuleRenderer {
    fn name(&self) -> &'static str {
        match (self.variant, self.no_split) {
            (Translucent::Plain, _) => "capsule",
            (Translucent::Depth, false) => "capsule-depth",
            (Translucent::Depth, true) => "capsule-depth-all",
            (Translucent::Coverage, false) => "capsule-coverage",
            (Translucent::Coverage, true) => "capsule-coverage-all",
        }
    }

    fn version(&self) -> String {
        "instanced segment quads, wgpu 30.0.2/Metal".into()
    }

    fn options(&self) -> Vec<(String, String)> {
        let mut o = vec![
            (
                "anti-aliasing".into(),
                "analytic, from the distance to the segment".into(),
            ),
            (
                "level of detail".into(),
                "none, every segment is drawn at every zoom".into(),
            ),
            (
                "translucent strokes".into(),
                format!("{:?}, all strokes: {}", self.variant, self.no_split),
            ),
            ("threads".into(), "1".into()),
        ];
        if let Some(s) = &self.state {
            o.push(("adapter".into(), s.target.adapter.clone()));
        }
        o
    }

    fn init(&mut self, width: u32, height: u32) -> anyhow::Result<()> {
        let target = Target::new(width, height, wgpu::TextureUsages::RENDER_ATTACHMENT)?;
        let d = &target.device;
        let shader = d.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("capsule"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(include_str!("capsule.wgsl"), include_str!("taper.wgsl")).into(),
            ),
        });
        let layout = bind_group_layout(d, 4, false);
        let depth = self.variant == Translucent::Depth;
        let format = target.texture.format();
        let make = |vs: &str, fs: &str, blend, write_mask, test: bool| {
            pipeline(
                d,
                &shader,
                &layout,
                format,
                vs,
                fs,
                blend,
                write_mask,
                depth.then_some(test),
            )
        };
        use wgpu::ColorWrites as W;
        let over = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
        let (mask, cover) = coverage_blends();
        let coverage = self.variant == Translucent::Coverage;
        // The coverage variant needs the target's alpha to stay 0 between strokes.
        let write = if coverage { W::COLOR } else { W::ALL };
        let main = make("vs", "fs", over, write, false);
        let extra = match self.variant {
            Translucent::Plain => Vec::new(),
            Translucent::Depth => vec![make("vs", "fs_depth", over, W::ALL, true)],
            Translucent::Coverage => vec![
                make("vs", "fs_mask", mask, W::ALPHA, false),
                make("vs", "fs_cover", cover, W::ALL, false),
            ],
        };
        let mut taper = Vec::new();
        if !depth {
            taper.push(make("vs_taper", "fs_taper", over, write, false));
        }
        if coverage {
            taper.push(make("vs_taper", "fs_taper_mask", mask, W::ALPHA, false));
            taper.push(make("vs_taper", "fs_taper_cover", cover, W::ALL, false));
        }
        let depth = depth.then(|| {
            d.create_texture(&wgpu::TextureDescriptor {
                label: Some("depth"),
                size: target.texture.size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default())
        });
        let camera = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("camera"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let points = Growing::new(d, "points");
        let stroke_of = Growing::new(d, "stroke_of");
        let styles = Growing::new(d, "styles");
        let pressure = Growing::new(d, "pressure");
        let bind = bind(
            d,
            &layout,
            &[
                &camera,
                &points.buffer,
                &stroke_of.buffer,
                &styles.buffer,
                &pressure.buffer,
            ],
        );
        self.state = Some(State {
            target,
            pipeline: main,
            layout,
            extra,
            depth,
            camera,
            points,
            stroke_of,
            styles,
            pressure,
            taper,
            bind,
        });
        Ok(())
    }

    fn load(&mut self, strokes: &[Stroke], mode: Mode) {
        self.retained = mode == Mode::Retained;
        self.tapered = strokes.iter().any(|s| !s.pressure.is_empty());
        self.starts.clear();
        if self.retained {
            self.upload(0, strokes.iter());
        }
    }

    fn render(&mut self, frame: &Frame) -> anyhow::Result<FrameStats> {
        let t0 = Instant::now();
        let mut draws: Vec<Draw> = Vec::new();
        if self.retained {
            if let Some(from) = frame.changed_from {
                let from = if self.tapered { 0 } else { from as usize };
                self.upload(from, frame.strokes[from..].iter());
            }
            for &i in frame.visible {
                self.push(&mut draws, i as usize);
            }
        } else {
            self.starts.clear();
            self.upload(0, frame.visible.iter().map(|&i| &frame.strokes[i as usize]));
            for slot in 0..frame.visible.len() {
                self.push(&mut draws, slot);
            }
        }
        let st = self.state.as_ref().context("init not called")?;
        let m = frame.world_to_px.map(|v| v as f32);
        let size = [st.target.width as f32, st.target.height as f32];
        let camera = [m[0], m[1], m[2], m[3], m[4], m[5], size[0], size[1]];
        st.target
            .queue
            .write_buffer(&st.camera, 0, bytemuck::bytes_of(&camera));
        let mut encoder = st.target.device.create_command_encoder(&Default::default());
        {
            let alpha = if self.variant == Translucent::Coverage {
                0.0
            } else {
                1.0
            };
            let mut pass = begin(&mut encoder, &st.target.view, alpha, st.depth.as_ref());
            let (plain, extra) = match st.taper.split_first() {
                Some((plain, extra)) if self.tapered => (plain, extra),
                _ => (&st.pipeline, st.extra.as_slice()),
            };
            pass.set_pipeline(plain);
            pass.set_bind_group(0, &st.bind, &[]);
            let mut current = Kind::Opaque;
            for Draw { kind, points } in draws {
                // One segment fewer than points.
                let segments = points.start..points.end.max(points.start + 1) - 1;
                if kind != current && kind != Kind::Coverage {
                    pass.set_pipeline(if kind == Kind::Opaque {
                        plain
                    } else {
                        &extra[0]
                    });
                }
                current = kind;
                match kind {
                    Kind::Opaque => pass.draw(0..4, segments),
                    Kind::Depth => {
                        pass.draw(0..4, segments.clone());
                        pass.draw(0..4, segments.start | EDGE_PASS..segments.end | EDGE_PASS);
                    }
                    Kind::Coverage => {
                        for p in extra {
                            pass.set_pipeline(p);
                            pass.draw(0..4, segments.clone());
                        }
                    }
                }
            }
        }
        let t1 = Instant::now();
        st.target.queue.submit([encoder.finish()]);
        Ok(FrameStats {
            cpu_encode: t1 - t0,
            cpu_submit: t1.elapsed(),
            gpu: None,
            batches: 1,
        })
    }

    fn finish(&mut self) {
        if let Some(st) = &self.state {
            st.target.finish();
        }
    }

    fn read_pixels(&mut self) -> anyhow::Result<Vec<u8>> {
        opaque_pixels(&self.state.as_ref().context("init not called")?.target)
    }

    fn gpu_memory_bytes(&self) -> Option<u64> {
        self.state.as_ref()?.target.gpu_memory_bytes()
    }
}

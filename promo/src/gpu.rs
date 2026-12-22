//! Draws a picture of the film: several moments of the shutter being open are added up, so what moves
//! is blurred like in a camera, then light spreads a little.

use anyhow::Context as _;
use bytemuck::{Pod, Zeroable};

pub const W: u32 = 1920;
pub const H: u32 = 1080;
const FLOAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const LEVELS: usize = 6;
pub const ATLAS: u32 = 4096;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct One {
    pub p: [[f32; 2]; 4],
    pub w: [f32; 4],
    pub data: [f32; 4],
    pub color: [f32; 4],
    pub uv: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Look {
    pub bloom: f32,
    /// Red and blue drift apart towards the edges.
    pub split: f32,
    /// How dark the corners are.
    pub dark: f32,
    pub grain: f32,
    pub flash: [f32; 4],
    pub seed: f32,
    pub level: f32,
    pub warp: f32,
    pub pad: f32,
}

pub struct Moment {
    pub back: [f32; 3],
    pub all: Vec<One>,
}

pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    scene: wgpu::TextureView,
    sum: wgpu::TextureView,
    out: wgpu::Texture,
    out_view: wgpu::TextureView,
    glow: Vec<wgpu::TextureView>,
    draw: wgpu::RenderPipeline,
    draw_bind: wgpu::BindGroup,
    add: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    last: wgpu::RenderPipeline,
    binds: Binds,
    look: wgpu::Buffer,
    quads: wgpu::Buffer,
    read: wgpu::Buffer,
}

struct Binds {
    add: wgpu::BindGroup,
    down: Vec<wgpu::BindGroup>,
    up: Vec<wgpu::BindGroup>,
    last: wgpu::BindGroup,
}

fn linear(c: f32) -> f64 {
    let c = f64::from(c);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

impl Gpu {
    /// `atlas`: straight RGBA, `ATLAS` pixels wide and high.
    pub fn new(atlas: &[u8]) -> anyhow::Result<Self> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                required_limits: adapter.limits(),
                ..Default::default()
            }))?;
        let texture = |w: u32, h: u32, format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        use wgpu::TextureUsages as U;
        let both = U::RENDER_ATTACHMENT | U::TEXTURE_BINDING;
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let scene = view(&texture(W, H, FLOAT, both));
        let sum = view(&texture(W, H, FLOAT, both));
        let glow: Vec<_> = (1..=LEVELS as u32)
            .map(|i| view(&texture(W >> i, H >> i, FLOAT, both)))
            .collect();
        let out = texture(
            W,
            H,
            wgpu::TextureFormat::Rgba8Unorm,
            U::RENDER_ATTACHMENT | U::COPY_SRC,
        );
        let picture = texture(
            ATLAS,
            ATLAS,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            U::TEXTURE_BINDING | U::COPY_DST,
        );
        queue.write_texture(
            picture.as_image_copy(),
            atlas,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(ATLAS * 4),
                rows_per_image: None,
            },
            picture.size(),
        );
        let buffer = |size: u64, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        use wgpu::BufferUsages as B;
        let frame = buffer(16, B::UNIFORM | B::COPY_DST);
        queue.write_buffer(
            &frame,
            0,
            bytemuck::cast_slice(&[W as f32, H as f32, 0.0, 0.0]),
        );
        let look = buffer(48, B::UNIFORM | B::COPY_DST);
        let quads = buffer(64 << 20, B::VERTEX | B::COPY_DST);
        let read = buffer(u64::from(W * H * 4), B::MAP_READ | B::COPY_DST);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let module = |s: &str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(s.into()),
            })
        };
        let (drawing, post) = (
            module(include_str!("scene.wgsl")),
            module(include_str!("post.wgsl")),
        );
        let attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4];
        let layout = [wgpu::VertexBufferLayout {
            array_stride: size_of::<One>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &attributes,
        }];
        let pipeline = |m: &wgpu::ShaderModule, fs: &str, format, blend, lines: bool| {
            let buffers: Vec<_> = if lines {
                layout.iter().cloned().map(Some).collect()
            } else {
                vec![]
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: None,
                vertex: wgpu::VertexState {
                    module: m,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology: if lines {
                        wgpu::PrimitiveTopology::TriangleStrip
                    } else {
                        wgpu::PrimitiveTopology::TriangleList
                    },
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: m,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let plus = |factor| {
            let c = wgpu::BlendComponent {
                src_factor: factor,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            };
            Some(wgpu::BlendState { color: c, alpha: c })
        };
        let draw = pipeline(
            &drawing,
            "fs",
            FLOAT,
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            true,
        );
        let add = pipeline(
            &post,
            "copy",
            FLOAT,
            plus(wgpu::BlendFactor::Constant),
            false,
        );
        let down = pipeline(&post, "down", FLOAT, None, false);
        let up = pipeline(&post, "up", FLOAT, plus(wgpu::BlendFactor::One), false);
        let last = pipeline(&post, "last", wgpu::TextureFormat::Rgba8Unorm, None, false);
        let bind = |p: &wgpu::RenderPipeline, entries: &[(u32, wgpu::BindingResource)]| {
            let entries: Vec<_> = entries
                .iter()
                .map(|(binding, resource)| wgpu::BindGroupEntry {
                    binding: *binding,
                    resource: resource.clone(),
                })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &p.get_bind_group_layout(0),
                entries: &entries,
            })
        };
        use wgpu::BindingResource as Res;
        let atlas_view = view(&picture);
        let draw_bind = bind(
            &draw,
            &[
                (0, frame.as_entire_binding()),
                (1, Res::TextureView(&atlas_view)),
                (2, Res::Sampler(&sampler)),
            ],
        );
        let single = |p: &wgpu::RenderPipeline, v: &wgpu::TextureView| {
            bind(p, &[(0, Res::TextureView(v)), (2, Res::Sampler(&sampler))])
        };
        let binds = Binds {
            add: single(&add, &scene),
            down: (0..LEVELS)
                .map(|i| single(&down, if i == 0 { &sum } else { &glow[i - 1] }))
                .collect(),
            up: (1..LEVELS).map(|i| single(&up, &glow[i])).collect(),
            last: bind(
                &last,
                &[
                    (0, Res::TextureView(&sum)),
                    (1, Res::TextureView(&glow[0])),
                    (2, Res::Sampler(&sampler)),
                    (3, look.as_entire_binding()),
                ],
            ),
        };
        let out_view = view(&out);
        Ok(Self {
            scene,
            sum,
            out,
            out_view,
            glow,
            draw,
            draw_bind,
            add,
            down,
            up,
            last,
            binds,
            look,
            quads,
            read,
            device,
            queue,
        })
    }

    /// RGBA, row by row.
    pub fn picture(&self, moments: &[Moment], look: &Look) -> anyhow::Result<Vec<u8>> {
        self.queue
            .write_buffer(&self.look, 0, bytemuck::bytes_of(look));
        let pass = |e: &mut wgpu::CommandEncoder,
                    to: &wgpu::TextureView,
                    clear: Option<wgpu::Color>,
                    f: &mut dyn FnMut(&mut wgpu::RenderPass)| {
            let load = clear.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear);
            let mut p = e.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: to,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            f(&mut p);
        };
        let share = 1.0 / moments.len() as f64;
        for (i, m) in moments.iter().enumerate() {
            anyhow::ensure!(
                size_of_val(&m.all[..]) <= 64 << 20,
                "too much in one picture"
            );
            self.queue
                .write_buffer(&self.quads, 0, bytemuck::cast_slice(&m.all));
            let mut e = self.device.create_command_encoder(&Default::default());
            let [r, g, b] = m.back.map(linear);
            pass(
                &mut e,
                &self.scene,
                Some(wgpu::Color { r, g, b, a: 1.0 }),
                &mut |p| {
                    p.set_pipeline(&self.draw);
                    p.set_bind_group(0, &self.draw_bind, &[]);
                    p.set_vertex_buffer(0, self.quads.slice(..));
                    p.draw(0..4, 0..m.all.len() as u32);
                },
            );
            let clear = (i == 0).then_some(wgpu::Color::BLACK);
            pass(&mut e, &self.sum, clear, &mut |p| {
                p.set_pipeline(&self.add);
                p.set_blend_constant(wgpu::Color {
                    r: share,
                    g: share,
                    b: share,
                    a: share,
                });
                p.set_bind_group(0, &self.binds.add, &[]);
                p.draw(0..3, 0..1);
            });
            // Each moment uses the same buffer.
            self.queue.submit([e.finish()]);
        }
        let mut e = self.device.create_command_encoder(&Default::default());
        for i in 0..LEVELS {
            pass(&mut e, &self.glow[i], Some(wgpu::Color::BLACK), &mut |p| {
                p.set_pipeline(&self.down);
                p.set_bind_group(0, &self.binds.down[i], &[]);
                p.draw(0..3, 0..1);
            });
        }
        for i in (0..LEVELS - 1).rev() {
            pass(&mut e, &self.glow[i], None, &mut |p| {
                p.set_pipeline(&self.up);
                p.set_bind_group(0, &self.binds.up[i], &[]);
                p.draw(0..3, 0..1);
            });
        }
        pass(&mut e, &self.out_view, Some(wgpu::Color::BLACK), &mut |p| {
            p.set_pipeline(&self.last);
            p.set_bind_group(0, &self.binds.last, &[]);
            p.draw(0..3, 0..1);
        });
        e.copy_texture_to_buffer(
            self.out.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.read,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(W * 4),
                    rows_per_image: None,
                },
            },
            self.out.size(),
        );
        self.queue.submit([e.finish()]);
        let slice = self.read.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .context("the GPU")?;
        let out = slice.get_mapped_range()?.to_vec();
        self.read.unmap();
        Ok(out)
    }
}

//! Custom stroke renderer: one instanced quad per segment, shaped and anti-aliased in the
//! fragment shader (see `capsule.wgsl`). Retained mode keeps the points in GPU buffers, so a
//! camera move only changes a uniform and the list of draws.

use anyhow::Context as _;
use bench_core::{Frame, FrameStats, Mode, Renderer, Stroke};
use std::time::Instant;
use wgpu_target::Target;

/// `stroke_of` value past the last point. The vertex shader looks up to two points ahead.
const NONE: u32 = u32::MAX;

/// A storage buffer that grows, keeping its content.
struct Growing {
    buffer: wgpu::Buffer,
    label: &'static str,
}

impl Growing {
    fn make(device: &wgpu::Device, label: &'static str, size: u64) -> wgpu::Buffer {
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
        Self { buffer: Self::make(device, label, 1024), label }
    }
    /// Writes `data` at `offset`. Returns whether the buffer was replaced by a larger one.
    fn write(&mut self, t: &Target, offset: u64, data: &[u8]) -> bool {
        let need = offset + data.len() as u64;
        let grow = need > self.buffer.size();
        if grow {
            let new = Self::make(&t.device, self.label, (need + need / 4).next_multiple_of(16));
            if offset > 0 {
                let mut e = t.device.create_command_encoder(&Default::default());
                e.copy_buffer_to_buffer(&self.buffer, 0, &new, 0, Some(offset));
                t.queue.submit([e.finish()]);
            }
            self.buffer = new;
        }
        if !data.is_empty() {
            t.queue.write_buffer(&self.buffer, offset, data);
        }
        grow
    }
}

struct State {
    target: Target,
    pipeline: wgpu::RenderPipeline,
    camera: wgpu::Buffer,
    points: Growing,
    stroke_of: Growing,
    styles: Growing,
    bind: wgpu::BindGroup,
}

impl State {
    fn bind(
        device: &wgpu::Device,
        pipeline: &wgpu::RenderPipeline,
        buffers: [&wgpu::Buffer; 4],
    ) -> wgpu::BindGroup {
        let entries: Vec<_> = (0..)
            .zip(buffers)
            .map(|(binding, b)| wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() })
            .collect();
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        })
    }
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
}

impl CapsuleRenderer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the strokes from index `from` on, in the GPU buffers and in `starts`.
    fn upload<'a>(&mut self, from: usize, strokes: impl Iterator<Item = &'a Stroke>) {
        let Some(st) = &mut self.state else { return };
        self.starts.truncate(from + 1);
        if self.starts.is_empty() {
            self.starts.push(0);
        }
        let first = self.starts[from];
        self.points.clear();
        self.stroke_of.clear();
        self.styles.clear();
        for (i, s) in strokes.enumerate() {
            self.points.extend_from_slice(&s.points);
            self.stroke_of.resize(self.points.len(), (from + i) as u32);
            self.styles.push([s.width.to_bits(), u32::from_le_bytes(s.color)]);
            self.starts.push(first + self.points.len() as u32);
        }
        self.points.extend([[0.0; 2]; 2]);
        self.stroke_of.extend([NONE; 2]);
        let first = u64::from(first);
        let mut grown = st.points.write(&st.target, first * 8, bytemuck::cast_slice(&self.points));
        grown |= st.stroke_of.write(&st.target, first * 4, bytemuck::cast_slice(&self.stroke_of));
        grown |= st.styles.write(&st.target, from as u64 * 8, bytemuck::cast_slice(&self.styles));
        if grown {
            st.bind = State::bind(
                &st.target.device,
                &st.pipeline,
                [&st.camera, &st.points.buffer, &st.stroke_of.buffer, &st.styles.buffer],
            );
        }
    }
}

impl Renderer for CapsuleRenderer {
    fn name(&self) -> &'static str {
        "capsule"
    }

    fn version(&self) -> String {
        "instanced segment quads, wgpu 30.0.2/Metal".into()
    }

    fn options(&self) -> Vec<(String, String)> {
        let mut o = vec![
            ("anti-aliasing".into(), "analytic, from the distance to the segment".into()),
            ("level of detail".into(), "none, every segment is drawn at every zoom".into()),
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
        let shader = d.create_shader_module(wgpu::include_wgsl!("capsule.wgsl"));
        let premultiplied = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
        let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("capsule"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target.texture.format(),
                    blend: Some(premultiplied),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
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
        let bind =
            State::bind(d, &pipeline, [&camera, &points.buffer, &stroke_of.buffer, &styles.buffer]);
        self.state = Some(State { target, pipeline, camera, points, stroke_of, styles, bind });
        Ok(())
    }

    fn load(&mut self, strokes: &[Stroke], mode: Mode) {
        self.retained = mode == Mode::Retained;
        self.starts.clear();
        if self.retained {
            self.upload(0, strokes.iter());
        }
    }

    fn render(&mut self, frame: &Frame) -> anyhow::Result<FrameStats> {
        let t0 = Instant::now();
        // Point ranges to draw. Strokes that follow each other in the buffers merge into one.
        let mut draws: Vec<(u32, u32)> = Vec::new();
        if self.retained {
            if let Some(from) = frame.changed_from {
                self.upload(from as usize, frame.strokes[from as usize..].iter());
            }
            for &i in frame.visible {
                let (a, b) = (self.starts[i as usize], self.starts[i as usize + 1]);
                match draws.last_mut() {
                    Some(d) if d.1 == a => d.1 = b,
                    _ => draws.push((a, b)),
                }
            }
        } else {
            self.starts.clear();
            self.upload(0, frame.visible.iter().map(|&i| &frame.strokes[i as usize]));
            draws.push((0, *self.starts.last().unwrap_or(&0)));
        }
        let st = self.state.as_ref().context("init not called")?;
        let m = frame.world_to_px.map(|v| v as f32);
        let size = [st.target.width as f32, st.target.height as f32];
        let camera = [m[0], m[1], m[2], m[3], m[4], m[5], size[0], size[1]];
        st.target.queue.write_buffer(&st.camera, 0, bytemuck::bytes_of(&camera));
        let mut encoder = st.target.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &st.target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&st.pipeline);
            pass.set_bind_group(0, &st.bind, &[]);
            for (a, b) in draws {
                // One segment fewer than points.
                pass.draw(0..4, a..b.max(a + 1) - 1);
            }
        }
        let t1 = Instant::now();
        st.target.queue.submit([encoder.finish()]);
        Ok(FrameStats { cpu_encode: t1 - t0, cpu_submit: t1.elapsed(), gpu: None, batches: 1 })
    }

    fn finish(&mut self) {
        if let Some(st) = &self.state {
            st.target.finish();
        }
    }

    fn read_pixels(&mut self) -> anyhow::Result<Vec<u8>> {
        self.state.as_ref().context("init not called")?.target.read_pixels()
    }

    fn gpu_memory_bytes(&self) -> Option<u64> {
        self.state.as_ref()?.target.gpu_memory_bytes()
    }
}

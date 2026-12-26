//! Paints the way between two views that are too far away from each other to fly there.

use crate::kit::Kit;
use wgpu_target::Target;

/// Bytes of `Warp` in warp.wgsl, with what is left at its end.
const BYTES: u64 = 32;

/// Faster than this, of the most, the pictures are computed smaller.
const FAST: f64 = 0.07;
/// How many times smaller, with so many pixels per point. The glass of a phone is so fine that nobody sees it, and its
/// graphics chip has less to give.
pub(crate) fn smaller(scale: f64) -> u32 {
    if scale > 2.4 { 3 } else { 2 }
}

pub(crate) struct Warper {
    /// All at once, the pictures alone, and the lines over them.
    pipelines: [wgpu::RenderPipeline; 3],
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
}

/// What `Warp` in warp.wgsl has besides the size.
#[derive(Clone, Copy)]
pub(crate) struct Step {
    pub way: f64,
    /// 0 to 1, by the clock.
    pub time: f64,
    pub dark: bool,
    pub scale: f64,
}

impl Step {
    /// How much of the way is done, and how fast it goes. It begins and ends at rest, and is fastest in the middle.
    fn way(&self) -> [f64; 2] {
        let t = self.time.clamp(0.0, 1.0);
        // One dives in faster and faster, and rises quickly and then floats.
        let t = t.powf(1.0 + 0.22 * self.way);
        let at = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        [at, 16.0 * (t * (1.0 - t)).powi(2)]
    }

    pub fn is_fast(&self) -> bool {
        self.way != 0.0 && self.way()[1] > FAST
    }

    /// How many times it looks at a picture for each pixel, about.
    pub fn looks(&self) -> f64 {
        if self.way == 0.0 {
            2.0
        } else if self.is_fast() {
            22.0 / f64::from(smaller(self.scale).pow(2)) + 1.0
        } else {
            10.0
        }
    }
}

impl Warper {
    /// `page`: the layout of a picture and its sampler.
    pub fn new(target: &Target, page: &wgpu::BindGroupLayout, kit: &Kit) -> Self {
        let d = &target.device;
        let (own, pipelines) = kit.once("warp", target.texture.format(), || {
            let shader = d.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("warp"),
                source: wgpu::ShaderSource::Wgsl(
                    concat!(include_str!("theme.wgsl"), include_str!("warp.wgsl")).into(),
                ),
            });
            let own = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("warp"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
            let layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("warp"),
                bind_group_layouts: &[Some(page), Some(page), Some(&own)],
                immediate_size: 0,
            });
            let pipelines = ["fs_warp", "fs_smear", "fs_over"].map(|entry| {
                d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("warp"),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some("vs_warp"),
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
                        entry_point: Some(entry),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: target.texture.format(),
                            blend: None,
                            write_mask: wgpu::ColorWrites::COLOR,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            });
            (own, pipelines)
        });
        let uniform = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("warp"),
            size: BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            bind: crate::bind(d, &own, &[&uniform]),
            pipelines,
            uniform,
        }
    }

    pub fn write(&self, target: &Target, s: Step) {
        let [at, speed] = s.way();
        let f = |v: f64| (v as f32).to_bits();
        let all = [
            f(f64::from(target.width)),
            f(f64::from(target.height)),
            f(s.way),
            f(at),
            f(speed),
            u32::from(s.dark),
            f(s.scale.max(0.5)),
            0,
        ];
        target
            .queue
            .write_buffer(&self.uniform, 0, bytemuck::cast_slice(&all));
    }

    /// `small`: what `smear` has painted, if it goes fast.
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass,
        old: &wgpu::BindGroup,
        new: &wgpu::BindGroup,
        small: Option<&wgpu::BindGroup>,
    ) {
        match small {
            Some(small) => self.paint(pass, 2, small, new),
            None => self.paint(pass, 0, old, new),
        }
    }

    pub fn smear(&self, pass: &mut wgpu::RenderPass, old: &wgpu::BindGroup, new: &wgpu::BindGroup) {
        self.paint(pass, 1, old, new);
    }

    fn paint(
        &self,
        pass: &mut wgpu::RenderPass,
        which: usize,
        old: &wgpu::BindGroup,
        new: &wgpu::BindGroup,
    ) {
        pass.set_pipeline(&self.pipelines[which]);
        pass.set_bind_group(0, old, &[]);
        pass.set_bind_group(1, new, &[]);
        pass.set_bind_group(2, &self.bind, &[]);
        pass.draw(0..4, 0..1);
    }
}

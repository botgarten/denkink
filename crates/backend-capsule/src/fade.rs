//! Lets the picture as it was go away softly over the new one: over all of it, or like a hand that
//! shades from one corner of a box to the other.

use crate::kit::Kit;
use wgpu_target::Target;

/// Bytes of `Fade` in fade.wgsl.
const BYTES: u64 = 48;
/// How soft the edge is that goes over a box, as a part of its diagonal.
const SOFT: f64 = 0.22;

pub(crate) struct Fader {
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
}

/// Sets the alpha of a tile back to 0.
pub(crate) struct Wiper(wgpu::RenderPipeline);

impl Wiper {
    pub fn new(target: &Target, kit: &Kit) -> Self {
        Self::with(target, kit, "wipe", "fs_wipe")
    }

    /// Makes everything opaque instead.
    pub fn cover(target: &Target, kit: &Kit) -> Self {
        Self::with(target, kit, "cover", "fs_cover")
    }

    fn with(target: &Target, kit: &Kit, name: &'static str, entry: &str) -> Self {
        let d = &target.device;
        Self(kit.once(name, target.texture.format(), || {
            let shader = d.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("wipe"),
                source: wgpu::ShaderSource::Wgsl(include_str!("wipe.wgsl").into()),
            });
            let layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("wipe"),
                bind_group_layouts: &[],
                immediate_size: 0,
            });
            d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("wipe"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_wipe"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target.texture.format(),
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALPHA,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        }))
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        pass.set_pipeline(&self.0);
        pass.draw(0..3, 0..1);
    }
}

/// px: left, top, width, height.
pub(crate) type Rect = [f64; 4];

impl Fader {
    /// `page`: the layout of a picture and its sampler.
    pub fn new(target: &Target, page: &wgpu::BindGroupLayout, kit: &Kit) -> Self {
        let d = &target.device;
        let (own, pipeline) = kit.once("fade", target.texture.format(), || {
            let shader = d.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("fade"),
                source: wgpu::ShaderSource::Wgsl(include_str!("fade.wgsl").into()),
            });
            let own = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("fade"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
            let layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("fade"),
                bind_group_layouts: &[Some(page), Some(&own)],
                immediate_size: 0,
            });
            let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("fade"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_fade"),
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
                    entry_point: Some("fs_fade"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target.texture.format(),
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::COLOR,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            });
            (own, pipeline)
        });
        let uniform = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fade"),
            size: BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            bind: crate::bind(d, &own, &[&uniform]),
            pipeline,
            uniform,
        }
    }

    pub fn write(&self, target: &Target, rect: Rect, gone: f64, over: Option<Rect>) {
        let size = [target.width, target.height].map(f64::from);
        let soft = if over.is_some() { SOFT } else { 0.0 };
        let b = over.unwrap_or_default();
        let [x, y, w, h] = rect;
        let all = [
            x, y, w, h, size[0], size[1], gone, soft, b[0], b[1], b[2], b[3],
        ];
        let all = all.map(|v| v as f32);
        target
            .queue
            .write_buffer(&self.uniform, 0, bytemuck::cast_slice(&all));
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass, page: &wgpu::BindGroup) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, page, &[]);
        pass.set_bind_group(1, &self.bind, &[]);
        pass.draw(0..4, 0..1);
    }
}

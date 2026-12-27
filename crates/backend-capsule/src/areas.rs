//! What is inside of strokes, on the GPU: triangles, made once for each stroke that has something there.

use crate::kit::Kit;
use crate::lod::Item;
use bench_core::{
    Part, Stroke,
    area::{self, Area, outward},
};
use std::collections::HashMap;
use wgpu_target::Target;

/// The number of what is inside of the live stroke.
pub(crate) const LIVE_AREA: u32 = u32::MAX - 100;

struct Mesh {
    corners: wgpu::Buffer,
    count: u32,
}

pub(crate) struct Areas {
    pipeline: wgpu::RenderPipeline,
    camera: wgpu::BindGroup,
    /// By the number of the stroke.
    all: HashMap<u32, Mesh>,
}

/// As in areas.wgsl: eight floats and a color.
type Corner = [u32; 9];

/// What a stroke shows besides its line, and its color.
fn of(s: &Stroke) -> Option<(Area, [u8; 4])> {
    let e = s.extra.as_ref()?;
    if let Some(Part::Area(a)) = &e.part {
        return Some(((**a).clone(), s.color));
    }
    let fill = e.fill?;
    Some((area::of(s, fill), fill.shown(s.color)))
}

fn corners(a: &Area, origin: [f32; 2], color: [u8; 4]) -> Vec<Corner> {
    let color = u32::from_le_bytes(color);
    let corner = |p: [f64; 2], n: [f64; 2], side: f64, radius: f64| -> Corner {
        let at = [0, 1].map(|i| p[i] - f64::from(origin[i]));
        let v = [at[0], at[1], n[0], n[1], side, radius].map(|v| (v as f32).to_bits());
        let o = origin.map(f32::to_bits);
        [v[0], v[1], v[2], v[3], v[4], v[5], o[0], o[1], color]
    };
    let mut out = Vec::new();
    for f in &a.faces {
        for k in 1..f.len() - 1 {
            out.extend([f[0], f[k], f[k + 1]].map(|p| corner(p, [0.0; 2], 0.0, 0.0)));
        }
    }
    let mut band = |[a, b]: [[f64; 2]; 2], from: f64, radius: f64| {
        let n = outward([a, b]);
        let [p, q, r, s] = [(a, from), (b, from), (b, 1.0), (a, 1.0)];
        let six = [p, q, r, r, s, p];
        out.extend(six.map(|(p, side)| corner(p, n, side, radius)));
    };
    a.rims.iter().for_each(|&r| band(r, 0.0, 0.0));
    a.lines.iter().for_each(|&l| band(l, -1.0, a.radius));
    out
}

impl Areas {
    pub fn new(target: &Target, camera: &wgpu::Buffer, kit: &Kit) -> Self {
        let d = &target.device;
        let (layout, pipeline) = kit.once("areas", target.texture.format(), || {
            let shader = d.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("areas"),
                source: wgpu::ShaderSource::Wgsl(
                    concat!(include_str!("theme.wgsl"), include_str!("areas.wgsl")).into(),
                ),
            });
            let layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("areas"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
            let pipeline_layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("areas"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let attributes = [0, 1, 2, 3, 4].map(|i| wgpu::VertexAttribute {
                format: if i == 4 {
                    wgpu::VertexFormat::Unorm8x4
                } else {
                    wgpu::VertexFormat::Float32x2
                },
                offset: u64::from(i) * 8,
                shader_location: i,
            });
            let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("areas"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_area"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<Corner>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &attributes,
                    })],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_area"),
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
            (layout, pipeline)
        });
        Self {
            camera: crate::bind_camera(d, &layout, &[camera]),
            pipeline,
            all: HashMap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.all.clear();
    }

    pub fn remove(&mut self, id: u32) {
        self.all.remove(&id);
    }

    /// Gets what is inside of a stroke ready. True if there is something.
    pub fn add(&mut self, target: &Target, id: u32, item: &Item) -> bool {
        self.put(target, id, &item.stroke, item.origin)
    }

    pub fn put(&mut self, target: &Target, id: u32, s: &Stroke, origin: [f32; 2]) -> bool {
        self.all.remove(&id);
        let Some((area, color)) = of(s) else {
            return false;
        };
        let corners = corners(&area, origin, color);
        if corners.is_empty() {
            return false;
        }
        let bytes: &[u8] = bytemuck::cast_slice(&corners);
        let buffer = target.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("area"),
            size: bytes.len() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        target.queue.write_buffer(&buffer, 0, bytes);
        let mesh = Mesh {
            corners: buffer,
            count: corners.len() as u32,
        };
        self.all.insert(id, mesh);
        true
    }

    pub fn has(&self, id: u32) -> bool {
        self.all.contains_key(&id)
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass, camera: u32, id: u32) {
        let Some(mesh) = self.all.get(&id) else {
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.camera, &[camera]);
        pass.set_vertex_buffer(0, mesh.corners.slice(..));
        pass.draw(0..mesh.count, 0..1);
    }
}

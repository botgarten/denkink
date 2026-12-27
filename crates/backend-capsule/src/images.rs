//! Images on the GPU: a texture for each, however many strokes show it, and four corners per stroke.

use crate::kit::Kit;
use crate::lod::Item;
use bench_core::ImageData;
use std::collections::HashMap;
use std::sync::{Arc, Weak};
use wgpu_target::Target;

struct Quad {
    corners: wgpu::Buffer,
    of: usize,
}

pub(crate) struct Images {
    pipeline: wgpu::RenderPipeline,
    /// Only notes where they are, see `Brief::pale`.
    ink: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    camera: wgpu::BindGroup,
    textures: HashMap<usize, (Weak<ImageData>, wgpu::BindGroup)>,
    /// By the number of the stroke.
    quads: HashMap<u32, Quad>,
    /// Plain ones over everything: their corners, and the texture for each color.
    faces: Vec<(wgpu::Buffer, [u8; 4])>,
    colors: HashMap<[u8; 4], wgpu::BindGroup>,
}

/// Numbers from here on are not strokes but faces.
const FACES: u32 = u32::MAX - 64;

/// A plain face over everything, with four corners in the order of their way around it.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub corners: [[f64; 2]; 4],
    pub color: [u8; 4],
}

fn corners(
    target: &Target,
    [a, b, c, e]: [[f32; 2]; 4],
    [u0, v0, u1, v1]: [f32; 4],
    o: [f32; 2],
) -> wgpu::Buffer {
    let corners: Vec<f32> = [(a, u0, v0), (b, u1, v0), (e, u0, v1), (c, u1, v1)]
        .into_iter()
        .flat_map(|(p, u, v)| [p[0] - o[0], p[1] - o[1], u, v, o[0], o[1]])
        .collect();
    let buffer = target.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("corners"),
        size: 96,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bytes = bytemuck::cast_slice(&corners);
    target.queue.write_buffer(&buffer, 0, bytes);
    buffer
}

/// Premultiplied, and every following size half as large.
fn sizes(d: &ImageData) -> Vec<([u32; 2], Vec<u8>)> {
    let pre = |p: &[u8; 4]| {
        let a = u32::from(p[3]);
        let mul = |v: u8| ((u32::from(v) * a + 127) / 255) as u8;
        [mul(p[0]), mul(p[1]), mul(p[2]), p[3]]
    };
    let first: Vec<u8> = d.rgba.as_chunks::<4>().0.iter().flat_map(pre).collect();
    let mut all = vec![([d.width, d.height], first)];
    while let Some(([w, h], from)) = all.last().filter(|(s, _)| s[0].max(s[1]) > 1) {
        let (w, h) = (*w as usize, *h as usize);
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut to = vec![0u8; nw * nh * 4];
        for y in 0..nh {
            let rows = [y * 2, (y * 2 + 1).min(h - 1)];
            for x in 0..nw {
                let columns = [x * 2, (x * 2 + 1).min(w - 1)];
                for c in 0..4 {
                    let at =
                        |r: usize, k: usize| u32::from(from[(rows[r] * w + columns[k]) * 4 + c]);
                    let sum = at(0, 0) + at(0, 1) + at(1, 0) + at(1, 1);
                    to[(y * nw + x) * 4 + c] = ((sum + 2) / 4) as u8;
                }
            }
        }
        all.push(([nw as u32, nh as u32], to));
    }
    all
}

impl Images {
    pub fn new(target: &Target, camera: &wgpu::Buffer, kit: &Kit) -> Self {
        let d = &target.device;
        let (layouts, [pipeline, ink]) = kit.once("images", target.texture.format(), || {
            let shader = d.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("images"),
                source: wgpu::ShaderSource::Wgsl(include_str!("images.wgsl").into()),
            });
            let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
                binding,
                visibility,
                ty,
                count: None,
            };
            let layouts = [
                vec![entry(
                    0,
                    wgpu::ShaderStages::VERTEX_FRAGMENT,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: None,
                    },
                )],
                vec![
                    entry(
                        0,
                        wgpu::ShaderStages::FRAGMENT,
                        wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                    ),
                    entry(
                        1,
                        wgpu::ShaderStages::FRAGMENT,
                        wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    ),
                ],
            ]
            .map(|entries| {
                d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("images"),
                    entries: &entries,
                })
            });
            let pipeline_layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("images"),
                bind_group_layouts: &layouts.each_ref().map(Some),
                immediate_size: 0,
            });
            let attributes = [0, 1, 2].map(|i| wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: u64::from(i) * 8,
                shader_location: i,
            });
            let (mask, _) = crate::coverage_blends();
            let over = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
            let pipelines = [
                (over, wgpu::ColorWrites::COLOR),
                (mask, wgpu::ColorWrites::ALPHA),
            ]
            .map(|(blend, write_mask)| {
                d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("images"),
                    layout: Some(&pipeline_layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some("vs_image"),
                        compilation_options: Default::default(),
                        buffers: &[Some(wgpu::VertexBufferLayout {
                            array_stride: 24,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &attributes,
                        })],
                    },
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleStrip,
                        ..Default::default()
                    },
                    depth_stencil: None,
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some("fs_image"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: target.texture.format(),
                            blend: Some(blend),
                            write_mask,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            });
            (layouts, pipelines)
        });
        let sampler = d.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let [first, layout] = layouts;
        let camera = crate::bind_camera(d, &first, &[camera]);
        Self {
            pipeline,
            ink,
            layout,
            sampler,
            camera,
            textures: HashMap::new(),
            quads: HashMap::new(),
            faces: Vec::new(),
            colors: HashMap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.quads.clear();
    }

    pub fn remove(&mut self, id: u32) {
        self.quads.remove(&id);
        self.textures.retain(|_, (d, _)| d.strong_count() > 0);
    }

    /// Gets the image of a stroke ready, if it has one.
    pub fn add(&mut self, target: &Target, id: u32, item: &Item) {
        let Some(image) = item.stroke.image() else {
            return;
        };
        let of = Arc::as_ptr(&image.data) as usize;
        // The same address can belong to another image after the first one is gone.
        self.textures.retain(|_, (d, _)| d.strong_count() > 0);
        if !self.textures.contains_key(&of) {
            let bind = self.texture(target, &image.data);
            self.textures
                .insert(of, (Arc::downgrade(&image.data), bind));
        }
        let [a, b, c, e] = item.stroke.points[..] else {
            return;
        };
        let corners = corners(target, [a, b, c, e], image.uv, item.origin);
        self.quads.insert(id, Quad { corners, of });
    }

    /// Shows plain faces instead of those from before. Returns the numbers to draw them with.
    pub fn show(&mut self, target: &Target, faces: &[Face]) -> std::ops::Range<u32> {
        self.faces.clear();
        for f in faces {
            if !self.colors.contains_key(&f.color) {
                let one = ImageData {
                    width: 1,
                    height: 1,
                    rgba: f.color.to_vec(),
                    file: Vec::new(),
                };
                let bind = self.texture(target, &one);
                self.colors.insert(f.color, bind);
            }
            let p = f.corners.map(|p| p.map(|v| v as f32));
            let corners = corners(target, p, [0.0, 0.0, 1.0, 1.0], p[0]);
            self.faces.push((corners, f.color));
        }
        FACES..FACES + faces.len() as u32
    }

    fn texture(&self, target: &Target, d: &ImageData) -> wgpu::BindGroup {
        let sizes = sizes(d);
        let extent = |[width, height]: [u32; 2]| wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = target.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("image"),
            size: extent([d.width, d.height]),
            mip_level_count: sizes.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (level, (size, px)) in (0..).zip(&sizes) {
            target.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                px,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size[0] * 4),
                    rows_per_image: None,
                },
                extent(*size),
            );
        }
        if sizes[0].1.len() > 1 << 20 {
            // Otherwise the next frame has to pass on the photos of a whole drawing at once.
            target.queue.submit([]);
        }
        let view = texture.create_view(&Default::default());
        target.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("image"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }

    /// `ink`: only notes where it is.
    pub fn draw(&self, pass: &mut wgpu::RenderPass, camera: u32, id: u32, ink: bool) {
        let found = if id >= FACES {
            let face = self.faces.get((id - FACES) as usize);
            face.and_then(|(corners, color)| Some((corners, self.colors.get(color)?)))
        } else {
            let q = self.quads.get(&id);
            q.and_then(|q| Some((&q.corners, &self.textures.get(&q.of)?.1)))
        };
        let Some((corners, bind)) = found else { return };
        pass.set_pipeline(if ink { &self.ink } else { &self.pipeline });
        pass.set_bind_group(0, &self.camera, &[camera]);
        pass.set_bind_group(1, bind, &[]);
        pass.set_vertex_buffer(0, corners.slice(..));
        pass.draw(0..4, 0..1);
    }
}

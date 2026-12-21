//! Keeps large buffers and textures mapped for the GPU.
//!
//! macOS unmaps what no command has used for a second or so. The next command that uses it waits
//! until all of it is mapped again, 5 to 15 ms for a document of 100,000 strokes. That hit the frame
//! in which a stroke was finished, because drawing it only needs small buffers.

/// Reading 4 bytes of each of them counts as use.
pub struct Resident {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) buffers: Vec<wgpu::Buffer>,
    pub(crate) textures: Vec<wgpu::Texture>,
    /// Takes what is read. Nobody looks at it.
    pub(crate) sink: wgpu::Buffer,
}

impl Resident {
    pub(crate) fn sink(device: &wgpu::Device) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sink"),
            size: 16,
            usage: wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    pub(crate) fn record(&self, encoder: &mut wgpu::CommandEncoder) {
        for b in &self.buffers {
            encoder.copy_buffer_to_buffer(b, 0, &self.sink, 0, Some(4));
        }
        for t in &self.textures {
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: t,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &self.sink,
                    layout: wgpu::TexelCopyBufferLayout::default(),
                },
                wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    /// For a window that draws no frames at the moment. Call it several times per second, from any
    /// thread.
    pub fn touch(&self) {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.record(&mut encoder);
        self.queue.submit([encoder.finish()]);
    }
}

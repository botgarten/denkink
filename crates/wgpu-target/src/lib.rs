//! Device, offscreen RGBA8 target, blocking wait and readback shared by the wgpu backends.

use anyhow::anyhow;

pub mod gpu_time;
pub mod trace;

pub struct Target {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub adapter: String,
    pub width: u32,
    pub height: u32,
}

impl Target {
    /// `usage` is added to `COPY_SRC`. The device gets the adapter's maximum limits.
    pub fn new(width: u32, height: u32, usage: wgpu::TextureUsages) -> anyhow::Result<Self> {
        Self::with_limits(width, height, usage, None)
    }

    /// `limits`: what to ask for instead of the adapter's maximum.
    pub fn with_limits(
        width: u32,
        height: u32,
        usage: wgpu::TextureUsages,
        limits: Option<wgpu::Limits>,
    ) -> anyhow::Result<Self> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|e| anyhow!("no wgpu adapter: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("stroke-bench"),
            required_limits: limits.unwrap_or_else(|| adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| anyhow!("no wgpu device: {e}"))?;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: usage | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let info = adapter.get_info();
        Ok(Self {
            view: texture.create_view(&wgpu::TextureViewDescriptor::default()),
            adapter: format!("{} ({:?})", info.name, info.backend),
            device,
            queue,
            texture,
            width,
            height,
        })
    }

    /// Blocks until all submitted work is done.
    pub fn finish(&self) {
        self.queue.on_submitted_work_done(|| {});
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("wgpu poll failed");
    }

    pub fn read_pixels(&self) -> anyhow::Result<Vec<u8>> {
        let (w, h) = (self.width, self.height);
        let bpr = (w * 4).next_multiple_of(256);
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(bpr) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bpr),
                    rows_per_image: None,
                },
            },
            self.texture.size(),
        );
        self.queue.submit([enc.finish()]);
        buf.slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("map failed"));
        self.device.poll(wgpu::PollType::wait_indefinitely())?;
        let data = buf
            .slice(..)
            .get_mapped_range()
            .map_err(|e| anyhow!("map failed: {e:?}"))?;
        Ok(data
            .chunks_exact(bpr as usize)
            .flat_map(|r| r[..w as usize * 4].to_vec())
            .collect())
    }

    pub fn gpu_memory_bytes(&self) -> Option<u64> {
        self.device
            .generate_allocator_report()
            .map(|r| r.total_allocated_bytes)
    }
}

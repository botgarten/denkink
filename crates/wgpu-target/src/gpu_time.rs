//! When the GPU really started and ended a frame, from Metal's own records. `Target::finish` also
//! waits for a system thread to report the end, which can come many ms late.

#[cfg(target_os = "macos")]
use objc2::{rc::Retained, runtime::ProtocolObject};
#[cfg(target_os = "macos")]
use objc2_metal::MTLCommandBuffer;

/// Seconds, all on the clock that the system calls uptime.
#[derive(Clone, Copy, Debug)]
pub struct Span {
    pub submitted: f64,
    pub start: f64,
    pub end: f64,
    pub reported: f64,
}

/// The first and the last command buffer of a frame.
#[derive(Default)]
pub struct Watch {
    #[cfg(target_os = "macos")]
    buffers: Vec<Retained<ProtocolObject<dyn MTLCommandBuffer>>>,
    submitted: f64,
}

// SAFETY: only the pointers to command buffers keep it on one thread. They are counted atomically, Metal lets any thread
// use a command buffer as long as only one does at a time, and nothing here is shared.
unsafe impl Send for Watch {}

impl Watch {
    /// Submits a frame between two empty command buffers, whose times mark its start and end. wgpu
    /// does not allow a look at the command buffers it fills itself.
    pub fn submit(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: impl IntoIterator<Item = wgpu::CommandBuffer>,
    ) {
        #[cfg(target_os = "macos")]
        self.buffers.clear();
        let before = self.marker(device);
        let after = self.marker(device);
        queue.submit([before].into_iter().chain(frame).chain([after]));
        self.submitted = now();
    }

    fn marker(&mut self, device: &wgpu::Device) -> wgpu::CommandBuffer {
        #[cfg_attr(not(feature = "hal"), allow(unused_mut))]
        let mut encoder = device.create_command_encoder(&Default::default());
        #[cfg(all(target_os = "macos", feature = "hal"))]
        // SAFETY: only takes another reference to the command buffer.
        unsafe {
            encoder.as_hal_mut::<wgpu::hal::api::Metal, _, _>(|e| {
                use objc2::Message as _;
                if let Some(b) = e.and_then(|e| e.raw_command_buffer()) {
                    self.buffers.push(b.retain());
                }
            });
        }
        encoder.finish()
    }

    /// Whether the frame is done, without waiting.
    pub fn done(&self) -> bool {
        #[cfg(target_os = "macos")]
        return self
            .buffers
            .last()
            .is_some_and(|b| b.status() == objc2_metal::MTLCommandBufferStatus::Completed);
        #[cfg(not(target_os = "macos"))]
        true
    }

    /// Call it once the frame is done.
    pub fn take(&mut self) -> Option<Span> {
        #[cfg(target_os = "macos")]
        {
            let reported = now();
            let span = Some(Span {
                submitted: self.submitted,
                start: self.buffers.first()?.GPUStartTime(),
                end: self.buffers.last()?.GPUEndTime(),
                reported,
            });
            self.buffers.clear();
            span
        }
        #[cfg(not(target_os = "macos"))]
        None
    }
}

fn now() -> f64 {
    #[cfg(target_os = "macos")]
    {
        let mut t = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: writes into the struct above.
        unsafe { libc::clock_gettime(libc::CLOCK_UPTIME_RAW, &mut t) };
        t.tv_sec as f64 + t.tv_nsec as f64 / 1e9
    }
    #[cfg(not(target_os = "macos"))]
    0.0
}

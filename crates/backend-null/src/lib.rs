//! Draws nothing. Its frame times are the harness overhead.

use bench_core::{Frame, FrameStats, Mode, Renderer, Stroke};
use std::{hint::black_box, time::Instant};

#[derive(Default)]
pub struct NullRenderer {
    size: usize,
}

impl Renderer for NullRenderer {
    fn name(&self) -> &'static str {
        "null"
    }
    fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").into()
    }
    fn options(&self) -> Vec<(String, String)> {
        Vec::new()
    }
    fn init(&mut self, width: u32, height: u32) -> anyhow::Result<()> {
        self.size = (width * height * 4) as usize;
        Ok(())
    }
    fn load(&mut self, _: &[Stroke], _: Mode) {}
    fn render(&mut self, frame: &Frame) -> anyhow::Result<FrameStats> {
        let t = Instant::now();
        black_box(frame.visible.len());
        Ok(FrameStats {
            cpu_encode: t.elapsed(),
            batches: 1,
            ..Default::default()
        })
    }
    fn finish(&mut self) {}
    fn read_pixels(&mut self) -> anyhow::Result<Vec<u8>> {
        Ok(vec![255; self.size])
    }
    fn gpu_memory_bytes(&self) -> Option<u64> {
        None
    }
}

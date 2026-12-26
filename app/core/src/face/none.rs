//! Where nobody has written it yet, there are no faces.

use anyhow::bail;
use rune::NativeSurface;
use std::sync::Arc;

#[derive(Clone)]
pub struct Picture;

impl Picture {
    pub fn show(&self, _: &NativeSurface, _: u64) -> anyhow::Result<()> {
        Ok(())
    }
}

pub type Give = Arc<dyn Fn(Picture) + Send + Sync>;

pub struct Camera;

impl Camera {
    pub fn open(_: Give) -> anyhow::Result<Self> {
        bail!("Denkink cannot use the camera here yet")
    }
}

pub struct Packer;

impl Packer {
    pub fn new(_: u32, _: u32) -> anyhow::Result<Self> {
        bail!("Denkink cannot send pictures here yet")
    }

    pub fn limit(&self, _: u32, _: u32) {}

    pub fn pack(&mut self, p: &Picture, _: bool) -> anyhow::Result<(Picture, Option<Vec<u8>>)> {
        Ok((p.clone(), None))
    }
}

#[derive(Default)]
pub struct Unpacker;

impl Unpacker {
    pub fn unpack(&mut self, _: &[u8]) -> anyhow::Result<Option<Picture>> {
        bail!("Denkink cannot show pictures here yet")
    }
}

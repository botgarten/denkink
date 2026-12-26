//! Opening a drawing, see `denkink_core::opens`.

use crate::Shared;
use crate::canvas::{Canvas, tile_memory};
use anyhow::Context as _;
use backend_capsule::TileRenderer;
use denkink_core::library::Spot;
use denkink_core::opens::{self, Coming};
use std::path::PathBuf;

fn memory(size: [f64; 2]) -> u64 {
    tile_memory(size.map(|v| v as u32).into())
}

impl Canvas {
    /// `then`: where to go in it.
    pub fn begin_to_open(
        &mut self,
        path: PathBuf,
        then: Option<(String, Spot)>,
        first: bool,
        l: &mut Shared,
    ) -> anyhow::Result<()> {
        let gpu = self.gpu.clone().context("there is no graphics card")?;
        let size = self.board.size;
        let mut c = Coming::begin(gpu, self.format, size, memory(size), path, l.waking());
        (c.then, c.first) = (then, first);
        l.opens = Some(c.shown());
        self.coming = Some(c);
        l.wake();
        Ok(())
    }

    /// The graphics card is another one now, and what was made for the one before is of no use.
    pub fn open_again(&mut self, l: &mut Shared) -> anyhow::Result<()> {
        match self.coming.take() {
            Some(c) => self.begin_to_open(c.path, c.then, c.first, l),
            None => Ok(()),
        }
    }

    /// Shows the drawing once it is there. True: one is still on its way.
    pub fn still_opens(&mut self, l: &mut Shared, r: &mut TileRenderer) -> bool {
        let Some(c) = &self.coming else { return false };
        // Until then the logo moves, and after that the drawing is there.
        l.wake();
        let Some(done) = c.look() else { return true };
        let c = self.coming.take().expect("seen above");
        l.opens = None;
        let size = self.board.size;
        let b = &mut self.board;
        let took = done.and_then(|new| {
            let store = l.store.as_mut().context("no folder")?;
            // The phone may have been turned meanwhile.
            opens::take(b, new, size, memory(size), store, r)?;
            c.then.map_or(Ok(()), |to| opens::visit(b, &to, store, r))
        });
        if let Err(e) = took {
            // What was here before is still here. A drawing that cannot be read stays as it is.
            l.note = Some(if c.first {
                format!("Could not open the last drawing: {e:#}")
            } else {
                format!("That did not work: {e:#}")
            });
        }
        self.told = self.board.changes;
        let gpu = self.gpu.clone();
        self.list(l, gpu.as_ref());
        false
    }
}

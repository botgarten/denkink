//! Opening a drawing. Reading a large one takes a second or more, so another thread does it with a renderer of its own,
//! while the logo shows that something happens.

use crate::Shared;
use crate::canvas::{Canvas, tile_memory};
use anyhow::Context as _;
use backend_capsule::TileRenderer;
use denkink_core::desk::{self, Read};
use denkink_core::library::Spot;
use denkink_core::picture::Gpu;
use denkink_core::store::title_of;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Instant;

/// What the page shows of it.
#[derive(Clone)]
pub struct Opens {
    pub name: String,
    pub since: Instant,
    /// The app has just begun, so there is nothing else to be seen.
    pub first: bool,
}

pub struct Coming {
    path: PathBuf,
    then: Option<(String, Spot)>,
    first: bool,
    done: Receiver<anyhow::Result<(TileRenderer, Read)>>,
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
        let format = self.format;
        let size = self.board.size.map(|v| v as u32);
        let (tell, done) = channel();
        let (wake, of) = (l.waking(), path.clone());
        std::thread::spawn(move || {
            let read = || {
                let Gpu { device, queue, kit } = &gpu;
                let size = (size[0].max(1), size[1].max(1));
                let mut r = desk::renderer(device, queue, format, size, tile_memory(size), kit)?;
                let read = desk::read(of, &mut r)?;
                Ok((r, read))
            };
            // If nobody waits for it any more, it is not needed.
            let _ = tell.send(read());
            wake();
        });
        l.opens = Some(Opens {
            name: title_of(&path),
            since: Instant::now(),
            first,
        });
        self.coming = Some(Coming {
            path,
            then,
            first,
            done,
        });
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
        let done = match c.done.try_recv() {
            Ok(done) => done,
            Err(TryRecvError::Empty) => {
                // The logo moves.
                l.wake();
                return true;
            }
            Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("reading it has failed")),
        };
        let c = self.coming.take().expect("seen above");
        l.opens = None;
        if let Err(e) = done.and_then(|(new, read)| self.take(new, read, c.then, l, r)) {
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
        l.wake();
        false
    }

    fn take(
        &mut self,
        new: TileRenderer,
        read: Read,
        then: Option<(String, Spot)>,
        l: &mut Shared,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        let store = l.store.as_mut().context("no folder")?;
        *r = new;
        // The phone may have been turned meanwhile.
        let size = self.board.size.map(|v| v as u32);
        r.resize(size[0], size[1]);
        r.limit_tiles(tile_memory((size[0], size[1])));
        desk::seat(&mut self.board, read, store, r);
        self.board.show_paper(r);
        store.remember()?;
        match then {
            Some((name, spot)) => self.visit(&name, &spot, l, r),
            None => Ok(()),
        }
    }

    pub fn visit(
        &mut self,
        name: &str,
        spot: &Spot,
        l: &mut Shared,
        r: &mut TileRenderer,
    ) -> anyhow::Result<()> {
        let before = self.board.changes;
        self.board.visit(name, spot, r)?;
        // A layer that was hidden is shown now.
        if let Some(store) = l.store.as_mut().filter(|_| self.board.changes != before) {
            store.note_change();
        }
        Ok(())
    }

    /// Tests have the time.
    #[cfg(test)]
    pub fn wait_for_it(&mut self) {
        if let Some(c) = &mut self.coming {
            let done = c.done.recv().expect("a drawing");
            let (tell, again) = channel();
            tell.send(done).expect("nobody else has it");
            c.done = again;
        }
    }
}

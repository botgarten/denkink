//! Opening a drawing while the window goes on. Reading a large one takes a second or so, thus another thread does it with
//! a renderer of its own, and the logo shows that something happens.

use crate::board::Board;
use crate::desk::{self, Read};
use crate::library::Spot;
use crate::picture::Gpu;
use crate::store::{Store, title_of};
use backend_capsule::TileRenderer;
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

type Done = anyhow::Result<(TileRenderer, Read)>;

/// A drawing on its way.
pub struct Coming {
    pub path: PathBuf,
    /// Where to go in it.
    pub then: Option<(String, Spot)>,
    pub first: bool,
    done: Receiver<Done>,
}

impl Coming {
    /// `size`: of the window, in pixels. `memory`: what tiles may take. `wake`: called once it is there.
    pub fn begin(
        gpu: Gpu,
        format: wgpu::TextureFormat,
        size: [f64; 2],
        memory: u64,
        path: PathBuf,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        let (tell, done) = channel();
        let of = path.clone();
        std::thread::spawn(move || {
            let read = || {
                let size = size.map(|v| (v as u32).max(1)).into();
                let mut r =
                    desk::renderer(&gpu.device, &gpu.queue, format, size, memory, &gpu.kit)?;
                let read = desk::read(of, &mut r)?;
                Ok((r, read))
            };
            // If nobody waits for it any more, it is not needed.
            let _ = tell.send(read());
            wake();
        });
        Self {
            path,
            then: None,
            first: false,
            done,
        }
    }

    pub fn shown(&self) -> Opens {
        Opens {
            name: title_of(&self.path),
            since: Instant::now(),
            first: self.first,
        }
    }

    /// None: it is not there yet.
    pub fn look(&self) -> Option<Done> {
        match self.done.try_recv() {
            Ok(done) => Some(done),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(anyhow::anyhow!("reading it has failed"))),
        }
    }

    /// Until it is there. For tests, which have the time.
    pub fn wait(&mut self) {
        if let Ok(done) = self.done.recv() {
            let (tell, again) = channel();
            let _ = tell.send(done);
            self.done = again;
        }
    }
}

/// Goes over to the drawing that has come. `size` and `memory` as they are by now.
pub fn take(
    b: &mut Board,
    (new, read): (TileRenderer, Read),
    size: [f64; 2],
    memory: u64,
    store: &mut Store,
    r: &mut TileRenderer,
) -> anyhow::Result<()> {
    *r = new;
    r.resize(size[0] as u32, size[1] as u32);
    r.limit_tiles(memory);
    desk::seat(b, read, store, r);
    b.show_paper(r);
    store.remember()
}

/// Goes to something in the drawing that is open.
pub fn visit(
    b: &mut Board,
    (name, spot): &(String, Spot),
    store: &mut Store,
    r: &mut TileRenderer,
) -> anyhow::Result<()> {
    let before = b.changes;
    b.visit(name, spot, r)?;
    // A layer that was hidden is shown now.
    if b.changes != before {
        store.note_change();
    }
    Ok(())
}

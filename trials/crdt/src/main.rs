//! What does it cost to keep a drawing in a CRDT library? See README.md.
//!
//!   crdt-trial run  own|loro|automerge|yrs  whole|parts  hand|generated  [STROKES]
//!   crdt-trial app  hand|generated  [STROKES]      the same strokes as the app writes them today
//!   crdt-trial check [SEED] [ROUNDS] [WHO]         does everybody end up with the same drawing?

mod check;
mod data;
mod loros;
mod memory;
mod merges;
mod own;
mod run;
mod yjs;

// The file format and the smoothing of the app, as they are.
#[allow(dead_code)]
#[path = "../../../app/core/src/doc.rs"]
mod doc;
#[allow(dead_code)]
#[path = "../../../app/core/src/file.rs"]
mod file;
#[allow(dead_code)]
#[path = "../../../app/core/src/smooth.rs"]
mod smooth;

/// What the two above need of the rest of the app.
mod photo {
    use bench_core::ImageData;
    use std::sync::Arc;

    pub fn read(_: Vec<u8>) -> anyhow::Result<Arc<ImageData>> {
        anyhow::bail!("there are no images in this trial")
    }

    pub fn unreadable(file: Vec<u8>) -> Arc<ImageData> {
        Arc::new(ImageData {
            width: 1,
            height: 1,
            rgba: vec![0; 4],
            file,
        })
    }
}

#[allow(dead_code)]
mod input {
    use std::time::Duration;

    #[derive(Clone, Copy)]
    pub enum Input {
        Move([f64; 2]),
        Primary(bool),
        Other,
    }

    pub struct Trace(pub Vec<(Duration, Input)>);
}

use data::{Edit, Id, Order, Thing};
use std::sync::Arc;

#[global_allocator]
static MEMORY: memory::Counting = memory::Counting;

/// One participant with a copy of the drawing.
pub trait Replica: Sized {
    const NAME: &str;

    /// `parts`: the order, the look and the shape of a stroke change on their own. Otherwise a stroke is
    /// one piece, and of two changes to it the later one counts.
    fn new(author: u32, parts: bool) -> Self;
    /// From here on, `undo` works.
    fn track(&mut self) {}
    /// One change by this participant. Returns the message for the others.
    fn change(&mut self, edits: &[Edit]) -> Vec<u8>;
    /// Takes a message, and says which strokes are different now.
    fn receive(&mut self, b: &[u8]) -> Vec<Id>;
    /// Takes back the last change by this participant. None if the library has nothing for it.
    fn undo(&mut self) -> Option<Vec<u8>> {
        None
    }
    /// What this one has seen.
    fn version(&mut self) -> Vec<u8>;
    /// A message with everything that somebody at `version` has not seen.
    fn since(&mut self, version: &[u8]) -> Vec<u8>;
    /// `short`: without anything that is only history. Empty if that is not possible.
    fn save(&mut self, short: bool) -> Vec<u8>;
    fn load(b: &[u8], author: u32, parts: bool) -> Self;
    fn get(&self, id: Id) -> Option<Arc<Thing>>;
    /// All strokes, bottom first.
    fn all(&self) -> Vec<(Order, Id, Arc<Thing>)>;
}

/// A stroke that is kept in one piece, after a change to it.
pub fn edited((order, thing): (Order, Thing), e: &Edit) -> Option<(Order, Thing)> {
    Some(match e {
        Edit::Shape(_, t) => (order, t.with_look(&thing.look())),
        Edit::Look(_, l) => (order, thing.with_look(l)),
        Edit::Order(_, o) => (o.clone(), thing),
        Edit::Add(..) | Edit::Remove(_) => return None,
    })
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let number = |i: usize, or: usize| args.get(i).map_or(Ok(or), |v| v.parse());
    match args[..] {
        ["run", which, how, strokes, ..] => {
            let (parts, n) = (how == "parts", number(4, 100_000)?);
            match which {
                "own" => run::run::<own::Own>(parts, strokes, n),
                "loro" => run::run::<loros::Loro>(parts, strokes, n),
                "automerge" => run::run::<merges::Automerge>(parts, strokes, n),
                "yrs" => run::run::<yjs::Yrs>(parts, strokes, n),
                _ => anyhow::bail!("who is {which}?"),
            }
        }
        ["app", strokes, ..] => run::app(strokes, number(2, 100_000)?),
        ["check", ..] => {
            let only = args.get(3).copied().unwrap_or_default();
            check::check(number(1, 1)? as u64, number(2, 20)?, only)
        }
        _ => anyhow::bail!("see the first lines of main.rs"),
    }
    Ok(())
}

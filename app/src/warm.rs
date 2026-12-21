//! Keeps the document mapped for the GPU between strokes, see `backend_capsule::Resident`.

use backend_capsule::Resident;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Shared = Arc<Mutex<Option<(Resident, Instant)>>>;

/// Uses everything large now and then, for a while after the last frame.
pub struct Warmer(Shared);

impl Warmer {
    pub fn new(every: Duration) -> Self {
        let shared = Shared::default();
        let theirs = shared.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(every);
                let mut now = theirs.lock().expect("resident");
                match &*now {
                    Some((r, until)) if Instant::now() < *until => r.touch(),
                    // Nothing happens for long: the memory may go.
                    _ => *now = None,
                }
            }
        });
        Self(shared)
    }

    /// The window has nothing to draw. Goes on for this long.
    pub fn rest(&self, r: Option<Resident>, keep: Duration) {
        *self.0.lock().expect("resident") = r.map(|r| (r, Instant::now() + keep));
    }

    /// The window draws again, and its frames do it themselves.
    pub fn stop(&self) {
        *self.0.lock().expect("resident") = None;
    }
}

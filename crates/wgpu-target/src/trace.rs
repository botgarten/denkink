//! What a frame spent its time on, for finding long frames. One frame at a time, per thread.
//! Cheap enough to stay on: a clock read per phase and a counter per upload.

use std::{cell::RefCell, time::Instant};

#[derive(Default)]
pub struct Frame {
    /// Name, ms, and ms that this thread was running, in order. A gap between the two means that
    /// the thread waited or was not scheduled.
    pub phases: Vec<(&'static str, f64, f64)>,
    /// GPU resources created, as "kind label" and bytes.
    pub created: Vec<(String, u64)>,
    pub uploads: u32,
    pub uploaded: u64,
    /// Whatever else helps to explain the frame.
    pub notes: Vec<(&'static str, f64)>,
}

struct State {
    last: Instant,
    cpu: f64,
    frame: Frame,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// CPU time of this thread in ms. Windows counts it in steps of about 16 ms.
#[cfg(windows)]
fn thread_ms() -> f64 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut std::ffi::c_void;
        fn GetThreadTimes(
            thread: *mut std::ffi::c_void,
            created: *mut u64,
            ended: *mut u64,
            kernel: *mut u64,
            user: *mut u64,
        ) -> i32;
    }
    let mut t = [0u64; 4];
    let [created, ended, kernel, user] = &mut t;
    // SAFETY: a FILETIME is 64 bits, and all four are written.
    unsafe { GetThreadTimes(GetCurrentThread(), created, ended, kernel, user) };
    (t[2] + t[3]) as f64 / 1e4
}

/// CPU time of this thread in ms.
#[cfg(not(windows))]
fn thread_ms() -> f64 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: writes into the struct above.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
    t.tv_sec as f64 * 1e3 + t.tv_nsec as f64 / 1e6
}

fn with(f: impl FnOnce(&mut State)) {
    STATE.with_borrow_mut(|s| s.as_mut().map(f));
}

/// Starts a frame and forgets the previous one.
pub fn start() {
    STATE.set(Some(State {
        last: Instant::now(),
        cpu: thread_ms(),
        frame: Frame::default(),
    }));
}

/// Ends a phase: everything since the last call belongs to `name`.
pub fn phase(name: &'static str) {
    with(|s| {
        let (now, cpu) = (Instant::now(), thread_ms());
        let wall = (now - s.last).as_secs_f64() * 1e3;
        s.frame.phases.push((name, wall, cpu - s.cpu));
        (s.last, s.cpu) = (now, cpu);
    });
}

pub fn created(kind: &str, label: &str, bytes: u64) {
    with(|s| s.frame.created.push((format!("{kind} {label}"), bytes)));
}

pub fn uploaded(bytes: usize) {
    with(|s| {
        s.frame.uploads += 1;
        s.frame.uploaded += bytes as u64;
    });
}

pub fn note(name: &'static str, value: f64) {
    with(|s| s.frame.notes.push((name, value)));
}

pub fn take() -> Frame {
    STATE.take().map(|s| s.frame).unwrap_or_default()
}

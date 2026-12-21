//! One line per frame, with the times when the GPU finished it and when it was on the screen.

use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_metal::{MTLCreateSystemDefaultDevice, MTLDevice as _, MTLSharedEvent};
use rune::{FrameEncoded, FrameOutcome, FramePresented};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct Row {
    pub start: Instant,
    /// When each input event of this frame arrived.
    pub events: Vec<Instant>,
    pub cpu: Duration,
    pub update_ms: f64,
    /// The renderer's own estimate of the frame's GPU time, ns.
    pub estimate: f64,
    pub missing: u32,
    pub sharp: bool,
    pub zoom: f64,
    pub points: usize,
    pub finished: Option<Instant>,
    /// When the GPU began, and when it was done with what the window's own picture needs. Only with
    /// `--steps`.
    pub steps: [Option<Instant>; 2],
    seq: Option<u64>,
    aimed: Option<Instant>,
    /// When the window had handed the frame to the GPU.
    encoded: Option<Instant>,
    presented: Option<Instant>,
}

impl Row {
    pub fn new(start: Instant) -> Self {
        Self {
            start,
            events: Vec::new(),
            cpu: Duration::ZERO,
            update_ms: 0.0,
            estimate: 0.0,
            missing: 0,
            sharp: false,
            zoom: 0.0,
            points: 0,
            finished: None,
            steps: [None; 2],
            seq: None,
            aimed: None,
            encoded: None,
            presented: None,
        }
    }
}

#[derive(Default)]
pub struct Log {
    pub rows: Vec<Row>,
}

impl Log {
    pub fn encoded(&mut self, f: &FrameEncoded) {
        if f.outcome() != FrameOutcome::Drawn {
            return;
        }
        if let Some(r) = self.rows.last_mut().filter(|r| r.seq.is_none()) {
            r.seq = Some(f.seq());
            r.aimed = f.presents_at();
            r.encoded = Some(Instant::now());
        }
    }

    pub fn presented(&mut self, p: &FramePresented) {
        let recent = self.rows.iter_mut().rev().take(100);
        for r in recent {
            if r.seq == Some(p.seq()) {
                r.presented = p.presented_at();
                return;
            }
        }
    }

    /// When a frame that began at `now` would have begun, had it been exactly on time, and the time
    /// between two frames. `None` until the window has drawn enough frames in a row to tell.
    pub fn on_time(&self, now: Instant) -> Option<(Instant, Duration)> {
        const FRAMES: usize = 60;
        let rows = self.rows.iter().rev().take(FRAMES);
        let mut ahead: Vec<_> = rows
            .filter_map(|r| r.aimed?.checked_duration_since(r.start))
            .collect();
        let mut aimed = self.rows.iter().rev().filter_map(|r| r.aimed);
        let (last, before) = (aimed.next()?, aimed.next()?);
        let step = last.checked_duration_since(before)?;
        if ahead.len() < FRAMES - 5 || step.is_zero() {
            return None;
        }
        ahead.sort_unstable();
        let mut start = last - ahead[ahead.len() / 2];
        while start + step / 2 < now {
            start += step;
        }
        Some((start, step))
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        let mut s = String::from(
            "start_ms,events,first_event_ms,last_event_ms,events_ms,cpu_ms,update_ms,estimate_ms,total_ms,\
             missing,sharp,zoom,points,aimed_ms,presented_ms,gpu_start_ms,gpu_own_ms,encoded_ms\n",
        );
        let Some(first) = self.rows.first().map(|r| r.start) else {
            anyhow::bail!("no frames");
        };
        // Relative to the frame's start. Empty if unknown.
        for r in &self.rows {
            let since = |t: Option<Instant>| {
                t.map_or(String::new(), |t| {
                    let ms = |d: Duration| d.as_secs_f64() * 1e3;
                    let t = match t.checked_duration_since(r.start) {
                        Some(d) => ms(d),
                        None => -ms(r.start.duration_since(t)),
                    };
                    format!("{t:.3}")
                })
            };
            let all: Vec<_> = r.events.iter().map(|&t| since(Some(t))).collect();
            let _ = writeln!(
                s,
                "{:.3},{},{},{},{},{:.3},{:.3},{:.3},{},{},{},{:.4},{},{},{},{},{},{}",
                r.start.duration_since(first).as_secs_f64() * 1e3,
                r.events.len(),
                since(r.events.first().copied()),
                since(r.events.last().copied()),
                all.join(" "),
                r.cpu.as_secs_f64() * 1e3,
                r.update_ms,
                r.estimate / 1e6,
                since(r.finished),
                r.missing,
                u8::from(r.sharp),
                r.zoom,
                r.points,
                since(r.aimed),
                since(r.presented),
                since(r.steps[0]),
                since(r.steps[1]),
                since(r.encoded),
            );
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Ok(std::fs::write(path, s)?)
    }
}

/// Learns when the GPU finished a frame, without making the window wait.
pub struct GpuClock {
    event: Retained<ProtocolObject<dyn MTLSharedEvent>>,
    ask: mpsc::Sender<u64>,
    done: mpsc::Receiver<(u64, Instant)>,
}

impl GpuClock {
    /// With `spin` a thread looks all the time, and does not depend on the system to wake it.
    pub fn new(spin: bool) -> Self {
        let event = MTLCreateSystemDefaultDevice()
            .and_then(|d| d.newSharedEvent())
            .expect("a Metal device");
        let (ask, asked) = mpsc::channel::<u64>();
        let (tell, done) = mpsc::channel();
        // Given away for good: the thread uses it until the process ends.
        let raw = Retained::into_raw(event.clone()) as usize;
        std::thread::spawn(move || {
            // SAFETY: an MTLSharedEvent that is never released. It may be used from any thread.
            let event = unsafe { &*(raw as *const rune_objc::metal::MTLSharedEvent) };
            // SAFETY: the same object.
            let own = unsafe { &*(raw as *const ProtocolObject<dyn MTLSharedEvent>) };
            for frame in asked {
                while spin && own.signaledValue() < frame {
                    std::hint::spin_loop();
                }
                while !event.wait_until_signaled_value(frame, 1000) {}
                if tell.send((frame, Instant::now())).is_err() {
                    return;
                }
            }
        });
        Self { event, ask, done }
    }

    /// `frame` counts from 1. The time is taken when everything in the encoder is done.
    pub fn watch(&self, encoder: &mut wgpu::CommandEncoder, frame: u64) {
        let event = Retained::as_ptr(&self.event).cast::<rune_objc::metal::MTLEvent>();
        // SAFETY: the event lives as long as `self`, and an MTLSharedEvent is an MTLEvent.
        unsafe { encoder.signal_metal_event_on_finish(&*event, frame) };
        let _ = self.ask.send(frame);
    }

    pub fn finished(&self) -> impl Iterator<Item = (u64, Instant)> + '_ {
        self.done.try_iter()
    }
}

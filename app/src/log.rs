//! One line per frame, with the times when the GPU finished it and when it was on the screen.

#[cfg(target_os = "macos")]
use objc2::{rc::Retained, runtime::ProtocolObject};
#[cfg(target_os = "macos")]
use objc2_metal::{MTLCreateSystemDefaultDevice, MTLDevice as _, MTLSharedEvent};
use rune::{FrameEncoded, FrameOutcome, FramePresented};
#[cfg(not(target_os = "macos"))]
use std::cell::RefCell;
use std::fmt::Write as _;
use std::path::Path;
#[cfg(not(target_os = "macos"))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
#[cfg(not(target_os = "macos"))]
use std::sync::{Arc, LazyLock, Mutex};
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
        if ahead.is_empty() {
            return self.at_its_own_pace(now, FRAMES);
        }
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

    /// Not every system says when a frame will be shown. Then all that is known is when the last ones began.
    fn at_its_own_pace(&self, now: Instant, frames: usize) -> Option<(Instant, Duration)> {
        let starts: Vec<_> = self
            .rows
            .iter()
            .rev()
            .take(frames)
            .map(|r| r.start)
            .collect();
        let mut steps: Vec<_> = starts
            .windows(2)
            .map(|w| w[0].saturating_duration_since(w[1]))
            .collect();
        steps.sort_unstable();
        let step = *steps.get(steps.len() / 2)?;
        (starts.len() == frames && !step.is_zero()).then_some((now, step))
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

/// Learns when the GPU has come to a place in a frame, without making the window wait. The GPU writes down its own time
/// there. How that belongs to ours is known from when the window hears of it: never before, and now and then nearly at once.
#[cfg(not(target_os = "macos"))]
pub struct GpuClock {
    stamps: RefCell<Option<Stamps>>,
    tell: mpsc::Sender<Told>,
    told: mpsc::Receiver<Told>,
}

/// A frame, when its place in the ring can be read, and when the window has heard of that.
#[cfg(not(target_os = "macos"))]
type Told = (u64, Option<usize>, Instant);

/// So many frames can be on their way.
#[cfg(not(target_os = "macos"))]
const RING: usize = 8;

/// What has to be added to the time of the GPU, ns, to get that of `START`. The same for all clocks.
#[cfg(not(target_os = "macos"))]
static APART: Mutex<Option<f64>> = Mutex::new(None);
#[cfg(not(target_os = "macos"))]
static START: LazyLock<Instant> = LazyLock::new(Instant::now);

#[cfg(not(target_os = "macos"))]
struct Stamps {
    set: wgpu::QuerySet,
    /// The GPU writes into the first one, and we read the others.
    to: wgpu::Buffer,
    read: Vec<wgpu::Buffer>,
    free: Vec<usize>,
    /// ns in one step of its clock.
    step: f64,
    device: wgpu::Device,
}

/// Listens until this has been heard. The window only hears of anything with its next frame, and then the clocks would
/// seem to be one frame apart.
#[cfg(not(target_os = "macos"))]
fn listen(device: wgpu::Device, heard: Arc<AtomicBool>) {
    type Wish = (wgpu::Device, Arc<AtomicBool>);
    static ASK: LazyLock<mpsc::Sender<Wish>> = LazyLock::new(|| {
        let (ask, asked) = mpsc::channel::<Wish>();
        let run = move || {
            for (device, heard) in asked {
                let from = Instant::now();
                while !heard.load(Ordering::Acquire) && from.elapsed() < Duration::from_millis(50) {
                    std::thread::sleep(Duration::from_micros(200));
                    let _ = device.poll(wgpu::PollType::Poll);
                }
            }
        };
        let _ = std::thread::Builder::new().name("clock".into()).spawn(run);
        ask
    });
    let _ = ASK.send((device, heard));
}

#[cfg(not(target_os = "macos"))]
impl GpuClock {
    #[cfg(not(windows))]
    pub const NEEDS: wgpu::Features =
        wgpu::Features::TIMESTAMP_QUERY.union(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);
    /// For DirectX, Rune does not name the other one, but a time can be written anywhere there.
    #[cfg(windows)]
    pub const NEEDS: wgpu::Features = wgpu::Features::TIMESTAMP_QUERY;

    pub fn new(_: bool) -> Self {
        let (tell, told) = mpsc::channel();
        LazyLock::force(&START);
        Self {
            stamps: RefCell::new(None),
            tell,
            told,
        }
    }

    /// With this device it is exact, if that can do it.
    pub fn set_up(&self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let step = f64::from(queue.get_timestamp_period());
        if self.stamps.borrow().is_some() || !device.features().contains(Self::NEEDS) || step <= 0.0
        {
            return;
        }
        let buffer = |size: u64, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("times"),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let set = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("times"),
            ty: wgpu::QueryType::Timestamp,
            count: RING as u32,
        });
        let own = wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC;
        let ours = wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST;
        *self.stamps.borrow_mut() = Some(Stamps {
            set,
            to: buffer(RING as u64 * EACH, own),
            read: (0..RING).map(|_| buffer(8, ours)).collect(),
            free: (0..RING).collect(),
            step,
            device: device.clone(),
        });
    }

    /// `frame` counts from 1. The time is that of this place in the encoder.
    pub fn watch(&self, encoder: &mut wgpu::CommandEncoder, frame: u64) {
        let tell = self.tell.clone();
        let mut stamps = self.stamps.borrow_mut();
        let slot = stamps.as_mut().and_then(|s| {
            let slot = s.free.pop()?;
            let (i, at) = (slot as u32, slot as u64 * EACH);
            encoder.write_timestamp(&s.set, i);
            encoder.resolve_query_set(&s.set, i..i + 1, &s.to, at);
            encoder.copy_buffer_to_buffer(&s.to, at, &s.read[slot], 0, 8);
            let told = tell.clone();
            let heard = Arc::new(AtomicBool::new(false));
            // Often in the beginning, and then now and then, because the clocks drift.
            if frame <= 30 || frame.is_multiple_of(100) {
                listen(s.device.clone(), heard.clone());
            }
            encoder.map_buffer_on_submit(&s.read[slot], wgpu::MapMode::Read, 0..8, move |r| {
                heard.store(true, Ordering::Release);
                let _ = told.send((frame, r.is_ok().then_some(slot), Instant::now()));
            });
            Some(slot)
        });
        if slot.is_none() {
            encoder.on_submitted_work_done(move || {
                let _ = tell.send((frame, None, Instant::now()));
            });
        }
    }

    pub fn finished(&self) -> impl Iterator<Item = (u64, Instant)> + '_ {
        self.told.try_iter().map(|(frame, slot, heard)| {
            let mut stamps = self.stamps.borrow_mut();
            let (Some(slot), Some(s)) = (slot, stamps.as_mut()) else {
                return (frame, heard);
            };
            let b = &s.read[slot];
            let ticks = b.slice(..).get_mapped_range().ok();
            let ticks = ticks.and_then(|v| Some(u64::from_le_bytes(*v.first_chunk()?)));
            b.unmap();
            s.free.push(slot);
            let Some(ticks) = ticks else {
                return (frame, heard);
            };
            let own = ticks as f64 * s.step;
            let ours = heard.saturating_duration_since(*START).as_nanos() as f64;
            let mut apart = APART.lock().expect("a number");
            // The two clocks do not run quite alike, so an old one does not count for ever.
            let now = apart.map_or(ours - own, |a| (a + 500.0).min(ours - own));
            *apart = Some(now);
            (
                frame,
                *START + Duration::from_nanos((own + now).max(0.0) as u64),
            )
        })
    }
}

/// Where in a buffer the GPU may write a time.
#[cfg(not(target_os = "macos"))]
const EACH: u64 = 256;

/// Learns when the GPU finished a frame, without making the window wait.
#[cfg(target_os = "macos")]
pub struct GpuClock {
    event: Retained<ProtocolObject<dyn MTLSharedEvent>>,
    ask: mpsc::Sender<u64>,
    done: mpsc::Receiver<(u64, Instant)>,
}

#[cfg(target_os = "macos")]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_have_a_pace_without_a_word_of_the_display() {
        let (mut log, from) = (Log::default(), Instant::now());
        let at = |i: u64| from + Duration::from_millis(i * 16 + u64::from(i % 7 == 0) * 3);
        log.rows.extend((0..59).map(|i| Row::new(at(i))));
        assert!(log.on_time(at(59)).is_none());
        log.rows.push(Row::new(at(59)));
        assert_eq!(
            log.on_time(at(60)),
            Some((at(60), Duration::from_millis(16)))
        );
    }
}

//! Linux: pens and touchpads as the kernel reports them, see https://docs.kernel.org/input/event-codes.html and
//! https://docs.kernel.org/input/multi-touch-protocol.html. The window gets the pointer from X11 or Wayland as before.
//!
//! Not everybody may read these devices. The package brings a rule by which whoever sits at the computer may read touchpads and
//! tablets, but not keyboards: `linux/70-denkink.rules`.

use super::{press, report, turn};
use crate::pad::Finger;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{ErrorKind, Read as _};
use std::os::fd::AsRawFd as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const SYN: u16 = 0;
const KEY: u16 = 1;
const ABS: u16 = 3;
const DROPPED: u16 = 3;
const TOOL_PEN: u16 = 0x140;
const TOOL_RUBBER: u16 = 0x141;
const TOUCH: u16 = 0x14a;
const PRESSURE: u16 = 0x18;
const SLOT: u16 = 0x2f;
const X: u16 = 0x35;
const Y: u16 = 0x36;
const ID: u16 = 0x39;
/// Of a touchpad: what is touched is not what is seen.
const IS_POINTER: u8 = 0;
const IS_DIRECT: u8 = 1;

/// `struct input_event`: the time, and three numbers.
const EVENT: usize = 24;

static ON: AtomicBool = AtomicBool::new(false);

/// `struct input_absinfo`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Range {
    value: i32,
    min: i32,
    max: i32,
    fuzz: i32,
    flat: i32,
    /// Units in a millimeter.
    fine: i32,
}

impl Range {
    fn part(&self, v: i32) -> f64 {
        let all = f64::from(self.max) - f64::from(self.min);
        ((f64::from(v) - f64::from(self.min)) / all.max(1.0)).clamp(0.0, 1.0)
    }

    /// In millimeters, or in units if nobody has said how large those are.
    fn long(&self) -> f64 {
        (f64::from(self.max) - f64::from(self.min)).max(1.0) / f64::from(self.fine.max(1))
    }
}

/// `_IOR('E', number, size)`.
fn ask(f: &File, number: u32, to: &mut [u8]) -> bool {
    let code = 2 << 30 | (to.len() as u32) << 16 | (b'E' as u32) << 8 | number;
    // SAFETY: the kernel writes at most as many bytes as the size in the number says.
    unsafe { libc::ioctl(f.as_raw_fd(), code as _, to.as_mut_ptr()) >= 0 }
}

fn has(bits: &[u8], n: u16) -> bool {
    bits.get(usize::from(n / 8))
        .is_some_and(|b| b >> (n % 8) & 1 == 1)
}

fn range(f: &File, axis: u16) -> Option<Range> {
    let mut b = [0; 24];
    ask(f, 0x40 + u32::from(axis), &mut b).then(|| {
        let n = |i: usize| i32::from_ne_bytes(b[i * 4..][..4].try_into().expect("four bytes"));
        Range {
            value: n(0),
            min: n(1),
            max: n(2),
            fuzz: n(3),
            flat: n(4),
            fine: n(5),
        }
    })
}

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Pad([Range; 2]),
    Pen(Range),
}

fn kind(f: &File) -> Option<Kind> {
    let (mut keys, mut axes, mut is) = ([0u8; 96], [0u8; 8], [0u8; 4]);
    if !ask(f, 0x20 + u32::from(KEY), &mut keys) || !ask(f, 0x20 + u32::from(ABS), &mut axes) {
        return None;
    }
    ask(f, 0x09, &mut is);
    if has(&keys, TOOL_PEN) && has(&axes, PRESSURE) {
        return range(f, PRESSURE).filter(|r| r.max > r.min).map(Kind::Pen);
    }
    let pad = has(&axes, X) && has(&axes, Y) && has(&keys, TOUCH);
    let here = u16::from(IS_DIRECT);
    if pad && has(&is, u16::from(IS_POINTER)) && !has(&is, here) {
        return Some(Kind::Pad([range(f, X)?, range(f, Y)?]));
    }
    None
}

/// What is known of a device, from one event to the next.
struct Device {
    kind: Kind,
    /// Fingers by their slots: its number, and where it is.
    slots: BTreeMap<i32, (i32, [i32; 2])>,
    slot: i32,
    changed: bool,
    near: bool,
    /// Its other end is the one that is near.
    rubber: bool,
    down: bool,
    hard: i32,
    /// Something was lost, up to the next report.
    lost: bool,
}

/// What a device says with a report.
#[derive(Debug, PartialEq)]
enum Says {
    Fingers(Vec<Finger>, [f64; 2]),
    /// How hard it is pressed, and whether that is the end that erases.
    Pen(Option<f64>, bool),
}

impl Device {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            slots: BTreeMap::new(),
            slot: 0,
            changed: false,
            near: false,
            rubber: false,
            down: false,
            hard: 0,
            lost: false,
        }
    }

    fn hear(&mut self, kind: u16, code: u16, value: i32) -> Option<Says> {
        if kind == SYN {
            if code == DROPPED {
                // Nobody knows which fingers are still there. They come again as new ones.
                self.lost = true;
                self.changed |= !self.slots.is_empty();
                self.slots.clear();
                return None;
            }
            let lost = std::mem::take(&mut self.lost);
            return (std::mem::take(&mut self.changed) || lost).then(|| self.says());
        }
        if self.lost {
            return None;
        }
        let pen = matches!(self.kind, Kind::Pen(_));
        match (kind, code) {
            (KEY, TOOL_PEN | TOOL_RUBBER) if pen => {
                (self.near, self.changed) = (value != 0, true);
                self.rubber = self.near && code == TOOL_RUBBER;
            }
            (KEY, TOUCH) if pen => (self.down, self.changed) = (value != 0, true),
            (ABS, PRESSURE) if pen => (self.hard, self.changed) = (value, true),
            (ABS, SLOT) => self.slot = value,
            (ABS, ID) if !pen => {
                self.changed = true;
                if value < 0 {
                    self.slots.remove(&self.slot);
                } else {
                    let at = self.slots.get(&self.slot).map_or([0; 2], |s| s.1);
                    self.slots.insert(self.slot, (value, at));
                }
            }
            (ABS, X | Y) if !pen => {
                if let Some(s) = self.slots.get_mut(&self.slot) {
                    s.1[usize::from(code == Y)] = value;
                    self.changed = true;
                }
            }
            _ => {}
        }
        None
    }

    fn says(&self) -> Says {
        match &self.kind {
            Kind::Pen(r) => {
                let hard = (self.near && self.down).then(|| r.part(self.hard));
                Says::Pen(hard, self.rubber)
            }
            Kind::Pad([x, y]) => {
                let one = |(id, at): &(i32, [i32; 2])| Finger {
                    id: *id as usize,
                    at: [x.part(at[0]), y.part(at[1])],
                };
                Says::Fingers(self.slots.values().map(one).collect(), [x.long(), y.long()])
            }
        }
    }
}

fn all() -> Vec<PathBuf> {
    let all = std::fs::read_dir("/dev/input")
        .into_iter()
        .flatten()
        .flatten();
    let all = all.map(|e| e.path());
    all.filter(|p| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("event"))
    })
    .collect()
}

fn open(path: &Path) -> std::io::Result<File> {
    let how = libc::O_NONBLOCK | libc::O_CLOEXEC;
    File::options().read(true).custom_flags(how).open(path)
}

pub fn watch() {
    let run = || {
        let mut open_ones: Vec<(PathBuf, File, Device)> = Vec::new();
        let mut looked: Option<std::time::Instant> = None;
        loop {
            // Tablets are plugged in later.
            if looked.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
                looked = Some(std::time::Instant::now());
                for p in all() {
                    if open_ones.iter().all(|o| o.0 != p)
                        && let Ok(f) = open(&p)
                        && let Some(k) = kind(&f)
                    {
                        open_ones.push((p, f, Device::new(k)));
                    }
                }
            }
            if open_ones.is_empty() {
                std::thread::sleep(Duration::from_secs(5));
                continue;
            }
            let entry = |o: &(PathBuf, File, Device)| libc::pollfd {
                fd: o.1.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            let mut waits: Vec<_> = open_ones.iter().map(entry).collect();
            // SAFETY: as many entries as it says, which live during the call.
            unsafe { libc::poll(waits.as_mut_ptr(), waits.len() as _, 5000) };
            let mut at = 0;
            open_ones.retain_mut(|(_, f, d)| {
                let woke = waits[at].revents != 0;
                at += 1;
                !woke || listen(f, d)
            });
        }
    };
    let _ = std::thread::Builder::new().name("pens".into()).spawn(run);
}

/// False: the device is gone.
fn listen(f: &mut File, d: &mut Device) -> bool {
    let mut b = [0; EVENT * 64];
    loop {
        let n = match f.read(&mut b) {
            Ok(0) => return false,
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::WouldBlock => return true,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => {
                press(None);
                return false;
            }
        };
        for e in b[..n].as_chunks::<EVENT>().0 {
            let two = |i: usize| u16::from_ne_bytes([e[i], e[i + 1]]);
            let value = i32::from_ne_bytes([e[20], e[21], e[22], e[23]]);
            match d.hear(two(16), two(18), value) {
                Some(Says::Pen(p, rubber)) => {
                    turn(rubber);
                    press(p);
                }
                Some(Says::Fingers(all, shape)) if ON.load(Ordering::Relaxed) => report(all, shape),
                _ => {}
            }
        }
    }
}

pub fn report_touches(on: bool) -> Result<(), String> {
    ON.store(on, Ordering::Relaxed);
    if !on {
        return Ok(());
    }
    let (mut pads, mut barred) = (0, false);
    for p in all() {
        match open(&p) {
            Ok(f) => pads += usize::from(matches!(kind(&f), Some(Kind::Pad(_)))),
            Err(e) => barred |= e.kind() == ErrorKind::PermissionDenied,
        }
    }
    match (pads, barred) {
        (1.., _) => Ok(()),
        (_, true) => Err("Denkink may not read the touchpad. The package has a rule for that, or your account has to be in the group “input”".into()),
        _ => Err("There is no touchpad".into()),
    }
}

/// It does not say so. Wayland tells by itself, in another way.
pub fn is_touchpad() -> Option<bool> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to(max: i32, fine: i32) -> Range {
        Range {
            max,
            fine,
            ..Range::default()
        }
    }

    fn says(d: &mut Device, all: &[(u16, u16, i32)]) -> Vec<Says> {
        all.iter().filter_map(|e| d.hear(e.0, e.1, e.2)).collect()
    }

    #[test]
    fn fingers_on_a_touchpad_are_followed() {
        let mut d = Device::new(Kind::Pad([to(1000, 10), to(500, 10)]));
        let one = says(
            &mut d,
            &[
                (ABS, ID, 7),
                (ABS, X, 500),
                (ABS, Y, 125),
                (KEY, TOUCH, 1),
                (SYN, 0, 0),
            ],
        );
        let finger = |id: usize, x: f64, y: f64| Finger { id, at: [x, y] };
        assert_eq!(
            one,
            [Says::Fingers(vec![finger(7, 0.5, 0.25)], [100.0, 50.0])]
        );
        // Only what is different is said.
        let two = says(
            &mut d,
            &[
                (ABS, X, 600),
                (ABS, SLOT, 1),
                (ABS, ID, 8),
                (ABS, X, 0),
                (ABS, Y, 500),
                (SYN, 0, 0),
            ],
        );
        assert_eq!(
            two,
            [Says::Fingers(
                vec![finger(7, 0.6, 0.25), finger(8, 0.0, 1.0)],
                [100.0, 50.0]
            )]
        );
        let left = says(
            &mut d,
            &[(ABS, SLOT, 0), (ABS, ID, -1), (SYN, 0, 0), (SYN, 0, 0)],
        );
        assert_eq!(
            left,
            [Says::Fingers(vec![finger(8, 0.0, 1.0)], [100.0, 50.0])]
        );
        // The kernel had no room any more: up to the next report nothing counts, and nobody stays down for ever.
        let lost = says(&mut d, &[(SYN, DROPPED, 0), (ABS, X, 900), (SYN, 0, 0)]);
        assert_eq!(lost, [Says::Fingers(vec![], [100.0, 50.0])]);
    }

    #[test]
    fn a_pen_tells_how_hard_it_is_pressed() {
        let mut d = Device::new(Kind::Pen(to(8000, 0)));
        let near = says(
            &mut d,
            &[(KEY, TOOL_PEN, 1), (ABS, PRESSURE, 0), (SYN, 0, 0)],
        );
        assert_eq!(near, [Says::Pen(None, false)]);
        let down = says(
            &mut d,
            &[
                (KEY, TOUCH, 1),
                (ABS, PRESSURE, 2000),
                (SYN, 0, 0),
                (ABS, PRESSURE, 9000),
                (SYN, 0, 0),
            ],
        );
        assert_eq!(
            down,
            [Says::Pen(Some(0.25), false), Says::Pen(Some(1.0), false)]
        );
        assert_eq!(
            says(&mut d, &[(KEY, TOUCH, 0), (SYN, 0, 0)]),
            [Says::Pen(None, false)]
        );
    }
}

//! Cameras that the kernel does not hand out as ready pictures, as in many new notebooks. `libcamera` makes pictures of
//! what they see, and PipeWire hands those out to all apps. Its library is looked for when it is needed, see
//! `pipewire/stream.h` and `spa/pod` for what is said to it.

use super::super::{Give, Kind, Picture, of_jpeg};
use anyhow::{Context as _, bail, ensure};
use std::ffi::{CStr, c_char, c_int, c_void};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

type Ref = *mut c_void;

/// So long it may take until there is a first picture. Such cameras are slow to begin.
const PATIENCE: Duration = Duration::from_secs(6);

// Types of values.
const ID: u32 = 3;
const RECT: u32 = 10;
const FRACTION: u32 = 11;
const OBJECT: u32 = 15;
const CHOICE: u32 = 19;
const A_FORMAT: u32 = 0x40003;
// What is said.
const EACH_FORMAT: u32 = 3;
const THE_FORMAT: u32 = 4;
const MEDIA: u32 = 1;
const PACKED: u32 = 2;
const PIXELS: u32 = 0x20001;
const SIZE: u32 = 0x20003;
const RATE: u32 = 0x20004;
const VIDEO: u32 = 2;
const RAW: u32 = 1;
const JPEG: u32 = 0x20002;
// Kinds of pixels.
const YUY2: u32 = 4;
const RGBX: u32 = 7;
const BGRX: u32 = 8;
const RGBA: u32 = 11;
const BGRA: u32 = 12;
const RGB: u32 = 15;
const BGR: u32 = 16;
const NV12: u32 = 23;
/// The best one first.
const KINDS: [u32; 8] = [NV12, YUY2, BGRX, RGBX, BGRA, RGBA, RGB, BGR];

/// `struct pw_stream_events` in its first version, which is all that is needed.
#[repr(C)]
struct Events {
    version: u32,
    destroy: Option<unsafe extern "C" fn(Ref)>,
    state: Option<unsafe extern "C" fn(Ref, c_int, c_int, *const c_char)>,
    control: Option<unsafe extern "C" fn()>,
    io: Option<unsafe extern "C" fn()>,
    param: Option<unsafe extern "C" fn(Ref, u32, *const u32)>,
    add: Option<unsafe extern "C" fn()>,
    remove: Option<unsafe extern "C" fn()>,
    process: Option<unsafe extern "C" fn(Ref)>,
    drained: Option<unsafe extern "C" fn()>,
}

/// `struct spa_chunk`.
#[repr(C)]
struct Chunk {
    offset: u32,
    size: u32,
    row: i32,
    flags: i32,
}

/// `struct spa_data`.
#[repr(C)]
struct Data {
    kind: u32,
    flags: u32,
    fd: i64,
    from: u32,
    most: u32,
    at: *const u8,
    chunk: *const Chunk,
}

/// `struct spa_buffer`.
#[repr(C)]
struct Buffer {
    metas: u32,
    n: u32,
    meta: *const c_void,
    data: *const Data,
}

struct Lib {
    init: unsafe extern "C" fn(*mut c_int, Ref),
    new_loop: unsafe extern "C" fn(*const c_char, *const c_void) -> Ref,
    get_loop: unsafe extern "C" fn(Ref) -> Ref,
    start: unsafe extern "C" fn(Ref) -> c_int,
    stop: unsafe extern "C" fn(Ref),
    free_loop: unsafe extern "C" fn(Ref),
    lock: unsafe extern "C" fn(Ref),
    unlock: unsafe extern "C" fn(Ref),
    about: unsafe extern "C" fn(*const c_char) -> Ref,
    new: unsafe extern "C" fn(Ref, *const c_char, Ref, *const Events, Ref) -> Ref,
    connect: unsafe extern "C" fn(Ref, c_int, u32, c_int, *mut *const u32, u32) -> c_int,
    /// The buffer is the first thing in what it gives.
    take: unsafe extern "C" fn(Ref) -> *mut *const Buffer,
    give_back: unsafe extern "C" fn(Ref, *mut *const Buffer) -> c_int,
    free: unsafe extern "C" fn(Ref),
}

fn lib() -> Option<&'static Lib> {
    static LIB: OnceLock<Option<Lib>> = OnceLock::new();
    // SAFETY: the types are those of the headers, which stay the same as long as the numbers in the name. It is never
    // closed again.
    let load = || unsafe {
        let how = libc::RTLD_NOW | libc::RTLD_LOCAL;
        let lib = libc::dlopen(c"libpipewire-0.3.so.0".as_ptr(), how);
        if lib.is_null() {
            return None;
        }
        macro_rules! find {
            ($name:literal) => {{
                let at = libc::dlsym(lib, $name.as_ptr());
                if at.is_null() {
                    return None;
                }
                std::mem::transmute(at)
            }};
        }
        let lib = Lib {
            init: find!(c"pw_init"),
            new_loop: find!(c"pw_thread_loop_new"),
            get_loop: find!(c"pw_thread_loop_get_loop"),
            start: find!(c"pw_thread_loop_start"),
            stop: find!(c"pw_thread_loop_stop"),
            free_loop: find!(c"pw_thread_loop_destroy"),
            lock: find!(c"pw_thread_loop_lock"),
            unlock: find!(c"pw_thread_loop_unlock"),
            about: find!(c"pw_properties_new_string"),
            new: find!(c"pw_stream_new_simple"),
            connect: find!(c"pw_stream_connect"),
            take: find!(c"pw_stream_dequeue_buffer"),
            give_back: find!(c"pw_stream_queue_buffer"),
            free: find!(c"pw_stream_destroy"),
        };
        (lib.init)(null_mut(), null_mut());
        Some(lib)
    };
    LIB.get_or_init(load).as_ref()
}

// --- Its language: everything is a size, a type and the value, filled up to 8 bytes ---

/// One property with one value, or the first one of several.
fn say(to: &mut Vec<u32>, key: u32, kind: u32, choice: Option<u32>, values: &[&[u32]]) {
    let each = values[0].len() as u32 * 4;
    let all = values.concat();
    to.extend([key, 0]);
    match choice {
        None => to.extend([each, kind]),
        Some(how) => to.extend([16 + all.len() as u32 * 4, CHOICE, how, 0, each, kind]),
    }
    to.extend(all);
    if !to.len().is_multiple_of(2) {
        to.push(0);
    }
}

/// What is wanted: pictures of 640 x 480, 30 in a second, or what is there.
fn wish(packed: u32) -> Vec<u32> {
    let (range, one_of) = (Some(1), Some(3));
    let mut all = vec![0, OBJECT, A_FORMAT, EACH_FORMAT];
    say(&mut all, MEDIA, ID, None, &[&[VIDEO]]);
    say(&mut all, PACKED, ID, None, &[&[packed]]);
    if packed == RAW {
        // The first one is said twice: as the best one, and as one of all.
        let kinds = [&KINDS[..1], &KINDS[..]].concat();
        let kinds: Vec<&[u32]> = kinds.chunks(1).collect();
        say(&mut all, PIXELS, ID, one_of, &kinds);
    }
    let sizes: [&[u32]; 3] = [&[640, 480], &[16, 16], &[8192, 8192]];
    say(&mut all, SIZE, RECT, range, &sizes);
    let rates: [&[u32]; 3] = [&[30, 1], &[0, 1], &[240, 1]];
    say(&mut all, RATE, FRACTION, range, &rates);
    all[0] = (all.len() as u32 - 2) * 4;
    all
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Format {
    packed: u32,
    pixels: u32,
    size: [usize; 2],
}

/// What has been agreed on. A single value can still come as a choice.
fn read(all: &[u32]) -> Format {
    let mut f = Format::default();
    let mut rest = all.get(4..).unwrap_or_default();
    while let [key, _, size, kind, more @ ..] = rest {
        let words = (*size as usize).div_ceil(4);
        let value = more.get(..words).unwrap_or_default();
        let value = if *kind == CHOICE {
            value.get(4..).unwrap_or_default()
        } else {
            value
        };
        match (key, value) {
            (&PACKED, [v, ..]) => f.packed = *v,
            (&PIXELS, [v, ..]) => f.pixels = *v,
            (&SIZE, [w, h, ..]) => f.size = [*w as usize, *h as usize],
            _ => {}
        }
        rest = more.get(words.next_multiple_of(2)..).unwrap_or_default();
    }
    f
}

/// A picture from its parts, each with the length of its rows. NV12 may have its colors somewhere else.
fn picture(f: Format, parts: &[(&[u8], usize)]) -> Option<Picture> {
    let &(first, row) = parts.first()?;
    let [w, h] = f.size;
    if w < 2 || h < 2 || w.max(h) > 8192 {
        return None;
    }
    if f.packed == JPEG {
        return of_jpeg(first).ok();
    }
    let or = |least: usize| if row == 0 { least } else { row };
    match f.pixels {
        NV12 => match parts.get(1) {
            None => Picture::of(Kind::Nv12, f.size, or(w), first),
            Some(&(color, other)) => {
                let (w, h) = (w & !1, h & !1);
                let mut all = Vec::with_capacity(w * h * 3 / 2);
                for (b, row, rows) in [(first, or(w), h), (color, other.max(w), h / 2)] {
                    for y in 0..rows {
                        all.extend(b.get(y * row..)?.get(..w)?);
                    }
                }
                Picture::of(Kind::Nv12, [w, h], w, &all)
            }
        },
        YUY2 => Picture::of(Kind::Yuyv, f.size, or(2 * w), first),
        kind => {
            let step = if matches!(kind, RGB | BGR) { 3 } else { 4 };
            let turned = matches!(kind, BGR | BGRX | BGRA);
            // Rows of three bytes per pixel are often filled up to four.
            let row = or((w * step).next_multiple_of(4));
            let mut rgba = Vec::with_capacity(w * h * 4);
            for y in 0..h {
                let line = first.get(y * row..)?.get(..w * step)?;
                rgba.extend(line.chunks_exact(step).flat_map(|p| match turned {
                    true => [p[2], p[1], p[0], 255],
                    false => [p[0], p[1], p[2], 255],
                }));
            }
            Picture::of_rgb(f.size, &rgba)
        }
    }
}

/// What the thread of PipeWire uses.
struct Inside {
    lib: &'static Lib,
    stream: Ref,
    format: Format,
    give: Give,
    /// Hears whether there are pictures, until the first one.
    tell: Option<Sender<Result<(), String>>>,
}

impl Inside {
    fn say(&mut self, what: Result<(), String>) {
        match (self.tell.take(), what) {
            (Some(tell), what) => drop(tell.send(what)),
            // Whoever waits for pictures says after a while that there are none.
            (None, Err(e)) => eprintln!("the camera: {e}"),
            (None, Ok(())) => {}
        }
    }
}

unsafe extern "C" fn on_state(me: Ref, _: c_int, now: c_int, why: *const c_char) {
    if now != -1 {
        return;
    }
    // SAFETY: what was given to the stream, which only its own thread uses. The text ends with a zero.
    unsafe {
        let why = (!why.is_null()).then(|| CStr::from_ptr(why).to_string_lossy().into_owned());
        (*me.cast::<Inside>()).say(Err(why.unwrap_or_else(|| "it has broken off".into())));
    }
}

unsafe extern "C" fn on_param(me: Ref, id: u32, value: *const u32) {
    if id != THE_FORMAT || value.is_null() {
        return;
    }
    // SAFETY: as above, and a value begins with its size, without the two numbers at its beginning.
    unsafe {
        let words = (*value as usize) / 4 + 2;
        (*me.cast::<Inside>()).format = read(std::slice::from_raw_parts(value, words));
    }
}

/// Before and after reading memory of another chip: `DMA_BUF_IOCTL_SYNC`.
fn sync(d: &Data, end: bool) {
    const SYNC: u32 = 0x4008_6200;
    if d.kind == 3 {
        let how: u64 = 1 | u64::from(end) << 2;
        // SAFETY: it reads this number. If it does not work, the picture may be damaged and nothing else.
        unsafe { libc::ioctl(d.fd as c_int, SYNC as _, &raw const how) };
    }
}

unsafe extern "C" fn on_picture(me: Ref) {
    // SAFETY: as above. The buffer belongs to us until it is given back, and only what it says to hold is read.
    unsafe {
        let me = &mut *me.cast::<Inside>();
        // Only the newest one.
        let mut last: *mut *const Buffer = null_mut();
        loop {
            let next = (me.lib.take)(me.stream);
            if next.is_null() {
                break;
            }
            if !last.is_null() {
                (me.lib.give_back)(me.stream, last);
            }
            last = next;
        }
        if last.is_null() {
            return;
        }
        let b = &**last;
        let all: &[Data] = match b.data.is_null() {
            true => &[],
            false => std::slice::from_raw_parts(b.data, b.n as usize),
        };
        let mut parts = Vec::new();
        for d in all {
            if d.at.is_null() || d.chunk.is_null() || (*d.chunk).flags & 1 != 0 {
                break;
            }
            let c = &*d.chunk;
            let from = c.offset.min(d.most);
            let size = c.size.min(d.most - from);
            if size == 0 {
                break;
            }
            sync(d, false);
            let px = std::slice::from_raw_parts(d.at.add(from as usize), size as usize);
            parts.push((px, c.row.max(0) as usize));
        }
        let p = picture(me.format, &parts);
        all[..parts.len()].iter().for_each(|d| sync(d, true));
        (me.lib.give_back)(me.stream, last);
        if let Some(p) = p {
            me.say(Ok(()));
            (me.give)(p);
        }
    }
}

static EVENTS: Events = Events {
    version: 0,
    destroy: None,
    state: Some(on_state),
    control: None,
    io: None,
    param: Some(on_param),
    add: None,
    remove: None,
    process: Some(on_picture),
    drained: None,
};

/// It is on until this is dropped.
pub struct Camera {
    lib: &'static Lib,
    all: Ref,
    stream: Ref,
    inside: *mut Inside,
}

// SAFETY: it is only touched again to end it, and the lock is for all threads.
unsafe impl Send for Camera {}

impl Camera {
    /// Comes back with the first picture. Err: there is no PipeWire, or it has no camera.
    pub fn open(give: Give) -> anyhow::Result<Self> {
        let lib = lib().context("there is no PipeWire")?;
        let (tell, hear) = channel();
        // SAFETY: as in the documentation of each function. From the start on, everything happens with the lock, and
        // what the stream uses lives longer than it.
        let me = unsafe {
            let all = (lib.new_loop)(c"camera".as_ptr(), null());
            ensure!(!all.is_null(), "PipeWire does not start");
            let mut me = Self {
                lib,
                all,
                stream: null_mut(),
                inside: null_mut(),
            };
            ensure!((lib.start)(all) >= 0, "PipeWire does not start");
            me.inside = Box::into_raw(Box::new(Inside {
                lib,
                stream: null_mut(),
                format: Format::default(),
                give,
                tell: Some(tell),
            }));
            (lib.lock)(all);
            let about = c"media.type=Video media.category=Capture media.role=Camera";
            me.stream = (lib.new)(
                (lib.get_loop)(all),
                c"Denkink".as_ptr(),
                (lib.about)(about.as_ptr()),
                &EVENTS,
                me.inside.cast(),
            );
            let mut done = -1;
            if !me.stream.is_null() {
                (*me.inside).stream = me.stream;
                let wishes = [wish(RAW), wish(JPEG)];
                let mut wishes = wishes.each_ref().map(|w| w.as_ptr());
                // Connected by itself, and the memory can be read here.
                let (into, any, how) = (0, u32::MAX, 1 | 4);
                done = (lib.connect)(me.stream, into, any, how, wishes.as_mut_ptr(), 2);
            }
            (lib.unlock)(all);
            ensure!(done >= 0, "PipeWire is not running");
            me
        };
        match hear.recv_timeout(PATIENCE) {
            Ok(Ok(())) => Ok(me),
            Ok(Err(e)) => bail!("{e}"),
            Err(_) => bail!("PipeWire has no camera that shows something"),
        }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        // SAFETY: the stream goes first, with the lock, and then its thread. After that nobody uses what is inside.
        unsafe {
            if !self.stream.is_null() {
                (self.lib.lock)(self.all);
                (self.lib.free)(self.stream);
                (self.lib.unlock)(self.all);
            }
            (self.lib.stop)(self.all);
            (self.lib.free_loop)(self.all);
            if !self.inside.is_null() {
                drop(Box::from_raw(self.inside));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Instant;

    #[test]
    fn what_is_said_can_be_read() {
        assert_eq!(size_of::<Data>(), 40);
        let w = wish(RAW);
        assert_eq!((w[0] as usize + 8, w.len() % 2), (w.len() * 4, 0));
        let f = Format {
            packed: RAW,
            pixels: NV12,
            size: [640, 480],
        };
        assert_eq!(read(&w), f);
        assert_eq!(read(&wish(JPEG)).packed, JPEG);
        // Damaged.
        for n in 0..w.len() {
            read(&w[..n]);
        }
    }

    /// The same picture in every kind, with rows that are longer than they have to be.
    #[test]
    fn every_kind_shows_the_same() {
        let red = |pixels: u32, parts: &[(&[u8], usize)]| {
            let f = Format {
                packed: RAW,
                pixels,
                size: [16, 8],
            };
            let (color, size) = picture(f, parts).expect("a picture").look(8, 4);
            assert_eq!(size, [16, 8]);
            // Brightness, blue and red.
            let far = [63u8, 102, 240]
                .iter()
                .zip(color)
                .any(|(a, b)| b.abs_diff(*a) > 3);
            assert!(!far, "{pixels}: {color:?}");
        };
        let rows = |px: &[u8], n: usize, rows: usize| {
            let mut line = px.repeat(n);
            line.resize(80, 0);
            line.repeat(rows)
        };
        red(RGB, &[(&rows(&[255, 0, 0], 16, 8), 80)]);
        red(BGR, &[(&rows(&[0, 0, 255], 16, 8), 80)]);
        red(RGBX, &[(&rows(&[255, 0, 0, 9], 16, 8), 80)]);
        red(BGRA, &[(&rows(&[0, 0, 255, 9], 16, 8), 80)]);
        red(YUY2, &[(&rows(&[81, 90, 81, 240], 8, 8), 80)]);
        let (light, color) = (rows(&[81], 16, 8), rows(&[90, 240], 8, 4));
        red(NV12, &[(&light, 80), (&color, 80)]);
        red(NV12, &[(&[light.clone(), color].concat(), 80)]);
        // Less than it says.
        let f = Format {
            packed: RAW,
            pixels: BGRX,
            size: [16, 8],
        };
        assert!(picture(f, &[(&light[..100], 80)]).is_none());
        assert!(picture(f, &[]).is_none());
    }

    /// Needs PipeWire with a camera, or `linux/fake-pipewire.sh`.
    #[test]
    #[ignore = "it needs PipeWire"]
    fn pipewire_gives_pictures() {
        for round in 0..3 {
            let (tell, seen) = channel();
            let from = Instant::now();
            // Through the front door: there is no other camera.
            let camera = super::super::Camera::open(Arc::new(move |p| drop(tell.send(p)))).unwrap();
            let all: Vec<Picture> = (0..20)
                .map(|_| seen.recv_timeout(Duration::from_secs(5)).unwrap())
                .collect();
            let took = from.elapsed();
            println!(
                "{round}: 20 pictures in {took:?}, {:?}",
                all[0].look(100, 100)
            );
            let from = Instant::now();
            drop(camera);
            assert!(from.elapsed() < Duration::from_millis(500));
            // Not one more.
            assert!(seen.try_iter().count() < 5);
        }
    }
}

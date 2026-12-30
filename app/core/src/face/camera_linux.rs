//! The camera of a computer with Linux, over Video4Linux: https://docs.kernel.org/userspace-api/media/v4l/v4l2.html
//! The kernel fills a few buffers one after the other, and a thread takes them out again.

#[path = "camera_pipewire.rs"]
mod pipewire;

use super::{Give, Kind, Picture, of_jpeg};
use anyhow::{Context as _, bail, ensure};
use std::ffi::{CString, c_int, c_ulong, c_void};
use std::io::Error;
use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

const CAPTURE: u32 = 1;
const MMAP: u32 = 1;
const ANY_FIELD: u32 = 0;
/// What a device can do.
const CAN_CAPTURE: u32 = 1;
const CAN_STREAM: u32 = 0x0400_0000;
const OF_THIS_ONE: u32 = 0x8000_0000;
/// A buffer that is damaged.
const BROKEN: u32 = 0x40;
const WANTED: [u32; 2] = [640, 480];

const fn four(name: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*name)
}

/// What is taken, the best one first.
const KINDS: [u32; 4] = [four(b"NV12"), four(b"YUYV"), four(b"MJPG"), four(b"JPEG")];

/// `struct v4l2_capability`.
#[repr(C)]
struct Can {
    driver: [u8; 16],
    card: [u8; 32],
    bus: [u8; 32],
    version: u32,
    all: u32,
    this: u32,
    reserved: [u32; 3],
}

/// `struct v4l2_fmtdesc`.
#[repr(C)]
struct Known {
    index: u32,
    kind: u32,
    flags: u32,
    about: [u8; 32],
    pixels: u32,
    code: u32,
    reserved: [u32; 3],
}

/// `struct v4l2_format` with a `struct v4l2_pix_format` in it. The union is 200 bytes large and holds pointers elsewhere.
#[repr(C, align(8))]
struct Shape {
    kind: u32,
    _gap: u32,
    w: u32,
    h: u32,
    pixels: u32,
    field: u32,
    row: u32,
    size: u32,
    rest: [u32; 44],
}

/// `struct v4l2_streamparm` with a `struct v4l2_captureparm` in it.
#[repr(C)]
struct Pace {
    kind: u32,
    can: u32,
    mode: u32,
    time: [u32; 2],
    rest: [u32; 46],
}

/// `struct v4l2_requestbuffers`.
#[repr(C)]
struct Wish {
    count: u32,
    kind: u32,
    memory: u32,
    can: u32,
    rest: u32,
}

/// `struct v4l2_buffer`.
#[repr(C)]
struct Buffer {
    index: u32,
    kind: u32,
    used: u32,
    flags: u32,
    field: u32,
    time: libc::timeval,
    code: [u32; 4],
    sequence: u32,
    memory: u32,
    /// Where it can be found, if the kernel has it.
    offset: c_ulong,
    length: u32,
    rest: [u32; 2],
}

const _: () = {
    assert!(size_of::<Can>() == 104 && size_of::<Known>() == 64 && size_of::<Shape>() == 208);
    assert!(size_of::<Pace>() == 204 && size_of::<Wish>() == 20 && size_of::<Buffer>() == 88);
};

/// `_IOR` is 2 and `_IOW` is 1.
const fn code<T>(way: u32, number: u32) -> u32 {
    way << 30 | (size_of::<T>() as u32) << 16 | (b'V' as u32) << 8 | number
}

fn ask<T>(fd: &OwnedFd, way: u32, number: u32, with: &mut T) -> std::io::Result<()> {
    loop {
        // SAFETY: each number is asked with the type that `videodev2.h` has for it, whose size is a part of it.
        let done = unsafe {
            libc::ioctl(
                fd.as_raw_fd(),
                code::<T>(way, number) as _,
                std::ptr::from_mut(with),
            )
        };
        let e = Error::last_os_error();
        if done != -1 {
            return Ok(());
        }
        if e.raw_os_error() != Some(libc::EINTR) {
            return Err(e);
        }
    }
}

fn new<T>() -> T {
    // SAFETY: only used for the types above, which are numbers and nothing else.
    unsafe { std::mem::zeroed() }
}

/// Memory of the kernel.
struct Map(*mut c_void, usize);

// SAFETY: it can be read from any thread.
unsafe impl Send for Map {}

impl Drop for Map {
    fn drop(&mut self) {
        // SAFETY: it was mapped with this size, and nobody reads it any more.
        unsafe { libc::munmap(self.0, self.1) };
    }
}

struct Device {
    /// Before the device, which has to be open as long as they are there.
    maps: Vec<Map>,
    fd: OwnedFd,
    size: [usize; 2],
    row: usize,
    pixels: u32,
}

impl Device {
    /// None: that is no camera.
    fn at(path: &str) -> std::io::Result<Option<OwnedFd>> {
        let path = CString::new(path).expect("no zero in it");
        // SAFETY: the path ends with a zero, and what is opened belongs to us.
        let fd = unsafe {
            let fd = libc::open(
                path.as_ptr(),
                libc::O_RDWR | libc::O_NONBLOCK | libc::O_CLOEXEC,
            );
            if fd < 0 {
                return Err(Error::last_os_error());
            }
            OwnedFd::from_raw_fd(fd)
        };
        let mut can: Can = new();
        ask(&fd, 2, 0, &mut can)?;
        let all = if can.all & OF_THIS_ONE != 0 {
            can.this
        } else {
            can.all
        };
        Ok((all & CAN_CAPTURE != 0 && all & CAN_STREAM != 0).then_some(fd))
    }

    /// The first one that works. The second one of a camera is often there for other things.
    fn find() -> anyhow::Result<Self> {
        let all = std::fs::read_dir("/dev").into_iter().flatten().flatten();
        let number = |e: std::fs::DirEntry| {
            e.file_name()
                .to_str()?
                .strip_prefix("video")?
                .parse::<u32>()
                .ok()
        };
        let mut all: Vec<u32> = all.filter_map(number).collect();
        all.sort_unstable();
        let mut why = None;
        for n in all {
            let path = format!("/dev/video{n}");
            match Self::at(&path) {
                Ok(Some(fd)) => match Self::set_up(fd) {
                    Ok(d) => return Ok(d),
                    Err(e) => why = Some(e),
                },
                Ok(None) => {}
                Err(e) if e.raw_os_error() == Some(libc::EACCES) => {
                    why = Some(anyhow::anyhow!(
                        "you may not use {path}. Your account has to be in the group “video”"
                    ));
                }
                Err(e) => why = why.or(Some(e.into())),
            }
        }
        Err(why.unwrap_or_else(|| anyhow::anyhow!("there is no camera")))
    }

    fn set_up(fd: OwnedFd) -> anyhow::Result<Self> {
        let mut known = Vec::new();
        for index in 0..64 {
            let mut k: Known = new();
            (k.index, k.kind) = (index, CAPTURE);
            if ask(&fd, 3, 2, &mut k).is_err() {
                break;
            }
            known.push(k.pixels);
        }
        let mut kinds = KINDS.into_iter().filter(|k| known.contains(k));
        let shape = kinds.find_map(|k| {
            let mut s: Shape = new();
            (s.kind, s.w, s.h) = (CAPTURE, WANTED[0], WANTED[1]);
            (s.pixels, s.field) = (k, ANY_FIELD);
            ask(&fd, 3, 5, &mut s).ok()?;
            (s.pixels == k && s.w >= 16 && s.h >= 16 && s.w.max(s.h) <= 8192).then_some(s)
        });
        let s = shape.context("the camera gives pictures of a kind that is not known here")?;
        // Not every camera lets somebody say that.
        let mut pace: Pace = new();
        (pace.kind, pace.time) = (CAPTURE, [1, 30]);
        let _ = ask(&fd, 3, 22, &mut pace);
        let mut wish: Wish = new();
        (wish.count, wish.kind, wish.memory) = (4, CAPTURE, MMAP);
        ask(&fd, 3, 8, &mut wish).map_err(|e| match e.raw_os_error() {
            Some(libc::EBUSY) => anyhow::anyhow!("another app uses the camera"),
            _ => e.into(),
        })?;
        let mut maps = Vec::new();
        for index in 0..wish.count {
            let mut b = Self::buffer(index);
            ask(&fd, 3, 9, &mut b)?;
            let size = b.length as usize;
            // SAFETY: the kernel has said where the buffer is and how large.
            let at = unsafe {
                let how = libc::PROT_READ | libc::PROT_WRITE;
                libc::mmap(
                    std::ptr::null_mut(),
                    size,
                    how,
                    libc::MAP_SHARED,
                    fd.as_raw_fd(),
                    b.offset as libc::off_t,
                )
            };
            ensure!(
                at != libc::MAP_FAILED,
                "no memory for the camera: {}",
                Error::last_os_error()
            );
            maps.push(Map(at, size));
            ask(&fd, 3, 15, &mut b)?;
        }
        ensure!(maps.len() > 1, "the camera has no memory");
        let mut kind = CAPTURE as c_int;
        ask(&fd, 1, 18, &mut kind).map_err(|e| match e.raw_os_error() {
            Some(libc::EBUSY) => anyhow::anyhow!("another app uses the camera"),
            _ => anyhow::anyhow!("the camera does not start: {e}"),
        })?;
        let small = if s.pixels == four(b"YUYV") {
            2 * s.w
        } else {
            s.w
        };
        Ok(Self {
            maps,
            fd,
            size: [s.w as usize, s.h as usize],
            row: s.row.max(small) as usize,
            pixels: s.pixels,
        })
    }

    fn buffer(index: u32) -> Buffer {
        let mut b: Buffer = new();
        (b.index, b.kind, b.memory) = (index, CAPTURE, MMAP);
        b
    }

    /// Waits a moment for the next one. None: there is nothing new, or it is damaged.
    fn next(&self) -> anyhow::Result<Option<Picture>> {
        let mut wait = libc::pollfd {
            fd: self.fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one entry, which lives during the call.
        if unsafe { libc::poll(&mut wait, 1, 100) } <= 0 {
            return Ok(None);
        }
        let mut b = Self::buffer(0);
        match ask(&self.fd, 3, 17, &mut b) {
            Ok(()) => {}
            Err(e) if e.raw_os_error() == Some(libc::ENODEV) => bail!("the camera is gone"),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                // Without a picture it is ready only because something is wrong with it.
                if wait.revents & libc::POLLERR != 0 {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                return Ok(None);
            }
            // As the kernel says, it can go on after that.
            Err(e) if e.raw_os_error() == Some(libc::EIO) => return Ok(None),
            Err(e) => return Err(e.into()),
        }
        let map = self
            .maps
            .get(b.index as usize)
            .context("a picture from nowhere")?;
        // Some say nothing about how much they have written.
        let used = if b.used == 0 {
            map.1
        } else {
            (b.used as usize).min(map.1)
        };
        // SAFETY: the kernel leaves this buffer alone until it is given back below.
        let px = unsafe { std::slice::from_raw_parts(map.0.cast::<u8>(), used) };
        let p = match self.pixels {
            _ if b.flags & BROKEN != 0 => None,
            k if k == four(b"NV12") => Picture::of(Kind::Nv12, self.size, self.row, px),
            k if k == four(b"YUYV") => Picture::of(Kind::Yuyv, self.size, self.row, px),
            _ => of_jpeg(px).ok(),
        };
        ask(&self.fd, 3, 15, &mut b)?;
        Ok(p)
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        let mut kind = CAPTURE as c_int;
        let _ = ask(&self.fd, 1, 19, &mut kind);
    }
}

/// It is on until this is dropped.
pub enum Camera {
    Kernel(#[allow(dead_code)] Kernel),
    PipeWire(#[allow(dead_code)] pipewire::Camera),
}

impl Camera {
    /// Takes a moment. PipeWire is asked if no camera gives its pictures to the kernel.
    pub fn open(give: Give) -> anyhow::Result<Self> {
        let e = match Kernel::open(give.clone()) {
            Ok(k) => return Ok(Self::Kernel(k)),
            Err(e) => e,
        };
        match pipewire::Camera::open(give) {
            Ok(p) => Ok(Self::PipeWire(p)),
            Err(other) => {
                eprintln!("the camera, with PipeWire: {other:#}");
                Err(e)
            }
        }
    }
}

pub struct Kernel {
    ends: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Kernel {
    fn open(give: Give) -> anyhow::Result<Self> {
        let device = Device::find()?;
        let ends = Arc::new(AtomicBool::new(false));
        let over = ends.clone();
        let run = move || {
            while !over.load(Ordering::Relaxed) {
                match device.next() {
                    Ok(p) => p.into_iter().for_each(|p| give(p)),
                    // Whoever waits for pictures says after a while that there are none.
                    Err(e) => return eprintln!("the camera: {e:#}"),
                }
            }
        };
        let thread = std::thread::Builder::new()
            .name("camera".into())
            .spawn(run)?;
        Ok(Self {
            ends,
            thread: Some(thread),
        })
    }
}

impl Drop for Kernel {
    fn drop(&mut self) {
        self.ends.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// Needs a camera, or `linux/fake-camera.c`, which gives a picture that is known.
    #[test]
    #[ignore = "it needs a camera"]
    fn a_camera_gives_pictures() {
        for round in 0..3 {
            let (tell, seen) = std::sync::mpsc::channel();
            let from = Instant::now();
            let camera = Camera::open(Arc::new(move |p| drop(tell.send(p)))).unwrap();
            let all: Vec<Picture> = (0..20)
                .map(|_| seen.recv_timeout(Duration::from_secs(5)).unwrap())
                .collect();
            println!(
                "{round}: 20 pictures in {:?}, {:?}",
                from.elapsed(),
                all[0].look(100, 100)
            );
            if std::env::var_os("DENKINK_FAKE_CAMERA").is_some() {
                // On the left it is red, on the right blue, and what moves is not at the same place.
                let [red, blue] = [40, 600].map(|x| all[5].look(x, 240).0);
                assert!(
                    red[2] > 200 && red[1] < 128 && blue[1] > 200 && blue[2] < 128,
                    "{red:?} {blue:?}"
                );
                assert_eq!(all[0].look(0, 0).1, [640, 480]);
            }
            let from = Instant::now();
            drop(camera);
            assert!(from.elapsed() < Duration::from_millis(500));
        }
    }
}

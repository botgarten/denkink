//! What Android itself writes down and reads: speech and pictures. A thin layer over `media/NdkMediaCodec.h`.

use anyhow::{Context as _, bail, ensure};
use std::ffi::{CString, c_char, c_void};
use std::ptr::null_mut;
use std::time::Duration;

type Ref = *mut c_void;

/// `AMediaCodecBufferInfo`.
#[repr(C)]
#[derive(Default)]
struct Info {
    offset: i32,
    size: i32,
    time: i64,
    flags: u32,
}

#[link(name = "mediandk")]
unsafe extern "C" {
    fn AMediaFormat_new() -> Ref;
    fn AMediaFormat_delete(f: Ref) -> i32;
    fn AMediaFormat_setInt32(f: Ref, name: *const c_char, v: i32);
    fn AMediaFormat_getInt32(f: Ref, name: *const c_char, out: *mut i32) -> bool;
    fn AMediaFormat_setString(f: Ref, name: *const c_char, v: *const c_char);
    fn AMediaCodec_createEncoderByType(mime: *const c_char) -> Ref;
    fn AMediaCodec_createDecoderByType(mime: *const c_char) -> Ref;
    fn AMediaCodec_delete(c: Ref) -> i32;
    fn AMediaCodec_configure(c: Ref, f: Ref, surface: Ref, crypto: Ref, flags: u32) -> i32;
    fn AMediaCodec_start(c: Ref) -> i32;
    fn AMediaCodec_stop(c: Ref) -> i32;
    fn AMediaCodec_setParameters(c: Ref, f: Ref) -> i32;
    fn AMediaCodec_getInputBuffer(c: Ref, i: usize, size: *mut usize) -> *mut u8;
    fn AMediaCodec_getOutputBuffer(c: Ref, i: usize, size: *mut usize) -> *mut u8;
    fn AMediaCodec_dequeueInputBuffer(c: Ref, us: i64) -> isize;
    fn AMediaCodec_queueInputBuffer(
        c: Ref,
        i: usize,
        offset: i64,
        size: usize,
        us: u64,
        flags: u32,
    ) -> i32;
    fn AMediaCodec_dequeueOutputBuffer(c: Ref, info: *mut Info, us: i64) -> isize;
    fn AMediaCodec_getInputFormat(c: Ref) -> Ref;
    fn AMediaCodec_getOutputFormat(c: Ref) -> Ref;
    fn AMediaCodec_releaseOutputBuffer(c: Ref, i: usize, render: bool) -> i32;
}

const ENCODE: u32 = 1;
/// Not a piece, but what one has to know to read them.
const ABOUT: u32 = 2;
const LATER: isize = -1;
const OTHER_FORMAT: isize = -2;
const OTHER_BUFFERS: isize = -3;

/// How something is written down, and its kind if it was made here.
pub struct Format(Ref, Option<CString>);

// SAFETY: it is a list of values, and nobody else has this one.
unsafe impl Send for Format {}

impl Format {
    pub fn empty() -> Self {
        // SAFETY: no conditions.
        Self(unsafe { AMediaFormat_new() }, None)
    }

    pub fn new(mime: &str) -> Self {
        let mut f = Self::empty();
        let mime = CString::new(mime).unwrap_or_default();
        // SAFETY: it copies both texts.
        unsafe { AMediaFormat_setString(f.0, c"mime".as_ptr(), mime.as_ptr()) };
        f.1 = Some(mime);
        f
    }

    pub fn with(self, name: &str, v: i32) -> Self {
        let name = CString::new(name).unwrap_or_default();
        // SAFETY: it copies the name.
        unsafe { AMediaFormat_setInt32(self.0, name.as_ptr(), v) };
        self
    }

    pub fn get(&self, name: &str) -> Option<i32> {
        let name = CString::new(name).ok()?;
        let mut v = 0;
        // SAFETY: both pointers live during the call.
        unsafe { AMediaFormat_getInt32(self.0, name.as_ptr(), &mut v) }.then_some(v)
    }
}

impl Drop for Format {
    fn drop(&mut self) {
        // SAFETY: it belongs to whoever has this.
        unsafe { AMediaFormat_delete(self.0) };
    }
}

/// What a codec has made of what it was given.
pub struct Out {
    pub data: Vec<u8>,
    /// Only what one has to know to read the rest.
    pub about: bool,
}

pub struct Codec {
    codec: Ref,
    /// How it puts down what it gives, once it has said so.
    pub gives: Option<Format>,
}

// SAFETY: a codec may be used by one thread after another, and nobody else has this one.
unsafe impl Send for Codec {}

impl Codec {
    /// `trouble`: what it means if there is none.
    pub fn encoder(how: &Format, trouble: &str) -> anyhow::Result<Self> {
        Self::make(how, ENCODE, trouble)
    }

    pub fn decoder(how: &Format, trouble: &str) -> anyhow::Result<Self> {
        Self::make(how, 0, trouble)
    }

    fn make(how: &Format, flags: u32, trouble: &str) -> anyhow::Result<Self> {
        let mime = how.1.as_ref().context("no kind")?;
        #[cfg(test)]
        hear_the_system();
        // SAFETY: the texts live during the calls, and what is made belongs to this.
        unsafe {
            let codec = match flags & ENCODE != 0 {
                true => AMediaCodec_createEncoderByType(mime.as_ptr()),
                false => AMediaCodec_createDecoderByType(mime.as_ptr()),
            };
            ensure!(!codec.is_null(), "{trouble}");
            let made = Self { codec, gives: None };
            let done = AMediaCodec_configure(codec, how.0, null_mut(), null_mut(), flags);
            ensure!(done == 0, "{trouble} ({done})");
            let done = AMediaCodec_start(codec);
            ensure!(done == 0, "{trouble} ({done})");
            Ok(made)
        }
    }

    /// Something to work on. `us`: when it is, which only has to go on.
    pub fn give(&mut self, data: &[u8], us: i64, flags: u32, wait: Duration) -> anyhow::Result<()> {
        self.fill(data.len(), us, flags, wait, |to| to.copy_from_slice(data))
    }

    /// The same, but written right where it has to go.
    pub fn fill(
        &mut self,
        size: usize,
        us: i64,
        flags: u32,
        wait: Duration,
        write: impl FnOnce(&mut [u8]),
    ) -> anyhow::Result<()> {
        // SAFETY: the buffer belongs to us between the two calls, and it has as many bytes as it says.
        unsafe {
            let i = AMediaCodec_dequeueInputBuffer(self.codec, wait.as_micros() as i64);
            let Ok(i) = usize::try_from(i) else {
                bail!("it is busy ({i})");
            };
            let mut room = 0;
            let to = AMediaCodec_getInputBuffer(self.codec, i, &mut room);
            let fits = !to.is_null() && room >= size;
            if fits {
                write(std::slice::from_raw_parts_mut(to, size));
            }
            let size = if fits { size } else { 0 };
            let done = AMediaCodec_queueInputBuffer(self.codec, i, 0, size, us as u64, flags);
            ensure!(done == 0 && fits, "it does not take that ({done}, {room})");
        }
        Ok(())
    }

    /// None: there is nothing more at the moment.
    pub fn take(&mut self, wait: Duration) -> anyhow::Result<Option<Out>> {
        loop {
            let mut info = Info::default();
            // SAFETY: the buffer belongs to us until it is given back, and it has as many bytes as it says.
            unsafe {
                let us = wait.as_micros() as i64;
                let i = AMediaCodec_dequeueOutputBuffer(self.codec, &mut info, us);
                match i {
                    LATER => return Ok(None),
                    OTHER_FORMAT => {
                        self.gives = Some(Format(AMediaCodec_getOutputFormat(self.codec), None));
                        continue;
                    }
                    OTHER_BUFFERS => continue,
                    _ => {}
                }
                let i = usize::try_from(i).context("it does not work any more")?;
                let mut room = 0;
                let from = AMediaCodec_getOutputBuffer(self.codec, i, &mut room);
                let (start, n) = (info.offset.max(0) as usize, info.size.max(0) as usize);
                let data = match !from.is_null() && start + n <= room {
                    true => std::slice::from_raw_parts(from.add(start), n).to_vec(),
                    false => Vec::new(),
                };
                AMediaCodec_releaseOutputBuffer(self.codec, i, false);
                return Ok(Some(Out {
                    data,
                    about: info.flags & ABOUT != 0,
                }));
            }
        }
    }

    /// How it wants to have what it is given.
    pub fn takes(&self) -> Format {
        // SAFETY: the codec lives, and the list belongs to us.
        Format(unsafe { AMediaCodec_getInputFormat(self.codec) }, None)
    }

    /// Changes something while it runs.
    pub fn set(&self, what: &Format) {
        // SAFETY: both live during the call.
        unsafe { AMediaCodec_setParameters(self.codec, what.0) };
    }
}

impl Drop for Codec {
    fn drop(&mut self) {
        // SAFETY: it belongs to whoever has this, and nothing of it is used any more.
        unsafe {
            AMediaCodec_stop(self.codec);
            AMediaCodec_delete(self.codec);
        }
    }
}

/// An app hears what the system answers. A test that runs alone on a phone has to begin with that itself.
#[cfg(test)]
pub fn hear_the_system() {
    unsafe extern "C" {
        fn dlopen(name: *const c_char, flags: i32) -> Ref;
        fn dlsym(from: Ref, name: *const c_char) -> Ref;
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: the function takes nothing and gives nothing.
    ONCE.call_once(|| unsafe {
        let lib = dlopen(c"libbinder_ndk.so".as_ptr(), 2);
        let start = dlsym(lib, c"ABinderProcess_startThreadPool".as_ptr());
        assert!(!start.is_null());
        std::mem::transmute::<Ref, extern "C" fn()>(start)();
    });
}

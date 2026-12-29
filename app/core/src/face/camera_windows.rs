//! The camera of a computer with Windows, over Media Foundation. A thread asks for one picture after the other.

use super::{Give, Kind, Picture};
use anyhow::{Context as _, ensure};
use std::ffi::c_void;
use std::mem::transmute;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::sync_channel;
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::Win32::Media::MediaFoundation::{
    IMF2DBuffer, IMFActivate, IMFAttributes, IMFMediaSource, IMFMediaType, IMFSourceReader,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
    MF_E_HW_MFT_FAILED_START_STREAMING, MF_E_NO_MORE_TYPES,
    MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE,
    MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING,
    MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR,
    MF_VERSION, MFMediaType_Video, MFSTARTUP_LITE, MFVideoFormat_NV12, MFVideoFormat_YUY2,
};
use windows::Win32::System::Com::{
    COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{GUID, HRESULT, Interface as _, s, w};

const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const WANTED: [u32; 2] = [640, 480];

/// What is needed of Media Foundation. Some editions of Windows come without it, and there the app has to start too.
struct Foundation {
    start: unsafe extern "system" fn(u32, u32) -> HRESULT,
    stop: unsafe extern "system" fn() -> HRESULT,
    attributes: unsafe extern "system" fn(*mut Option<IMFAttributes>, u32) -> HRESULT,
    media_type: unsafe extern "system" fn(*mut Option<IMFMediaType>) -> HRESULT,
    devices:
        unsafe extern "system" fn(*mut c_void, *mut *mut Option<IMFActivate>, *mut u32) -> HRESULT,
    reader: unsafe extern "system" fn(
        *mut c_void,
        *mut c_void,
        *mut Option<IMFSourceReader>,
    ) -> HRESULT,
}

fn foundation() -> anyhow::Result<&'static Foundation> {
    static FOUND: OnceLock<Option<Foundation>> = OnceLock::new();
    let load = || {
        // SAFETY: they are what the headers of these libraries say, and the libraries stay.
        unsafe {
            let library = |name| LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok();
            let (plat, mf, read) = (
                library(w!("mfplat.dll"))?,
                library(w!("mf.dll"))?,
                library(w!("mfreadwrite.dll"))?,
            );
            Some(Foundation {
                start: transmute::<Any, _>(GetProcAddress(plat, s!("MFStartup"))?),
                stop: transmute::<Any, _>(GetProcAddress(plat, s!("MFShutdown"))?),
                attributes: transmute::<Any, _>(GetProcAddress(plat, s!("MFCreateAttributes"))?),
                media_type: transmute::<Any, _>(GetProcAddress(plat, s!("MFCreateMediaType"))?),
                devices: transmute::<Any, _>(GetProcAddress(mf, s!("MFEnumDeviceSources"))?),
                reader: transmute::<Any, _>(GetProcAddress(
                    read,
                    s!("MFCreateSourceReaderFromMediaSource"),
                )?),
            })
        }
    };
    let found = FOUND.get_or_init(load).as_ref();
    found.context("this Windows has no Media Foundation. The Media Feature Pack brings it")
}

type Any = unsafe extern "system" fn() -> isize;

/// Both of them are there as long as this is, on this thread.
struct Set;

impl Set {
    fn up() -> anyhow::Result<Self> {
        // SAFETY: on a thread of its own, and `drop` is the opposite.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let set = foundation().and_then(|f| Ok((f.start)(MF_VERSION, MFSTARTUP_LITE).ok()?));
            if set.is_err() {
                CoUninitialize();
            }
            set?;
        }
        Ok(Self)
    }
}

impl Drop for Set {
    fn drop(&mut self) {
        // SAFETY: everything that was made after `up` is gone by now.
        unsafe {
            if let Ok(f) = foundation() {
                let _ = (f.stop)();
            }
            CoUninitialize();
        }
    }
}

fn attributes(n: u32) -> anyhow::Result<IMFAttributes> {
    let mut a = None;
    // SAFETY: it makes one, or says why not.
    unsafe { (foundation()?.attributes)(&mut a, n).ok()? };
    a.context("no memory")
}

struct Device {
    /// Before what it reads from.
    reader: IMFSourceReader,
    source: IMFMediaSource,
    kind: Kind,
    size: [usize; 2],
    row: usize,
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: nobody reads any more. Only then the light of the camera goes out.
        unsafe {
            let _ = self.source.Shutdown();
        }
    }
}

fn first() -> anyhow::Result<IMFMediaSource> {
    let how = attributes(1)?;
    // SAFETY: as in mfidl.h. All that are found are given back, and then the list of them.
    unsafe {
        let camera = &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID;
        how.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, camera)?;
        let (mut all, mut n) = (std::ptr::null_mut::<Option<IMFActivate>>(), 0);
        (foundation()?.devices)(how.as_raw(), &mut all, &mut n).ok()?;
        let found: Vec<IMFActivate> = (0..n as usize)
            .filter_map(|i| (*all.add(i)).take())
            .collect();
        CoTaskMemFree(Some(all.cast()));
        ensure!(!found.is_empty(), "there is no camera");
        let mut why = None;
        for one in found {
            match one.ActivateObject::<IMFMediaSource>() {
                Ok(s) => return Ok(s),
                Err(e) => why = Some(e),
            }
        }
        let why = why.expect("one has failed");
        Err(told(&why))
    }
}

/// What went wrong, in words that help.
fn told(e: &windows::core::Error) -> anyhow::Error {
    match e.code() {
        E_ACCESSDENIED => {
            anyhow::anyhow!("Windows does not allow it: Settings, Privacy & security, Camera")
        }
        MF_E_HW_MFT_FAILED_START_STREAMING => anyhow::anyhow!("another app uses the camera"),
        MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED => anyhow::anyhow!("the camera is gone"),
        _ => anyhow::anyhow!("the camera cannot be used: {e}"),
    }
}

impl Device {
    fn find() -> anyhow::Result<Self> {
        let source = first()?;
        let how = attributes(1)?;
        // SAFETY: as in mfreadwrite.h.
        unsafe {
            // It turns whatever the camera gives into what is wanted here.
            how.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            let mut reader = None;
            let made = (foundation()?.reader)(source.as_raw(), how.as_raw(), &mut reader).ok();
            made.map_err(|e| told(&e))?;
            let reader: IMFSourceReader = reader.context("no memory")?;
            let size = Self::best(&reader);
            let mut device = Self {
                reader,
                source,
                kind: Kind::Nv12,
                size: [0; 2],
                row: 0,
            };
            let kinds = [
                (Kind::Nv12, MFVideoFormat_NV12),
                (Kind::Yuyv, MFVideoFormat_YUY2),
            ];
            let set = kinds.iter().find(|(_, k)| {
                let sizes = [Some(size), None];
                sizes.into_iter().any(|s| device.set(k, s).is_ok())
            });
            device.kind = set
                .context("the camera gives pictures of a kind that is not known here")?
                .0;
            device.look()?;
            Ok(device)
        }
    }

    /// The size that the camera has itself and that is nearest to what is needed, quick enough if possible.
    unsafe fn best(reader: &IMFSourceReader) -> (u64, Option<u64>) {
        let mut best: Option<(u32, u64, u64)> = None;
        for i in 0..500 {
            // SAFETY: it says when there are no more of them.
            let one = unsafe { reader.GetNativeMediaType(STREAM, i) };
            let one = match one {
                Ok(t) => t,
                Err(e) if e.code() == MF_E_NO_MORE_TYPES => break,
                Err(_) => break,
            };
            // SAFETY: both are numbers.
            let (size, rate) = unsafe {
                (
                    one.GetUINT64(&MF_MT_FRAME_SIZE),
                    one.GetUINT64(&MF_MT_FRAME_RATE),
                )
            };
            let (Ok(size), rate) = (size, rate.unwrap_or(30 << 32 | 1)) else {
                continue;
            };
            let [w, h] = [(size >> 32) as u32, size as u32];
            let hz = (rate >> 32) as u32 / (rate as u32).max(1);
            let small = if w.min(h) < WANTED[1] { 4000 } else { 0 };
            let far = w.abs_diff(WANTED[0])
                + h.abs_diff(WANTED[1])
                + small
                + 100 * hz.abs_diff(30).min(30);
            if best.is_none_or(|b| far < b.0) {
                best = Some((far, size, rate));
            }
        }
        best.map_or(
            (u64::from(WANTED[0]) << 32 | u64::from(WANTED[1]), None),
            |b| (b.1, Some(b.2)),
        )
    }

    unsafe fn set(&self, kind: &GUID, size: Option<(u64, Option<u64>)>) -> anyhow::Result<()> {
        // SAFETY: as in mfreadwrite.h.
        unsafe {
            let mut t = None;
            (foundation()?.media_type)(&mut t).ok()?;
            let t = t.context("no memory")?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, kind)?;
            if let Some((size, rate)) = size {
                t.SetUINT64(&MF_MT_FRAME_SIZE, size)?;
                if let Some(r) = rate {
                    t.SetUINT64(&MF_MT_FRAME_RATE, r)?;
                }
            }
            Ok(self.reader.SetCurrentMediaType(STREAM, None, &t)?)
        }
    }

    /// How large the pictures are that come. It can change while they do.
    fn look(&mut self) -> anyhow::Result<()> {
        // SAFETY: the reader has a type since `find`.
        let (size, row) = unsafe {
            let t = self.reader.GetCurrentMediaType(STREAM)?;
            (
                t.GetUINT64(&MF_MT_FRAME_SIZE)?,
                t.GetUINT32(&MF_MT_DEFAULT_STRIDE),
            )
        };
        self.size = [(size >> 32) as usize, (size & 0xffff_ffff) as usize];
        let least = self.size[0] * if self.kind == Kind::Yuyv { 2 } else { 1 };
        // It is a number with a sign, and from below to above only for other kinds.
        self.row = (row.unwrap_or(0) as i32).max(0) as usize;
        self.row = self.row.max(least);
        Ok(())
    }

    /// Waits for the next one. None: there is nothing new.
    fn next(&mut self) -> anyhow::Result<Option<Picture>> {
        let (mut flags, mut sample) = (0, None);
        // SAFETY: all of them live during the call.
        unsafe {
            self.reader
                .ReadSample(STREAM, 0, None, Some(&mut flags), None, Some(&mut sample))
        }
        .map_err(|e| told(&e))?;
        let over = (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_ENDOFSTREAM.0) as u32;
        ensure!(flags & over == 0, "the camera is gone");
        if flags & 0x30 != 0 {
            self.look()?;
        }
        let Some(sample) = sample else {
            return Ok(None);
        };
        // SAFETY: the memory is only read between both calls, and as much of it as they say.
        unsafe {
            let b = sample.ConvertToContiguousBuffer()?;
            // This one knows how long the rows really are.
            if let Ok(flat) = b.cast::<IMF2DBuffer>() {
                let (mut at, mut row) = (std::ptr::null_mut(), 0);
                if flat.Lock2D(&mut at, &mut row).is_ok() {
                    let rows = if self.kind == Kind::Nv12 {
                        self.size[1] * 3 / 2
                    } else {
                        self.size[1]
                    };
                    let p = usize::try_from(row).ok().and_then(|row| {
                        let px = std::slice::from_raw_parts(at.cast_const(), row * rows);
                        Picture::of(self.kind, self.size, row, px)
                    });
                    flat.Unlock2D()?;
                    if p.is_some() {
                        return Ok(p);
                    }
                }
            }
            let (mut at, mut n) = (std::ptr::null_mut(), 0);
            b.Lock(&mut at, None, Some(&mut n))?;
            let px = std::slice::from_raw_parts(at.cast_const(), n as usize);
            let p = Picture::of(self.kind, self.size, self.row, px);
            b.Unlock()?;
            Ok(p)
        }
    }
}

/// It is on until this is dropped.
pub struct Camera {
    ends: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Camera {
    /// Takes a moment.
    pub fn open(give: Give) -> anyhow::Result<Self> {
        let ends = Arc::new(AtomicBool::new(false));
        let over = ends.clone();
        let (tell, ready) = sync_channel(1);
        // All of it belongs to one thread.
        let run = move || {
            let set = match Set::up() {
                Ok(s) => s,
                Err(e) => return drop(tell.send(Err(e))),
            };
            let mut device = match Device::find() {
                Ok(d) => d,
                Err(e) => return drop(tell.send(Err(e))),
            };
            let _ = tell.send(Ok(()));
            while !over.load(Ordering::Relaxed) {
                match device.next() {
                    Ok(p) => p.into_iter().for_each(|p| give(p)),
                    Err(e) => {
                        eprintln!("the camera: {e:#}");
                        break;
                    }
                }
            }
            drop(device);
            drop(set);
        };
        let thread = std::thread::Builder::new()
            .name("camera".into())
            .spawn(run)?;
        let camera = Self {
            ends,
            thread: Some(thread),
        };
        ready.recv().context("the camera does not start")??;
        Ok(camera)
    }
}

impl Drop for Camera {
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

    /// Whether there is one or not: it opens or says why not, and does not hang.
    #[test]
    fn a_camera_opens_or_says_why_not() {
        match Camera::open(Arc::new(|_| {})) {
            Ok(c) => drop(c),
            Err(e) => assert!(!format!("{e:#}").is_empty()),
        }
    }
}

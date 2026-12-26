//! What the system does for faces: the camera, and pictures as H.264 and back. All of it is part of macOS.

use super::{SIDE, whole_in};
use anyhow::{Context as _, ensure};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject};
use objc2::{AnyThread as _, DefinedClass as _, class, define_class, msg_send};
use rune::NativeSurface;
use rune::native_surface::ColorInfo;
use rune::native_surface::macos::{CFRetained, CVPixelBuffer, PixelBuffer};
use rune_objc::core_media::{CMSampleBuffer, CMTime};
use std::ffi::{CStr, c_char, c_void};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};

/// Any object of the system: they are all counted in the same way.
type Ref = *const c_void;
type Status = i32;
/// `FourCharCode`.
const H264: u32 = u32::from_be_bytes(*b"avc1");
/// Brightness, and colors in half the size.
const PIXELS: u32 = u32::from_be_bytes(*b"420v");
/// Nobody sends larger ones, whatever they say.
const LARGEST: i32 = 1024;

#[repr(C)]
struct Told {
    call: unsafe extern "C" fn(
        *mut c_void,
        *mut c_void,
        Status,
        u32,
        *const CVPixelBuffer,
        CMTime,
        CMTime,
    ),
    user: *mut c_void,
}

/// `CMVideoDimensions`.
#[repr(C)]
struct Size {
    w: i32,
    h: i32,
}

type Packs = unsafe extern "C" fn(*mut c_void, *mut c_void, Status, u32, *const CMSampleBuffer);

#[link(name = "VideoToolbox", kind = "framework")]
unsafe extern "C" {
    fn VTCompressionSessionCreate(
        allocator: Ref,
        width: i32,
        height: i32,
        codec: u32,
        encoder: Ref,
        pixels: Ref,
        memory: Ref,
        call: Packs,
        user: *mut c_void,
        out: *mut Ref,
    ) -> Status;
    fn VTCompressionSessionInvalidate(s: Ref);
    fn VTCompressionSessionGetPixelBufferPool(s: Ref) -> Ref;
    fn VTCompressionSessionEncodeFrame(
        s: Ref,
        image: *const CVPixelBuffer,
        at: CMTime,
        long: CMTime,
        how: Ref,
        frame: *mut c_void,
        info: *mut u32,
    ) -> Status;
    fn VTCompressionSessionCompleteFrames(s: Ref, until: CMTime) -> Status;
    fn VTSessionSetProperty(s: Ref, key: Ref, value: Ref) -> Status;
    fn VTPixelTransferSessionCreate(allocator: Ref, out: *mut Ref) -> Status;
    fn VTPixelTransferSessionTransferImage(
        s: Ref,
        from: *const CVPixelBuffer,
        to: *const CVPixelBuffer,
    ) -> Status;
    fn VTDecompressionSessionCreate(
        allocator: Ref,
        format: Ref,
        decoder: Ref,
        pixels: Ref,
        call: *const Told,
        out: *mut Ref,
    ) -> Status;
    fn VTDecompressionSessionInvalidate(s: Ref);
    fn VTDecompressionSessionDecodeFrame(
        s: Ref,
        sample: Ref,
        flags: u32,
        frame: *mut c_void,
        info: *mut u32,
    ) -> Status;

    static kVTVideoEncoderSpecification_EnableLowLatencyRateControl: Ref;
    static kVTCompressionPropertyKey_RealTime: Ref;
    static kVTCompressionPropertyKey_AllowFrameReordering: Ref;
    static kVTCompressionPropertyKey_ProfileLevel: Ref;
    static kVTProfileLevel_H264_ConstrainedHigh_AutoLevel: Ref;
    static kVTCompressionPropertyKey_AverageBitRate: Ref;
    static kVTCompressionPropertyKey_ExpectedFrameRate: Ref;
    static kVTCompressionPropertyKey_MaxKeyFrameInterval: Ref;
    static kVTCompressionPropertyKey_ColorPrimaries: Ref;
    static kVTCompressionPropertyKey_TransferFunction: Ref;
    static kVTCompressionPropertyKey_YCbCrMatrix: Ref;
    static kVTEncodeFrameOptionKey_ForceKeyFrame: Ref;
    static kVTPixelTransferPropertyKey_ScalingMode: Ref;
    static kVTScalingMode_Trim: Ref;
    static kVTPixelTransferPropertyKey_DestinationColorPrimaries: Ref;
    static kVTPixelTransferPropertyKey_DestinationTransferFunction: Ref;
    static kVTPixelTransferPropertyKey_DestinationYCbCrMatrix: Ref;
}

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    fn CVPixelBufferPoolCreatePixelBuffer(
        allocator: Ref,
        pool: Ref,
        out: *mut *const CVPixelBuffer,
    ) -> Status;

    static kCVPixelBufferPixelFormatTypeKey: Ref;
    static kCVPixelBufferIOSurfacePropertiesKey: Ref;
    static kCVPixelBufferMetalCompatibilityKey: Ref;
    static kCVImageBufferColorPrimaries_ITU_R_709_2: Ref;
    static kCVImageBufferTransferFunction_ITU_R_709_2: Ref;
    static kCVImageBufferYCbCrMatrix_ITU_R_709_2: Ref;
}

#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMVideoFormatDescriptionCreateFromH264ParameterSets(
        allocator: Ref,
        count: usize,
        sets: *const *const u8,
        sizes: *const usize,
        header: i32,
        out: *mut Ref,
    ) -> Status;
    fn CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
        format: Ref,
        i: usize,
        set: *mut *const u8,
        size: *mut usize,
        count: *mut usize,
        header: *mut i32,
    ) -> Status;
    fn CMVideoFormatDescriptionGetDimensions(format: Ref) -> Size;
    fn CMBlockBufferCreateWithMemoryBlock(
        allocator: Ref,
        memory: *mut c_void,
        size: usize,
        memory_allocator: Ref,
        source: Ref,
        offset: usize,
        long: usize,
        flags: u32,
        out: *mut Ref,
    ) -> Status;
    fn CMBlockBufferReplaceDataBytes(from: Ref, to: Ref, offset: usize, long: usize) -> Status;
    fn CMSampleBufferCreateReady(
        allocator: Ref,
        data: Ref,
        format: Ref,
        samples: isize,
        times: isize,
        time: Ref,
        sizes: isize,
        size: *const usize,
        out: *mut Ref,
    ) -> Status;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(r: Ref);
}

/// An object that belongs to whoever has this.
struct Own(Ref);

// SAFETY: sessions and descriptions may be used by one thread after another, and nobody else has this one.
unsafe impl Send for Own {}

impl Own {
    /// What a function of the system has made, if it has worked.
    fn of(what: &str, make: impl FnOnce(*mut Ref) -> Status) -> anyhow::Result<Self> {
        let mut out = null();
        let done = make(&mut out);
        ensure!(done == 0 && !out.is_null(), "{what} ({done})");
        Ok(Self(out))
    }
}

impl Drop for Own {
    fn drop(&mut self) {
        // SAFETY: `of` got it with one count that belongs to it.
        unsafe { CFRelease(self.0) };
    }
}

fn number(n: i32) -> Retained<AnyObject> {
    // SAFETY: as in NSNumber.h.
    unsafe { msg_send![class!(NSNumber), numberWithInt: n] }
}

fn yes(on: bool) -> Retained<AnyObject> {
    // SAFETY: as in NSNumber.h. It is the same as `CFBoolean`.
    unsafe { msg_send![class!(NSNumber), numberWithBool: Bool::new(on)] }
}

fn at(o: &AnyObject) -> Ref {
    std::ptr::from_ref(o).cast()
}

/// It is the same as a `CFDictionary`.
fn dictionary<const N: usize>(all: [(Ref, &AnyObject); N]) -> Retained<AnyObject> {
    let keys = all.map(|a| a.0.cast::<AnyObject>());
    let values = all.map(|a| std::ptr::from_ref(a.1));
    // SAFETY: as in NSDictionary.h: both are N objects that live during the call, and it keeps them.
    unsafe {
        msg_send![class!(NSDictionary), dictionaryWithObjects: values.as_ptr(), forKeys: keys.as_ptr(), count: N]
    }
}

/// How pictures lie in memory, so that the window can show them without a copy.
fn pixels() -> Retained<AnyObject> {
    let (kind, on, any) = (number(PIXELS as i32), yes(true), dictionary([]));
    // SAFETY: the names are constants of the system.
    let keys = unsafe {
        [
            kCVPixelBufferPixelFormatTypeKey,
            kCVPixelBufferMetalCompatibilityKey,
            kCVPixelBufferIOSurfacePropertiesKey,
        ]
    };
    dictionary([(keys[0], &kind), (keys[1], &on), (keys[2], &any)])
}

fn set(session: &Own, key: Ref, value: Ref) {
    // What a system does not know it does in its own way.
    // SAFETY: the session is alive, and it keeps the value.
    unsafe { VTSessionSetProperty(session.0, key, value) };
}

/// A picture as the system has it. Nobody changes it any more.
#[derive(Clone)]
pub struct Picture(CFRetained<CVPixelBuffer>);

// SAFETY: the count of owners is safe to change from anywhere, and the pixels are only read.
unsafe impl Send for Picture {}

impl Picture {
    pub fn show(&self, on: &NativeSurface, n: u64) -> anyhow::Result<()> {
        let p = PixelBuffer::new(self.0.clone())
            .or_else(|_| PixelBuffer::new_with_color(self.0.clone(), ColorInfo::default()));
        p.and_then(|p| on.push(p, n)).map_err(anyhow::Error::msg)
    }

    /// One in which each point of the brightness is what `of` says, and all colors as well.
    #[cfg(any(test, feature = "trial"))]
    pub fn drawn([w, h]: [usize; 2], of: impl Fn(usize, usize) -> [u8; 3]) -> Self {
        use rune_objc::core_video::CVPixelBufferLockFlags;
        let how = pixels();
        // SAFETY: `how` is a dictionary with what `create` wants, and it is alive. The memory is locked while it
        // is written, nobody else has it yet, and rows and planes are as large as the buffer says.
        unsafe {
            let how = &*at(&how).cast();
            let b = CVPixelBuffer::create(w, h, PIXELS, Some(how)).expect("a picture");
            let flags = CVPixelBufferLockFlags::empty();
            assert_eq!(b.lock_base_address(flags), 0);
            for plane in 0..2 {
                let start = b.base_address_of_plane(plane).cast::<u8>();
                let row = b.bytes_per_row_of_plane(plane).unwrap();
                for y in 0..h >> plane {
                    for x in 0..w >> plane {
                        let [light, blue, red] = of(x << plane, y << plane);
                        let to = start.add(y * row);
                        match plane {
                            0 => to.add(x).write(light),
                            _ => to.add(2 * x).cast::<[u8; 2]>().write([blue, red]),
                        }
                    }
                }
            }
            b.unlock_base_address(flags);
            Self(b)
        }
    }

    /// Brightness, blue and red at a point, and how large it is.
    #[cfg(any(test, feature = "trial"))]
    pub fn look(&self, x: usize, y: usize) -> ([u8; 3], [usize; 2]) {
        use rune_objc::core_video::CVPixelBufferLockFlags;
        let b = &self.0;
        // SAFETY: as above, and it is only read.
        unsafe {
            let flags = CVPixelBufferLockFlags::ReadOnly;
            assert_eq!(b.lock_base_address(flags), 0);
            let row = |p: usize| b.bytes_per_row_of_plane(p).unwrap();
            let start = |p: usize| b.base_address_of_plane(p).cast::<u8>();
            let light = start(0).add(y * row(0) + x).read();
            let color = start(1).add(y / 2 * row(1) + x / 2 * 2);
            let color = color.cast::<[u8; 2]>().read();
            b.unlock_base_address(flags);
            ([light, color[0], color[1]], [b.width(), b.height()])
        }
    }
}

// --- To bytes ---

type Packed = Mutex<Option<Vec<u8>>>;

/// Cuts pictures to a small square and writes them down.
pub struct Packer {
    session: Own,
    cut: Own,
    /// Where the system puts what is done. It stays where it is until the session has ended.
    out: Box<Packed>,
    at: i64,
}

impl Packer {
    pub fn new(bits: u32, rate: u32) -> anyhow::Result<Self> {
        let out = Box::new(Packed::default());
        let user = std::ptr::from_ref(&*out).cast_mut().cast();
        let (how, side) = (pixels(), SIDE as i32);
        // SAFETY: a constant of the system.
        let quick = unsafe { kVTVideoEncoderSpecification_EnableLowLatencyRateControl };
        let quick = dictionary([(quick, &yes(true))]);
        let make = |encoder: Ref| {
            Own::of("pictures cannot be sent", |to| {
                // SAFETY: as in VTCompressionSession.h. `out` lives longer than the session.
                unsafe {
                    VTCompressionSessionCreate(
                        null(),
                        side,
                        side,
                        H264,
                        encoder,
                        at(&how),
                        null(),
                        packed,
                        user,
                        to,
                    )
                }
            })
        };
        // Not every Mac can do it without delay.
        let session = make(at(&quick)).or_else(|_| make(null()))?;
        let cut = Own::of("pictures cannot be cut", |to| {
            // SAFETY: as in VTPixelTransferSession.h.
            unsafe { VTPixelTransferSessionCreate(null(), to) }
        })?;
        // SAFETY: all of them are constants of the system.
        unsafe {
            set(&session, kVTCompressionPropertyKey_RealTime, at(&yes(true)));
            let later = kVTCompressionPropertyKey_AllowFrameReordering;
            set(&session, later, at(&yes(false)));
            let profile = kVTProfileLevel_H264_ConstrainedHigh_AutoLevel;
            set(&session, kVTCompressionPropertyKey_ProfileLevel, profile);
            // Whoever needs a whole one asks for it.
            let every = kVTCompressionPropertyKey_MaxKeyFrameInterval;
            set(&session, every, at(&number(600)));
            set(
                &cut,
                kVTPixelTransferPropertyKey_ScalingMode,
                kVTScalingMode_Trim,
            );
            let colors = [
                kCVImageBufferColorPrimaries_ITU_R_709_2,
                kCVImageBufferTransferFunction_ITU_R_709_2,
                kCVImageBufferYCbCrMatrix_ITU_R_709_2,
            ];
            let packs = [
                kVTCompressionPropertyKey_ColorPrimaries,
                kVTCompressionPropertyKey_TransferFunction,
                kVTCompressionPropertyKey_YCbCrMatrix,
            ];
            let cuts = [
                kVTPixelTransferPropertyKey_DestinationColorPrimaries,
                kVTPixelTransferPropertyKey_DestinationTransferFunction,
                kVTPixelTransferPropertyKey_DestinationYCbCrMatrix,
            ];
            for i in 0..3 {
                set(&session, packs[i], colors[i]);
                set(&cut, cuts[i], colors[i]);
            }
        }
        let p = Self {
            session,
            cut,
            out,
            at: 0,
        };
        p.limit(bits, rate);
        Ok(p)
    }

    /// Bits and pictures in a second.
    pub fn limit(&self, bits: u32, rate: u32) {
        // SAFETY: constants of the system.
        let (b, r) = unsafe {
            (
                kVTCompressionPropertyKey_AverageBitRate,
                kVTCompressionPropertyKey_ExpectedFrameRate,
            )
        };
        set(&self.session, b, at(&number(bits as i32)));
        set(&self.session, r, at(&number(rate as i32)));
    }

    /// The square that is sent, and its bytes. Not every picture gives some. `whole`: it can be read without the
    /// ones before.
    pub fn pack(&mut self, p: &Picture, whole: bool) -> anyhow::Result<(Picture, Option<Vec<u8>>)> {
        let mut small = null();
        // SAFETY: the session gives its pool, and it makes a picture that belongs to us.
        let small = unsafe {
            let pool = VTCompressionSessionGetPixelBufferPool(self.session.0);
            ensure!(!pool.is_null(), "no room for pictures");
            let done = CVPixelBufferPoolCreatePixelBuffer(null(), pool, &mut small);
            ensure!(done == 0, "no room for a picture ({done})");
            Picture(CFRetained::from_create_rule(small).context("no picture")?)
        };
        // SAFETY: both pictures live during the call, and nobody has seen the new one yet.
        let done = unsafe {
            VTPixelTransferSessionTransferImage(self.cut.0, p.0.as_ptr(), small.0.as_ptr())
        };
        ensure!(done == 0, "a picture cannot be cut ({done})");
        // SAFETY: a constant of the system.
        let key = unsafe { kVTEncodeFrameOptionKey_ForceKeyFrame };
        let how = dictionary([(key, &yes(true))]);
        let how = if whole { at(&how) } else { null() };
        self.at += 1;
        // In milliseconds. It only has to go on.
        let time = CMTime::make(self.at * 66, 1000);
        // SAFETY: the picture lives during the call and is kept by the session as long as it needs it. Afterwards
        // `packed` was called for all.
        let done = unsafe {
            let s = self.session.0;
            let image = small.0.as_ptr();
            let done = VTCompressionSessionEncodeFrame(
                s,
                image,
                time,
                CMTime::make(66, 1000),
                how,
                null_mut(),
                null_mut(),
            );
            VTCompressionSessionCompleteFrames(s, time);
            done
        };
        ensure!(done == 0, "a picture cannot be packed ({done})");
        Ok((small, self.out.lock().expect("a picture").take()))
    }
}

impl Drop for Packer {
    fn drop(&mut self) {
        // SAFETY: after that `packed` is not called any more, and only then `out` goes.
        unsafe { VTCompressionSessionInvalidate(self.session.0) };
    }
}

/// The system has packed one.
unsafe extern "C" fn packed(
    user: *mut c_void,
    _: *mut c_void,
    done: Status,
    _: u32,
    sample: *const CMSampleBuffer,
) {
    if done != 0 || sample.is_null() {
        return;
    }
    // SAFETY: `user` is the box in `Packer`, and the sample lives during the call.
    let (out, sample) = unsafe { (&*user.cast::<Packed>(), &*sample) };
    if let Some(b) = bytes_of(sample) {
        *out.lock().expect("a picture") = Some(b);
    }
}

/// The parts of it, each after its length as u32, as the system writes them. A whole one has before that what one
/// has to know to read it, in the same way.
fn bytes_of(sample: &CMSampleBuffer) -> Option<Vec<u8>> {
    let data = sample.data_buffer()?;
    let mut b = vec![0; data.data_length()];
    data.copy_data_bytes(0, &mut b).ok()?;
    if !whole_in(&b) {
        return Some(b);
    }
    let format = sample.format_description()?;
    let mut all = Vec::with_capacity(b.len() + 64);
    for i in 0..2 {
        let (mut set, mut size) = (null(), 0);
        // SAFETY: the description lives, and what it points to as long as it.
        unsafe {
            let f = format.as_ptr().cast();
            let done = CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                f,
                i,
                &mut set,
                &mut size,
                null_mut(),
                null_mut(),
            );
            if done != 0 || set.is_null() {
                return None;
            }
            all.extend((size as u32).to_be_bytes());
            all.extend(std::slice::from_raw_parts(set, size));
        }
    }
    all.extend(b);
    Some(all)
}

// --- And back ---

/// Reads the pictures of one person.
#[derive(Default)]
pub struct Unpacker {
    /// What one has to know to read them.
    sets: [Vec<u8>; 2],
    ready: Option<Reads>,
}

struct Reads {
    format: Own,
    session: Own,
    out: Box<Mutex<Option<Picture>>>,
}

impl Drop for Reads {
    fn drop(&mut self) {
        // SAFETY: after that `unpacked` is not called any more, and only then `out` goes.
        unsafe { VTDecompressionSessionInvalidate(self.session.0) };
    }
}

impl Reads {
    fn new(sets: &[Vec<u8>; 2]) -> anyhow::Result<Self> {
        let (starts, sizes) = (
            sets.each_ref().map(|s| s.as_ptr()),
            sets.each_ref().map(Vec::len),
        );
        let format = Own::of("no picture", |to| {
            // SAFETY: two parts with their sizes, which live during the call.
            unsafe {
                CMVideoFormatDescriptionCreateFromH264ParameterSets(
                    null(),
                    2,
                    starts.as_ptr(),
                    sizes.as_ptr(),
                    4,
                    to,
                )
            }
        })?;
        // SAFETY: it is a description of pictures.
        let Size { w, h } = unsafe { CMVideoFormatDescriptionGetDimensions(format.0) };
        let fits = [w, h].iter().all(|v| (16..=LARGEST).contains(v));
        ensure!(fits, "a picture of {w} × {h}");
        let out = Box::new(Mutex::new(None));
        let told = Told {
            call: unpacked,
            user: std::ptr::from_ref(&*out).cast_mut().cast(),
        };
        let how = pixels();
        let session = Own::of("pictures cannot be read", |to| {
            // SAFETY: as in VTDecompressionSession.h. `out` lives longer than the session.
            unsafe { VTDecompressionSessionCreate(null(), format.0, null(), at(&how), &told, to) }
        })?;
        Ok(Self {
            format,
            session,
            out,
        })
    }

    fn read(&self, b: &[u8]) -> anyhow::Result<Picture> {
        let data = Own::of("no memory", |to| {
            // SAFETY: without memory it takes its own, as much as there are bytes, at once (the last flag).
            unsafe {
                CMBlockBufferCreateWithMemoryBlock(
                    null(),
                    null_mut(),
                    b.len(),
                    null(),
                    null(),
                    0,
                    b.len(),
                    1,
                    to,
                )
            }
        })?;
        // SAFETY: `b` has as many bytes as the memory.
        let done = unsafe { CMBlockBufferReplaceDataBytes(b.as_ptr().cast(), data.0, 0, b.len()) };
        ensure!(done == 0, "no memory ({done})");
        let size = b.len();
        let sample = Own::of("no picture", |to| {
            // SAFETY: one sample with one size and without a time.
            unsafe {
                CMSampleBufferCreateReady(null(), data.0, self.format.0, 1, 0, null(), 1, &size, to)
            }
        })?;
        // SAFETY: without flags `unpacked` was called before it returns.
        let done = unsafe {
            VTDecompressionSessionDecodeFrame(self.session.0, sample.0, 0, null_mut(), null_mut())
        };
        let p = self.out.lock().expect("a picture").take();
        ensure!(done == 0, "a picture cannot be read ({done})");
        p.context("a picture is damaged")
    }
}

unsafe extern "C" fn unpacked(
    user: *mut c_void,
    _: *mut c_void,
    done: Status,
    _: u32,
    image: *const CVPixelBuffer,
    _: CMTime,
    _: CMTime,
) {
    if done != 0 {
        return;
    }
    // SAFETY: `user` is the box in `Reads`. The picture lives during the call, and counting it keeps it.
    unsafe {
        let out = &*user.cast::<Mutex<Option<Picture>>>();
        *out.lock().expect("a picture") = CFRetained::from_get_rule(image).map(Picture);
    }
}

impl Unpacker {
    pub fn unpack(&mut self, b: &[u8]) -> anyhow::Result<Option<Picture>> {
        let (mut rest, mut sets) = (b, [const { Vec::new() }; 2]);
        let mut inside = Vec::with_capacity(b.len());
        while let Some((n, more)) = rest.split_first_chunk() {
            let n = u32::from_be_bytes(*n) as usize;
            let part = more.get(..n).filter(|p| !p.is_empty());
            let part = part.context("a part of a picture is missing")?;
            match part[0] & 31 {
                7 => sets[0] = part.to_vec(),
                8 => sets[1] = part.to_vec(),
                _ => inside.extend(&rest[..4 + n]),
            }
            rest = &more[n..];
        }
        ensure!(
            rest.is_empty() && !inside.is_empty(),
            "a picture is damaged"
        );
        if sets.iter().all(|s| !s.is_empty()) && (sets != self.sets || self.ready.is_none()) {
            self.ready = Some(Reads::new(&sets)?);
            self.sets = sets;
        }
        let ready = self
            .ready
            .as_ref()
            .context("the first picture is missing")?;
        ready.read(&inside).map(Some)
    }
}

// --- The camera ---

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeVideo: &'static AnyObject;
    static AVCaptureSessionPreset640x480: &'static AnyObject;
}

unsafe extern "C" {
    fn dispatch_queue_create(name: *const c_char, how: *const c_void) -> *mut AnyObject;
    fn dispatch_release(queue: *mut AnyObject);
}

/// Who gets the pictures.
pub type Give = Arc<dyn Fn(Picture) + Send + Sync>;

define_class!(
    // SAFETY: NSObject wants nothing of whoever is made from it, and there is no Drop.
    #[unsafe(super(NSObject))]
    #[name = "DenkinkEye"]
    #[ivars = Give]
    struct Eye;

    impl Eye {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        fn sees(&self, _: *mut AnyObject, sample: *const c_void, _: *mut AnyObject) {
            // SAFETY: it is a sample, and it lives during the call.
            let sample = unsafe { sample.cast::<CMSampleBuffer>().as_ref() };
            if let Some(p) = sample.and_then(CMSampleBuffer::pixel_buffer) {
                (self.ivars())(Picture(p));
            }
        }
    }
);

/// It is on until this is dropped.
pub struct Camera {
    session: Retained<AnyObject>,
    output: Retained<AnyObject>,
    queue: *mut AnyObject,
    _eye: Retained<Eye>,
}

// SAFETY: the session may be used from any thread, one after the other, and nobody else has it.
unsafe impl Send for Camera {}

impl Camera {
    /// Takes a moment. The system has allowed it before.
    pub fn open(give: Give) -> anyhow::Result<Self> {
        const NAME: &CStr = c"denkink.camera";
        // SAFETY: as in the headers of AVFoundation: whatever may be missing is checked, and only what the session
        // says it can take is given to it.
        unsafe {
            let device: Option<Retained<AnyObject>> =
                msg_send![class!(AVCaptureDevice), defaultDeviceWithMediaType: AVMediaTypeVideo];
            let device = device.context("there is no camera")?;
            let none = null_mut::<*mut AnyObject>();
            let input: Option<Retained<AnyObject>> = msg_send![class!(AVCaptureDeviceInput), deviceInputWithDevice: &*device, error: none];
            let input = input.context("the camera cannot be opened")?;
            let session: Retained<AnyObject> = msg_send![class!(AVCaptureSession), new];
            let output: Retained<AnyObject> = msg_send![class!(AVCaptureVideoDataOutput), new];
            let takes: Bool = msg_send![&session, canAddInput: &*input];
            let gives: Bool = msg_send![&session, canAddOutput: &*output];
            ensure!(
                takes.as_bool() && gives.as_bool(),
                "the camera cannot be used"
            );
            let _: () = msg_send![&session, beginConfiguration];
            let _: () = msg_send![&session, addInput: &*input];
            let small: Bool =
                msg_send![&session, canSetSessionPreset: AVCaptureSessionPreset640x480];
            if small.as_bool() {
                let _: () = msg_send![&session, setSessionPreset: AVCaptureSessionPreset640x480];
            }
            let _: () = msg_send![&session, addOutput: &*output];
            let kind = dictionary([(kCVPixelBufferPixelFormatTypeKey, &number(PIXELS as i32))]);
            let _: () = msg_send![&output, setVideoSettings: &*kind];
            let _: () = msg_send![&output, setAlwaysDiscardsLateVideoFrames: Bool::YES];
            let eye = Eye::alloc().set_ivars(give);
            let eye: Retained<Eye> = msg_send![super(eye), init];
            let queue = dispatch_queue_create(NAME.as_ptr(), null());
            let _: () = msg_send![&output, setSampleBufferDelegate: &*eye, queue: queue];
            let _: () = msg_send![&session, commitConfiguration];
            // From here on `drop` puts everything right.
            let camera = Self {
                session,
                output,
                queue,
                _eye: eye,
            };
            let _: () = msg_send![&camera.session, startRunning];
            let runs: Bool = msg_send![&camera.session, isRunning];
            ensure!(runs.as_bool(), "the camera does not start");
            Ok(camera)
        }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        let nobody = null_mut::<AnyObject>();
        // SAFETY: as in the headers. Without somebody to give pictures to, the queue must be nothing as well.
        unsafe {
            let _: () = msg_send![&self.session, stopRunning];
            let _: () = msg_send![&self.output, setSampleBufferDelegate: nobody, queue: nobody];
            dispatch_release(self.queue);
        }
    }
}

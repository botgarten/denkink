//! Writes speech down. The system has all that is needed for it.

use super::{BITS, PIECE, RATE};
use anyhow::ensure;
use std::ffi::c_void;
use std::ptr::null_mut;

/// `AudioStreamBasicDescription`.
#[repr(C)]
#[derive(Default)]
struct Format {
    rate: f64,
    id: u32,
    flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels: u32,
    bits: u32,
    reserved: u32,
}

/// `AudioBuffer`.
#[repr(C)]
struct Buffer {
    channels: u32,
    bytes: u32,
    data: *mut c_void,
}

/// `AudioBufferList` with one of them.
#[repr(C)]
struct List {
    count: u32,
    one: Buffer,
}

/// `AudioStreamPacketDescription`.
#[repr(C)]
#[derive(Default)]
struct Packet {
    start: i64,
    frames: u32,
    bytes: u32,
}

type Converter = *mut c_void;
type Give =
    unsafe extern "C" fn(Converter, *mut u32, *mut List, *mut *mut Packet, *mut c_void) -> i32;

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioConverterNew(from: *const Format, to: *const Format, out: *mut Converter) -> i32;
    fn AudioConverterDispose(c: Converter) -> i32;
    fn AudioConverterSetProperty(c: Converter, id: u32, size: u32, v: *const c_void) -> i32;
    fn AudioConverterFillComplexBuffer(
        c: Converter,
        give: Give,
        user: *mut c_void,
        packets: *mut u32,
        out: *mut List,
        about: *mut Packet,
    ) -> i32;
}

const PCM: u32 = u32::from_be_bytes(*b"lpcm");
const OPUS: u32 = u32::from_be_bytes(*b"opus");
/// `kAudioConverterEncodeBitRate`.
const BIT_RATE: u32 = u32::from_be_bytes(*b"brat");
/// Floating point numbers without gaps.
const FLOATS: u32 = 1 | 8;
/// What `give` says when there is nothing more at the moment.
const LATER: i32 = 1;

pub struct Encoder(Converter);

// SAFETY: a converter may be used by one thread after another, and nobody else has this one.
unsafe impl Send for Encoder {}

impl Encoder {
    pub fn new() -> anyhow::Result<Self> {
        let from = Format {
            rate: RATE.into(),
            id: PCM,
            flags: FLOATS,
            bytes_per_packet: 4,
            frames_per_packet: 1,
            bytes_per_frame: 4,
            channels: 1,
            bits: 32,
            reserved: 0,
        };
        let to = Format {
            rate: RATE.into(),
            id: OPUS,
            frames_per_packet: PIECE as u32,
            channels: 1,
            ..Format::default()
        };
        let mut c = null_mut();
        // SAFETY: both formats live during the call, as in AudioConverter.h.
        let done = unsafe { AudioConverterNew(&from, &to, &mut c) };
        ensure!(done == 0 && !c.is_null(), "speech cannot be sent ({done})");
        let rate = BITS;
        // Without that it takes what the system finds right.
        // SAFETY: the property is one u32.
        unsafe { AudioConverterSetProperty(c, BIT_RATE, 4, (&raw const rate).cast()) };
        Ok(Self(c))
    }

    /// None: it wants to hear more first.
    pub fn encode(&mut self, piece: &[f32; PIECE]) -> Option<Vec<u8>> {
        /// Gives the piece once.
        unsafe extern "C" fn give(
            _: Converter,
            count: *mut u32,
            out: *mut List,
            _: *mut *mut Packet,
            user: *mut c_void,
        ) -> i32 {
            // SAFETY: `user` is what `encode` has passed, which waits until the converter is done, and the
            // converter gives pointers to a count and to a list with one buffer.
            unsafe {
                let left = &mut *user.cast::<Option<*const f32>>();
                let Some(piece) = left.take() else {
                    *count = 0;
                    return LATER;
                };
                *count = PIECE as u32;
                (*out).one = Buffer {
                    channels: 1,
                    bytes: (PIECE * 4) as u32,
                    data: piece.cast_mut().cast(),
                };
            }
            0
        }
        let mut out = vec![0u8; 1500];
        let mut list = List {
            count: 1,
            one: Buffer {
                channels: 1,
                bytes: out.len() as u32,
                data: out.as_mut_ptr().cast(),
            },
        };
        let (mut packets, mut about) = (1u32, Packet::default());
        let mut left = Some(piece.as_ptr());
        // SAFETY: all of them live until it returns, `out` has as many bytes as the list says, and the
        // converter only reads from the piece.
        let done = unsafe {
            AudioConverterFillComplexBuffer(
                self.0,
                give,
                (&raw mut left).cast(),
                &mut packets,
                &mut list,
                &mut about,
            )
        };
        if packets == 0 || !matches!(done, 0 | LATER) {
            return None;
        }
        out.truncate((about.bytes as usize).min(out.len()));
        Some(out)
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: it was made by `AudioConverterNew` and is not used any more.
        unsafe { AudioConverterDispose(self.0) };
    }
}

//! Writes speech down with libopus, here as Rust. The systems do not bring anything for it.

use super::{BITS, PIECE, RATE};
use anyhow::ensure;
use unsafe_libopus::{
    OPUS_APPLICATION_AUDIO, OPUS_OK, OPUS_SET_BITRATE_REQUEST, OPUS_SET_COMPLEXITY_REQUEST,
    OpusEncoder, opus_encode_float, opus_encoder_create, opus_encoder_ctl, opus_encoder_destroy,
};

pub struct Encoder(*mut OpusEncoder);

// SAFETY: it may be used by one thread after another, and nobody else has this one.
unsafe impl Send for Encoder {}

impl Encoder {
    pub fn new() -> anyhow::Result<Self> {
        let mut done = OPUS_OK;
        // Not the one for voices: that takes a coder for them at this rate, which has more of a gap where a piece is lost.
        // SAFETY: as in opus.h, and what is set afterwards are numbers.
        let e = unsafe { opus_encoder_create(RATE as i32, 1, OPUS_APPLICATION_AUDIO, &mut done) };
        ensure!(
            done == OPUS_OK && !e.is_null(),
            "speech cannot be sent ({done})"
        );
        // SAFETY: it is there, see above.
        unsafe {
            opus_encoder_ctl!(e, OPUS_SET_BITRATE_REQUEST, BITS as i32);
            opus_encoder_ctl!(e, OPUS_SET_COMPLEXITY_REQUEST, 8);
        }
        Ok(Self(e))
    }

    /// None: it could not be written down.
    pub fn encode(&mut self, piece: &[f32; PIECE]) -> Option<Vec<u8>> {
        let mut out = vec![0; 1500];
        // SAFETY: the piece has as many samples as it says, for one channel, and `out` as many bytes.
        let n = unsafe {
            opus_encode_float(
                self.0,
                piece.as_ptr(),
                PIECE as i32,
                out.as_mut_ptr(),
                out.len() as i32,
            )
        };
        out.truncate(usize::try_from(n).ok().filter(|n| *n > 0)?);
        Some(out)
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: it was made in `new` and is not used any more.
        unsafe { opus_encoder_destroy(self.0) };
    }
}

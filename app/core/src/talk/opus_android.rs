//! Writes speech down. The system has all that is needed for it, from Android 10 on: see `media/NdkMediaCodec.h`.

use super::{BITS, PIECE, RATE};
use crate::media::{Codec, Format};
use std::collections::VecDeque;
use std::time::Duration;

pub struct Encoder {
    codec: Codec,
    at: i64,
    done: VecDeque<Vec<u8>>,
}

impl Encoder {
    pub fn new() -> anyhow::Result<Self> {
        let how = Format::new("audio/opus")
            .with("sample-rate", RATE as i32)
            .with("channel-count", 1)
            .with("bitrate", BITS as i32)
            .with("max-input-size", 2 * PIECE as i32);
        Ok(Self {
            codec: Codec::encoder(&how, "speech cannot be sent")?,
            at: 0,
            done: VecDeque::new(),
        })
    }

    /// None: it wants to hear more first.
    pub fn encode(&mut self, piece: &[f32; PIECE]) -> Option<Vec<u8>> {
        /// It takes one or two of them. Longer than that nobody waits: the microphone goes on.
        const SOON: Duration = Duration::from_millis(12);
        let one = |v: &f32| ((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes();
        let bytes: Vec<u8> = piece.iter().flat_map(one).collect();
        self.codec.give(&bytes, self.at * 20_000, 0, SOON).ok()?;
        self.at += 1;
        while let Ok(Some(out)) = self.codec.take(if self.done.is_empty() {
            SOON
        } else {
            Duration::ZERO
        }) {
            // At the beginning it says how it writes, and everybody knows that.
            if !out.about && !out.data.is_empty() {
                self.done.push_back(out.data);
            }
        }
        // If it has fallen behind, that is made up for.
        while self.done.len() > 3 {
            self.done.pop_front();
        }
        self.done.pop_front()
    }
}

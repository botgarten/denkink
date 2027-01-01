//! For numbers that are looked up thousands of times in a frame.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

/// Mixes numbers with one multiplication. Only for numbers that are given here, not for what comes from elsewhere as it is.
#[derive(Clone, Copy, Default)]
pub struct Mixer(u64);

impl Hasher for Mixer {
    fn write(&mut self, b: &[u8]) {
        b.iter().for_each(|b| self.write_u64((*b).into()));
    }

    fn write_u16(&mut self, v: u16) {
        self.write_u64(v.into());
    }

    fn write_i32(&mut self, v: i32) {
        self.write_u64(v as u64);
    }

    fn write_u32(&mut self, v: u32) {
        self.write_u64(v.into());
    }

    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }

    fn finish(&self) -> u64 {
        // The table looks at the upper and the lower bits.
        self.0 ^ (self.0 >> 32)
    }
}

pub type Map<K, V> = HashMap<K, V, BuildHasherDefault<Mixer>>;
pub type Set<K> = HashSet<K, BuildHasherDefault<Mixer>>;

/// Small numbers, each of which is in it or not.
#[derive(Clone, Debug, Default)]
pub struct Bits {
    words: Vec<u64>,
    count: usize,
}

impl Bits {
    pub fn has(&self, i: u32) -> bool {
        let word = self.words.get(i as usize / 64);
        word.is_some_and(|w| w >> (i % 64) & 1 != 0)
    }

    /// True: it was not there before.
    pub fn insert(&mut self, i: u32) -> bool {
        let at = i as usize / 64;
        if at >= self.words.len() {
            self.words.resize(at + 1, 0);
        }
        let new = !self.has(i);
        self.words[at] |= 1 << (i % 64);
        self.count += usize::from(new);
        new
    }

    /// True: it was there.
    pub fn remove(&mut self, i: u32) -> bool {
        let there = self.has(i);
        if there {
            self.words[i as usize / 64] &= !(1 << (i % 64));
            self.count -= 1;
        }
        there
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Ascending.
    pub fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        (0..).zip(&self.words).flat_map(|(at, &word)| {
            let mut left = word;
            std::iter::from_fn(move || {
                let bit = (left != 0).then(|| left.trailing_zeros())?;
                left &= left - 1;
                Some(at * 64 + bit)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_are_a_set() {
        let mut bits = Bits::default();
        let mut set = std::collections::BTreeSet::new();
        for k in 0..2000u32 {
            let i = k.wrapping_mul(2_654_435_761) % 700;
            if k % 3 == 0 {
                assert_eq!(bits.remove(i), set.remove(&i));
            } else {
                assert_eq!(bits.insert(i), set.insert(i));
            }
        }
        assert!(bits.iter().eq(set.iter().copied()) && bits.len() == set.len());
        assert!(!bits.has(100_000));
    }
}

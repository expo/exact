//! A quick hash, for the maps of the renderer and to name what is drawn. The standard one also withstands
//! keys that someone chose to collide, and would be a large part of what a frame of a scroll takes.
use std::{
    collections::{HashMap, HashSet},
    hash::{BuildHasherDefault, Hash, Hasher},
};

pub type QuickMap<K, V> = HashMap<K, V, BuildHasherDefault<Quick>>;
pub type QuickSet<K> = HashSet<K, BuildHasherDefault<Quick>>;

/// Each bit that goes in can change each of the 64 that come out, so that two things of one name are as
/// good as impossible: a tile with the name of another is not drawn again.
#[derive(Default)]
pub struct Quick(u64);

impl Quick {
    /// The name of what is hashed here.
    pub fn of(what: impl Hash) -> u64 {
        let mut hash = Self::default();
        what.hash(&mut hash);
        hash.finish()
    }

    fn add(&mut self, part: u64) {
        let product = u128::from(self.0 ^ part) * 0x9e37_79b9_7f4a_7c15;
        self.0 = product as u64 ^ (product >> 64) as u64;
    }
}

impl Hasher for Quick {
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for word in words {
            self.add(u64::from_ne_bytes(*word));
        }
        if !rest.is_empty() {
            let mut word = [0; 8];
            word[..rest.len()].copy_from_slice(rest);
            self.add(u64::from_ne_bytes(word));
        }
    }

    #[inline]
    fn write_isize(&mut self, part: isize) {
        self.add(part as u64);
    }

    #[inline]
    fn write_u8(&mut self, part: u8) {
        self.add(u64::from(part));
    }

    #[inline]
    fn write_u16(&mut self, part: u16) {
        self.add(u64::from(part));
    }

    #[inline]
    fn write_u32(&mut self, part: u32) {
        self.add(u64::from(part));
    }

    #[inline]
    fn write_u64(&mut self, part: u64) {
        self.add(part);
    }

    #[inline]
    fn write_usize(&mut self, part: usize) {
        self.add(part as u64);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn things_that_differ_in_one_bit_have_names_that_differ_everywhere() {
        let mut names = HashSet::new();
        let mut changed = [0; 64];
        let bits = 100 * 8;
        for seed in 0..40 {
            let mut bytes: [u8; 100] = std::array::from_fn(|at| (at * seed) as u8);
            let name = Quick::of(bytes);
            names.insert(name);
            for bit in 0..bits {
                bytes[bit / 8] ^= 1 << (bit % 8);
                let other = Quick::of(bytes);
                bytes[bit / 8] ^= 1 << (bit % 8);
                names.insert(other);
                for (at, changed) in changed.iter_mut().enumerate() {
                    *changed += ((name ^ other) >> at) & 1;
                }
            }
        }
        assert_eq!(names.len(), 40 * (bits + 1));
        let half = 40 * bits as u64 / 2;
        for changed in changed {
            assert!(changed.abs_diff(half) < half / 10, "{changed} of {half}");
        }
    }
}

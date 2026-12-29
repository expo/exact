use std::sync::Arc;

/// Bytes that Exact holds and nobody changes, at an address that a `u64` may have.
#[derive(Clone)]
pub struct Table {
    words: Arc<[u64]>,
    length: usize,
}

impl Table {
    pub fn new(bytes: &[u8]) -> Self {
        Self::from_aligned(bytes.len(), |out| out.copy_from_slice(bytes))
    }

    /// Allocates one 8-byte-aligned buffer and lets `fill` write the table directly into it so
    /// rows cross memory once without an intermediate copy.
    pub fn from_aligned(length: usize, fill: impl FnOnce(&mut [u8])) -> Self {
        let word_count = length.div_ceil(8);
        let mut words: Box<[u64]> = vec![0u64; word_count].into_boxed_slice();
        if length > 0 {
            // SAFETY: `words` is `word_count * 8 >= length` initialized bytes and uniquely owned.
            let slice =
                unsafe { std::slice::from_raw_parts_mut(words.as_mut_ptr().cast::<u8>(), length) };
            fill(slice);
        }
        Self {
            words: Arc::from(words),
            length,
        }
    }

    /// Wraps an already-allocated 8-byte-aligned IBSL buffer with zero copy.
    pub fn from_words(words: Arc<[u64]>, length: usize) -> Self {
        assert!(length <= words.len().saturating_mul(8));
        Self { words, length }
    }

    pub fn bytes(&self) -> &[u8] {
        // SAFETY: `words` holds at least `length` initialized bytes.
        unsafe { std::slice::from_raw_parts(self.words.as_ptr().cast(), self.length) }
    }
}

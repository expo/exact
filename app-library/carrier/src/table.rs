use std::sync::Arc;

/// Bytes that Exact holds and nobody changes, at an address that a `u64` may have.
#[derive(Clone)]
pub struct Table {
    words: Arc<[u64]>,
    length: usize,
}

impl Table {
    pub fn new(bytes: &[u8]) -> Self {
        let words = bytes.chunks(8).map(|chunk| {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            u64::from_ne_bytes(word)
        });
        Self {
            words: words.collect(),
            length: bytes.len(),
        }
    }

    pub fn from_words(words: Arc<[u64]>, length: usize) -> Self {
        assert!(length <= words.len().saturating_mul(8));
        Self { words, length }
    }

    pub fn bytes(&self) -> &[u8] {
        // SAFETY: `words` holds at least `length` initialized bytes.
        unsafe { std::slice::from_raw_parts(self.words.as_ptr().cast(), self.length) }
    }
}

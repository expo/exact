use std::sync::Arc;

/// Bytes that Exact holds and nobody changes, at an address that a `u64` may have.
#[derive(Clone)]
pub struct Table {
    words: Arc<[u64]>,
    length: usize,
}

impl Table {
    pub fn new(bytes: &[u8]) -> Self {
        let word_count = bytes.len().div_ceil(8);
        let mut words: Arc<[u64]> = (0..word_count).map(|_| 0u64).collect();
        if !bytes.is_empty() {
            let slice = Arc::get_mut(&mut words).expect("unique newly allocated table");
            // SAFETY: `slice` holds `word_count * 8 >= bytes.len()` initialized bytes.
            let dst = unsafe {
                std::slice::from_raw_parts_mut(slice.as_mut_ptr().cast::<u8>(), bytes.len())
            };
            dst.copy_from_slice(bytes);
        }
        Self {
            words,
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

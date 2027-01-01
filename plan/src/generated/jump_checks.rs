//! What the checks of one validation pass share.
use alloc::vec::Vec;

#[cfg(not(any(exact_flat_code, exact_text_root)))]
pub(super) fn validation_slot(slots: &[u64], key: u64, hash: u64) -> usize {
    // Bound work on colliding input. Replacing a checked range costs a
    // rescan on its next use. Only a full range match can skip a check.
    let mask = slots.len() - 1;
    let mut index = (hash >> (64 - slots.len().ilog2())) as usize;
    for _ in 1..32 {
        if slots[index] == 0 || slots[index] == key {
            break;
        }
        index = (index + 1) & mask;
    }
    index
}

/// Reused across a validation pass. Each bit of `boundaries` marks an instruction
/// end in the current body, including a jump to its end.
pub(super) struct JumpChecks {
    #[cfg(test)]
    pub(super) scans: usize,
    pub(super) boundaries: Vec<u64>,
    // Both offsets fit the body's u32 byte length. A callback stores the
    // count through its own jump, before any jumps inside the callback.
    pub(super) jumps: Vec<(u32, u32)>,
    pub(super) bodies: Vec<usize>,
    pub(super) validated: [u64; 512],
    #[cfg(not(any(exact_flat_code, exact_text_root)))]
    pub(super) wide: Vec<u64>,
}

impl JumpChecks {
    /// The ranges that passed, by the slots of the table in use.
    #[inline]
    pub(super) fn validated(&mut self) -> &mut [u64] {
        #[cfg(not(any(exact_flat_code, exact_text_root)))]
        if !self.wide.is_empty() {
            return &mut self.wide;
        }
        &mut self.validated
    }
}

impl Default for JumpChecks {
    fn default() -> Self {
        Self {
            boundaries: Vec::new(),
            jumps: Vec::new(),
            bodies: Vec::new(),
            validated: [0; 512],
            #[cfg(not(any(exact_flat_code, exact_text_root)))]
            wide: Vec::new(),
            #[cfg(test)]
            scans: 0,
        }
    }
}

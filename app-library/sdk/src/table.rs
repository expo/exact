use crate::{abi, runtime, Error, Value};
use std::{ops::Deref, sync::Arc};

/// A table that Exact holds, as a call's argument. It can be read in the turn that brought it, and
/// kept for longer.
#[derive(Clone, Copy)]
pub struct Table {
    pub(crate) turn: u64,
    pub(crate) handle: u64,
    pub(crate) bytes: abi::Bytes,
}

impl Table {
    /// # Panics
    /// After the first `await` that waited, because the address was good for one turn only.
    pub fn read<T>(&self, read: impl FnOnce(&[u8]) -> T) -> T {
        let turn = runtime::current(|runtime| runtime.turn());
        assert_eq!(
            self.turn, turn,
            "this table was good for an earlier turn; keep it"
        );
        // SAFETY: the address is good until this turn ends, and `read` cannot let it out.
        read(unsafe { bytes(&self.bytes) })
    }

    /// Asks Exact to hold the table for longer.
    pub async fn keep(self) -> Result<Kept, Error> {
        self.read(|_| ());
        let kept = runtime::current(|runtime| {
            runtime.work(abi::work::KEEP, [Value::Number(self.handle as f64)]);
            runtime.keep(self.handle)
        });
        match kept.await {
            Some(hold) => Ok(Kept {
                bytes: self.bytes,
                _hold: Arc::new(hold),
            }),
            None => Err(Error::code("E_MEMORY", "Exact cannot keep another table")),
        }
    }
}

/// A table that any thread can read. The library does not close before the last clone is gone.
#[derive(Clone)]
pub struct Kept {
    bytes: abi::Bytes,
    _hold: Arc<runtime::Hold>,
}

// SAFETY: nobody changes the bytes, and `_hold` keeps them.
unsafe impl Send for Kept {}
unsafe impl Sync for Kept {}

impl Deref for Kept {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        // SAFETY: Exact holds the bytes until `_hold` is released.
        unsafe { bytes(&self.bytes) }
    }
}

unsafe fn bytes(bytes: &abi::Bytes) -> &[u8] {
    match bytes.length {
        0 => &[],
        // SAFETY: the caller's.
        length => unsafe { std::slice::from_raw_parts(bytes.data, length) },
    }
}

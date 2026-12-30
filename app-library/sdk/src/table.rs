use crate::{
    abi, runtime,
    slab::{Row, Rows},
    Error,
};
#[cfg(not(target_arch = "wasm32"))]
use std::ops::Deref;
use std::{
    future::Future,
    ops::{Bound, RangeBounds},
    sync::Arc,
};

/// A table that Exact holds, as a call's argument. It can be read in the turn that brought it, and
/// kept for longer.
#[derive(Clone, Copy)]
pub struct Table {
    pub(crate) turn: (u64, u64),
    pub(crate) handle: u64,
    pub(crate) bytes: abi::Bytes,
}

impl Table {
    pub fn len(&self) -> usize {
        self.bytes.length
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.length == 0
    }

    fn check_turn(&self) {
        let turn = runtime::current(|runtime| runtime.turn());
        assert_eq!(
            self.turn, turn,
            "this table was good for an earlier turn; keep it"
        );
    }

    /// # Panics
    /// After the first `await` that waited, because the address was good for one turn only.
    pub fn read<T>(&self, read: impl FnOnce(&[u8]) -> T) -> T {
        self.read_range(.., read)
    }

    /// Validates this table as typed `R` rows and reads them in place without copying.
    ///
    /// # Panics
    /// As `read` does.
    pub fn rows<R: Row, T>(&self, read: impl FnOnce(Rows<'_, R>) -> T) -> Result<T, Error> {
        self.read(|bytes| {
            // SAFETY: `Table` and `Kept` views come only from Exact's IBSL encoder, which
            // validates UTF-8 when sealing the table.
            let rows =
                unsafe { Rows::<R>::open(bytes) }.map_err(|why| Error::code("E_TABLE", why))?;
            Ok(read(rows))
        })
    }

    /// Reads `range` of the table: slices in place on native hosts, copies only `range` on wasm32.
    ///
    /// # Panics
    /// As `read` does, or if `range` is outside the table.
    pub fn read_range<T>(
        &self,
        range: impl RangeBounds<usize>,
        read: impl FnOnce(&[u8]) -> T,
    ) -> T {
        self.check_turn();
        let (start, end) = bounds(range, self.bytes.length);
        #[cfg(not(target_arch = "wasm32"))]
        {
            // SAFETY: the address is good until this turn ends, and `read` cannot let it out.
            read(&unsafe { bytes(&self.bytes) }[start..end])
        }
        #[cfg(target_arch = "wasm32")]
        {
            read_imported(self.handle, start, end, read)
        }
    }

    /// Asks Exact at once to hold the table for longer. The answer comes in a later turn.
    ///
    /// # Panics
    /// As `read` does.
    pub fn keep(&self) -> impl Future<Output = Result<Kept, Error>> {
        self.check_turn();
        let kept = runtime::current(|runtime| runtime.keep(self.handle));
        #[cfg(target_arch = "wasm32")]
        let handle = self.handle;
        let bytes = self.bytes;
        async move {
            let hold = kept.await.map(Arc::new);
            hold.map(|_hold| Kept {
                #[cfg(target_arch = "wasm32")]
                handle,
                bytes,
                _hold,
            })
            .ok_or_else(|| Error::code("E_MEMORY", "Exact cannot keep another table"))
        }
    }
}

/// A table that any thread can read. The library does not close before the last clone is gone.
#[derive(Clone)]
pub struct Kept {
    #[cfg(target_arch = "wasm32")]
    handle: u64,
    bytes: abi::Bytes,
    _hold: Arc<runtime::Hold>,
}

// SAFETY: nobody changes the bytes, and `_hold` keeps them.
unsafe impl Send for Kept {}
unsafe impl Sync for Kept {}

impl Kept {
    pub fn len(&self) -> usize {
        self.bytes.length
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.length == 0
    }

    pub fn read<T>(&self, read: impl FnOnce(&[u8]) -> T) -> T {
        self.read_range(.., read)
    }

    /// Validates this kept table as typed `R` rows and reads them in place.
    pub fn rows<R: Row, T>(&self, read: impl FnOnce(Rows<'_, R>) -> T) -> Result<T, Error> {
        self.read(|bytes| {
            // SAFETY: `Table` and `Kept` views come only from Exact's IBSL encoder, which
            // validates UTF-8 when sealing the table.
            let rows =
                unsafe { Rows::<R>::open(bytes) }.map_err(|why| Error::code("E_TABLE", why))?;
            Ok(read(rows))
        })
    }

    pub fn read_range<T>(
        &self,
        range: impl RangeBounds<usize>,
        read: impl FnOnce(&[u8]) -> T,
    ) -> T {
        let (start, end) = bounds(range, self.bytes.length);
        #[cfg(not(target_arch = "wasm32"))]
        {
            // SAFETY: Exact holds the bytes until `_hold` is released.
            read(&unsafe { bytes(&self.bytes) }[start..end])
        }
        #[cfg(target_arch = "wasm32")]
        {
            read_imported(self.handle, start, end, read)
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Deref for Kept {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        // SAFETY: Exact holds the bytes until `_hold` is released.
        unsafe { bytes(&self.bytes) }
    }
}

fn bounds(range: impl RangeBounds<usize>, length: usize) -> (usize, usize) {
    let start = match range.start_bound() {
        Bound::Included(&n) => n,
        Bound::Excluded(&n) => n.checked_add(1).expect("range start overflow"),
        Bound::Unbounded => 0,
    };
    let end = match range.end_bound() {
        Bound::Included(&n) => n.checked_add(1).expect("range end overflow"),
        Bound::Excluded(&n) => n,
        Bound::Unbounded => length,
    };
    assert!(
        start <= end && end <= length,
        "range {start}..{end} is outside table of {length} bytes"
    );
    (start, end)
}

#[cfg(target_arch = "wasm32")]
fn read_imported<T>(handle: u64, start: usize, end: usize, read: impl FnOnce(&[u8]) -> T) -> T {
    let length = end - start;
    if length == 0 {
        return read(&[]);
    }
    let mut words = vec![0u64; length.div_ceil(8)];
    // SAFETY: `words` holds at least `length` writable, 8-byte-aligned bytes.
    let status = unsafe { abi::wasm::read(handle, start, length, words.as_mut_ptr().cast()) };
    assert_eq!(status, 0, "Exact refused to read table handle {handle}");
    // SAFETY: `words` was initialized to zero and written by `abi::wasm::read` for `length` bytes.
    let bytes = unsafe { std::slice::from_raw_parts(words.as_ptr().cast::<u8>(), length) };
    read(bytes)
}

pub(crate) unsafe fn bytes(bytes: &abi::Bytes) -> &[u8] {
    match bytes.length {
        0 => &[],
        // SAFETY: the caller's.
        length => unsafe { std::slice::from_raw_parts(bytes.data, length) },
    }
}

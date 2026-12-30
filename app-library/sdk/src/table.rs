use crate::{
    abi, runtime,
    slab::{Row, Rows},
    Error,
};
use core::marker::PhantomData;
#[cfg(not(target_arch = "wasm32"))]
use std::ops::Deref;
use std::{
    future::Future,
    ops::{Bound, RangeBounds},
    sync::Arc,
};

/// A raw untyped table view as Exact delivers it in a turn batch.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct RawTable {
    pub(crate) turn: (u64, u64),
    pub(crate) handle: u64,
    pub(crate) bytes: abi::Bytes,
}

impl RawTable {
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
            // SAFETY: `RawTable` views come only from Exact's IBSL encoder, which validates UTF-8
            // when sealing the table.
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
    pub fn keep(&self) -> impl Future<Output = Result<RawKept, Error>> {
        self.check_turn();
        let kept = runtime::current(|runtime| runtime.keep(self.handle));
        #[cfg(target_arch = "wasm32")]
        let handle = self.handle;
        let bytes = self.bytes;
        async move {
            let hold = kept.await.map(Arc::new);
            hold.map(|_hold| RawKept {
                #[cfg(target_arch = "wasm32")]
                handle,
                bytes,
                _hold,
            })
            .ok_or_else(|| Error::code("E_MEMORY", "Exact cannot keep another table"))
        }
    }
}

/// A raw kept table that any thread can read until dropped.
#[doc(hidden)]
#[derive(Clone)]
pub struct RawKept {
    #[cfg(target_arch = "wasm32")]
    handle: u64,
    bytes: abi::Bytes,
    _hold: Arc<runtime::Hold>,
}

// SAFETY: nobody changes the bytes, and `_hold` keeps them.
unsafe impl Send for RawKept {}
unsafe impl Sync for RawKept {}

impl RawKept {
    pub fn len(&self) -> usize {
        self.bytes.length
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.length == 0
    }

    pub fn read<T>(&self, read: impl FnOnce(&[u8]) -> T) -> T {
        self.read_range(.., read)
    }

    pub fn rows<R: Row, T>(&self, read: impl FnOnce(Rows<'_, R>) -> T) -> Result<T, Error> {
        self.read(|bytes| {
            // SAFETY: `RawKept` views come only from Exact's IBSL encoder.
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
impl Deref for RawKept {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        // SAFETY: Exact holds the bytes until `_hold` is released.
        unsafe { bytes(&self.bytes) }
    }
}

/// A typed table of flat Contract `R` records delivered as a source parameter (LLP 1279 D4).
///
/// Reads in place during the turn that brought it, copies into `Vec<R>` with [`Table::to_vec`],
/// or asks Exact to hold it past an `.await` with [`Table::keep`].
pub struct Table<R: Row> {
    raw: RawTable,
    row_count: usize,
    _marker: PhantomData<fn() -> R>,
}

impl<R: Row> Clone for Table<R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R: Row> Copy for Table<R> {}

impl<R: Row> Table<R> {
    /// Validates the 64-byte IBSL v1 header in O(1) before entering a typed source method.
    #[doc(hidden)]
    pub fn from_raw(raw: RawTable) -> Result<Self, Error> {
        let total = raw.len();
        let prefix = total.min(exact_slab::SLAB_HEADER_BYTES);
        let header = raw.read_range(0..prefix, |head| {
            exact_slab::Header::open_header(
                head,
                total,
                R::SCHEMA_ID,
                R::ROW_STRIDE,
                R::HAS_NULL_MASK,
            )
        });
        let header = header.map_err(|why| Error::code("E_TABLE", why))?;
        Ok(Self {
            raw,
            row_count: header.row_count,
            _marker: PhantomData,
        })
    }

    /// Number of rows in the table.
    pub fn len(&self) -> usize {
        self.row_count
    }

    pub fn is_empty(&self) -> bool {
        self.row_count == 0
    }

    /// Lends typed `Rows<'_, R>` for the closure without copying rows.
    ///
    /// # Panics
    /// After the first `await` that waited, because the address was good for one turn only.
    pub fn rows<T>(&self, read: impl FnOnce(Rows<'_, R>) -> T) -> T {
        self.raw.read(|bytes| {
            // SAFETY: `Table<R>` validated the IBSL v1 header on entry from Exact's encoder.
            let rows = unsafe { Rows::<R>::open(bytes) }.expect("validated IBSL table");
            read(rows)
        })
    }

    /// Copies every row into an owned `Vec<R>`.
    ///
    /// # Panics
    /// As [`Table::rows`] does.
    pub fn to_vec(&self) -> Vec<R> {
        self.rows(|rows| rows.iter().map(R::to_owned).collect())
    }

    /// Asks Exact at once to hold the table for longer. The answer comes in a later turn.
    ///
    /// # Panics
    /// As [`Table::rows`] does.
    pub fn keep(&self) -> impl Future<Output = Result<Kept<R>, Error>> {
        let keep = self.raw.keep();
        let row_count = self.row_count;
        async move {
            Ok(Kept {
                raw: keep.await?,
                row_count,
                _marker: PhantomData,
            })
        }
    }
}

/// A kept typed table of `R` rows that any thread can read until dropped.
pub struct Kept<R: Row> {
    raw: RawKept,
    row_count: usize,
    _marker: PhantomData<fn() -> R>,
}

impl<R: Row> Clone for Kept<R> {
    fn clone(&self) -> Self {
        Self {
            raw: self.raw.clone(),
            row_count: self.row_count,
            _marker: PhantomData,
        }
    }
}

// SAFETY: `RawKept` is `Send + Sync` and `PhantomData<fn() -> R>` holds no `R`.
unsafe impl<R: Row> Send for Kept<R> {}
unsafe impl<R: Row> Sync for Kept<R> {}

impl<R: Row> Kept<R> {
    pub fn len(&self) -> usize {
        self.row_count
    }

    pub fn is_empty(&self) -> bool {
        self.row_count == 0
    }

    pub fn rows<T>(&self, read: impl FnOnce(Rows<'_, R>) -> T) -> T {
        self.raw.read(|bytes| {
            // SAFETY: `Kept<R>` was kept from a validated `Table<R>`.
            let rows = unsafe { Rows::<R>::open(bytes) }.expect("validated IBSL table");
            read(rows)
        })
    }

    pub fn to_vec(&self) -> Vec<R> {
        self.rows(|rows| rows.iter().map(R::to_owned).collect())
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

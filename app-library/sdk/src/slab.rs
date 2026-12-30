//! O(1)-validated IBSL v1 table reader for compiled app code (LLP 1279 D1, D4).
//!
//! Exact validates and seals each table once when it is made; a call checks only header framing,
//! schema hash, row stride, and section bounds via [`exact_slab::Header::open`].

use crate::abi;
use core::marker::PhantomData;
pub use exact_slab::{is_null, read_bool, read_f64};

pub const ERR_PANIC: i32 = -1;
pub const ERR_INVALID: i32 = -2;
pub const ERR_TABLE: i32 = -3;
pub const ERR_UTF8: i32 = -4;

/// Generated for every flat Contract record type in `exact_types`.
///
/// # Safety
/// Implementors must ensure `ROW_STRIDE`, `SCHEMA_ID`, `HAS_NULL_MASK`, and `row` match the
/// IBSL v1 layout produced by Exact for this record type.
pub unsafe trait Row: Sized {
    const NAME: &'static str;
    const SCHEMA_ID: u64;
    const ROW_STRIDE: usize;
    const HAS_NULL_MASK: bool;

    type Ref<'a>;

    /// # Safety
    /// `row_bytes` must be `Self::ROW_STRIDE` bytes from a valid IBSL v1 table whose string `pool`
    /// is valid UTF-8 and whose string spans lie on UTF-8 boundaries in `pool`.
    unsafe fn row<'a>(row_bytes: &'a [u8], pool: &'a [u8]) -> Self::Ref<'a>;

    /// Copies one borrowed row view into an owned `Self` record.
    fn to_owned(row: Self::Ref<'_>) -> Self;
}

/// Zero-copy typed view of an IBSL v1 table borrowing its backing slice for the call or turn.
///
/// ```compile_fail
/// use exact_app::slab::{Row, Rows};
/// use std::cell::RefCell;
///
/// struct Order;
/// unsafe impl Row for Order {
///     const NAME: &'static str = "Order";
///     const SCHEMA_ID: u64 = 1;
///     const ROW_STRIDE: usize = 8;
///     const HAS_NULL_MASK: bool = false;
///     type Ref<'a> = f64;
///     unsafe fn row<'a>(row_bytes: &'a [u8], _: &'a [u8]) -> f64 {
///         exact_app::slab::read_f64(row_bytes, 0)
///     }
///     fn to_owned(_: f64) -> Self { Order }
/// }
///
/// thread_local! {
///     static KEPT: RefCell<Option<Rows<'static, Order>>> = const { RefCell::new(None) };
/// }
///
/// fn stash(orders: Rows<'_, Order>) {
///     KEPT.with(|slot| *slot.borrow_mut() = Some(orders));
/// }
/// ```
///
/// Safe code cannot construct `&str` from unchecked bytes via `Rows::open` or `read_str`:
///
/// ```compile_fail
/// let _ = exact_app::slab::read_str(&[0, 0, 0, 0, 2, 0, 0, 0], &[0xff, 0xfe], 0);
/// ```
///
/// ```compile_fail
/// use exact_app::slab::{Row, Rows};
/// struct S;
/// unsafe impl Row for S {
///     const NAME: &'static str = "S";
///     const SCHEMA_ID: u64 = 1;
///     const ROW_STRIDE: usize = 8;
///     const HAS_NULL_MASK: bool = false;
///     type Ref<'a> = ();
///     unsafe fn row<'a>(_: &'a [u8], _: &'a [u8]) {}
///     fn to_owned(_: ()) -> Self { S }
/// }
/// let _ = Rows::<S>::open(&[]);
/// ```
pub struct Rows<'a, R: Row> {
    rows: &'a [u8],
    pool: &'a [u8],
    row_count: usize,
    _marker: PhantomData<fn() -> R>,
}

impl<R: Row> Clone for Rows<'_, R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R: Row> Copy for Rows<'_, R> {}

impl<'a, R: Row> Rows<'a, R> {
    /// # Safety
    /// `bytes` must have been produced by Exact's IBSL v1 encoder so its string pool is valid
    /// UTF-8 and every non-null string column span lies on UTF-8 boundaries in the pool.
    pub unsafe fn open(bytes: &'a [u8]) -> Result<Self, &'static str> {
        let h = exact_slab::Header::open(bytes, R::SCHEMA_ID, R::ROW_STRIDE, R::HAS_NULL_MASK)?;
        Ok(Self {
            rows: &bytes[h.rows_offset..h.pool_offset],
            pool: &bytes[h.pool_offset..h.pool_end],
            row_count: h.row_count,
            _marker: PhantomData,
        })
    }

    /// # Safety
    /// `view.bytes` must reference readable immutable IBSL v1 bytes produced by Exact's encoder
    /// for lifetime `'a`.
    #[inline]
    pub unsafe fn open_direct(view: &'a abi::View) -> Result<Self, i32> {
        if view.bytes.length < exact_slab::SLAB_HEADER_BYTES || view.bytes.data.is_null() {
            return Err(ERR_TABLE);
        }
        let slice = unsafe { core::slice::from_raw_parts(view.bytes.data, view.bytes.length) };
        unsafe { Self::open(slice) }.map_err(|_| ERR_TABLE)
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.row_count
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.row_count == 0
    }

    #[inline]
    pub fn get(&self, index: usize) -> Option<R::Ref<'a>> {
        if index >= self.row_count {
            return None;
        }
        let start = index * R::ROW_STRIDE;
        // SAFETY: `self` was opened from a host-encoded IBSL table with verified row bounds.
        Some(unsafe { R::row(&self.rows[start..start + R::ROW_STRIDE], self.pool) })
    }

    #[inline]
    pub fn iter(&self) -> RowsIter<'a, R> {
        RowsIter {
            rows: *self,
            index: 0,
        }
    }
}

pub struct RowsIter<'a, R: Row> {
    rows: Rows<'a, R>,
    index: usize,
}

impl<'a, R: Row> Iterator for RowsIter<'a, R> {
    type Item = R::Ref<'a>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let item = self.rows.get(self.index)?;
        self.index += 1;
        Some(item)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let rem = self.rows.row_count - self.index;
        (rem, Some(rem))
    }
}

impl<R: Row> ExactSizeIterator for RowsIter<'_, R> {}

impl<'a, R: Row> IntoIterator for Rows<'a, R> {
    type Item = R::Ref<'a>;
    type IntoIter = RowsIter<'a, R>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a, R: Row> IntoIterator for &Rows<'a, R> {
    type Item = R::Ref<'a>;
    type IntoIter = RowsIter<'a, R>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// # Safety
/// `bytes` must reference readable memory for `bytes.length` bytes for lifetime `'a`.
#[inline]
pub unsafe fn read_str_arg<'a>(bytes: &'a abi::Bytes) -> Result<&'a str, i32> {
    if bytes.length == 0 {
        return Ok("");
    }
    if bytes.data.is_null() {
        return Err(ERR_INVALID);
    }
    let slice = unsafe { core::slice::from_raw_parts(bytes.data, bytes.length) };
    core::str::from_utf8(slice).map_err(|_| ERR_UTF8)
}

/// # Safety
/// `pool` must be valid UTF-8 and the `(start, len)` span at `row[offset..offset + 8]` must lie
/// on UTF-8 character boundaries in `pool`.
#[inline]
pub unsafe fn read_str<'a>(row: &[u8], pool: &'a [u8], offset: usize) -> &'a str {
    let (start, end) =
        exact_slab::read_str_range(row, offset).expect("table string range overflow");
    let slice = pool
        .get(start..end)
        .expect("table string range out of bounds");
    // SAFETY: caller guarantees `pool` is valid UTF-8 and `(start, end)` are char boundaries.
    unsafe { core::str::from_utf8_unchecked(slice) }
}

/// Generated alongside [`Row`] for every flat Contract record so Rust can build IBSL v1 tables.
pub trait WriteRow: Row {
    fn write_row(&self, dst: &mut RowBuf<'_>) -> Result<(), &'static str>;
}

/// Cursor writing one flat row into a [`TableBuilder`].
pub struct RowBuf<'a> {
    row: &'a mut [u8],
    pool: &'a mut Vec<u8>,
    ascii_only: &'a mut bool,
    pool_base: usize,
}

impl RowBuf<'_> {
    #[inline]
    pub fn write_null(&mut self, field_index: usize) {
        let mut mask = exact_slab::get64(self.row, 0);
        mask |= 1u64 << field_index;
        self.row[..8].copy_from_slice(&mask.to_le_bytes());
    }

    #[inline]
    pub fn write_f64(&mut self, offset: usize, value: f64) -> Result<(), &'static str> {
        if !value.is_finite() {
            return Err("table number must be finite");
        }
        self.row[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
        Ok(())
    }

    #[inline]
    pub fn write_bool(&mut self, offset: usize, value: bool) {
        self.row[offset..offset + 4].copy_from_slice(&u32::from(value).to_le_bytes());
    }

    #[inline]
    pub fn write_str(&mut self, offset: usize, value: &str) -> Result<(), &'static str> {
        let bytes = value.as_bytes();
        let start = self.pool.len();
        let next = start
            .checked_add(bytes.len())
            .ok_or("table string pool overflow")?;
        if exact_slab::align_to(self.pool_base.saturating_add(next), 8) > exact_slab::MAX_BYTES {
            return Err("table exceeds 16 MiB limit");
        }
        *self.ascii_only &= bytes.is_ascii();
        self.row[offset..offset + 4].copy_from_slice(&(start as u32).to_le_bytes());
        self.row[offset + 4..offset + 8].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
        self.pool.extend_from_slice(bytes);
        Ok(())
    }
}

/// Builds a sealed, 8-byte-aligned IBSL v1 byte image matching [`exact_slab::Header::open`].
pub struct TableBuilder<R: WriteRow> {
    rows: Vec<u8>,
    pool: Vec<u8>,
    row_count: usize,
    ascii_only: bool,
    _marker: PhantomData<fn() -> R>,
}

impl<R: WriteRow> Default for TableBuilder<R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: WriteRow> TableBuilder<R> {
    pub fn new() -> Self {
        Self {
            rows: Vec::new(),
            pool: Vec::new(),
            row_count: 0,
            ascii_only: true,
            _marker: PhantomData,
        }
    }

    pub fn with_capacity(rows: usize) -> Self {
        Self {
            rows: Vec::with_capacity(rows.saturating_mul(R::ROW_STRIDE)),
            pool: Vec::new(),
            row_count: 0,
            ascii_only: true,
            _marker: PhantomData,
        }
    }

    pub fn len(&self) -> usize {
        self.row_count
    }

    pub fn is_empty(&self) -> bool {
        self.row_count == 0
    }

    pub fn push(&mut self, record: &R) -> Result<(), &'static str> {
        let next_count = self
            .row_count
            .checked_add(1)
            .ok_or("table row count overflow")?;
        let dir_end = exact_slab::SLAB_HEADER_BYTES
            .checked_add(
                next_count
                    .checked_mul(exact_slab::SLAB_DIR_ENTRY_BYTES)
                    .ok_or("table overflow")?,
            )
            .ok_or("table overflow")?;
        let rows_end = dir_end
            .checked_add(
                next_count
                    .checked_mul(R::ROW_STRIDE)
                    .ok_or("table overflow")?,
            )
            .ok_or("table overflow")?;
        if exact_slab::align_to(rows_end.saturating_add(self.pool.len()), 8) > exact_slab::MAX_BYTES
        {
            return Err("table exceeds 16 MiB limit");
        }
        let start = self.rows.len();
        self.rows.resize(start + R::ROW_STRIDE, 0);
        let pool_before = self.pool.len();
        let ascii_before = self.ascii_only;
        let mut buf = RowBuf {
            row: &mut self.rows[start..start + R::ROW_STRIDE],
            pool: &mut self.pool,
            ascii_only: &mut self.ascii_only,
            pool_base: rows_end,
        };
        if let Err(err) = record.write_row(&mut buf) {
            self.rows.truncate(start);
            self.pool.truncate(pool_before);
            self.ascii_only = ascii_before;
            return Err(err);
        }
        self.row_count = next_count;
        Ok(())
    }

    /// Seals the accumulated rows into an IBSL v1 byte vector (`slab_id = 1`, `row_rev = 1`).
    pub fn finish(self) -> Result<Vec<u8>, &'static str> {
        let count_u32 = u32::try_from(self.row_count).map_err(|_| "table row count overflow")?;
        let rows_off = exact_slab::SLAB_HEADER_BYTES
            .checked_add(
                self.row_count
                    .checked_mul(exact_slab::SLAB_DIR_ENTRY_BYTES)
                    .ok_or("table directory overflow")?,
            )
            .ok_or("table directory overflow")?;
        let pool_off = rows_off
            .checked_add(self.rows.len())
            .ok_or("table rows overflow")?;
        let pool_len = self.pool.len();
        let total = exact_slab::align_to(
            pool_off
                .checked_add(pool_len)
                .ok_or("table pool overflow")?,
            8,
        );
        if total > exact_slab::MAX_BYTES {
            return Err("table exceeds 16 MiB limit");
        }
        let mut out = vec![0u8; total];
        let flags = if self.ascii_only {
            exact_slab::FLAG_ASCII_ONLY
        } else {
            0
        } | if R::HAS_NULL_MASK {
            exact_slab::FLAG_HAS_NULL_MASK
        } else {
            0
        };
        out[0..4].copy_from_slice(&exact_slab::SLAB_MAGIC.to_le_bytes());
        out[4..8].copy_from_slice(&exact_slab::SLAB_VERSION.to_le_bytes());
        out[8..16].copy_from_slice(&R::SCHEMA_ID.to_le_bytes());
        out[16..24].copy_from_slice(&1u64.to_le_bytes());
        out[24..28].copy_from_slice(&count_u32.to_le_bytes());
        out[28..32].copy_from_slice(&(R::ROW_STRIDE as u32).to_le_bytes());
        out[32..36].copy_from_slice(&flags.to_le_bytes());
        out[36..40].copy_from_slice(&(exact_slab::SLAB_HEADER_BYTES as u32).to_le_bytes());
        out[40..44].copy_from_slice(&(rows_off as u32).to_le_bytes());
        out[44..48].copy_from_slice(&(pool_off as u32).to_le_bytes());
        out[48..52].copy_from_slice(&(pool_len as u32).to_le_bytes());
        out[56..64].copy_from_slice(&(total as u64).to_le_bytes());
        for r in 0..self.row_count {
            let entry = exact_slab::SLAB_HEADER_BYTES + r * exact_slab::SLAB_DIR_ENTRY_BYTES + 8;
            out[entry..entry + 8].copy_from_slice(&1u64.to_le_bytes());
        }
        out[rows_off..rows_off + self.rows.len()].copy_from_slice(&self.rows);
        if !self.pool.is_empty() {
            out[pool_off..pool_off + pool_len].copy_from_slice(&self.pool);
        }
        Ok(out)
    }
}

/// Encodes a slice of flat Contract records into an IBSL v1 byte image.
pub fn encode_table<R: WriteRow>(rows: &[R]) -> Result<Vec<u8>, &'static str> {
    let mut builder = TableBuilder::<R>::with_capacity(rows.len());
    for row in rows {
        builder.push(row)?;
    }
    builder.finish()
}

#[cfg(test)]
#[path = "slab_tests.rs"]
mod tests;

//! O(1)-validated IBSL v1 table reader for compiled app code (LLP 1279 D1, D4).
//!
//! Exact's encoder checks and seals each table once when it is made. A call only validates the
//! fixed header, schema hash, row stride, and section bounds; cell reads stay memory-safe for
//! any bytes because row slices and string spans are bounds-checked on read.

use crate::abi;
use core::marker::PhantomData;

pub const SLAB_MAGIC: u32 = u32::from_le_bytes(*b"IBSL");
pub const SLAB_VERSION: u32 = 1;
pub const SLAB_HEADER_BYTES: usize = 64;
pub const SLAB_DIR_ENTRY_BYTES: usize = 24;
pub const FLAG_ASCII_ONLY: u32 = 1 << 0;
pub const FLAG_STR_OFFS_UTF16: u32 = 1 << 1;
pub const FLAG_HAS_NULL_MASK: u32 = 1 << 2;

/// Status code returned when a direct function panics.
pub const ERR_PANIC: i32 = -1;
/// Status code returned when the host passed a null pointer.
pub const ERR_INVALID: i32 = -2;
/// Status code returned when an input table header, schema, stride, or length is invalid.
pub const ERR_TABLE: i32 = -3;
/// Status code returned when a string argument is not valid UTF-8.
pub const ERR_UTF8: i32 = -4;

/// Generated for every flat Contract record type in `exact_types`.
pub trait Row: Sized {
    const NAME: &'static str;
    const SCHEMA_ID: u64;
    const ROW_STRIDE: usize;
    const HAS_NULL_MASK: bool;

    type Ref<'a>;

    fn row<'a>(row_bytes: &'a [u8], pool: &'a [u8]) -> Self::Ref<'a>;
}

/// A zero-copy typed view of an IBSL v1 table borrowing its backing slice for the call or turn.
///
/// The lifetime `'a` keeps a view from escaping the direct call or turn that received it:
///
/// ```compile_fail
/// use exact_app::slab::{Row, Rows};
/// use std::cell::RefCell;
///
/// struct Order;
/// impl Row for Order {
///     const NAME: &'static str = "Order";
///     const SCHEMA_ID: u64 = 1;
///     const ROW_STRIDE: usize = 8;
///     const HAS_NULL_MASK: bool = false;
///     type Ref<'a> = f64;
///     fn row<'a>(row_bytes: &'a [u8], _: &'a [u8]) -> f64 {
///         exact_app::slab::read_f64(row_bytes, 0)
///     }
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
    /// Validate header framing, schema hash, row stride, and section bounds in O(1) time.
    pub fn open(bytes: &'a [u8]) -> Result<Self, &'static str> {
        if bytes.len() < SLAB_HEADER_BYTES {
            return Err("truncated table header");
        }
        if get32(bytes, 0) != SLAB_MAGIC || get32(bytes, 4) != SLAB_VERSION {
            return Err("invalid table magic or version");
        }
        if get64(bytes, 8) != R::SCHEMA_ID {
            return Err("table schema does not match expected row type");
        }
        let row_count = get32(bytes, 24) as usize;
        let row_stride = get32(bytes, 28) as usize;
        if row_stride != R::ROW_STRIDE {
            return Err("table row stride does not match expected row type");
        }
        let flags = get32(bytes, 32);
        if flags & !(FLAG_ASCII_ONLY | FLAG_STR_OFFS_UTF16 | FLAG_HAS_NULL_MASK) != 0 {
            return Err("unknown table flags");
        }
        if flags & FLAG_STR_OFFS_UTF16 != 0 {
            return Err("native tables require UTF-8 string offsets");
        }
        if (flags & FLAG_HAS_NULL_MASK != 0) != R::HAS_NULL_MASK {
            return Err("table null mask flag does not match schema");
        }
        let dir_offset = get32(bytes, 36) as usize;
        let rows_offset = get32(bytes, 40) as usize;
        let pool_offset = get32(bytes, 44) as usize;
        let pool_len = get32(bytes, 48) as usize;
        let total_bytes = get64(bytes, 56) as usize;
        if dir_offset != SLAB_HEADER_BYTES || total_bytes != bytes.len() {
            return Err("table section offsets or total length are invalid");
        }
        let expected_rows_offset = row_count
            .checked_mul(SLAB_DIR_ENTRY_BYTES)
            .and_then(|n| SLAB_HEADER_BYTES.checked_add(n))
            .ok_or("table directory offset overflow")?;
        if rows_offset != expected_rows_offset {
            return Err("table rows offset does not match row count");
        }
        let expected_pool_offset = row_count
            .checked_mul(row_stride)
            .and_then(|n| rows_offset.checked_add(n))
            .ok_or("table rows byte length overflow")?;
        if pool_offset != expected_pool_offset {
            return Err("table string pool offset does not match rows section");
        }
        let pool_end = pool_offset
            .checked_add(pool_len)
            .ok_or("table string pool length overflow")?;
        if pool_end > bytes.len() {
            return Err("table string pool runs past end of buffer");
        }
        Ok(Self {
            rows: &bytes[rows_offset..pool_offset],
            pool: &bytes[pool_offset..pool_end],
            row_count,
            _marker: PhantomData,
        })
    }

    /// Open a direct-call [`abi::View`] borrowing for the lifetime of the call.
    ///
    /// # Safety
    /// `view.bytes` must point to readable immutable IBSL v1 bytes for lifetime `'a`.
    #[inline]
    pub unsafe fn open_direct(view: &'a abi::View) -> Result<Self, i32> {
        if view.bytes.length < SLAB_HEADER_BYTES || view.bytes.data.is_null() {
            return Err(ERR_TABLE);
        }
        let slice = unsafe { core::slice::from_raw_parts(view.bytes.data, view.bytes.length) };
        Self::open(slice).map_err(|_| ERR_TABLE)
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
        Some(R::row(&self.rows[start..start + R::ROW_STRIDE], self.pool))
    }

    #[inline]
    pub fn iter(&self) -> RowsIter<'a, R> {
        RowsIter {
            rows: *self,
            index: 0,
        }
    }
}

/// Iterator over typed rows.
pub struct RowsIter<'a, R: Row> {
    rows: Rows<'a, R>,
    index: usize,
}

impl<'a, R: Row> Iterator for RowsIter<'a, R> {
    type Item = R::Ref<'a>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let row = self.rows.get(self.index)?;
        self.index += 1;
        Some(row)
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

/// Decode a borrowed UTF-8 string argument passed in an [`abi::Bytes`] slot.
///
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

#[inline]
pub fn is_null(row: &[u8], field_index: usize) -> bool {
    (get64(row, 0) & (1u64 << field_index)) != 0
}

#[inline]
pub fn read_f64(row: &[u8], offset: usize) -> f64 {
    f64::from_le_bytes(row[offset..offset + 8].try_into().unwrap())
}

#[inline]
pub fn read_bool(row: &[u8], offset: usize) -> bool {
    get32(row, offset) != 0
}

#[inline]
pub fn read_str<'a>(row: &[u8], pool: &'a [u8], offset: usize) -> &'a str {
    let start = get32(row, offset) as usize;
    let len = get32(row, offset + 4) as usize;
    let end = start.checked_add(len).expect("table string range overflow");
    let slice = pool
        .get(start..end)
        .expect("table string range out of bounds");
    // SAFETY: Exact's encoder writes valid UTF-8 strings into the pool at valid byte ranges and
    // seals the table immutable before handing out a handle.
    unsafe { core::str::from_utf8_unchecked(slice) }
}

#[inline]
fn get32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

#[inline]
fn get64(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

#[cfg(test)]
#[path = "slab_tests.rs"]
mod tests;

//! Direct-function call guard and call-scoped table views (LLP 1279 D1, D4).
//!
//! A direct function has no session (`runtime::CURRENT` is cleared for its duration), catches
//! panics before returning to C, and invalidates every [`View`] the moment it returns.

use crate::abi;
use crate::runtime::{self, Runtime};
use crate::slab::{Row, Rows, RowsIter};
use core::cell::Cell;
use core::marker::PhantomData;
use std::rc::Rc;

/// Status code returned when a direct function panics.
pub const ERR_PANIC: i32 = -1;
/// Status code returned when the host passed null pointers.
pub const ERR_INVALID: i32 = -2;
/// Status code returned when an input table failed validation.
pub const ERR_TABLE: i32 = -3;
/// Status code returned when a string argument is not valid UTF-8.
pub const ERR_UTF8: i32 = -4;

thread_local! {
    /// Active direct call token on this thread (`0` outside any direct call).
    static DIRECT_CALL: Cell<u64> = const { Cell::new(0) };
    /// Monotonic counter so a view stashed in call 1 stays dead during call 2.
    static NEXT_CALL: Cell<u64> = const { Cell::new(1) };
}

/// Keeps a direct call's view token live and hides any session runtime until drop.
pub struct CallGuard {
    id: u64,
    prev_call: u64,
    prev_runtime: Option<Rc<Runtime>>,
}

impl CallGuard {
    #[inline]
    pub fn id(&self) -> u64 {
        self.id
    }
}

impl Drop for CallGuard {
    fn drop(&mut self) {
        DIRECT_CALL.set(self.prev_call);
        let _ = runtime::swap_current(self.prev_runtime.take());
    }
}

/// Begin one direct call on the current thread.
#[inline]
pub fn enter() -> CallGuard {
    let id = NEXT_CALL.with(|next| {
        let mut id = next.get();
        if id == 0 {
            id = 1;
        }
        next.set(id.wrapping_add(1));
        id
    });
    let prev_call = DIRECT_CALL.replace(id);
    let prev_runtime = runtime::swap_current(None);
    CallGuard {
        id,
        prev_call,
        prev_runtime,
    }
}

#[inline]
fn check_live(call_id: u64) {
    assert!(
        call_id != 0 && DIRECT_CALL.get() == call_id,
        "this table view is dead after its direct call returned"
    );
}

/// Decode a borrowed UTF-8 string argument passed in an [`abi::Bytes`] slot.
///
/// # Safety
/// `bytes` must reference readable memory for `bytes.length` bytes for the duration of the call.
#[inline]
pub unsafe fn read_str<'a>(bytes: &'a abi::Bytes) -> Result<&'a str, i32> {
    if bytes.length == 0 {
        return Ok("");
    }
    if bytes.data.is_null() {
        return Err(ERR_INVALID);
    }
    let slice = unsafe { core::slice::from_raw_parts(bytes.data, bytes.length) };
    core::str::from_utf8(slice).map_err(|_| ERR_UTF8)
}

/// A typed, zero-copy view of a shared table passed to a direct function.
///
/// Valid only while the direct call that received it is running; reading a kept copy after that
/// call returns panics rather than reading detached memory.
pub struct View<R: Row> {
    call_id: u64,
    data: *const u8,
    len: usize,
    row_count: usize,
    rows_offset: usize,
    pool_offset: usize,
    pool_len: usize,
    _marker: PhantomData<*const R>,
}

impl<R: Row> Clone for View<R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R: Row> Copy for View<R> {}

impl<R: Row> View<R> {
    /// Validate an incoming [`abi::View`] and bind it to `call_id`.
    ///
    /// # Safety
    /// `view.bytes` must remain readable for the duration of the direct call `call_id`.
    pub unsafe fn open_direct(view: &abi::View, call_id: u64) -> Result<Self, i32> {
        if view.bytes.length < crate::slab::SLAB_HEADER_BYTES || view.bytes.data.is_null() {
            return Err(ERR_TABLE);
        }
        let slice = unsafe { core::slice::from_raw_parts(view.bytes.data, view.bytes.length) };
        let rows = Rows::<R>::open(slice).map_err(|_| ERR_TABLE)?;
        let rows_offset = u32::from_le_bytes(slice[40..44].try_into().unwrap()) as usize;
        let pool_offset = u32::from_le_bytes(slice[44..48].try_into().unwrap()) as usize;
        let pool_len = u32::from_le_bytes(slice[48..52].try_into().unwrap()) as usize;
        Ok(Self {
            call_id,
            data: view.bytes.data,
            len: view.bytes.length,
            row_count: rows.len(),
            rows_offset,
            pool_offset,
            pool_len,
            _marker: PhantomData,
        })
    }

    #[inline]
    fn rows(&self) -> Rows<'_, R> {
        check_live(self.call_id);
        // SAFETY: `check_live` verified the direct call that owns `self.data` is still active,
        // and `open_direct` validated every offset and UTF-8 string span in the buffer.
        let slice = unsafe { core::slice::from_raw_parts(self.data, self.len) };
        Rows::from_validated(
            slice,
            self.row_count,
            self.rows_offset,
            self.pool_offset,
            self.pool_len,
        )
    }

    #[inline]
    pub fn len(&self) -> usize {
        check_live(self.call_id);
        self.row_count
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub fn get(&self, index: usize) -> Option<R::Ref<'_>> {
        self.rows().get(index)
    }

    #[inline]
    pub fn iter(&self) -> RowsIter<'_, R> {
        self.rows().iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slab::{
        ColumnCheck, ColumnKind, FLAG_ASCII_ONLY, SLAB_DIR_ENTRY_BYTES, SLAB_HEADER_BYTES,
        SLAB_MAGIC, SLAB_VERSION,
    };
    use std::panic::{catch_unwind, AssertUnwindSafe};

    struct Num;
    impl Row for Num {
        const NAME: &'static str = "Num";
        const SCHEMA_ID: u64 = 0x42;
        const ROW_STRIDE: usize = 8;
        const HAS_NULL_MASK: bool = false;
        const COLUMNS: &'static [ColumnCheck] = &[ColumnCheck {
            field_index: 0,
            offset: 0,
            kind: ColumnKind::Number,
            nullable: false,
        }];
        type Ref<'a> = f64;
        fn row<'a>(row_bytes: &'a [u8], _: &'a str) -> f64 {
            crate::slab::read_f64(row_bytes, 0)
        }
    }

    fn one_num(v: f64) -> Vec<u8> {
        let rows_offset = SLAB_HEADER_BYTES + SLAB_DIR_ENTRY_BYTES;
        let pool_offset = rows_offset + 8;
        let mut buf = vec![0u8; pool_offset];
        buf[0..4].copy_from_slice(&SLAB_MAGIC.to_le_bytes());
        buf[4..8].copy_from_slice(&SLAB_VERSION.to_le_bytes());
        buf[8..16].copy_from_slice(&Num::SCHEMA_ID.to_le_bytes());
        buf[24..28].copy_from_slice(&1u32.to_le_bytes());
        buf[28..32].copy_from_slice(&8u32.to_le_bytes());
        buf[32..36].copy_from_slice(&FLAG_ASCII_ONLY.to_le_bytes());
        buf[36..40].copy_from_slice(&(SLAB_HEADER_BYTES as u32).to_le_bytes());
        buf[40..44].copy_from_slice(&(rows_offset as u32).to_le_bytes());
        buf[44..48].copy_from_slice(&(pool_offset as u32).to_le_bytes());
        buf[56..64].copy_from_slice(&(pool_offset as u64).to_le_bytes());
        buf[rows_offset..rows_offset + 8].copy_from_slice(&v.to_bits().to_le_bytes());
        buf
    }

    #[test]
    fn kept_view_cannot_be_read_after_call_or_in_next_call() {
        let slab = one_num(7.0);
        let raw = abi::View {
            handle: 1,
            bytes: abi::Bytes {
                data: slab.as_ptr(),
                length: slab.len(),
            },
        };
        let kept = {
            let guard = enter();
            let view = unsafe { View::<Num>::open_direct(&raw, guard.id()) }.unwrap();
            assert_eq!(view.len(), 1);
            assert_eq!(view.get(0), Some(7.0));
            view
        };
        // Reading outside the call panics.
        assert!(catch_unwind(AssertUnwindSafe(|| kept.len())).is_err());
        assert!(catch_unwind(AssertUnwindSafe(|| kept.get(0))).is_err());
        // Reading during a subsequent call also panics because the call token changed.
        let _second = enter();
        assert!(catch_unwind(AssertUnwindSafe(|| kept.len())).is_err());
    }

    #[test]
    fn direct_call_has_no_session_and_rejects_bad_str_and_null_view() {
        let _guard = enter();
        assert!(catch_unwind(|| crate::reopen()).is_err());
        let null_view = abi::View {
            handle: 1,
            bytes: abi::Bytes {
                data: core::ptr::null(),
                length: 64,
            },
        };
        assert_eq!(
            unsafe { View::<Num>::open_direct(&null_view, _guard.id()) }.err(),
            Some(ERR_TABLE)
        );
        let bad_utf8 = [0xFFu8, 0xFE];
        let bad_bytes = abi::Bytes {
            data: bad_utf8.as_ptr(),
            length: bad_utf8.len(),
        };
        assert_eq!(unsafe { read_str(&bad_bytes) }, Err(ERR_UTF8));
    }
}

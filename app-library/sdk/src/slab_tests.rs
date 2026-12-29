use super::*;
use std::panic::catch_unwind;

struct Sample;

#[derive(Clone, Copy)]
struct SampleRow<'a> {
    bytes: &'a [u8],
    pool: &'a [u8],
}

impl<'a> SampleRow<'a> {
    fn price(&self) -> f64 {
        read_f64(self.bytes, 0)
    }
    fn active(&self) -> bool {
        read_bool(self.bytes, 8)
    }
    fn name(&self) -> &'a str {
        read_str(self.bytes, self.pool, 12)
    }
}

impl Row for Sample {
    const NAME: &'static str = "Sample";
    const SCHEMA_ID: u64 = 0x1122_3344_5566_7788;
    const ROW_STRIDE: usize = 24;
    const HAS_NULL_MASK: bool = false;
    type Ref<'a> = SampleRow<'a>;
    fn row<'a>(row_bytes: &'a [u8], pool: &'a [u8]) -> Self::Ref<'a> {
        SampleRow {
            bytes: row_bytes,
            pool,
        }
    }
}

fn valid_slab(price: f64, active: bool, name: &str) -> Vec<u8> {
    let dir_offset = SLAB_HEADER_BYTES;
    let rows_offset = dir_offset + SLAB_DIR_ENTRY_BYTES;
    let pool_offset = rows_offset + Sample::ROW_STRIDE;
    let pool_len = name.len();
    let total = (pool_offset + pool_len + 7) & !7;
    let mut buf = vec![0u8; total];
    let put32 = |buf: &mut [u8], at: usize, v: u32| {
        buf[at..at + 4].copy_from_slice(&v.to_le_bytes());
    };
    let put64 = |buf: &mut [u8], at: usize, v: u64| {
        buf[at..at + 8].copy_from_slice(&v.to_le_bytes());
    };
    put32(&mut buf, 0, SLAB_MAGIC);
    put32(&mut buf, 4, SLAB_VERSION);
    put64(&mut buf, 8, Sample::SCHEMA_ID);
    put64(&mut buf, 16, 1);
    put32(&mut buf, 24, 1);
    put32(&mut buf, 28, Sample::ROW_STRIDE as u32);
    put32(
        &mut buf,
        32,
        if name.is_ascii() { FLAG_ASCII_ONLY } else { 0 },
    );
    put32(&mut buf, 36, dir_offset as u32);
    put32(&mut buf, 40, rows_offset as u32);
    put32(&mut buf, 44, pool_offset as u32);
    put32(&mut buf, 48, pool_len as u32);
    put32(&mut buf, 52, 0);
    put64(&mut buf, 56, total as u64);
    put64(&mut buf, rows_offset, price.to_bits());
    put32(&mut buf, rows_offset + 8, u32::from(active));
    put32(&mut buf, rows_offset + 12, 0);
    put32(&mut buf, rows_offset + 16, pool_len as u32);
    buf[pool_offset..pool_offset + pool_len].copy_from_slice(name.as_bytes());
    buf
}

#[test]
fn direct_open_reads_typed_columns_and_refuses_wrong_schema_and_cutoff_length() {
    let good = valid_slab(12.5, true, "café");
    let view = abi::View {
        handle: 1,
        bytes: abi::Bytes {
            data: good.as_ptr(),
            length: good.len(),
        },
    };
    let rows = unsafe { Rows::<Sample>::open_direct(&view) }.unwrap();
    assert_eq!(rows.len(), 1);
    let row = rows.get(0).unwrap();
    assert_eq!(row.price(), 12.5);
    assert!(row.active());
    assert_eq!(row.name(), "café");
    assert!(rows.get(1).is_none());

    // Wrong schema hash refused at the call.
    let mut wrong_schema = good.clone();
    wrong_schema[8] ^= 1;
    let wrong_view = abi::View {
        handle: 1,
        bytes: abi::Bytes {
            data: wrong_schema.as_ptr(),
            length: wrong_schema.len(),
        },
    };
    assert_eq!(
        unsafe { Rows::<Sample>::open_direct(&wrong_view) }.err(),
        Some(ERR_TABLE)
    );

    // Cut-off length refused at the call (header truncation and payload truncation).
    for cut in [0, 32, good.len() - 1] {
        let cut_view = abi::View {
            handle: 1,
            bytes: abi::Bytes {
                data: good.as_ptr(),
                length: cut,
            },
        };
        assert_eq!(
            unsafe { Rows::<Sample>::open_direct(&cut_view) }.err(),
            Some(ERR_TABLE)
        );
    }

    // Wrong stride, bad magic, UTF-16 flag, and null pointer refused at the call.
    let mut wrong_stride = good.clone();
    wrong_stride[28..32].copy_from_slice(&32u32.to_le_bytes());
    assert!(Rows::<Sample>::open(&wrong_stride).is_err());

    let mut bad_magic = good.clone();
    bad_magic[0] = b'X';
    assert!(Rows::<Sample>::open(&bad_magic).is_err());

    let mut utf16 = good.clone();
    utf16[32..36].copy_from_slice(&FLAG_STR_OFFS_UTF16.to_le_bytes());
    assert!(Rows::<Sample>::open(&utf16).is_err());

    let null_view = abi::View {
        handle: 1,
        bytes: abi::Bytes {
            data: core::ptr::null(),
            length: good.len(),
        },
    };
    assert_eq!(
        unsafe { Rows::<Sample>::open_direct(&null_view) }.err(),
        Some(ERR_TABLE)
    );

    // Out-of-bounds string range panics cleanly instead of reading past the pool.
    let rows_offset = u32::from_le_bytes(good[40..44].try_into().unwrap()) as usize;
    let mut oob_str = good.clone();
    oob_str[rows_offset + 16..rows_offset + 20].copy_from_slice(&99u32.to_le_bytes());
    let opened = Rows::<Sample>::open(&oob_str).unwrap();
    assert!(catch_unwind(|| opened.get(0).unwrap().name()).is_err());
}

#[test]
fn direct_call_thread_has_no_session_and_rejects_bad_str_arg() {
    assert!(catch_unwind(|| crate::reopen()).is_err());
    let bad_utf8 = [0xFFu8, 0xFE];
    let bad_bytes = abi::Bytes {
        data: bad_utf8.as_ptr(),
        length: bad_utf8.len(),
    };
    assert_eq!(unsafe { read_str_arg(&bad_bytes) }, Err(ERR_UTF8));
}

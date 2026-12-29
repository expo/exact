use super::*;
use std::panic::catch_unwind;

struct Order;

#[derive(Clone, Copy)]
struct OrderRow<'a> {
    bytes: &'a [u8],
    pool: &'a [u8],
}

impl<'a> OrderRow<'a> {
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

impl Row for Order {
    const NAME: &'static str = "Order";
    const SCHEMA_ID: u64 = exact_slab::GOLDEN_ORDER_SCHEMA_ID;
    const ROW_STRIDE: usize = 24;
    const HAS_NULL_MASK: bool = false;
    type Ref<'a> = OrderRow<'a>;
    fn row<'a>(row_bytes: &'a [u8], pool: &'a [u8]) -> Self::Ref<'a> {
        OrderRow {
            bytes: row_bytes,
            pool,
        }
    }
}

fn view_of(bytes: &[u8]) -> abi::View {
    abi::View {
        handle: 1,
        bytes: abi::Bytes {
            data: bytes.as_ptr(),
            length: bytes.len(),
        },
    }
}

#[test]
fn direct_open_reads_golden_table_and_refuses_damaged_inputs() {
    let good = exact_slab::GOLDEN_ORDER_BYTES;
    let good_view = view_of(&good);
    let rows = unsafe { Rows::<Order>::open_direct(&good_view) }.unwrap();
    assert_eq!(rows.len(), 2);
    let r0 = rows.get(0).unwrap();
    assert_eq!((r0.price(), r0.active(), r0.name()), (12.5, true, "hi"));
    let r1 = rows.get(1).unwrap();
    assert_eq!((r1.price(), r1.active(), r1.name()), (4.0, false, "ok"));
    assert!(rows.get(2).is_none());

    // Non-ASCII UTF-8 round-trip via exact_slab encoder.
    let layout = exact_slab::RowLayout::new(&[
        ("price", exact_slab::ColKind::F64, false),
        ("active", exact_slab::ColKind::Bool, false),
        ("name", exact_slab::ColKind::Str, false),
    ])
    .unwrap();
    let (words, len) = exact_slab::encode_words(&layout, 1, |_, c| match c {
        0 => Some(exact_slab::Cell::F64(12.5)),
        1 => Some(exact_slab::Cell::Bool(true)),
        2 => Some(exact_slab::Cell::Str("café")),
        _ => None,
    })
    .unwrap();
    let utf8_bytes: Vec<u8> = (0..len).map(|i| exact_slab::word_byte(&words, i)).collect();
    assert_eq!(
        Rows::<Order>::open(&utf8_bytes)
            .unwrap()
            .get(0)
            .unwrap()
            .name(),
        "café"
    );

    // Wrong schema, bad magic, wrong stride, UTF-16 flag, cutoff lengths, and null pointer.
    for mut bad in [
        {
            let mut b = good.to_vec();
            b[8] ^= 1;
            b
        },
        {
            let mut b = good.to_vec();
            b[0] = b'X';
            b
        },
        {
            let mut b = good.to_vec();
            b[28..32].copy_from_slice(&32u32.to_le_bytes());
            b
        },
        {
            let mut b = good.to_vec();
            b[32..36].copy_from_slice(&exact_slab::FLAG_STR_OFFS_UTF16.to_le_bytes());
            b
        },
    ] {
        assert_eq!(
            unsafe { Rows::<Order>::open_direct(&view_of(&bad)) }.err(),
            Some(ERR_TABLE)
        );
        bad.truncate(0);
    }
    for cut in [0, 32, good.len() - 1] {
        assert_eq!(
            unsafe { Rows::<Order>::open_direct(&view_of(&good[..cut])) }.err(),
            Some(ERR_TABLE)
        );
    }
    let null_view = abi::View {
        handle: 1,
        bytes: abi::Bytes {
            data: core::ptr::null(),
            length: good.len(),
        },
    };
    assert_eq!(
        unsafe { Rows::<Order>::open_direct(&null_view) }.err(),
        Some(ERR_TABLE)
    );

    // Out-of-bounds string range panics instead of reading past the pool.
    let mut oob = good.to_vec();
    let rows_off = exact_slab::get32(&oob, 40) as usize;
    oob[rows_off + 16..rows_off + 20].copy_from_slice(&99u32.to_le_bytes());
    let opened = Rows::<Order>::open(&oob).unwrap();
    assert!(catch_unwind(|| opened.get(0).unwrap().name()).is_err());
}

#[test]
fn direct_call_thread_has_no_session_and_rejects_bad_str_arg() {
    assert!(catch_unwind(|| crate::reopen()).is_err());
    let bad = [0xFFu8, 0xFE];
    let bytes = abi::Bytes {
        data: bad.as_ptr(),
        length: bad.len(),
    };
    assert_eq!(unsafe { read_str_arg(&bytes) }, Err(ERR_UTF8));
}

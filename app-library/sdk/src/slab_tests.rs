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
        // SAFETY: `OrderRow` is only created by `Order::row` from an Exact-encoded table.
        unsafe { read_str(self.bytes, self.pool, 12) }
    }
}

unsafe impl Row for Order {
    const NAME: &'static str = "Order";
    const SCHEMA_ID: u64 = exact_slab::GOLDEN_ORDER_SCHEMA_ID;
    const ROW_STRIDE: usize = 24;
    const HAS_NULL_MASK: bool = false;
    type Ref<'a> = OrderRow<'a>;
    unsafe fn row<'a>(row_bytes: &'a [u8], pool: &'a [u8]) -> Self::Ref<'a> {
        OrderRow {
            bytes: row_bytes,
            pool,
        }
    }
    fn to_owned(_: Self::Ref<'_>) -> Self {
        Order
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
        unsafe { Rows::<Order>::open(&utf8_bytes) }
            .unwrap()
            .get(0)
            .unwrap()
            .name(),
        "café"
    );

    // Wrong schema, cutoffs, and null pointer are rejected by `open_direct` with `ERR_TABLE`.
    let mut wrong_schema = good.to_vec();
    wrong_schema[8] ^= 1;
    assert_eq!(
        unsafe { Rows::<Order>::open_direct(&view_of(&wrong_schema)) }.err(),
        Some(ERR_TABLE)
    );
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
    let opened = unsafe { Rows::<Order>::open(&oob) }.unwrap();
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

struct OwnedOrder {
    price: f64,
    active: bool,
    name: String,
}

unsafe impl Row for OwnedOrder {
    const NAME: &'static str = "Order";
    const SCHEMA_ID: u64 = exact_slab::GOLDEN_ORDER_SCHEMA_ID;
    const ROW_STRIDE: usize = 24;
    const HAS_NULL_MASK: bool = false;
    type Ref<'a> = OrderRow<'a>;
    unsafe fn row<'a>(row_bytes: &'a [u8], pool: &'a [u8]) -> Self::Ref<'a> {
        OrderRow {
            bytes: row_bytes,
            pool,
        }
    }
    fn to_owned(row: Self::Ref<'_>) -> Self {
        Self {
            price: row.price(),
            active: row.active(),
            name: row.name().to_owned(),
        }
    }
}

impl WriteRow for OwnedOrder {
    fn write_row(&self, dst: &mut RowBuf<'_>) -> Result<(), &'static str> {
        dst.write_f64(0, self.price)?;
        dst.write_bool(8, self.active);
        dst.write_str(12, &self.name)?;
        Ok(())
    }
}

#[test]
fn table_builder_matches_golden_bytes_and_rejects_non_finite() {
    let rows = [
        OwnedOrder {
            price: 12.5,
            active: true,
            name: "hi".into(),
        },
        OwnedOrder {
            price: 4.0,
            active: false,
            name: "ok".into(),
        },
    ];
    let built = encode_table(&rows).unwrap();
    assert_eq!(built.as_slice(), &exact_slab::GOLDEN_ORDER_BYTES);
    let view = unsafe { Rows::<OwnedOrder>::open(&built) }.unwrap();
    assert_eq!(view.len(), 2);
    assert_eq!(view.get(0).unwrap().name(), "hi");

    let mut b = TableBuilder::<OwnedOrder>::new();
    assert!(b
        .push(&OwnedOrder {
            price: f64::NAN,
            active: true,
            name: "bad".into(),
        })
        .is_err());
    assert!(b.is_empty());
}

//! Encodes Contract flat-record list arguments directly into IBSL v1 `Table` views for
//! `EXACT_CALL` so rows cross memory once (LLP 1279 D4).

use exact_library_carrier::Table;
use exact_plan::{Plan, TypeKind, TypesId, Value};

const SLAB_MAGIC: u32 = u32::from_le_bytes(*b"IBSL");
const SLAB_VERSION: u32 = 1;
const SLAB_HEADER_BYTES: usize = 64;
const SLAB_DIR_ENTRY_BYTES: usize = 24;
const FLAG_ASCII_ONLY: u32 = 1 << 0;
const FLAG_HAS_NULL_MASK: u32 = 1 << 2;
const MAX_FIELDS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum ColKind {
    Number = 1,
    Bool = 4,
    String = 5,
    Unit = 6,
}

impl ColKind {
    fn dims(self) -> (usize, usize) {
        match self {
            Self::Number => (8, 8),
            Self::Bool => (4, 4),
            Self::String => (4, 8),
            Self::Unit => (1, 0),
        }
    }
}

struct Col {
    kind: ColKind,
    nullable: bool,
    offset: usize,
}

pub struct RowLayout {
    pub schema_id: u64,
    pub has_null_mask: bool,
    pub stride: usize,
    cols: Vec<Col>,
}

/// Whether `ty` is a `List` whose element is a flat `Record` representable as an IBSL v1 table.
pub fn flat_list_layout(plan: &Plan, ty: TypesId) -> Option<RowLayout> {
    let list = plan.types.get(ty.0 as usize)?;
    if list.kind != TypeKind::List {
        return None;
    }
    let elem_id = list.elem?;
    let elem = plan.types.get(elem_id.0 as usize)?;
    if elem.kind != TypeKind::Record {
        return None;
    }
    let count = elem.fields.len as usize;
    if count == 0 || count > MAX_FIELDS {
        return None;
    }
    let mut raw_cols = Vec::with_capacity(count);
    for fid in elem.fields.iter() {
        let field = plan.field(fid);
        let (kind, nullable) = scalar_of(plan, field.ty)?;
        raw_cols.push((plan.str(field.name), kind, nullable));
    }
    let has_null_mask = raw_cols.iter().any(|(_, _, n)| *n);
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            hash = (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
        }
    };
    feed(&(raw_cols.len() as u32).to_le_bytes());
    let mut cursor = if has_null_mask { 8 } else { 0 };
    let mut cols = Vec::with_capacity(count);
    for (name, kind, nullable) in raw_cols {
        feed(&[kind as u8, u8::from(nullable)]);
        feed(&(name.len() as u32).to_le_bytes());
        feed(name.as_bytes());
        let (align, bytes) = kind.dims();
        cursor = (cursor + (align - 1)) & !(align - 1);
        let offset = if bytes == 0 { 0 } else { cursor };
        cursor += bytes;
        cols.push(Col {
            kind,
            nullable,
            offset,
        });
    }
    let stride = ((cursor + 7) & !7).max(8);
    Some(RowLayout {
        schema_id: hash,
        has_null_mask,
        stride,
        cols,
    })
}

fn scalar_of(plan: &Plan, ty: TypesId) -> Option<(ColKind, bool)> {
    let row = plan.types.get(ty.0 as usize)?;
    match row.kind {
        TypeKind::Number => Some((ColKind::Number, false)),
        TypeKind::Bool => Some((ColKind::Bool, false)),
        TypeKind::String => Some((ColKind::String, false)),
        TypeKind::Unit => Some((ColKind::Unit, false)),
        TypeKind::Option => {
            let (kind, nested) = scalar_of(plan, row.elem?)?;
            (!nested).then_some((kind, true))
        }
        _ => None,
    }
}

/// Splits a Contract call's evaluated arguments into `(args_bytes, tables)` for `app.rs`.
///
/// Each parameter declared as a list of flat records is encoded once directly into an aligned
/// IBSL v1 [`Table`] for `EXACT_CALL` views; all other parameters are plan-encoded into
/// `args_bytes`.
pub fn encode_call_values(
    plan: &Plan,
    source: &str,
    values: &[Value],
) -> Result<(Vec<u8>, Vec<Table>), String> {
    let Some(row) = plan.sources.iter().find(|s| plan.str(s.name) == source) else {
        return Ok((Value::list(values.to_vec()).to_bytes(), Vec::new()));
    };
    let start = row.params.start as usize;
    let end = start + row.params.len as usize;
    let Some(params) = plan.source_params.get(start..end) else {
        return Err(format!("source `{source}` parameters run past plan table"));
    };
    if params.len() != values.len() {
        return Ok((Value::list(values.to_vec()).to_bytes(), Vec::new()));
    }
    let mut scalar_args = Vec::new();
    let mut tables = Vec::new();
    for (param, value) in params.iter().zip(values) {
        if let Some(layout) = flat_list_layout(plan, param.ty) {
            let Value::List(rows) = value else {
                return Err(format!(
                    "source `{source}` expected a list for table parameter"
                ));
            };
            tables.push(encode_table(rows, &layout)?);
        } else {
            scalar_args.push(value.clone());
        }
    }
    Ok((Value::list(scalar_args).to_bytes(), tables))
}

fn encode_table(rows: &[Value], layout: &RowLayout) -> Result<Table, String> {
    let count = u32::try_from(rows.len()).map_err(|_| "table row count exceeds u32")?;
    let rows_offset = rows
        .len()
        .checked_mul(SLAB_DIR_ENTRY_BYTES)
        .and_then(|n| SLAB_HEADER_BYTES.checked_add(n))
        .ok_or("table directory offset overflow")?;
    let pool_offset = rows
        .len()
        .checked_mul(layout.stride)
        .and_then(|n| rows_offset.checked_add(n))
        .ok_or("table rows offset overflow")?;
    u32::try_from(pool_offset).map_err(|_| "table pool offset exceeds u32")?;

    let mut pool_len = 0usize;
    let mut ascii = true;
    for (index, row) in rows.iter().enumerate() {
        let Value::Record(fields) = row else {
            return Err(format!("table row {index} must be a record"));
        };
        if fields.len() != layout.cols.len() {
            return Err(format!(
                "table row {index} has {} fields, expected {}",
                fields.len(),
                layout.cols.len()
            ));
        }
        for (col, val) in layout.cols.iter().zip(fields) {
            let val = match (col.nullable, val) {
                (true, Value::Option(None)) => continue,
                (true, Value::Option(Some(inner))) => inner.as_ref(),
                (false, v) => v,
                (true, _) => {
                    return Err(format!("table row {index} nullable column expects option"))
                }
            };
            match (col.kind, val) {
                (ColKind::Number, Value::Number(n)) if n.is_finite() => {}
                (ColKind::Bool, Value::Bool(_)) => {}
                (ColKind::String, v) => {
                    let s = v.as_str().ok_or("table string column expects string")?;
                    ascii &= s.is_ascii();
                    pool_len = pool_len
                        .checked_add(s.len())
                        .ok_or("table string pool overflow")?;
                }
                (ColKind::Unit, Value::Unit) => {}
                _ => {
                    return Err(format!(
                        "table row {index} value does not match column type"
                    ))
                }
            }
        }
    }
    let pool_len_u32 = u32::try_from(pool_len).map_err(|_| "table string pool exceeds u32")?;
    let total = pool_offset
        .checked_add(pool_len)
        .and_then(|n| n.checked_add(7))
        .ok_or("table length overflow")?
        & !7;

    Ok(Table::from_aligned(total, |out| {
        let mut pool_pos = 0usize;
        for (index, row) in rows.iter().enumerate() {
            let Value::Record(fields) = row else {
                unreachable!()
            };
            let row_at = rows_offset + index * layout.stride;
            let mut nulls = 0u64;
            for (field_idx, (col, val)) in layout.cols.iter().zip(fields).enumerate() {
                let val = match (col.nullable, val) {
                    (true, Value::Option(None)) => {
                        nulls |= 1u64 << field_idx;
                        continue;
                    }
                    (true, Value::Option(Some(inner))) => inner.as_ref(),
                    (false, v) => v,
                    _ => unreachable!(),
                };
                let at = row_at + col.offset;
                match (col.kind, val) {
                    (ColKind::Number, Value::Number(n)) => put64(out, at, n.to_bits()),
                    (ColKind::Bool, Value::Bool(b)) => put32(out, at, u32::from(*b)),
                    (ColKind::String, v) => {
                        let s = v.as_str().unwrap();
                        put32(out, at, pool_pos as u32);
                        put32(out, at + 4, s.len() as u32);
                        let dst = pool_offset + pool_pos;
                        out[dst..dst + s.len()].copy_from_slice(s.as_bytes());
                        pool_pos += s.len();
                    }
                    (ColKind::Unit, Value::Unit) => {}
                    _ => unreachable!(),
                }
            }
            if layout.has_null_mask {
                put64(out, row_at, nulls);
            }
        }
        let mut flags = if layout.has_null_mask {
            FLAG_HAS_NULL_MASK
        } else {
            0
        };
        if ascii {
            flags |= FLAG_ASCII_ONLY;
        }
        put32(out, 0, SLAB_MAGIC);
        put32(out, 4, SLAB_VERSION);
        put64(out, 8, layout.schema_id);
        put64(out, 16, 0);
        put32(out, 24, count);
        put32(out, 28, layout.stride as u32);
        put32(out, 32, flags);
        put32(out, 36, SLAB_HEADER_BYTES as u32);
        put32(out, 40, rows_offset as u32);
        put32(out, 44, pool_offset as u32);
        put32(out, 48, pool_len_u32);
        put32(out, 52, 0);
        put64(out, 56, total as u64);
    }))
}

/// Validates untrusted IBSL v1 bytes completely (header, offsets, UTF-8 string pool, and every
/// row's cell values) where raw bytes first become a [`Table`].
pub fn validate_ibsl_bytes(bytes: &[u8], layout: &RowLayout) -> Result<(), &'static str> {
    if bytes.len() < SLAB_HEADER_BYTES {
        return Err("truncated table header");
    }
    if get32(bytes, 0) != SLAB_MAGIC || get32(bytes, 4) != SLAB_VERSION {
        return Err("invalid table magic or version");
    }
    if get64(bytes, 8) != layout.schema_id {
        return Err("table schema mismatch");
    }
    let row_count = get32(bytes, 24) as usize;
    let row_stride = get32(bytes, 28) as usize;
    if row_stride != layout.stride {
        return Err("table row stride mismatch");
    }
    let flags = get32(bytes, 32);
    if flags & !(FLAG_ASCII_ONLY | FLAG_HAS_NULL_MASK) != 0 {
        return Err("invalid or unsupported table flags");
    }
    if (flags & FLAG_HAS_NULL_MASK != 0) != layout.has_null_mask {
        return Err("table null mask flag mismatch");
    }
    let dir_offset = get32(bytes, 36) as usize;
    let rows_offset = get32(bytes, 40) as usize;
    let pool_offset = get32(bytes, 44) as usize;
    let pool_len = get32(bytes, 48) as usize;
    let total_bytes = get64(bytes, 56) as usize;
    if dir_offset != SLAB_HEADER_BYTES || total_bytes != bytes.len() {
        return Err("table offsets or total length are invalid");
    }
    let expected_rows = row_count
        .checked_mul(SLAB_DIR_ENTRY_BYTES)
        .and_then(|n| SLAB_HEADER_BYTES.checked_add(n))
        .ok_or("table directory overflow")?;
    if rows_offset != expected_rows {
        return Err("table rows offset mismatch");
    }
    let expected_pool = row_count
        .checked_mul(row_stride)
        .and_then(|n| rows_offset.checked_add(n))
        .ok_or("table rows overflow")?;
    if pool_offset != expected_pool {
        return Err("table pool offset mismatch");
    }
    let pool_end = pool_offset
        .checked_add(pool_len)
        .ok_or("table pool length overflow")?;
    if pool_end > bytes.len() {
        return Err("table string pool runs past buffer");
    }
    let pool_bytes = &bytes[pool_offset..pool_end];
    let ascii = flags & FLAG_ASCII_ONLY != 0;
    if ascii && !pool_bytes.is_ascii() {
        return Err("table marked ASCII-only contains non-ASCII bytes");
    }
    let pool =
        core::str::from_utf8(pool_bytes).map_err(|_| "invalid UTF-8 in table string pool")?;
    for i in 0..row_count {
        let row = &bytes[rows_offset + i * row_stride..rows_offset + (i + 1) * row_stride];
        let nulls = if layout.has_null_mask {
            get64(row, 0)
        } else {
            0
        };
        for (field_idx, col) in layout.cols.iter().enumerate() {
            if col.nullable && (nulls & (1u64 << field_idx)) != 0 {
                continue;
            }
            match col.kind {
                ColKind::Number => {
                    let v = f64::from_le_bytes(row[col.offset..col.offset + 8].try_into().unwrap());
                    if !v.is_finite() {
                        return Err("table contains non-finite number");
                    }
                }
                ColKind::Bool => {
                    if get32(row, col.offset) > 1 {
                        return Err("table contains invalid boolean");
                    }
                }
                ColKind::String => {
                    let off = get32(row, col.offset) as usize;
                    let len = get32(row, col.offset + 4) as usize;
                    let end = off.checked_add(len).ok_or("table string span overflow")?;
                    if end > pool.len() {
                        return Err("table string span runs past pool");
                    }
                    if !ascii && (!pool.is_char_boundary(off) || !pool.is_char_boundary(end)) {
                        return Err("table string span splits a UTF-8 character");
                    }
                }
                ColKind::Unit => {}
            }
        }
    }
    Ok(())
}

/// Validates untrusted bytes and seals them into an immutable [`Table`].
pub fn table_from_ibsl_bytes(bytes: &[u8], layout: &RowLayout) -> Result<Table, &'static str> {
    validate_ibsl_bytes(bytes, layout)?;
    Ok(Table::new(bytes))
}

#[inline]
fn get32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

#[inline]
fn get64(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

#[inline]
fn put32(out: &mut [u8], at: usize, value: u32) {
    out[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

#[inline]
fn put64(out: &mut [u8], at: usize, value: u64) {
    out[at..at + 8].copy_from_slice(&value.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_app::slab::{Row, Rows};
    use exact_plan::builder::PlanBuilder;

    struct Order;
    struct OrderRow<'a> {
        bytes: &'a [u8],
        pool: &'a [u8],
    }
    impl<'a> OrderRow<'a> {
        fn price(&self) -> f64 {
            exact_app::slab::read_f64(self.bytes, 0)
        }
        fn active(&self) -> bool {
            exact_app::slab::read_bool(self.bytes, 8)
        }
        fn name(&self) -> &'a str {
            exact_app::slab::read_str(self.bytes, self.pool, 12)
        }
    }
    impl Row for Order {
        const NAME: &'static str = "Order";
        const SCHEMA_ID: u64 = 0; // overridden in test check below
        const ROW_STRIDE: usize = 24;
        const HAS_NULL_MASK: bool = false;
        type Ref<'a> = OrderRow<'a>;
        fn row<'a>(row_bytes: &'a [u8], pool: &'a [u8]) -> OrderRow<'a> {
            OrderRow {
                bytes: row_bytes,
                pool,
            }
        }
    }

    #[test]
    fn encodes_flat_record_list_directly_into_ibsl_table_and_validates_utf8() {
        let mut pb = PlanBuilder::new(0, 0);
        let num = pb.primitive(TypeKind::Number);
        let b = pb.primitive(TypeKind::Bool);
        let s = pb.primitive(TypeKind::String);
        let rec = pb.record("Order", &[("price", num), ("active", b), ("name", s)]);
        let list = pb.list(rec);
        pb.source("sumOrders", &[list, num], num);
        let plan = pb.finish().unwrap();

        let layout = flat_list_layout(&plan, list).unwrap();
        assert_eq!(layout.stride, 24);
        assert!(!layout.has_null_mask);

        let items = Value::list(vec![
            Value::record(vec![
                Value::Number(12.0),
                Value::Bool(true),
                Value::str("a"),
            ]),
            Value::record(vec![
                Value::Number(5.0),
                Value::Bool(false),
                Value::str("b"),
            ]),
            Value::record(vec![
                Value::Number(20.0),
                Value::Bool(true),
                Value::str("café"),
            ]),
        ]);
        let (args_bytes, tables) =
            encode_call_values(&plan, "sumOrders", &[items, Value::Number(10.0)]).unwrap();
        assert_eq!(
            Value::from_bytes(&args_bytes).unwrap(),
            Value::list(vec![Value::Number(10.0)])
        );
        assert_eq!(tables.len(), 1);
        assert!(validate_ibsl_bytes(tables[0].bytes(), &layout).is_ok());

        let mut raw = tables[0].bytes().to_vec();
        assert_eq!(
            u64::from_le_bytes(raw[8..16].try_into().unwrap()),
            layout.schema_id
        );
        raw[8..16].copy_from_slice(&0u64.to_le_bytes());
        let rows = Rows::<Order>::open(&raw).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows.get(0).unwrap().price(), 12.0);
        assert!(rows.get(0).unwrap().active());
        assert_eq!(rows.get(0).unwrap().name(), "a");
        assert!(!rows.get(1).unwrap().active());
        assert_eq!(rows.get(2).unwrap().price(), 20.0);
        assert_eq!(rows.get(2).unwrap().name(), "café");
    }

    #[test]
    fn rejects_every_damaged_table_where_bytes_become_a_table() {
        let mut pb = PlanBuilder::new(0, 0);
        let num = pb.primitive(TypeKind::Number);
        let b = pb.primitive(TypeKind::Bool);
        let s = pb.primitive(TypeKind::String);
        let rec = pb.record("Order", &[("price", num), ("active", b), ("name", s)]);
        let list = pb.list(rec);
        pb.source("sumOrders", &[list], num);
        let plan = pb.finish().unwrap();
        let layout = flat_list_layout(&plan, list).unwrap();

        let items = Value::list(vec![Value::record(vec![
            Value::Number(12.5),
            Value::Bool(true),
            Value::str("café"),
        ])]);
        let (_, tables) = encode_call_values(&plan, "sumOrders", &[items]).unwrap();
        let good = tables[0].bytes().to_vec();
        assert!(table_from_ibsl_bytes(&good, &layout).is_ok());

        // Truncated header.
        assert!(table_from_ibsl_bytes(&good[..32], &layout).is_err());

        // Bad magic & version.
        let mut bad = good.clone();
        bad[0] = b'X';
        assert!(table_from_ibsl_bytes(&bad, &layout).is_err());
        let mut bad = good.clone();
        bad[4] = 9;
        assert!(table_from_ibsl_bytes(&bad, &layout).is_err());

        // Wrong schema id & stride.
        let mut bad = good.clone();
        bad[8] ^= 1;
        assert!(table_from_ibsl_bytes(&bad, &layout).is_err());
        let mut bad = good.clone();
        bad[28..32].copy_from_slice(&32u32.to_le_bytes());
        assert!(table_from_ibsl_bytes(&bad, &layout).is_err());

        // ASCII flag lie on UTF-8 pool ("café").
        let mut bad = good.clone();
        bad[32..36].copy_from_slice(&FLAG_ASCII_ONLY.to_le_bytes());
        assert!(table_from_ibsl_bytes(&bad, &layout).is_err());

        // Pool past end of buffer.
        let mut bad = good.clone();
        bad[48..52].copy_from_slice(&999u32.to_le_bytes());
        assert!(table_from_ibsl_bytes(&bad, &layout).is_err());

        // Invalid UTF-8 in string pool.
        let pool_offset = get32(&good, 44) as usize;
        let mut bad = good.clone();
        bad[pool_offset] = 0xFF;
        assert!(table_from_ibsl_bytes(&bad, &layout).is_err());

        // Out-of-bounds string span & mid-codepoint UTF-8 span.
        let rows_offset = get32(&good, 40) as usize;
        let mut bad = good.clone();
        bad[rows_offset + 16..rows_offset + 20].copy_from_slice(&99u32.to_le_bytes());
        assert!(table_from_ibsl_bytes(&bad, &layout).is_err());
        let mut bad = good.clone();
        bad[rows_offset + 12..rows_offset + 16].copy_from_slice(&4u32.to_le_bytes());
        bad[rows_offset + 16..rows_offset + 20].copy_from_slice(&1u32.to_le_bytes());
        assert!(table_from_ibsl_bytes(&bad, &layout).is_err());

        // Invalid bool (2) and non-finite f64 (NaN).
        let mut bad = good.clone();
        bad[rows_offset + 8..rows_offset + 12].copy_from_slice(&2u32.to_le_bytes());
        assert!(table_from_ibsl_bytes(&bad, &layout).is_err());
        let mut bad = good.clone();
        bad[rows_offset..rows_offset + 8].copy_from_slice(&f64::NAN.to_bits().to_le_bytes());
        assert!(table_from_ibsl_bytes(&bad, &layout).is_err());
    }
}

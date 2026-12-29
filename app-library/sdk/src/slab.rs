//! Safe IBSL v1 table reader and validation for compiled app code (LLP 1279 D4).
//!
//! Validates framing, section bounds, schema hash, row stride, UTF-8 string pool, and per-row
//! cell invariants where a table enters so subsequent typed column reads perform no unchecked
//! pointer arithmetic.

use core::marker::PhantomData;

pub const SLAB_MAGIC: u32 = u32::from_le_bytes(*b"IBSL");
pub const SLAB_VERSION: u32 = 1;
pub const SLAB_HEADER_BYTES: usize = 64;
pub const SLAB_DIR_ENTRY_BYTES: usize = 24;
pub const FLAG_ASCII_ONLY: u32 = 1 << 0;
pub const FLAG_STR_OFFS_UTF16: u32 = 1 << 1;
pub const FLAG_HAS_NULL_MASK: u32 = 1 << 2;

/// Scalar kind checked for each column when a table enters app code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnKind {
    Number,
    Bool,
    String,
    Unit,
}

/// Static column descriptor used by [`Rows::open`] to validate every row on entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnCheck {
    pub field_index: usize,
    pub offset: usize,
    pub kind: ColumnKind,
    pub nullable: bool,
}

/// Generated for every flat Contract record type in `exact_types`.
pub trait Row: Sized {
    const NAME: &'static str;
    const SCHEMA_ID: u64;
    const ROW_STRIDE: usize;
    const HAS_NULL_MASK: bool;
    const COLUMNS: &'static [ColumnCheck];

    type Ref<'a>;

    fn row<'a>(row_bytes: &'a [u8], pool: &'a str) -> Self::Ref<'a>;
}

/// A validated, zero-copy view of typed IBSL v1 rows borrowing `bytes`.
pub struct Rows<'a, R: Row> {
    bytes: &'a [u8],
    row_count: usize,
    rows_offset: usize,
    pool: &'a str,
    _marker: PhantomData<fn() -> R>,
}

impl<R: Row> Clone for Rows<'_, R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R: Row> Copy for Rows<'_, R> {}

impl<'a, R: Row> Rows<'a, R> {
    /// Validate header framing, schema identity, section bounds, UTF-8 string pool, and every
    /// cell in `bytes`.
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
        let has_null_mask = flags & FLAG_HAS_NULL_MASK != 0;
        if has_null_mask != R::HAS_NULL_MASK {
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
        let pool_bytes = &bytes[pool_offset..pool_end];
        let ascii = flags & FLAG_ASCII_ONLY != 0;
        let pool = if ascii {
            if !pool_bytes.is_ascii() {
                return Err("table marked ASCII-only contains non-ASCII bytes");
            }
            core::str::from_utf8(pool_bytes).map_err(|_| "invalid UTF-8 in table string pool")?
        } else {
            core::str::from_utf8(pool_bytes).map_err(|_| "invalid UTF-8 in table string pool")?
        };
        validate_rows::<R>(bytes, row_count, rows_offset, pool, ascii)?;
        Ok(Self {
            bytes,
            row_count,
            rows_offset,
            pool,
            _marker: PhantomData,
        })
    }

    /// Construct from already-validated offsets (used by [`crate::View`] after checking liveness).
    pub(crate) fn from_validated(
        bytes: &'a [u8],
        row_count: usize,
        rows_offset: usize,
        pool_offset: usize,
        pool_len: usize,
    ) -> Self {
        let pool = core::str::from_utf8(&bytes[pool_offset..pool_offset + pool_len])
            .expect("validated table pool");
        Self {
            bytes,
            row_count,
            rows_offset,
            pool,
            _marker: PhantomData,
        }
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
        let start = self.rows_offset + index * R::ROW_STRIDE;
        Some(R::row(&self.bytes[start..start + R::ROW_STRIDE], self.pool))
    }

    #[inline]
    pub fn iter(&self) -> RowsIter<'a, R> {
        RowsIter {
            rows: *self,
            index: 0,
        }
    }
}

/// Iterator over validated typed rows.
pub struct RowsIter<'a, R: Row> {
    rows: Rows<'a, R>,
    index: usize,
}

impl<'a, R: Row> Iterator for RowsIter<'a, R> {
    type Item = R::Ref<'a>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.index >= self.rows.row_count {
            return None;
        }
        let row = self.rows.get(self.index);
        self.index += 1;
        row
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

fn validate_rows<R: Row>(
    bytes: &[u8],
    row_count: usize,
    rows_offset: usize,
    pool: &str,
    ascii: bool,
) -> Result<(), &'static str> {
    let stride = R::ROW_STRIDE;
    let pool_len = pool.len();
    for i in 0..row_count {
        let row = &bytes[rows_offset + i * stride..rows_offset + (i + 1) * stride];
        let nulls = if R::HAS_NULL_MASK { get64(row, 0) } else { 0 };
        for col in R::COLUMNS {
            if col.nullable && (nulls & (1u64 << col.field_index)) != 0 {
                continue;
            }
            match col.kind {
                ColumnKind::Number => {
                    let v = f64::from_le_bytes(row[col.offset..col.offset + 8].try_into().unwrap());
                    if !v.is_finite() {
                        return Err("table contains a non-finite number");
                    }
                }
                ColumnKind::Bool => {
                    if get32(row, col.offset) > 1 {
                        return Err("table contains an invalid boolean value");
                    }
                }
                ColumnKind::String => {
                    let off = get32(row, col.offset) as usize;
                    let len = get32(row, col.offset + 4) as usize;
                    let end = off.checked_add(len).ok_or("table string span overflow")?;
                    if end > pool_len {
                        return Err("table string span runs past string pool");
                    }
                    if !ascii && (!pool.is_char_boundary(off) || !pool.is_char_boundary(end)) {
                        return Err("table string span splits a UTF-8 character");
                    }
                }
                ColumnKind::Unit => {}
            }
        }
    }
    Ok(())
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
pub fn read_str<'a>(row: &[u8], pool: &'a str, offset: usize) -> &'a str {
    let start = get32(row, offset) as usize;
    let len = get32(row, offset + 4) as usize;
    &pool[start..start + len]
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
mod tests {
    use super::*;

    struct Sample;

    #[derive(Clone, Copy)]
    struct SampleRow<'a> {
        bytes: &'a [u8],
        pool: &'a str,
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
        const COLUMNS: &'static [ColumnCheck] = &[
            ColumnCheck {
                field_index: 0,
                offset: 0,
                kind: ColumnKind::Number,
                nullable: false,
            },
            ColumnCheck {
                field_index: 1,
                offset: 8,
                kind: ColumnKind::Bool,
                nullable: false,
            },
            ColumnCheck {
                field_index: 2,
                offset: 12,
                kind: ColumnKind::String,
                nullable: false,
            },
        ];
        type Ref<'a> = SampleRow<'a>;
        fn row<'a>(row_bytes: &'a [u8], pool: &'a str) -> Self::Ref<'a> {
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
    fn opens_valid_slab_and_refuses_every_damaged_variant() {
        let good = valid_slab(12.5, true, "café");
        let rows = Rows::<Sample>::open(&good).unwrap();
        assert_eq!(rows.len(), 1);
        let row = rows.get(0).unwrap();
        assert_eq!(row.price(), 12.5);
        assert!(row.active());
        assert_eq!(row.name(), "café");
        assert!(rows.get(1).is_none());

        // Truncated header.
        assert!(Rows::<Sample>::open(&good[..32]).is_err());

        // Bad magic.
        let mut bad = good.clone();
        bad[0] = b'X';
        assert!(Rows::<Sample>::open(&bad).is_err());

        // Bad version.
        let mut bad = good.clone();
        bad[4] = 2;
        assert!(Rows::<Sample>::open(&bad).is_err());

        // Wrong schema id.
        let mut bad = good.clone();
        bad[8] ^= 1;
        assert!(Rows::<Sample>::open(&bad).is_err());

        // Wrong stride.
        let mut bad = good.clone();
        bad[28..32].copy_from_slice(&32u32.to_le_bytes());
        assert!(Rows::<Sample>::open(&bad).is_err());

        // Unknown flags.
        let mut bad = good.clone();
        bad[32..36].copy_from_slice(&0x80u32.to_le_bytes());
        assert!(Rows::<Sample>::open(&bad).is_err());

        // UTF-16 string offset flag refused for native views.
        let mut bad = good.clone();
        bad[32..36].copy_from_slice(&FLAG_STR_OFFS_UTF16.to_le_bytes());
        assert!(Rows::<Sample>::open(&bad).is_err());

        // Null mask mismatch.
        let mut bad = good.clone();
        bad[32..36].copy_from_slice(&FLAG_HAS_NULL_MASK.to_le_bytes());
        assert!(Rows::<Sample>::open(&bad).is_err());

        // ASCII flag on non-ASCII pool.
        let mut bad = good.clone();
        bad[32..36].copy_from_slice(&FLAG_ASCII_ONLY.to_le_bytes());
        assert!(Rows::<Sample>::open(&bad).is_err());

        // Bad total_bytes.
        let mut bad = good.clone();
        bad[56..64].copy_from_slice(&((good.len() + 8) as u64).to_le_bytes());
        assert!(Rows::<Sample>::open(&bad).is_err());

        // Bad rows_offset.
        let mut bad = good.clone();
        bad[40..44].copy_from_slice(&72u32.to_le_bytes());
        assert!(Rows::<Sample>::open(&bad).is_err());

        // Pool past end of buffer.
        let mut bad = good.clone();
        bad[48..52].copy_from_slice(&999u32.to_le_bytes());
        assert!(Rows::<Sample>::open(&bad).is_err());

        // Invalid UTF-8 in pool.
        let pool_offset = u32::from_le_bytes(good[44..48].try_into().unwrap()) as usize;
        let mut bad = good.clone();
        bad[pool_offset] = 0xFF;
        assert!(Rows::<Sample>::open(&bad).is_err());

        // Out-of-bounds string span.
        let rows_offset = u32::from_le_bytes(good[40..44].try_into().unwrap()) as usize;
        let mut bad = good.clone();
        bad[rows_offset + 16..rows_offset + 20].copy_from_slice(&99u32.to_le_bytes());
        assert!(Rows::<Sample>::open(&bad).is_err());

        // Mid-codepoint UTF-8 string span ("café" has 2-byte 'é' at bytes 3..5).
        let mut bad = good.clone();
        bad[rows_offset + 12..rows_offset + 16].copy_from_slice(&4u32.to_le_bytes());
        bad[rows_offset + 16..rows_offset + 20].copy_from_slice(&1u32.to_le_bytes());
        assert!(Rows::<Sample>::open(&bad).is_err());

        // Invalid boolean value (2).
        let mut bad = good.clone();
        bad[rows_offset + 8..rows_offset + 12].copy_from_slice(&2u32.to_le_bytes());
        assert!(Rows::<Sample>::open(&bad).is_err());

        // Non-finite number (NaN).
        let mut bad = good.clone();
        bad[rows_offset..rows_offset + 8].copy_from_slice(&f64::NAN.to_bits().to_le_bytes());
        assert!(Rows::<Sample>::open(&bad).is_err());
    }
}

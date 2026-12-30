//! Shared `#![no_std]` IBSL v1 binary table format (LLP 1208 D6, LLP 1279 D4).
//!
//! Zero dependencies so compiled app code (`exact-app`) and the engine share one definition of the
//! header, column kinds, row layout, schema hash, encoder, and validator.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::sync::Arc;
use alloc::{vec, vec::Vec};

pub const SLAB_MAGIC: u32 = u32::from_le_bytes(*b"IBSL");
pub const SLAB_VERSION: u32 = 1;
pub const SLAB_HEADER_BYTES: usize = 64;
pub const SLAB_DIR_ENTRY_BYTES: usize = 24;
pub const FLAG_ASCII_ONLY: u32 = 1 << 0;
pub const FLAG_STR_OFFS_UTF16: u32 = 1 << 1;
pub const FLAG_HAS_NULL_MASK: u32 = 1 << 2;
pub const MAX_FIELDS: usize = 64;
pub const MAX_BYTES: usize = 16 << 20;

/// Scalar column types in IBSL v1 (`I64`/`U32` are used by `exact-js-value`; compiled app tables
/// use `F64`, `Bool`, `Str`, and `Unit`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ColKind {
    F64 = 1,
    I64 = 2,
    U32 = 3,
    Bool = 4,
    Str = 5,
    Unit = 6,
}

impl ColKind {
    pub fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::F64),
            2 => Some(Self::I64),
            3 => Some(Self::U32),
            4 => Some(Self::Bool),
            5 => Some(Self::Str),
            6 => Some(Self::Unit),
            _ => None,
        }
    }

    pub fn from_app_tag(tag: u8) -> Option<Self> {
        Self::from_tag(tag).filter(|k| matches!(k, Self::F64 | Self::Bool | Self::Str))
    }

    /// `(alignment, byte_size)` of one column slot inside a row.
    pub fn dims(self) -> (usize, usize) {
        match self {
            Self::F64 | Self::I64 => (8, 8),
            Self::U32 | Self::Bool => (4, 4),
            Self::Str => (4, 8),
            Self::Unit => (1, 0),
        }
    }

    pub fn canonical_name(self) -> &'static str {
        match self {
            Self::F64 => "number",
            Self::I64 => "i64",
            Self::U32 => "u32",
            Self::Bool => "bool",
            Self::Str => "string",
            Self::Unit => "unit",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColLayout {
    pub kind: ColKind,
    pub nullable: bool,
    pub offset: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowLayout {
    pub schema_id: u64,
    pub has_null_mask: bool,
    pub stride: usize,
    pub cols: Vec<ColLayout>,
}

#[inline]
pub const fn align_to(offset: usize, align: usize) -> usize {
    (offset + (align - 1)) & !(align - 1)
}

#[inline]
const fn align8(n: usize) -> usize {
    align_to(n, 8)
}

/// FNV-1a 64-bit hash over `[len:u32, (kind_tag:u8, nullable:u8, name_len:u32, name_bytes)*]`.
pub fn compute_schema_id<'a>(
    count: usize,
    cols: impl IntoIterator<Item = (&'a str, u8, bool)>,
) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            hash = (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
        }
    };
    feed(&(count as u32).to_le_bytes());
    for (name, tag, nullable) in cols {
        feed(&[tag, u8::from(nullable)]);
        feed(&(name.len() as u32).to_le_bytes());
        feed(name.as_bytes());
    }
    hash
}

/// Computes `(has_null_mask, row_stride, cols)` for columns in declared order.
pub fn layout_columns(
    cols: impl IntoIterator<Item = (ColKind, bool)>,
) -> (bool, usize, Vec<ColLayout>) {
    let raw: Vec<_> = cols.into_iter().collect();
    let has_null_mask = raw.iter().any(|&(_, n)| n);
    let mut cursor = if has_null_mask { 8 } else { 0 };
    let out = raw
        .into_iter()
        .map(|(kind, nullable)| {
            let (align, bytes) = kind.dims();
            cursor = align_to(cursor, align);
            let offset = if bytes == 0 { 0 } else { cursor };
            cursor += bytes;
            ColLayout {
                kind,
                nullable,
                offset,
            }
        })
        .collect();
    (has_null_mask, align8(cursor).max(8), out)
}

impl RowLayout {
    pub fn new(cols: &[(&str, ColKind, bool)]) -> Option<Self> {
        if cols.is_empty() || cols.len() > MAX_FIELDS {
            return None;
        }
        let schema_id = compute_schema_id(
            cols.len(),
            cols.iter().map(|&(n, k, null)| (n, k as u8, null)),
        );
        let (has_null_mask, stride, laid) =
            layout_columns(cols.iter().map(|&(_, k, null)| (k, null)));
        Some(Self {
            schema_id,
            has_null_mask,
            stride,
            cols: laid,
        })
    }
}

/// Validated IBSL v1 header slice offsets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub row_count: usize,
    pub rows_offset: usize,
    pub pool_offset: usize,
    pub pool_end: usize,
    pub flags: u32,
}

impl Header {
    /// O(1) framing, schema hash, row stride, flag, and section bounds check.
    pub fn open(
        bytes: &[u8],
        schema_id: u64,
        row_stride: usize,
        has_null_mask: bool,
    ) -> Result<Self, &'static str> {
        Self::open_header(bytes, bytes.len(), schema_id, row_stride, has_null_mask)
    }

    /// Validates the 64-byte IBSL v1 header against `total_len` without reading the full buffer.
    pub fn open_header(
        bytes: &[u8],
        total_len: usize,
        schema_id: u64,
        row_stride: usize,
        has_null_mask: bool,
    ) -> Result<Self, &'static str> {
        if bytes.len() < SLAB_HEADER_BYTES || total_len < SLAB_HEADER_BYTES {
            return Err("truncated table header");
        }
        if get32(bytes, 0) != SLAB_MAGIC || get32(bytes, 4) != SLAB_VERSION {
            return Err("invalid table magic or version");
        }
        if get64(bytes, 8) != schema_id {
            return Err("table schema does not match expected row type");
        }
        let row_count = get32(bytes, 24) as usize;
        let stride = get32(bytes, 28) as usize;
        let flags = get32(bytes, 32);
        if stride != row_stride {
            return Err("table row stride does not match expected row type");
        }
        if flags & !(FLAG_ASCII_ONLY | FLAG_STR_OFFS_UTF16 | FLAG_HAS_NULL_MASK) != 0
            || flags & FLAG_STR_OFFS_UTF16 != 0
            || (flags & FLAG_HAS_NULL_MASK != 0) != has_null_mask
        {
            return Err("table flags do not match schema");
        }
        let dir_offset = get32(bytes, 36) as usize;
        let rows_offset = get32(bytes, 40) as usize;
        let pool_offset = get32(bytes, 44) as usize;
        let pool_len = get32(bytes, 48) as usize;
        let total_bytes = get64(bytes, 56);
        let exp_rows = row_count
            .checked_mul(SLAB_DIR_ENTRY_BYTES)
            .and_then(|n| SLAB_HEADER_BYTES.checked_add(n))
            .ok_or("table directory offset overflow")?;
        let exp_pool = row_count
            .checked_mul(stride)
            .and_then(|n| rows_offset.checked_add(n))
            .ok_or("table rows byte length overflow")?;
        let pool_end = pool_offset
            .checked_add(pool_len)
            .ok_or("table string pool overflow")?;
        if dir_offset != SLAB_HEADER_BYTES
            || rows_offset != exp_rows
            || pool_offset != exp_pool
            || total_bytes != total_len as u64
            || pool_end > total_len
        {
            return Err("table section offsets or total length are invalid");
        }
        Ok(Self {
            row_count,
            rows_offset,
            pool_offset,
            pool_end,
            flags,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Cell<'a> {
    Null,
    F64(f64),
    Bool(bool),
    Str(&'a str),
}

/// Builds an 8-byte-aligned IBSL v1 table (`slab_id = 1`, `row_rev = 1`, UTF-8 byte offsets)
/// in a single forward pass over rows, checking the 16 MiB budget as strings are appended.
pub struct SlabWriter<'a> {
    layout: &'a RowLayout,
    row_count: u32,
    rows_off: usize,
    pool_off: usize,
    words: Vec<u64>,
    pool: Vec<u8>,
    ascii_only: bool,
}

impl<'a> SlabWriter<'a> {
    pub fn new(layout: &'a RowLayout, row_count: usize) -> Option<Self> {
        let count_u32 = u32::try_from(row_count).ok()?;
        let rows_off =
            align8(SLAB_HEADER_BYTES.checked_add(row_count.checked_mul(SLAB_DIR_ENTRY_BYTES)?)?);
        let pool_off = align8(rows_off.checked_add(row_count.checked_mul(layout.stride)?)?);
        if pool_off > MAX_BYTES {
            return None;
        }
        Some(Self {
            layout,
            row_count: count_u32,
            rows_off,
            pool_off,
            words: vec![0u64; pool_off >> 3],
            pool: Vec::new(),
            ascii_only: true,
        })
    }

    #[inline]
    pub fn begin_row(&mut self, r: usize) {
        self.words[(SLAB_HEADER_BYTES + r * SLAB_DIR_ENTRY_BYTES + 8) >> 3] = 1;
    }

    #[inline]
    pub fn write_null(&mut self, r: usize, col_idx: usize) {
        self.words[(self.rows_off + r * self.layout.stride) >> 3] |= 1u64 << col_idx;
    }

    #[inline]
    pub fn write_f64(&mut self, r: usize, col_off: usize, value: f64) -> bool {
        if !value.is_finite() {
            return false;
        }
        self.words[(self.rows_off + r * self.layout.stride + col_off) >> 3] = value.to_bits();
        true
    }

    #[inline]
    pub fn write_bool(&mut self, r: usize, col_off: usize, value: bool) {
        put32(
            &mut self.words,
            self.rows_off + r * self.layout.stride + col_off,
            u32::from(value),
        );
    }

    #[inline]
    pub fn write_str_bytes(&mut self, r: usize, col_off: usize, bytes: &[u8]) -> bool {
        let start = self.pool.len();
        let Some(next_pool) = start.checked_add(bytes.len()) else {
            return false;
        };
        let Some(end) = self.pool_off.checked_add(next_pool) else {
            return false;
        };
        if align8(end) > MAX_BYTES {
            return false;
        }
        self.ascii_only &= bytes.is_ascii();
        let at = self.rows_off + r * self.layout.stride + col_off;
        put32(&mut self.words, at, start as u32);
        put32(&mut self.words, at + 4, bytes.len() as u32);
        self.pool.extend_from_slice(bytes);
        true
    }

    pub fn finish(mut self) -> (Arc<[u64]>, usize) {
        let pool_len = self.pool.len();
        let total = align8(self.pool_off + pool_len);
        let flags = if self.ascii_only { FLAG_ASCII_ONLY } else { 0 }
            | if self.layout.has_null_mask {
                FLAG_HAS_NULL_MASK
            } else {
                0
            };
        let pair = |lo: u32, hi: u32| u64::from(lo) | (u64::from(hi) << 32);
        self.words[..8].copy_from_slice(&[
            pair(SLAB_MAGIC, SLAB_VERSION),
            self.layout.schema_id,
            1,
            pair(self.row_count, self.layout.stride as u32),
            pair(flags, SLAB_HEADER_BYTES as u32),
            pair(self.rows_off as u32, self.pool_off as u32),
            pair(pool_len as u32, 0),
            total as u64,
        ]);
        if !self.pool.is_empty() {
            self.words.resize(total >> 3, 0);
            put_bytes(&mut self.words, self.pool_off, &self.pool);
        }
        (Arc::from(self.words.into_boxed_slice()), total)
    }
}

/// Encodes rows directly into an 8-byte-aligned `Arc<[u64]>` IBSL v1 buffer.
pub fn encode_words<'a>(
    layout: &RowLayout,
    row_count: usize,
    mut cell_at: impl FnMut(usize, usize) -> Option<Cell<'a>>,
) -> Option<(Arc<[u64]>, usize)> {
    let mut writer = SlabWriter::new(layout, row_count)?;
    for r in 0..row_count {
        writer.begin_row(r);
        for (c, col) in layout.cols.iter().enumerate() {
            let cell = cell_at(r, c)?;
            if matches!(cell, Cell::Null) {
                if !col.nullable {
                    return None;
                }
                writer.write_null(r, c);
                continue;
            }
            match (col.kind, cell) {
                (ColKind::F64, Cell::F64(n)) => {
                    if !writer.write_f64(r, col.offset, n) {
                        return None;
                    }
                }
                (ColKind::Bool, Cell::Bool(b)) => writer.write_bool(r, col.offset, b),
                (ColKind::Str, Cell::Str(s)) => {
                    if !writer.write_str_bytes(r, col.offset, s.as_bytes()) {
                        return None;
                    }
                }
                _ => return None,
            }
        }
    }
    Some(writer.finish())
}

#[inline]
fn put32(words: &mut [u64], off: usize, v: u32) {
    words[off >> 3] |= u64::from(v) << ((off & 7) * 8);
}

#[cfg(feature = "plan")]
pub fn flat_record_layout(
    plan: &exact_plan::Plan,
    elem_ty: exact_plan::TypesId,
) -> Option<RowLayout> {
    let elem = plan.types.get(elem_ty.0 as usize)?;
    let count = elem.fields.len as usize;
    if elem.kind != exact_plan::TypeKind::Record || count == 0 || count > MAX_FIELDS {
        return None;
    }
    // Tagged enums lower to a record whose first field is `"$"` (variant discriminant).
    if elem
        .fields
        .iter()
        .next()
        .is_some_and(|fid| plan.str(plan.field(fid).name) == "$")
    {
        return None;
    }
    let cols: Vec<_> = elem
        .fields
        .iter()
        .map(|fid| {
            let field = plan.field(fid);
            let (kind, nullable) = scalar_of(plan, field.ty)?;
            Some((plan.str(field.name), kind, nullable))
        })
        .collect::<Option<_>>()?;
    RowLayout::new(&cols)
}

#[cfg(feature = "plan")]
pub fn flat_list_layout(plan: &exact_plan::Plan, ty: exact_plan::TypesId) -> Option<RowLayout> {
    let list = plan.types.get(ty.0 as usize)?;
    (list.kind == exact_plan::TypeKind::List)
        .then(|| flat_record_layout(plan, list.elem?))
        .flatten()
}

#[cfg(feature = "plan")]
fn scalar_of(plan: &exact_plan::Plan, ty: exact_plan::TypesId) -> Option<(ColKind, bool)> {
    let row = plan.types.get(ty.0 as usize)?;
    match row.kind {
        exact_plan::TypeKind::Number => Some((ColKind::F64, false)),
        exact_plan::TypeKind::Bool => Some((ColKind::Bool, false)),
        exact_plan::TypeKind::String => Some((ColKind::Str, false)),
        exact_plan::TypeKind::Option => {
            let (kind, nested) = scalar_of(plan, row.elem?)?;
            (!nested).then_some((kind, true))
        }
        exact_plan::TypeKind::Unit | exact_plan::TypeKind::List | exact_plan::TypeKind::Record => {
            None
        }
    }
}

fn put_bytes(words: &mut [u64], mut off: usize, mut src: &[u8]) {
    while !src.is_empty() && (off & 7) != 0 {
        words[off >> 3] |= u64::from(src[0]) << ((off & 7) * 8);
        off += 1;
        src = &src[1..];
    }
    let mut chunks = src.chunks_exact(8);
    for chunk in &mut chunks {
        words[off >> 3] = u64::from_le_bytes(chunk.try_into().unwrap());
        off += 8;
    }
    for &b in chunks.remainder() {
        words[off >> 3] |= u64::from(b) << ((off & 7) * 8);
        off += 1;
    }
}

#[inline]
pub fn get32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

#[inline]
pub fn get64(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap())
}

#[inline]
pub fn word_byte(words: &[u64], off: usize) -> u8 {
    ((words[off >> 3] >> ((off & 7) * 8)) & 0xff) as u8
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
pub fn read_str_range(row: &[u8], offset: usize) -> Option<(usize, usize)> {
    let start = get32(row, offset) as usize;
    Some((start, start.checked_add(get32(row, offset + 4) as usize)?))
}

/// Fixed IBSL v1 byte image for `Order { price: f64, active: bool, name: string }` with rows
/// `[(12.5, true, "hi"), (4.0, false, "ok")]` (`slab_id = 1`, `row_rev = 1`, ASCII UTF-8).
#[cfg(any(test, feature = "test-golden"))]
#[doc(hidden)]
pub const GOLDEN_ORDER_SCHEMA_ID: u64 = 0xc36e_b1ec_cdd9_b409;

#[cfg(any(test, feature = "test-golden"))]
#[doc(hidden)]
pub const GOLDEN_ORDER_BYTES: [u8; 168] = [
    0x49, 0x42, 0x53, 0x4c, 0x01, 0x00, 0x00, 0x00, 0x09, 0xb4, 0xd9, 0xcd, 0xec, 0xb1, 0x6e, 0xc3,
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x18, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x00, 0x70, 0x00, 0x00, 0x00, 0xa0, 0x00, 0x00, 0x00,
    0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xa8, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x29, 0x40, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x40,
    0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    b'h', b'i', b'o', b'k', 0x00, 0x00, 0x00, 0x00,
];

#[cfg(test)]
mod tests {
    use super::*;

    fn order_layout() -> RowLayout {
        RowLayout::new(&[
            ("price", ColKind::F64, false),
            ("active", ColKind::Bool, false),
            ("name", ColKind::Str, false),
        ])
        .unwrap()
    }

    fn words_to_bytes(words: &[u64], len: usize) -> Vec<u8> {
        (0..len).map(|i| word_byte(words, i)).collect()
    }

    #[test]
    fn golden_order_table_matches_fixed_bytes_and_validates() {
        let layout = order_layout();
        let rows = [(12.5, true, "hi"), (4.0, false, "ok")];
        let (words, len) = encode_words(&layout, rows.len(), |r, c| match c {
            0 => Some(Cell::F64(rows[r].0)),
            1 => Some(Cell::Bool(rows[r].1)),
            2 => Some(Cell::Str(rows[r].2)),
            _ => None,
        })
        .unwrap();
        let bytes = words_to_bytes(&words, len);
        assert_eq!(bytes.as_slice(), &GOLDEN_ORDER_BYTES);
        let hdr = Header::open(
            &bytes,
            layout.schema_id,
            layout.stride,
            layout.has_null_mask,
        )
        .unwrap();
        assert_eq!(hdr.row_count, 2);
        let row0 = &bytes[hdr.rows_offset..hdr.rows_offset + layout.stride];
        assert_eq!(read_f64(row0, 0), 12.5);
        assert!(read_bool(row0, 8));
        let (s, e) = read_str_range(row0, 12).unwrap();
        assert_eq!(&bytes[hdr.pool_offset + s..hdr.pool_offset + e], b"hi");
    }

    #[test]
    fn header_open_rejects_every_damaged_header_and_high_total_bits() {
        let layout = order_layout();
        let base = GOLDEN_ORDER_BYTES.to_vec();
        let cases: &[(&str, fn(&mut Vec<u8>))] = &[
            ("magic", |b| b[0] = b'X'),
            ("version", |b| b[4] = 2),
            ("schema", |b| b[8] ^= 1),
            ("stride", |b| b[28] = 32),
            ("utf16_flag", |b| b[32] |= FLAG_STR_OFFS_UTF16 as u8),
            ("null_mask_flag", |b| b[32] |= FLAG_HAS_NULL_MASK as u8),
            ("unknown_flag", |b| b[32] |= 0x80),
            ("truncated", |b| b.truncate(100)),
            ("bad_total", |b| b[56] = 160),
            ("high_total_bits", |b| b[60] = 1),
            ("bad_rows_off", |b| b[40] = 120),
            ("bad_pool_off", |b| b[44] = 168),
        ];
        for (name, corrupt) in cases {
            let mut damaged = base.clone();
            corrupt(&mut damaged);
            assert!(
                Header::open(
                    &damaged,
                    layout.schema_id,
                    layout.stride,
                    layout.has_null_mask
                )
                .is_err(),
                "{name}"
            );
        }
        // Encoder refuses non-finite numbers and writes UTF-8 flag accurately.
        assert!(encode_words(&layout, 1, |_, c| match c {
            0 => Some(Cell::F64(f64::NAN)),
            1 => Some(Cell::Bool(true)),
            2 => Some(Cell::Str("x")),
            _ => None,
        })
        .is_none());
        let (words, len) = encode_words(&layout, 1, |_, c| match c {
            0 => Some(Cell::F64(1.0)),
            1 => Some(Cell::Bool(true)),
            2 => Some(Cell::Str("é")),
            _ => None,
        })
        .unwrap();
        let non_ascii = words_to_bytes(&words, len);
        let hdr = Header::open(
            &non_ascii,
            layout.schema_id,
            layout.stride,
            layout.has_null_mask,
        )
        .unwrap();
        assert_eq!(hdr.flags & FLAG_ASCII_ONLY, 0);
    }
}

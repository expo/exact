//! Encodes Contract flat-record list call arguments directly into 8-byte-aligned IBSL v1 tables
//! (`Arc<[u64]>`) on the engine thread so `Call<C>` stays `Send + Sync` and rows cross memory once
//! into `EXACT_CALL` views (LLP 1279 D4).

use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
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

#[derive(Clone, Debug, PartialEq, Eq)]
struct ColSpec {
    kind: ColKind,
    nullable: bool,
    offset: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RowLayout {
    schema_id: u64,
    has_null_mask: bool,
    stride: usize,
    cols: Vec<ColSpec>,
}

/// One pre-encoded argument for a source that accepts at least one flat-record list.
#[derive(Clone, Debug, PartialEq, Eq)]
enum EncodedArg {
    /// Plan-Value bytes for a single non-table argument.
    Value(Vec<u8>),
    /// One 8-byte-aligned IBSL v1 table (`words` holds `byte_len` bytes).
    Table {
        words: Arc<[u64]>,
        byte_len: usize,
        layout: RowLayout,
    },
}

/// `Send + Sync` pre-encoded call arguments kept on `Call` only under `--cfg exact_app_library`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawCallArgs {
    args: Vec<EncodedArg>,
}

impl RawCallArgs {
    /// Splits into Plan-Value scalar `args` bytes (`Value::List` of non-table arguments) and
    /// zero-copy `(Arc<[u64]>, byte_len)` IBSL v1 table buffers for `app.rs` `EXACT_CALL` views.
    pub fn into_library_parts(self) -> (Vec<u8>, Vec<(Arc<[u64]>, usize)>) {
        let mut scalar_count = 0u32;
        let mut scalar_bytes = 0usize;
        let mut table_count = 0usize;
        for arg in &self.args {
            match arg {
                EncodedArg::Value(b) => {
                    scalar_count += 1;
                    scalar_bytes += b.len();
                }
                EncodedArg::Table { .. } => table_count += 1,
            }
        }
        let mut args_out = Vec::with_capacity(5 + scalar_bytes);
        args_out.push(6); // Plan Value::List tag
        args_out.extend_from_slice(&scalar_count.to_le_bytes());
        let mut tables = Vec::with_capacity(table_count);
        for arg in self.args {
            match arg {
                EncodedArg::Value(b) => args_out.extend_from_slice(&b),
                EncodedArg::Table {
                    words, byte_len, ..
                } => tables.push((words, byte_len)),
            }
        }
        (args_out, tables)
    }

    /// Reassembles all arguments as one Plan-Value list for a source answered by `app.ts`.
    pub fn into_plan_list_bytes(self) -> Vec<u8> {
        let mut out = Vec::new();
        out.push(6); // Plan Value::List tag
        out.extend_from_slice(&(self.args.len() as u32).to_le_bytes());
        for arg in self.args {
            match arg {
                EncodedArg::Value(b) => out.extend_from_slice(&b),
                EncodedArg::Table {
                    words,
                    byte_len,
                    layout,
                } => write_ibsl_as_plan_list(&words, byte_len, &layout, &mut out),
            }
        }
        out
    }
}

/// Encodes `values` for `source` when at least one parameter is a flat-record list; returns `None`
/// for scalar-only sources so they stay on the ordinary path.
pub fn encode_call_args(plan: &Plan, source: &str, values: &[Value]) -> Option<RawCallArgs> {
    let row = plan
        .sources
        .iter()
        .find(|row| plan.str(row.name) == source)?;
    let start = row.params.start as usize;
    let end = start.checked_add(row.params.len as usize)?;
    let params = plan.source_params.get(start..end)?;
    if params.len() != values.len() {
        return None;
    }
    let layouts: Vec<Option<RowLayout>> = params
        .iter()
        .map(|p| flat_list_layout(plan, p.ty))
        .collect();
    if !layouts.iter().any(Option::is_some) {
        return None;
    }
    let mut encoded = Vec::with_capacity(values.len());
    for (val, layout) in values.iter().zip(layouts) {
        match (val, layout) {
            (Value::List(items), Some(layout)) => {
                let (words, byte_len) = encode_flat_list(&layout, items.as_slice())?;
                encoded.push(EncodedArg::Table {
                    words,
                    byte_len,
                    layout,
                });
            }
            (_, None) => encoded.push(EncodedArg::Value(val.to_bytes())),
            _ => return None,
        }
    }
    Some(RawCallArgs { args: encoded })
}

fn flat_list_layout(plan: &Plan, ty: TypesId) -> Option<RowLayout> {
    let list = plan.types.get(ty.0 as usize)?;
    if list.kind != TypeKind::List {
        return None;
    }
    let elem = plan.types.get(list.elem?.0 as usize)?;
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
        cols.push(ColSpec {
            kind,
            nullable,
            offset,
        });
    }
    let stride = (cursor + 7) & !7;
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
        TypeKind::List | TypeKind::Record => None,
    }
}

struct WordBuf {
    words: Vec<u64>,
}

impl WordBuf {
    fn new(byte_len: usize) -> Self {
        Self {
            words: vec![0u64; byte_len.div_ceil(8)],
        }
    }

    #[inline]
    fn put_u64(&mut self, off: usize, v: u64) {
        debug_assert_eq!(off & 7, 0);
        self.words[off >> 3] = v;
    }

    #[inline]
    fn put_u32(&mut self, off: usize, v: u32) {
        debug_assert_eq!(off & 3, 0);
        let shift = (off & 7) * 8;
        self.words[off >> 3] |= u64::from(v) << shift;
    }

    fn put_bytes(&mut self, mut off: usize, mut src: &[u8]) {
        while !src.is_empty() && (off & 7) != 0 {
            self.words[off >> 3] |= u64::from(src[0]) << ((off & 7) * 8);
            off += 1;
            src = &src[1..];
        }
        let mut chunks = src.chunks_exact(8);
        for chunk in &mut chunks {
            self.words[off >> 3] = u64::from_le_bytes(chunk.try_into().unwrap());
            off += 8;
        }
        for &b in chunks.remainder() {
            self.words[off >> 3] |= u64::from(b) << ((off & 7) * 8);
            off += 1;
        }
    }

    fn finish(self) -> Arc<[u64]> {
        Arc::from(self.words.into_boxed_slice())
    }
}

fn encode_flat_list(layout: &RowLayout, rows: &[Value]) -> Option<(Arc<[u64]>, usize)> {
    let row_count = u32::try_from(rows.len()).ok()?;
    let mut pool_len = 0usize;
    let mut pool_utf16 = 0u32;
    let mut ascii_only = true;
    for row in rows {
        let Value::Record(fields) = row else {
            return None;
        };
        if fields.len() != layout.cols.len() {
            return None;
        }
        for (col, val) in layout.cols.iter().zip(fields.as_slice()) {
            if col.kind != ColKind::String {
                continue;
            }
            let inner = unwrap_opt(val, col.nullable)?;
            if let Some(v) = inner {
                let text = v.as_str()?;
                pool_len = pool_len.checked_add(text.len())?;
                if !text.is_ascii() {
                    ascii_only = false;
                }
                let u16_len = if text.is_ascii() {
                    text.len()
                } else {
                    text.encode_utf16().count()
                };
                pool_utf16 = pool_utf16.checked_add(u32::try_from(u16_len).ok()?)?;
            }
        }
    }

    let dir_off = SLAB_HEADER_BYTES;
    let dir_bytes = rows.len().checked_mul(SLAB_DIR_ENTRY_BYTES)?;
    let rows_off = align8(dir_off.checked_add(dir_bytes)?);
    let rows_bytes = rows.len().checked_mul(layout.stride)?;
    let pool_off = align8(rows_off.checked_add(rows_bytes)?);
    let total = align8(pool_off.checked_add(pool_len)?);
    if total > (16 << 20) {
        return None;
    }

    let mut flags = 0u32;
    if ascii_only {
        flags |= FLAG_ASCII_ONLY;
    }
    if layout.has_null_mask {
        flags |= FLAG_HAS_NULL_MASK;
    }

    let mut out = WordBuf::new(total);
    out.put_u32(0, SLAB_MAGIC);
    out.put_u32(4, SLAB_VERSION);
    out.put_u64(8, layout.schema_id);
    out.put_u64(16, 1);
    out.put_u32(24, row_count);
    out.put_u32(28, layout.stride as u32);
    out.put_u32(32, flags);
    out.put_u32(36, dir_off as u32);
    out.put_u32(40, rows_off as u32);
    out.put_u32(44, pool_off as u32);
    out.put_u32(48, pool_len as u32);
    out.put_u32(52, pool_utf16);
    out.put_u64(56, total as u64);

    let mut pool_cursor = 0usize;
    for (r_idx, row) in rows.iter().enumerate() {
        let dir_at = dir_off + r_idx * SLAB_DIR_ENTRY_BYTES;
        out.put_u64(dir_at + 8, 1); // row_rev = 1
        let Value::Record(fields) = row else {
            return None;
        };
        let row_at = rows_off + r_idx * layout.stride;
        let mut null_mask = 0u64;
        for (c_idx, (col, val)) in layout.cols.iter().zip(fields.as_slice()).enumerate() {
            let Some(v) = unwrap_opt(val, col.nullable)? else {
                null_mask |= 1u64 << c_idx;
                continue;
            };
            let at = row_at + col.offset;
            match col.kind {
                ColKind::Number => {
                    let Value::Number(n) = v else { return None };
                    out.put_u64(at, n.to_bits());
                }
                ColKind::Bool => {
                    let Value::Bool(b) = v else { return None };
                    out.put_u32(at, u32::from(*b));
                }
                ColKind::String => {
                    let text = v.as_str()?;
                    let bytes = text.as_bytes();
                    out.put_u32(at, pool_cursor as u32);
                    out.put_u32(at + 4, bytes.len() as u32);
                    out.put_bytes(pool_off + pool_cursor, bytes);
                    pool_cursor += bytes.len();
                }
                ColKind::Unit => {
                    if !matches!(v, Value::Unit) {
                        return None;
                    }
                }
            }
        }
        if layout.has_null_mask {
            out.put_u64(row_at, null_mask);
        }
    }

    Some((out.finish(), total))
}

fn unwrap_opt(val: &Value, nullable: bool) -> Option<Option<&Value>> {
    if !nullable {
        return Some(Some(val));
    }
    match val {
        Value::Option(None) => Some(None),
        Value::Option(Some(inner)) => Some(Some(inner)),
        other => Some(Some(other)),
    }
}

#[inline]
fn align8(n: usize) -> usize {
    (n + 7) & !7
}

#[inline]
fn read_byte(words: &[u64], off: usize) -> u8 {
    ((words[off >> 3] >> ((off & 7) * 8)) & 0xff) as u8
}

#[inline]
fn read_u32(words: &[u64], off: usize) -> u32 {
    ((words[off >> 3] >> ((off & 7) * 8)) & 0xffff_ffff) as u32
}

#[inline]
fn read_u64(words: &[u64], off: usize) -> u64 {
    words[off >> 3]
}

fn write_ibsl_as_plan_list(words: &[u64], byte_len: usize, layout: &RowLayout, out: &mut Vec<u8>) {
    if byte_len < SLAB_HEADER_BYTES {
        out.push(6);
        out.extend_from_slice(&0u32.to_le_bytes());
        return;
    }
    let row_count = read_u32(words, 24) as usize;
    let rows_off = read_u32(words, 40) as usize;
    let pool_off = read_u32(words, 44) as usize;
    out.push(6); // Value::List
    out.extend_from_slice(&(row_count as u32).to_le_bytes());
    for r in 0..row_count {
        let row_at = rows_off + r * layout.stride;
        let null_mask = if layout.has_null_mask {
            read_u64(words, row_at)
        } else {
            0
        };
        out.push(7); // Value::Record
        out.extend_from_slice(&(layout.cols.len() as u32).to_le_bytes());
        for (c_idx, col) in layout.cols.iter().enumerate() {
            if col.nullable {
                if (null_mask & (1u64 << c_idx)) != 0 {
                    out.push(4); // Option::None
                    continue;
                }
                out.push(5); // Option::Some
            }
            let at = row_at + col.offset;
            match col.kind {
                ColKind::Number => {
                    out.push(0);
                    out.extend_from_slice(&read_u64(words, at).to_le_bytes());
                }
                ColKind::Bool => {
                    out.push(1);
                    out.push(u8::from(read_u32(words, at) != 0));
                }
                ColKind::String => {
                    let s_off = read_u32(words, at) as usize;
                    let s_len = read_u32(words, at + 4) as usize;
                    out.push(2);
                    out.extend_from_slice(&(s_len as u32).to_le_bytes());
                    let start = pool_off + s_off;
                    for i in 0..s_len {
                        out.push(read_byte(words, start + i));
                    }
                }
                ColKind::Unit => out.push(3),
            }
        }
    }
}

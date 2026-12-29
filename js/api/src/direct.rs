//! Shared direct-function signatures, table schemas, SHA-256 type digests, and the `XD01`
//! bytecode trailer section (LLP 1279 D1, D4; P11).

use sha2::{Digest, Sha256};
use std::fmt::Write as _;

/// Maximum number of parameters a direct function may accept.
pub const MAX_DIRECT_PARAMS: usize = 16;
/// Maximum number of fields in a flat table row or return record (LLP 1279 D4).
pub const MAX_FIELDS: usize = 64;

/// A column's scalar type in an IBSL v1 shared table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TableScalar {
    Number = 1,
    Bool = 4,
    String = 5,
    Unit = 6,
}

impl TableScalar {
    pub fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Number),
            4 => Some(Self::Bool),
            5 => Some(Self::String),
            6 => Some(Self::Unit),
            _ => None,
        }
    }

    pub fn dimensions(self) -> (usize, usize) {
        match self {
            Self::Number => (8, 8),
            Self::Bool => (4, 4),
            Self::String => (4, 8),
            Self::Unit => (1, 0),
        }
    }

    pub fn canonical_name(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Bool => "bool",
            Self::String => "string",
            Self::Unit => "unit",
        }
    }
}

/// One positional column of a flat Contract record table.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TableColumn {
    pub name: String,
    pub kind: TableScalar,
    pub nullable: bool,
}

/// A flat Contract record schema shared across TypeScript, Ibex, and compiled app code.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TableSchema {
    pub name: String,
    pub columns: Vec<TableColumn>,
}

impl TableSchema {
    /// FNV-1a 64-bit schema hash matching `exact_js_value::slab::SlabLayout::schema_id`.
    pub fn schema_id(&self) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut feed = |bytes: &[u8]| {
            for &byte in bytes {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
            }
        };
        feed(&(self.columns.len() as u32).to_le_bytes());
        for col in &self.columns {
            feed(&[col.kind as u8, u8::from(col.nullable)]);
            feed(&(col.name.len() as u32).to_le_bytes());
            feed(col.name.as_bytes());
        }
        hash
    }

    pub fn has_null_mask(&self) -> bool {
        self.columns.iter().any(|c| c.nullable)
    }

    /// `(row_stride, byte_offsets)` matching `exact_js_value::slab::SlabLayout` and
    /// `ibex_seam::TypedSlabSchema`.
    pub fn layout(&self) -> (usize, Vec<usize>) {
        let mut cursor = if self.has_null_mask() { 8 } else { 0 };
        let mut offsets = Vec::with_capacity(self.columns.len());
        for col in &self.columns {
            let (align, bytes) = col.kind.dimensions();
            cursor = (cursor + (align - 1)) & !(align - 1);
            offsets.push(if bytes == 0 { 0 } else { cursor });
            cursor += bytes;
        }
        let stride = ((cursor + 7) & !7).max(8);
        (stride, offsets)
    }

    pub fn write_canonical(&self, out: &mut String) {
        out.push_str("table{");
        for (i, col) in self.columns.iter().enumerate() {
            if i != 0 {
                out.push(',');
            }
            out.push_str(&col.name);
            out.push(':');
            out.push_str(col.kind.canonical_name());
            if col.nullable {
                out.push('?');
            }
        }
        out.push('}');
    }
}

/// Scalar type permitted inside a direct function's flat return record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ReturnScalar {
    Number = 1,
    Bool = 2,
}

impl ReturnScalar {
    pub fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Number),
            2 => Some(Self::Bool),
            _ => None,
        }
    }

    /// `(align, size)` in `#[repr(C)]`.
    pub fn c_dimensions(self) -> (usize, usize) {
        match self {
            Self::Number => (8, 8),
            Self::Bool => (1, 1),
        }
    }

    pub fn canonical_name(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Bool => "bool",
        }
    }
}

/// One field of a flat return record.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ReturnField {
    pub name: String,
    pub kind: ReturnScalar,
}

/// One parameter of a direct function.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum DirectParam {
    Table(TableSchema),
    Number,
    Bool,
    String,
}

impl DirectParam {
    pub fn write_canonical(&self, out: &mut String) {
        match self {
            Self::Table(schema) => schema.write_canonical(out),
            Self::Number => out.push_str("number"),
            Self::Bool => out.push_str("bool"),
            Self::String => out.push_str("string"),
        }
    }
}

/// Return value of a direct function: a number, a boolean, or a flat record of numbers and booleans.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum DirectReturn {
    Number,
    Bool,
    Record {
        name: String,
        fields: Vec<ReturnField>,
    },
}

/// C struct layout for a direct function's return buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReturnLayout {
    pub size: usize,
    pub align: usize,
    pub field_offsets: Vec<usize>,
}

impl DirectReturn {
    /// Layout matching `#[repr(C)]` for `f64`, `bool`, or a struct of `f64` and `bool` fields.
    pub fn c_layout(&self) -> ReturnLayout {
        match self {
            Self::Number => ReturnLayout {
                size: 8,
                align: 8,
                field_offsets: Vec::new(),
            },
            Self::Bool => ReturnLayout {
                size: 1,
                align: 1,
                field_offsets: Vec::new(),
            },
            Self::Record { fields, .. } => {
                let mut offset = 0usize;
                let mut max_align = 1usize;
                let mut field_offsets = Vec::with_capacity(fields.len());
                for field in fields {
                    let (align, size) = field.kind.c_dimensions();
                    max_align = max_align.max(align);
                    offset = (offset + (align - 1)) & !(align - 1);
                    field_offsets.push(offset);
                    offset += size;
                }
                let size = (offset + (max_align - 1)) & !(max_align - 1);
                ReturnLayout {
                    size,
                    align: max_align,
                    field_offsets,
                }
            }
        }
    }

    pub fn write_canonical(&self, out: &mut String) {
        match self {
            Self::Number => out.push_str("number"),
            Self::Bool => out.push_str("bool"),
            Self::Record { fields, .. } => {
                out.push('{');
                for (i, field) in fields.iter().enumerate() {
                    if i != 0 {
                        out.push(',');
                    }
                    out.push_str(&field.name);
                    out.push(':');
                    out.push_str(field.kind.canonical_name());
                }
                out.push('}');
            }
        }
    }
}

/// Complete typed description of one direct function exported by compiled app code.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DirectFunction {
    pub name: String,
    pub params: Vec<DirectParam>,
    pub ret: DirectReturn,
}

impl DirectFunction {
    /// Canonical type string listing every parameter and return type with field names in order.
    pub fn canonical_signature(&self) -> String {
        let mut out = String::from("(");
        for (i, param) in self.params.iter().enumerate() {
            if i != 0 {
                out.push(',');
            }
            param.write_canonical(&mut out);
        }
        out.push_str(")->");
        self.ret.write_canonical(&mut out);
        out
    }

    /// Lowercase SHA-256 hex digest of [`Self::canonical_signature`] (LLP 1279 D1).
    pub fn digest(&self) -> String {
        let hash = Sha256::digest(self.canonical_signature().as_bytes());
        let mut hex = String::with_capacity(64);
        for byte in hash {
            let _ = write!(hex, "{byte:02x}");
        }
        hex
    }
}

/// Direct-function and shared-table metadata carried in an `.ibc` `XD01` trailer section.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DirectTrailer {
    pub tables: Vec<TableSchema>,
    pub functions: Vec<DirectFunction>,
}

impl DirectTrailer {
    pub fn is_empty(&self) -> bool {
        self.tables.is_empty() && self.functions.is_empty()
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        put_u32(&mut out, self.tables.len() as u32);
        for table in &self.tables {
            encode_table(&mut out, table);
        }
        put_u32(&mut out, self.functions.len() as u32);
        for func in &self.functions {
            put_str(&mut out, &func.name);
            put_u32(&mut out, func.params.len() as u32);
            for param in &func.params {
                match param {
                    DirectParam::Table(schema) => {
                        out.push(1);
                        encode_table(&mut out, schema);
                    }
                    DirectParam::Number => out.push(2),
                    DirectParam::Bool => out.push(3),
                    DirectParam::String => out.push(4),
                }
            }
            match &func.ret {
                DirectReturn::Number => out.push(1),
                DirectReturn::Bool => out.push(2),
                DirectReturn::Record { name, fields } => {
                    out.push(3);
                    put_str(&mut out, name);
                    put_u32(&mut out, fields.len() as u32);
                    for field in fields {
                        put_str(&mut out, &field.name);
                        out.push(field.kind as u8);
                    }
                }
            }
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader(bytes);
        let table_count = r.u32()? as usize;
        if table_count > 1024 {
            return None;
        }
        let mut tables = Vec::with_capacity(table_count);
        for _ in 0..table_count {
            tables.push(r.table()?);
        }
        let func_count = r.u32()? as usize;
        if func_count > 1024 {
            return None;
        }
        let mut functions = Vec::with_capacity(func_count);
        for _ in 0..func_count {
            let name = r.string()?;
            let param_count = r.u32()? as usize;
            if param_count > MAX_DIRECT_PARAMS {
                return None;
            }
            let mut params = Vec::with_capacity(param_count);
            for _ in 0..param_count {
                let param = match r.u8()? {
                    1 => DirectParam::Table(r.table()?),
                    2 => DirectParam::Number,
                    3 => DirectParam::Bool,
                    4 => DirectParam::String,
                    _ => return None,
                };
                params.push(param);
            }
            let ret = match r.u8()? {
                1 => DirectReturn::Number,
                2 => DirectReturn::Bool,
                3 => {
                    let rec_name = r.string()?;
                    let field_count = r.u32()? as usize;
                    if field_count > MAX_FIELDS {
                        return None;
                    }
                    let mut fields = Vec::with_capacity(field_count);
                    for _ in 0..field_count {
                        let field_name = r.string()?;
                        let kind = ReturnScalar::from_tag(r.u8()?)?;
                        fields.push(ReturnField {
                            name: field_name,
                            kind,
                        });
                    }
                    DirectReturn::Record {
                        name: rec_name,
                        fields,
                    }
                }
                _ => return None,
            };
            functions.push(DirectFunction { name, params, ret });
        }
        if !r.0.is_empty() {
            return None;
        }
        Some(Self { tables, functions })
    }
}

/// Refuses any direct function required by `app.ts` that `app.rs` does not offer or offers with
/// a different type digest, with one sentence (LLP 1279 D1).
pub fn check_direct_exports(
    required: &[(String, String)],
    offered: &[(String, String)],
) -> Result<(), String> {
    for (name, digest) in required {
        match offered.iter().find(|(have, _)| have == name) {
            None => {
                return Err(format!(
                    "app.ts imports direct function `{name}`, which app.rs does not offer."
                ));
            }
            Some((_, have_digest)) if have_digest != digest => {
                return Err(format!(
                    "app.ts imports direct function `{name}` with other types than app.rs offers."
                ));
            }
            Some(_) => {}
        }
    }
    Ok(())
}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    put_u32(out, s.len() as u32);
    out.extend_from_slice(s.as_bytes());
}

fn encode_table(out: &mut Vec<u8>, table: &TableSchema) {
    put_str(out, &table.name);
    put_u32(out, table.columns.len() as u32);
    for col in &table.columns {
        put_str(out, &col.name);
        out.push(col.kind as u8);
        out.push(u8::from(col.nullable));
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn u8(&mut self) -> Option<u8> {
        let (&first, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(first)
    }

    fn u32(&mut self) -> Option<u32> {
        let (chunk, rest) = self.0.split_first_chunk::<4>()?;
        self.0 = rest;
        Some(u32::from_le_bytes(*chunk))
    }

    fn string(&mut self) -> Option<String> {
        let len = self.u32()? as usize;
        if len > self.0.len() {
            return None;
        }
        let (bytes, rest) = self.0.split_at(len);
        self.0 = rest;
        core::str::from_utf8(bytes).ok().map(str::to_owned)
    }

    fn table(&mut self) -> Option<TableSchema> {
        let name = self.string()?;
        let col_count = self.u32()? as usize;
        if col_count > MAX_FIELDS {
            return None;
        }
        let mut columns = Vec::with_capacity(col_count);
        for _ in 0..col_count {
            let col_name = self.string()?;
            let kind = TableScalar::from_tag(self.u8()?)?;
            let nullable = match self.u8()? {
                0 => false,
                1 => true,
                _ => return None,
            };
            columns.push(TableColumn {
                name: col_name,
                kind,
                nullable,
            });
        }
        Some(TableSchema { name, columns })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_js_value::slab::{ColumnKind, SlabLayout};

    fn order_schema() -> TableSchema {
        TableSchema {
            name: "Order".into(),
            columns: vec![
                TableColumn {
                    name: "price".into(),
                    kind: TableScalar::Number,
                    nullable: false,
                },
                TableColumn {
                    name: "quantity".into(),
                    kind: TableScalar::Number,
                    nullable: false,
                },
                TableColumn {
                    name: "active".into(),
                    kind: TableScalar::Bool,
                    nullable: false,
                },
                TableColumn {
                    name: "name".into(),
                    kind: TableScalar::String,
                    nullable: false,
                },
            ],
        }
    }

    #[test]
    fn table_schema_matches_exact_js_value_slab_layout_and_hash() {
        let schema = order_schema();
        let slab_layout = SlabLayout::from_fields(
            None,
            vec![
                ("price".into(), ColumnKind::F64, false),
                ("quantity".into(), ColumnKind::F64, false),
                ("active".into(), ColumnKind::Bool, false),
                ("name".into(), ColumnKind::String, false),
            ],
        )
        .unwrap();
        assert_eq!(schema.schema_id(), slab_layout.schema_id());
        let (stride, offsets) = schema.layout();
        assert_eq!(stride, slab_layout.row_stride());
        let expected_offsets: Vec<_> = slab_layout
            .columns()
            .iter()
            .map(|c| c.byte_offset)
            .collect();
        assert_eq!(offsets, expected_offsets);
    }

    #[test]
    fn return_record_c_layout_matches_repr_c_alignment() {
        let ret = DirectReturn::Record {
            name: "Mix".into(),
            fields: vec![
                ReturnField {
                    name: "ok".into(),
                    kind: ReturnScalar::Bool,
                },
                ReturnField {
                    name: "total".into(),
                    kind: ReturnScalar::Number,
                },
                ReturnField {
                    name: "flag".into(),
                    kind: ReturnScalar::Bool,
                },
            ],
        };
        let layout = ret.c_layout();
        assert_eq!(layout.align, 8);
        assert_eq!(layout.field_offsets, vec![0, 8, 16]);
        assert_eq!(layout.size, 24);
    }

    #[test]
    fn digest_changes_when_field_names_order_or_types_change() {
        let a = DirectFunction {
            name: "best".into(),
            params: vec![DirectParam::Table(order_schema()), DirectParam::Number],
            ret: DirectReturn::Record {
                name: "Best".into(),
                fields: vec![
                    ReturnField {
                        name: "total".into(),
                        kind: ReturnScalar::Number,
                    },
                    ReturnField {
                        name: "active".into(),
                        kind: ReturnScalar::Number,
                    },
                ],
            },
        };
        let mut renamed = a.clone();
        if let DirectReturn::Record { fields, .. } = &mut renamed.ret {
            fields[0].name = "sum".into();
        }
        let mut reordered = a.clone();
        if let DirectReturn::Record { fields, .. } = &mut reordered.ret {
            fields.swap(0, 1);
        }
        assert_eq!(
            a.canonical_signature(),
            "(table{price:number,quantity:number,active:bool,name:string},number)->{total:number,active:number}"
        );
        assert_eq!(a.digest().len(), 64);
        assert_ne!(a.digest(), renamed.digest());
        assert_ne!(a.digest(), reordered.digest());
    }

    #[test]
    fn trailer_round_trips_and_rejects_truncation() {
        let trailer = DirectTrailer {
            tables: vec![order_schema()],
            functions: vec![DirectFunction {
                name: "best".into(),
                params: vec![
                    DirectParam::Table(order_schema()),
                    DirectParam::Number,
                    DirectParam::Bool,
                    DirectParam::String,
                ],
                ret: DirectReturn::Record {
                    name: "Best".into(),
                    fields: vec![
                        ReturnField {
                            name: "total".into(),
                            kind: ReturnScalar::Number,
                        },
                        ReturnField {
                            name: "found".into(),
                            kind: ReturnScalar::Bool,
                        },
                    ],
                },
            }],
        };
        let encoded = trailer.encode();
        assert_eq!(DirectTrailer::decode(&encoded), Some(trailer));
        for cut in 0..encoded.len() {
            assert_eq!(DirectTrailer::decode(&encoded[..cut]), None);
        }
    }

    #[test]
    fn check_direct_exports_reports_missing_and_mismatched_digests() {
        let req = vec![("best".into(), "aaa".into())];
        assert!(check_direct_exports(&req, &[("best".into(), "aaa".into())]).is_ok());
        let missing = check_direct_exports(&req, &[]).unwrap_err();
        assert!(missing.contains("best") && missing.contains("does not offer"));
        let wrong = check_direct_exports(&req, &[("best".into(), "bbb".into())]).unwrap_err();
        assert!(wrong.contains("best") && wrong.contains("other types"));
    }
}

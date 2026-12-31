//! One-pass IBSL v1 table decoding directly into `exact_plan::Value::List(Items)` without
//! intermediate plan encoding or a second conformance walk (LLP 1279 D4).

use crate::{flat_list_layout, is_null, read_bool, read_f64, read_str_range, ColKind, Header};
use alloc::{borrow::ToOwned, format, string::String, vec::Vec};
use exact_plan::{FieldsRange, Items, Plan, TypeKind, TypesId, Value};

/// Decodes an IBSL v1 table directly into a conformant `Value::List(Items)`.
///
/// Returns:
/// - `Ok(None)` when `page_budget` (`(max_nodes, max_bytes)`) would be exceeded.
/// - `Ok(Some(value))` when the table is valid and conforms to `ty` (numbers finite, UTF-8 valid,
///   string enums in vocabulary, list length within Contract bounds).
/// - `Err(reason)` when the table does not match `ty` or is malformed.
pub fn decode_table(
    plan: &Plan,
    ty: TypesId,
    bytes: &[u8],
    page_budget: Option<(u64, usize)>,
) -> Result<Option<Value>, String> {
    let layout = flat_list_layout(plan, ty)
        .ok_or_else(|| "a table answer requires a list of flat records".to_owned())?;
    let header = Header::open(bytes, layout.schema_id, layout.stride, layout.has_null_mask)
        .map_err(String::from)?;
    if plan.list_length_violation(ty, header.row_count).is_some() {
        return Err("list length exceeds declared Contract bounds".into());
    }

    let elem_ty = plan.type_(ty).elem.expect("flat list element");
    let elem_row = plan.type_(elem_ty);
    let col_count = layout.cols.len();

    // Precompute string-enum vocabularies once per column outside the row loop.
    let mut enums: Vec<Option<FieldsRange>> = Vec::with_capacity(col_count);
    for fid in elem_row.fields.iter() {
        let fty = plan.field(fid).ty;
        let frow = plan.type_(fty);
        let inner = if frow.kind == TypeKind::Option {
            plan.type_(frow.elem.expect("option element"))
        } else {
            frow
        };
        let vocab =
            (inner.kind == TypeKind::String && !inner.fields.is_empty()).then_some(inner.fields);
        enums.push(vocab);
    }

    let rows_slice = &bytes[header.rows_offset..header.pool_offset];
    let pool_slice = &bytes[header.pool_offset..header.pool_end];
    if (header.flags & crate::FLAG_ASCII_ONLY) != 0 && !pool_slice.is_ascii() {
        return Err("table string pool is not ASCII as flagged".into());
    }
    let pool_str = core::str::from_utf8(pool_slice)
        .map_err(|_| "table string pool contains invalid UTF-8".to_owned())?;

    let mut nodes_left = page_budget.map(|(n, _)| n);
    let mut bytes_left = page_budget.map(|(_, b)| b);
    let has_nullable = layout.has_null_mask;
    if let Some(left) = nodes_left.as_mut() {
        let min_nodes =
            1u64.saturating_add((header.row_count as u64).saturating_mul((col_count as u64) + 1));
        if min_nodes > *left {
            return Ok(None);
        }
        *left -= min_nodes;
    }

    let mut rows = Vec::with_capacity(header.row_count);
    let mut fields = Vec::with_capacity(col_count);
    let stride = layout.stride;

    for r in 0..header.row_count {
        let row_bytes = &rows_slice[r * stride..(r + 1) * stride];
        for (c, col) in layout.cols.iter().enumerate() {
            if has_nullable && col.nullable && is_null(row_bytes, c) {
                fields.push(Value::NONE);
                continue;
            }
            let val = match col.kind {
                ColKind::F64 => {
                    let n = read_f64(row_bytes, col.offset);
                    if !n.is_finite() {
                        return Err(format!("row {r} column {c} contains a non-finite number"));
                    }
                    Value::Number(n)
                }
                ColKind::Bool => Value::Bool(read_bool(row_bytes, col.offset)),
                ColKind::Str => {
                    let (start, end) = read_str_range(row_bytes, col.offset)
                        .ok_or_else(|| format!("row {r} column {c} string range overflow"))?;
                    let text = pool_str
                        .get(start..end)
                        .ok_or_else(|| format!("row {r} column {c} string range out of bounds"))?;
                    if let Some(vocab) = enums[c] {
                        if !vocab.iter().any(|f| plan.str(plan.field(f).name) == text) {
                            return Err(format!(
                                "row {r} column {c} value `{text}` is outside its enum"
                            ));
                        }
                    }
                    if let Some(left) = bytes_left.as_mut() {
                        if text.len() > *left {
                            return Ok(None);
                        }
                        *left -= text.len();
                    }
                    Value::str(text)
                }
                _ => return Err("unsupported table column kind".into()),
            };
            if has_nullable && col.nullable {
                if let Some(left) = nodes_left.as_mut() {
                    if *left == 0 {
                        return Ok(None);
                    }
                    *left -= 1;
                }
                fields.push(Value::some(val));
            } else {
                fields.push(val);
            }
        }
        rows.push(Value::Record(Items::from(fields.drain(..))));
    }

    Ok(Some(Value::List(Items::from(rows))))
}

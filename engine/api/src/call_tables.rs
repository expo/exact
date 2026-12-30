//! Encodes Contract flat-record list call arguments directly into 8-byte-aligned IBSL v1 tables
//! (`Arc<[u64]>`) on the engine thread so `Call<C>` stays `Send + Sync` and rows cross memory once
//! into `EXACT_CALL` views (LLP 1279 D4).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use exact_plan::{Plan, TypeKind, TypesId, Value};
use exact_slab::{
    encode_words, word_byte, word_u32, word_u64, Cell, ColKind, RowLayout, MAX_FIELDS,
    SLAB_HEADER_BYTES,
};

#[derive(Clone, Debug, PartialEq, Eq)]
enum EncodedArg {
    Value(Vec<u8>),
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
    pub fn into_library_parts(self) -> (Vec<u8>, Vec<(Arc<[u64]>, usize)>) {
        let mut args_out = alloc::vec![6, 0, 0, 0, 0];
        let mut scalars = 0u32;
        let mut tables = Vec::new();
        for arg in self.args {
            match arg {
                EncodedArg::Value(b) => {
                    scalars += 1;
                    args_out.extend_from_slice(&b);
                }
                EncodedArg::Table {
                    words, byte_len, ..
                } => tables.push((words, byte_len)),
            }
        }
        args_out[1..5].copy_from_slice(&scalars.to_le_bytes());
        (args_out, tables)
    }

    pub fn to_plan_list_bytes(&self) -> Vec<u8> {
        let mut out = alloc::vec![6];
        out.extend_from_slice(&(self.args.len() as u32).to_le_bytes());
        for arg in &self.args {
            match arg {
                EncodedArg::Value(b) => out.extend_from_slice(b),
                EncodedArg::Table {
                    words,
                    byte_len,
                    layout,
                } => {
                    write_ibsl_as_plan_list(words, *byte_len, layout, &mut out);
                }
            }
        }
        out
    }
}

/// Whether `source` is an app source with at least one flat-record list parameter.
pub fn source_has_table_param(plan: &Plan, source: &str) -> bool {
    if exact_plan::host_owned_source(source)
        || plan.module_named(source).is_some()
        || plan.fetch_named(source).is_some()
    {
        return false;
    }
    source_params(plan, source).is_some_and(|params| {
        params
            .iter()
            .any(|p| flat_list_layout(plan, p.ty).is_some())
    })
}

/// Encodes `values` for `source` when at least one parameter is a flat-record list.
/// Returns `Ok(None)` when `source` has no flat-record list parameters, or `Err(reason)` when a
/// flat-record list argument violates size, finiteness, or shape rules (never silently falling back).
pub fn encode_call_args(
    plan: &Plan,
    source: &str,
    values: &[Value],
) -> Result<Option<RawCallArgs>, String> {
    let Some(params) = source_params(plan, source) else {
        return Ok(None);
    };
    if params.len() != values.len() {
        return Ok(None);
    }
    let layouts: Vec<_> = params
        .iter()
        .map(|p| flat_list_layout(plan, p.ty))
        .collect();
    if !layouts.iter().any(Option::is_some) {
        return Ok(None);
    }
    let mut args = Vec::with_capacity(values.len());
    for (val, layout) in values.iter().zip(layouts) {
        match (val, layout) {
            (Value::List(items), Some(layout)) => {
                let rows = items.as_slice();
                let mut cell_err: Option<String> = None;
                let encoded = encode_words(&layout, rows.len(), |r, c| {
                    let Value::Record(fields) = &rows[r] else {
                        cell_err.get_or_insert_with(|| {
                            format!("flat table row {r} for `{source}` must be a record")
                        });
                        return None;
                    };
                    let Some(col) = layout.cols.get(c) else {
                        return None;
                    };
                    if fields.len() != layout.cols.len() {
                        cell_err.get_or_insert_with(|| {
                            format!("flat table row {r} for `{source}` has the wrong field count")
                        });
                        return None;
                    }
                    match value_to_cell(&fields[c], col.kind, col.nullable) {
                        Ok(cell) => Some(cell),
                        Err(why) => {
                            cell_err.get_or_insert_with(|| {
                                format!("flat table column {c} for `{source}` {why}")
                            });
                            None
                        }
                    }
                });
                let Some((words, byte_len)) = encoded else {
                    return Err(
                        cell_err.unwrap_or_else(|| "flat table exceeds 16 MiB limit".to_string())
                    );
                };
                args.push(EncodedArg::Table {
                    words,
                    byte_len,
                    layout,
                });
            }
            (_, None) => args.push(EncodedArg::Value(val.to_bytes())),
            (_, Some(_)) => {
                return Err(format!(
                    "flat table parameter for `{source}` requires a list"
                ));
            }
        }
    }
    Ok(Some(RawCallArgs { args }))
}

fn source_params<'a>(plan: &'a Plan, source: &str) -> Option<&'a [exact_plan::SourceParamsRow]> {
    let row = plan.sources.iter().find(|r| plan.str(r.name) == source)?;
    let start = row.params.start as usize;
    plan.source_params
        .get(start..start.checked_add(row.params.len as usize)?)
}

pub fn flat_list_layout(plan: &Plan, ty: TypesId) -> Option<RowLayout> {
    let list = plan.types.get(ty.0 as usize)?;
    let elem = (list.kind == TypeKind::List).then(|| plan.types.get(list.elem?.0 as usize))??;
    let count = elem.fields.len as usize;
    if elem.kind != TypeKind::Record || count == 0 || count > MAX_FIELDS {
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

fn scalar_of(plan: &Plan, ty: TypesId) -> Option<(ColKind, bool)> {
    let row = plan.types.get(ty.0 as usize)?;
    match row.kind {
        TypeKind::Number => Some((ColKind::F64, false)),
        TypeKind::Bool => Some((ColKind::Bool, false)),
        TypeKind::String => Some((ColKind::Str, false)),
        TypeKind::Option => {
            let (kind, nested) = scalar_of(plan, row.elem?)?;
            (!nested).then_some((kind, true))
        }
        TypeKind::Unit | TypeKind::List | TypeKind::Record => None,
    }
}

fn value_to_cell(val: &Value, kind: ColKind, nullable: bool) -> Result<Cell<'_>, &'static str> {
    let val = if nullable {
        match val {
            Value::Option(None) => return Ok(Cell::Null),
            Value::Option(Some(inner)) => inner.as_ref(),
            other => other,
        }
    } else {
        val
    };
    match (kind, val) {
        (ColKind::F64, Value::Number(n)) if n.is_finite() => Ok(Cell::F64(*n)),
        (ColKind::F64, Value::Number(_)) => Err("requires a finite number"),
        (ColKind::Bool, Value::Bool(b)) => Ok(Cell::Bool(*b)),
        (ColKind::Str, v) => v.as_str().map(Cell::Str).ok_or("requires a string"),
        _ => Err("has the wrong value type"),
    }
}

fn write_ibsl_as_plan_list(words: &[u64], byte_len: usize, layout: &RowLayout, out: &mut Vec<u8>) {
    out.push(6);
    if byte_len < SLAB_HEADER_BYTES {
        out.extend_from_slice(&0u32.to_le_bytes());
        return;
    }
    let (rows, rows_off, pool_off) = (
        word_u32(words, 24) as usize,
        word_u32(words, 40) as usize,
        word_u32(words, 44) as usize,
    );
    out.extend_from_slice(&(rows as u32).to_le_bytes());
    for r in 0..rows {
        let row_at = rows_off + r * layout.stride;
        let nulls = if layout.has_null_mask {
            word_u64(words, row_at)
        } else {
            0
        };
        out.push(7);
        out.extend_from_slice(&(layout.cols.len() as u32).to_le_bytes());
        for (c, col) in layout.cols.iter().enumerate() {
            if col.nullable {
                if (nulls & (1u64 << c)) != 0 {
                    out.push(4);
                    continue;
                }
                out.push(5);
            }
            let at = row_at + col.offset;
            match col.kind {
                ColKind::F64 => {
                    out.push(0);
                    out.extend_from_slice(&word_u64(words, at).to_le_bytes());
                }
                ColKind::Bool => {
                    out.push(1);
                    out.push(u8::from(word_u32(words, at) != 0));
                }
                ColKind::Str => {
                    let (off, len) = (
                        word_u32(words, at) as usize,
                        word_u32(words, at + 4) as usize,
                    );
                    out.push(2);
                    out.extend_from_slice(&(len as u32).to_le_bytes());
                    out.extend((0..len).map(|i| word_byte(words, pool_off + off + i)));
                }
                ColKind::Unit => out.push(3),
                ColKind::I64 | ColKind::U32 => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_plan::builder::PlanBuilder;

    #[test]
    fn encodes_flat_record_list_matching_golden_bytes_and_round_trips_plan_bytes() {
        let mut b = PlanBuilder::new(0, 0);
        let num = b.primitive(TypeKind::Number);
        let boolean = b.primitive(TypeKind::Bool);
        let string = b.primitive(TypeKind::String);
        let order = b.record(
            "Order",
            &[("price", num), ("active", boolean), ("name", string)],
        );
        let orders_list = b.list(order);
        b.source("sumOrders", &[orders_list, num], num);
        let plan = b.finish().unwrap();

        assert!(source_has_table_param(&plan, "sumOrders"));
        let values = alloc::vec![
            Value::list(alloc::vec![
                Value::record(alloc::vec![
                    Value::Number(12.5),
                    Value::Bool(true),
                    Value::str("hi")
                ]),
                Value::record(alloc::vec![
                    Value::Number(4.0),
                    Value::Bool(false),
                    Value::str("ok")
                ]),
            ]),
            Value::Number(10.0),
        ];
        let raw = encode_call_args(&plan, "sumOrders", &values)
            .unwrap()
            .unwrap();
        let expected_bytes = Value::list(values.clone()).to_bytes();
        assert_eq!(
            Value::from_bytes(&raw.to_plan_list_bytes()).unwrap(),
            Value::list(values)
        );
        // 2.3: Call::with_raw_args exposes materialized plan bytes via args(), into_args(),
        // PartialEq, and serde serialization so no call path can read empty args.
        let call_raw =
            crate::Call::with_raw_args(1u64, "t".into(), "sumOrders".into(), raw.clone());
        let call_plain =
            crate::Call::new(1u64, "t".into(), "sumOrders".into(), expected_bytes.clone());
        assert_eq!(call_raw, call_plain);
        assert_eq!(call_raw.args().as_ref(), expected_bytes.as_slice());
        assert_eq!(
            serde_json::to_string(&call_raw).unwrap(),
            serde_json::to_string(&call_plain).unwrap()
        );
        assert_eq!(call_raw.into_args(), expected_bytes);

        let (scalar_args, tables) = raw.into_library_parts();
        assert_eq!(
            Value::from_bytes(&scalar_args).unwrap(),
            Value::list(alloc::vec![Value::Number(10.0)])
        );
        let (words, len) = &tables[0];
        let bytes: Vec<u8> = (0..*len).map(|i| word_byte(words, i)).collect();
        assert_eq!(bytes.as_slice(), &exact_slab::GOLDEN_ORDER_BYTES);
    }

    #[test]
    fn refuses_non_finite_oversized_and_unit_flat_lists() {
        let mut b = PlanBuilder::new(0, 0);
        let num = b.primitive(TypeKind::Number);
        let unit = b.primitive(TypeKind::Unit);
        let row = b.record("Item", &[("x", num)]);
        let list = b.list(row);
        b.source("check", &[list], num);
        let unit_row = b.record("Ev", &[("u", unit)]);
        let unit_list = b.list(unit_row);
        b.source("ev", &[unit_list], num);
        let plan = b.finish().unwrap();

        // 2.2: unit columns are not flat tables.
        assert!(!source_has_table_param(&plan, "ev"));

        // 2.7: non-finite number refused with clear error, never Ok(None).
        let nan_args = alloc::vec![Value::list(alloc::vec![Value::record(alloc::vec![
            Value::Number(f64::NAN)
        ])])];
        let err = encode_call_args(&plan, "check", &nan_args).unwrap_err();
        assert!(err.contains("finite"), "{err}");

        // 2.7: oversized list (> 16 MiB) refused with clear error, never Ok(None).
        let huge_rows: Vec<Value> = (0..700_000)
            .map(|_| Value::record(alloc::vec![Value::Number(1.0)]))
            .collect();
        let err = encode_call_args(&plan, "check", &[Value::list(huge_rows)]).unwrap_err();
        assert!(err.contains("16 MiB"), "{err}");
    }
}

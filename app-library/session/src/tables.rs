//! One-pass conversion from plan-encoded call argument bytes into `(scalar_args, tables)` for
//! compiled app libraries (`app.rs`, LLP 1279 D4). Calls owned by `app.ts` are never passed here.

use exact_library_carrier::Table;
use exact_plan::bytes::Reader;
use exact_plan::Plan;
use exact_slab::{flat_list_layout, ColKind, RowLayout, SlabWriter};
use std::collections::BTreeMap;

const MAX_SKIP_DEPTH: u32 = 64;

/// Builds a map of parameter table layouts for only those `sources` owned by a compiled library
/// that have at least one flat-record list parameter.
pub(crate) fn source_layouts<'a>(
    plan: &Plan,
    sources: impl Iterator<Item = &'a str>,
) -> BTreeMap<String, Vec<Option<RowLayout>>> {
    let mut out = BTreeMap::new();
    for source in sources {
        let Some(row) = plan.sources.iter().find(|r| plan.str(r.name) == source) else {
            continue;
        };
        let start = row.params.start as usize;
        let Some(end) = start.checked_add(row.params.len as usize) else {
            continue;
        };
        let Some(params) = plan.source_params.get(start..end) else {
            continue;
        };
        let layouts: Vec<_> = params
            .iter()
            .map(|p| flat_list_layout(plan, p.ty))
            .collect();
        if layouts.iter().any(Option::is_some) {
            out.insert(source.to_owned(), layouts);
        }
    }
    out
}

/// Splits one plan-encoded list of call arguments in a single pass into:
/// - `scalar_args`: a plan-encoded `Value::List` of non-table arguments (raw slices copied as-is)
/// - `tables`: IBSL v1 tables encoded directly from flat-record list arguments without intermediate
///   `Value` allocations.
pub(crate) fn split_call_args(
    source: &str,
    layouts: &[Option<RowLayout>],
    args: &[u8],
) -> Result<(Vec<u8>, Vec<Table>), String> {
    let mut r = Reader::new(args);
    let tag = r
        .u8()
        .map_err(|_| format!("bad arguments for `{source}`"))?;
    if tag != 6 {
        return Err(format!("arguments for `{source}` are not a list"));
    }
    let count = r
        .u32()
        .map_err(|_| format!("truncated argument list for `{source}`"))? as usize;
    if count != layouts.len() {
        return Err(format!(
            "`{source}` expects {} arguments, received {count}",
            layouts.len()
        ));
    }

    let mut scalar_args = vec![6, 0, 0, 0, 0];
    let mut scalar_count = 0u32;
    let mut tables = Vec::new();

    for layout in layouts {
        match layout {
            None => {
                let start = r.position();
                skip_value(&mut r, 0).map_err(|_| format!("bad arguments for `{source}`"))?;
                let end = r.position();
                scalar_args.extend_from_slice(&args[start..end]);
                scalar_count += 1;
            }
            Some(layout) => {
                tables.push(read_table(&mut r, source, layout)?);
            }
        }
    }
    if !r.is_empty() {
        return Err(format!("trailing argument bytes for `{source}`"));
    }
    scalar_args[1..5].copy_from_slice(&scalar_count.to_le_bytes());
    Ok((scalar_args, tables))
}

fn read_table(r: &mut Reader<'_>, source: &str, layout: &RowLayout) -> Result<Table, String> {
    let tag = r
        .u8()
        .map_err(|_| format!("flat table parameter for `{source}` requires a list"))?;
    if tag != 6 {
        return Err(format!(
            "flat table parameter for `{source}` requires a list"
        ));
    }
    let row_count =
        r.u32()
            .map_err(|_| format!("truncated flat table list for `{source}`"))? as usize;
    let mut writer = SlabWriter::new(layout, row_count)
        .ok_or_else(|| "flat table exceeds 4 GiB IBSL v1 format limit".to_owned())?;

    let cols = layout.cols.len();
    for row_idx in 0..row_count {
        writer.begin_row(row_idx);
        let row_tag = r
            .u8()
            .map_err(|_| format!("truncated flat table row {row_idx} for `{source}`"))?;
        if row_tag != 7 {
            return Err(format!(
                "flat table row {row_idx} for `{source}` must be a record"
            ));
        }
        let field_count = r
            .u32()
            .map_err(|_| format!("truncated flat table row {row_idx} for `{source}`"))?
            as usize;
        if field_count != cols {
            return Err(format!(
                "flat table row {row_idx} for `{source}` has the wrong field count"
            ));
        }
        for (c, col) in layout.cols.iter().enumerate() {
            let mut ftag = r
                .u8()
                .map_err(|_| format!("truncated flat table column {c} for `{source}`"))?;
            if col.nullable {
                match ftag {
                    4 => {
                        writer.write_null(row_idx, c);
                        continue;
                    }
                    5 => {
                        ftag = r.u8().map_err(|_| {
                            format!("truncated flat table column {c} for `{source}`")
                        })?;
                    }
                    _ => {}
                }
            }
            match (col.kind, ftag) {
                (ColKind::F64, 0) => {
                    let raw = r
                        .bytes(8)
                        .map_err(|_| format!("truncated flat table column {c} for `{source}`"))?;
                    let value = f64::from_le_bytes(raw.try_into().unwrap());
                    if !writer.write_f64(row_idx, col.offset, value) {
                        return Err(format!(
                            "flat table column {c} for `{source}` requires a finite number"
                        ));
                    }
                }
                (ColKind::Bool, 1) => {
                    let raw = r
                        .u8()
                        .map_err(|_| format!("truncated flat table column {c} for `{source}`"))?;
                    writer.write_bool(row_idx, col.offset, raw != 0);
                }
                (ColKind::Str, 2) => {
                    let len = r
                        .u32()
                        .map_err(|_| format!("truncated flat table column {c} for `{source}`"))?
                        as usize;
                    let bytes = r
                        .bytes(len)
                        .map_err(|_| format!("truncated flat table column {c} for `{source}`"))?;
                    if !bytes.is_ascii() && core::str::from_utf8(bytes).is_err() {
                        return Err(format!(
                            "flat table column {c} for `{source}` contains invalid UTF-8"
                        ));
                    }
                    if !writer.write_str_bytes(row_idx, col.offset, bytes) {
                        return Err("flat table exceeds 4 GiB IBSL v1 format limit".to_owned());
                    }
                }
                _ => {
                    return Err(format!(
                        "flat table column {c} for `{source}` has the wrong value type"
                    ));
                }
            }
        }
    }

    let (words, total) = writer.finish_words();
    Ok(Table::from_words(words, total))
}

fn skip_value(r: &mut Reader<'_>, depth: u32) -> Result<(), ()> {
    if depth >= MAX_SKIP_DEPTH {
        return Err(());
    }
    match r.u8().map_err(|_| ())? {
        0 => {
            r.bytes(8).map_err(|_| ())?;
            Ok(())
        }
        1 => {
            r.bytes(1).map_err(|_| ())?;
            Ok(())
        }
        2 => {
            let len = r.u32().map_err(|_| ())? as usize;
            r.bytes(len).map_err(|_| ())?;
            Ok(())
        }
        3 | 4 => Ok(()),
        5 => skip_value(r, depth + 1),
        6 | 7 => {
            let count = r.u32().map_err(|_| ())? as usize;
            if count > r.remaining() {
                return Err(());
            }
            for _ in 0..count {
                skip_value(r, depth + 1)?;
            }
            Ok(())
        }
        _ => Err(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exact_plan::builder::PlanBuilder;
    use exact_plan::{TypeKind, Value};

    #[test]
    fn splits_plan_bytes_into_golden_ibsl_table_and_scalar_args() {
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

        let layouts = source_layouts(&plan, ["sumOrders"].into_iter());
        let values = vec![
            Value::list(vec![
                Value::record(vec![
                    Value::Number(12.5),
                    Value::Bool(true),
                    Value::str("hi"),
                ]),
                Value::record(vec![
                    Value::Number(4.0),
                    Value::Bool(false),
                    Value::str("ok"),
                ]),
            ]),
            Value::Number(10.0),
        ];
        let plan_bytes = Value::list(values).to_bytes();
        let (scalar_args, tables) =
            split_call_args("sumOrders", &layouts["sumOrders"], &plan_bytes).unwrap();
        assert_eq!(
            Value::from_bytes(&scalar_args).unwrap(),
            Value::list(vec![Value::Number(10.0)])
        );
        assert_eq!(tables.len(), 1);
        assert_eq!(tables[0].bytes(), &exact_slab::GOLDEN_ORDER_BYTES);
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

        let layouts = source_layouts(&plan, ["check", "ev"].into_iter());
        assert!(!layouts.contains_key("ev"));

        let nan_bytes = Value::list(vec![Value::list(vec![Value::record(vec![Value::Number(
            f64::NAN,
        )])])])
        .to_bytes();
        let err = split_call_args("check", &layouts["check"], &nan_bytes)
            .err()
            .expect("non-finite number refused");
        assert!(err.contains("finite"), "{err}");

        let huge_rows: Vec<Value> = (0..700_000)
            .map(|_| Value::record(vec![Value::Number(1.0)]))
            .collect();
        let huge_bytes = Value::list(vec![Value::list(huge_rows)]).to_bytes();
        let (_, tables) = split_call_args("check", &layouts["check"], &huge_bytes)
            .expect("native hosts accept tables larger than 16 MiB");
        assert_eq!(tables.len(), 1);
        assert!(tables[0].bytes().len() > exact_slab::WASM_MAX_BYTES);
    }

    #[test]
    fn libraries_take_wakes_and_fails_bad_list_and_leaves_ts_sources_untouched() {
        use crate::{abi, AppLibraries, Libraries, NoNetwork};
        use exact_engine_api::{Call, CallFailureKind, Reply as EngineReply};
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };

        extern "C" fn stub_open(_: *const abi::Host) -> *mut core::ffi::c_void {
            core::ptr::NonNull::<u8>::dangling().as_ptr().cast()
        }
        extern "C" fn stub_turn(
            _: *mut core::ffi::c_void,
            _: *const abi::Batch,
            work: *mut abi::Batch,
        ) -> i32 {
            unsafe {
                (*work).records.data = core::ptr::null();
                (*work).records.length = 0;
                (*work).views = core::ptr::null();
                (*work).view_count = 0;
            }
            0
        }
        extern "C" fn stub_noop(_: *mut core::ffi::c_void) {}
        struct SyncLib(abi::Library);
        unsafe impl Sync for SyncLib {}
        extern "C" fn stub_entry(_: *const abi::Platform) -> *const abi::Library {
            static LIB: std::sync::OnceLock<(Vec<u8>, SyncLib)> = std::sync::OnceLock::new();
            let (_, lib) = LIB.get_or_init(|| {
                let exports = Value::list(vec![Value::list(vec![
                    Value::Number(f64::from(abi::export::SOURCE)),
                    Value::str("check"),
                    Value::str(""),
                ])])
                .to_bytes();
                let lib = abi::Library {
                    version: abi::VERSION,
                    size: core::mem::size_of::<abi::Library>() as u32,
                    exports: abi::Bytes {
                        data: exports.as_ptr(),
                        length: exports.len(),
                    },
                    functions: core::ptr::null(),
                    function_count: 0,
                    open: stub_open,
                    turn: stub_turn,
                    release: stub_noop,
                    close: stub_noop,
                    drop_view: None,
                };
                (exports, SyncLib(lib))
            });
            &lib.0
        }

        let mut b = PlanBuilder::new(0, 0);
        let num = b.primitive(TypeKind::Number);
        let row = b.record("Item", &[("x", num)]);
        let list = b.list(row);
        b.source("check", &[list], num);
        b.source("tsOnly", &[list], num);
        let plan = b.finish().unwrap();

        let wakes = Arc::new(AtomicUsize::new(0));
        let wakes_cb = wakes.clone();
        let mut libs: Libraries<u64> = Libraries::new(move || {
            wakes_cb.fetch_add(1, Ordering::Relaxed);
        });
        static ENTRIES: [abi::Entry; 1] = [stub_entry];
        let app = AppLibraries::linked(&ENTRIES, "");
        unsafe { libs.install(&app, &abi::Platform::NONE, |_| Ok((NoNetwork, ()))) }.unwrap();
        libs.set_plan(&plan);

        let nan_bytes = Value::list(vec![Value::list(vec![Value::record(vec![Value::Number(
            f64::NAN,
        )])])])
        .to_bytes();
        let mut calls = vec![
            Call {
                capability: 1,
                target: "r1".into(),
                source: "check".into(),
                args: nan_bytes.clone(),
            },
            Call {
                capability: 2,
                target: "r2".into(),
                source: "tsOnly".into(),
                args: nan_bytes.clone(),
            },
        ];
        libs.take(&mut calls, |cap| *cap);
        // `app.ts` source stays completely untouched in `calls`.
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].source, "tsOnly");
        assert_eq!(calls[0].args, nan_bytes);
        // `app.rs` source failed through the normal wake + answers() path.
        assert_eq!(wakes.load(Ordering::Relaxed), 1);
        assert!(!libs.idle());
        let answers = libs.answers();
        assert_eq!(answers.len(), 1);
        assert_eq!(answers[0].0, 1);
        assert!(matches!(
            &answers[0].1,
            EngineReply::Called(Err(err))
                if err.kind == CallFailureKind::BadArguments && err.message.contains("finite")
        ));
        assert!(libs.idle());
    }

    #[test]
    #[ignore = "release after-measurement for one-pass plan-bytes table encoding"]
    fn bench_after_plan_bytes() {
        use std::hint::black_box;
        use std::time::Instant;

        let mut b = PlanBuilder::new(0, 0);
        let num = b.primitive(TypeKind::Number);
        let boolean = b.primitive(TypeKind::Bool);
        let string = b.primitive(TypeKind::String);
        let order = b.record(
            "Order",
            &[
                ("price", num),
                ("quantity", num),
                ("active", boolean),
                ("name", string),
            ],
        );
        let orders_list = b.list(order);
        b.source("sumScreen", &[orders_list, num], num);
        let plan = b.finish().unwrap();
        let layouts = source_layouts(&plan, ["sumScreen"].into_iter());
        let src_layouts = &layouts["sumScreen"];

        for &(n, iters) in &[(1usize, 1000usize), (100, 500), (4096, 200)] {
            let rows: Vec<Value> = (0..n)
                .map(|i| {
                    Value::record(vec![
                        Value::Number(5.0 + ((i * 7) % 90) as f64),
                        Value::Number(1.0 + (i % 5) as f64),
                        Value::Bool(i % 5 < 2),
                        Value::str(&format!("item-{i}")),
                    ])
                })
                .collect();
            let values = Value::list(vec![Value::list(rows), Value::Number(20.0)]);

            for _ in 0..10 {
                let bytes = black_box(&values).to_bytes();
                black_box(split_call_args("sumScreen", src_layouts, &bytes).unwrap());
            }

            let mut total_samples = Vec::with_capacity(iters);
            let mut split_samples = Vec::with_capacity(iters);
            let mut last_bytes = 0usize;
            for _ in 0..iters {
                let t0 = Instant::now();
                let bytes = black_box(&values).to_bytes();
                let t1 = Instant::now();
                let (args, tables) = split_call_args("sumScreen", src_layouts, &bytes).unwrap();
                let t2 = Instant::now();
                last_bytes = tables[0].bytes().len();
                black_box((args, tables));
                total_samples.push((t2 - t0).as_nanos() as u64);
                split_samples.push((t2 - t1).as_nanos() as u64);
            }
            total_samples.sort_unstable();
            split_samples.sort_unstable();
            let med = total_samples[total_samples.len() / 2] as f64 / 1000.0;
            let min = total_samples[0] as f64 / 1000.0;
            let max = total_samples[total_samples.len() - 1] as f64 / 1000.0;
            let split_med = split_samples[split_samples.len() / 2] as f64 / 1000.0;
            eprintln!(
                "AFTER_PLAN_BYTES rows={n} slab_bytes={last_bytes} iters={iters}: total_median={med:.2}us (min={min:.2}us max={max:.2}us) split_only_median={split_med:.2}us"
            );
        }
    }
}

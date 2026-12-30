//! One-pass IBSL v1 table decoding directly into `exact_plan::Value::List(Items)` without
//! intermediate plan encoding or a second conformance walk (LLP 1279 D4).

use alloc::{format, string::String, vec::Vec};
use exact_plan::{FieldsRange, Items, Plan, TypeKind, TypesId, Value};
use exact_slab::{flat_list_layout, is_null, read_bool, read_f64, read_str_range, ColKind, Header};

/// Decodes an IBSL v1 table directly into a conformant `Value::List(Items)`.
///
/// Returns:
/// - `Ok(None)` when `page_budget` (`(max_nodes, max_bytes)`) would be exceeded.
/// - `Ok(Some(value))` when the table is valid and conforms to `ty` (numbers finite, UTF-8 valid,
///   string enums in vocabulary, list length within Contract bounds).
/// - `Err(reason)` when the table does not match `ty` or is malformed.
pub(crate) fn decode_ibsl_table(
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
    if (header.flags & exact_slab::FLAG_ASCII_ONLY) != 0 && !pool_slice.is_ascii() {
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

#[cfg(test)]
mod tests {
    use super::*;
    use exact_plan::builder::PlanBuilder;
    use exact_slab::SlabWriter;

    fn order_plan() -> (Plan, TypesId) {
        let mut b = PlanBuilder::new(0, 0);
        let num = b.primitive(TypeKind::Number);
        let boolean = b.primitive(TypeKind::Bool);
        let string = b.primitive(TypeKind::String);
        let order = b.record(
            "Order",
            &[("price", num), ("active", boolean), ("name", string)],
        );
        let list = b.list(order);
        b.source("orders", &[], list);
        (b.finish().unwrap(), list)
    }

    fn golden_order_bytes(plan: &Plan, list_ty: TypesId) -> Vec<u8> {
        let layout = flat_list_layout(plan, list_ty).unwrap();
        let mut w = SlabWriter::new(&layout, 2).unwrap();
        w.begin_row(0);
        assert!(w.write_f64(0, layout.cols[0].offset, 12.5));
        w.write_bool(0, layout.cols[1].offset, true);
        assert!(w.write_str_bytes(0, layout.cols[2].offset, b"hi"));
        w.begin_row(1);
        assert!(w.write_f64(1, layout.cols[0].offset, 4.0));
        w.write_bool(1, layout.cols[1].offset, false);
        assert!(w.write_str_bytes(1, layout.cols[2].offset, b"ok"));
        let (words, total) = w.finish_words();
        let mut bytes = Vec::with_capacity(total);
        for word in words {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes.truncate(total);
        bytes
    }

    #[test]
    fn decodes_golden_ibsl_table_directly_into_conformant_value() {
        let (plan, list_ty) = order_plan();
        let golden = golden_order_bytes(&plan, list_ty);
        let value = decode_ibsl_table(&plan, list_ty, &golden, None)
            .unwrap()
            .unwrap();
        assert!(value.conforms(&plan, list_ty));
        let expected = Value::list(vec![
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
        ]);
        assert_eq!(value, expected);
    }

    #[test]
    fn refuses_bad_schema_non_finite_utf8_and_enforces_page_budget() {
        let (plan, list_ty) = order_plan();
        let golden = golden_order_bytes(&plan, list_ty);
        let mut bad_schema = golden.clone();
        bad_schema[8] ^= 1;
        assert!(decode_ibsl_table(&plan, list_ty, &bad_schema, None).is_err());

        // Non-finite number in row 0.
        let mut nan_buf = golden.clone();
        let rows_off = exact_slab::get32(&nan_buf, 40) as usize;
        nan_buf[rows_off..rows_off + 8].copy_from_slice(&f64::NAN.to_le_bytes());
        assert!(decode_ibsl_table(&plan, list_ty, &nan_buf, None).is_err());

        // Invalid UTF-8 in string pool.
        let mut bad_utf8 = golden.clone();
        let pool_off = exact_slab::get32(&bad_utf8, 44) as usize;
        bad_utf8[pool_off] = 0xff;
        assert!(decode_ibsl_table(&plan, list_ty, &bad_utf8, None).is_err());

        // Tight page budget returns Ok(None).
        assert_eq!(
            decode_ibsl_table(&plan, list_ty, &golden, Some((4, 1024))).unwrap(),
            None
        );

        // Table larger than 16 MiB decodes cleanly when unbounded.
        let mut b = PlanBuilder::new(0, 0);
        let num = b.primitive(TypeKind::Number);
        let row = b.record("Row", &[("x", num)]);
        let list = b.list(row);
        let plan_big = b.finish().unwrap();
        let layout = flat_list_layout(&plan_big, list).unwrap();
        let mut w = SlabWriter::new(&layout, 600_000).unwrap();
        for i in 0..600_000 {
            w.begin_row(i);
            w.write_f64(i, 0, i as f64);
        }
        let (words, total) = w.finish_words();
        assert!(total > exact_slab::WASM_MAX_BYTES);
        let mut bytes = Vec::with_capacity(total);
        for word in words {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes.truncate(total);
        let decoded = decode_ibsl_table(&plan_big, list, &bytes, None)
            .unwrap()
            .unwrap();
        let Value::List(items) = decoded else {
            panic!("expected list value");
        };
        assert_eq!(items.len(), 600_000);
    }

    fn build_messages_ibsl(plan: &Plan, list_ty: TypesId, count: usize, shuffled: bool) -> Vec<u8> {
        let layout = flat_list_layout(plan, list_ty).unwrap();
        let mut w = SlabWriter::new(&layout, count).unwrap();
        let mut buf = String::with_capacity(64);
        for i in 0..count {
            let id = if shuffled {
                (i.wrapping_mul(2654435761)) % count
            } else {
                i
            };
            w.begin_row(i);
            for (c, col) in layout.cols.iter().enumerate() {
                match c {
                    0 => {
                        assert!(w.write_f64(i, col.offset, id as f64));
                    }
                    1 => {
                        buf.clear();
                        use core::fmt::Write;
                        let _ = write!(buf, "user{:06}@ex", id % 10_000);
                        assert!(w.write_str_bytes(i, col.offset, buf.as_bytes()));
                    }
                    2 => {
                        buf.clear();
                        use core::fmt::Write;
                        let _ = write!(buf, "Subject line for msg {id:06}");
                        assert!(w.write_str_bytes(i, col.offset, buf.as_bytes()));
                    }
                    3 => {
                        buf.clear();
                        use core::fmt::Write;
                        let _ = write!(buf, "Message body preview text #{id:06}");
                        assert!(w.write_str_bytes(i, col.offset, buf.as_bytes()));
                    }
                    4 => {
                        w.write_bool(i, col.offset, id % 3 == 0);
                    }
                    _ => unreachable!(),
                }
            }
        }
        let (words, total) = w.finish_words();
        let mut bytes = Vec::with_capacity(total);
        for word in words {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes.truncate(total);
        bytes
    }

    fn median_ms(mut samples: Vec<f64>) -> f64 {
        samples.sort_by(|a, b| a.total_cmp(b));
        samples[samples.len() / 2]
    }

    #[test]
    #[ignore = "Goal 4 benchmark: run in --release with --ignored --nocapture"]
    fn bench_goal4_decode_and_100k_screen() {
        use crate::{CoreEngine, Verdict, Viewport};
        use exact_engine_api::{Acknowledgement, Calls, Engine, Reply, SharedBytes};
        use exact_scene::Snapshot;
        use std::time::Instant;

        let source = r#"
type Message = {
  id: number,
  sender: string,
  subject: string,
  body: string,
  unread: bool,
}

component App:
  resource messages = messages() as shape Message[] else empty()
  view:
    list id="inbox" testId="inbox" listStyle="none" virtualized=true width=390 height=600 estimated-item-height=40 initial-item-count=15:
      for msg in messages key=msg.id:
        column height=40 testId=`row-${msg.id}`:
          text msg.sender
          text msg.subject
"#;
        let plan = contract::compile(source).unwrap();
        let res = plan
            .resources
            .iter()
            .find(|r| plan.str(r.name) == "messages")
            .unwrap();
        let list_ty = res.ty;

        for count in [4_096usize, 100_000usize] {
            let ibsl = build_messages_ibsl(&plan, list_ty, count, false);
            let decoded_once = decode_ibsl_table(&plan, list_ty, &ibsl, None)
                .unwrap()
                .unwrap();
            let plan_bytes = decoded_once.to_bytes();

            let mut one_pass = Vec::new();
            let mut plan_decode = Vec::new();
            let mut two_pass = Vec::new();
            for _ in 0..5 {
                let t0 = Instant::now();
                let v = decode_ibsl_table(&plan, list_ty, &ibsl, None)
                    .unwrap()
                    .unwrap();
                one_pass.push(t0.elapsed().as_secs_f64() * 1000.0);
                drop(v);

                let t1 = Instant::now();
                let v2 = Value::from_bytes(&plan_bytes).unwrap();
                assert!(v2.conforms(&plan, list_ty));
                plan_decode.push(t1.elapsed().as_secs_f64() * 1000.0);
                drop(v2);

                let t2 = Instant::now();
                let v3 = decode_ibsl_table(&plan, list_ty, &ibsl, None)
                    .unwrap()
                    .unwrap();
                let enc = v3.to_bytes();
                let v4 = Value::from_bytes(&enc).unwrap();
                assert!(v4.conforms(&plan, list_ty));
                two_pass.push(t2.elapsed().as_secs_f64() * 1000.0);
                drop(v3);
                drop(v4);
            }
            eprintln!(
                "[Goal4 decode] rows={count} ibsl_bytes={} plan_bytes={} | one_pass={:.3}ms | plan_from_bytes+conforms={:.3}ms | two_pass_roundtrip={:.3}ms",
                ibsl.len(),
                plan_bytes.len(),
                median_ms(one_pass),
                median_ms(plan_decode),
                median_ms(two_pass),
            );
        }

        // Full CoreEngine 15-of-100,000 screen cost (monotonic and shuffled keys).
        for (label, shuffled) in [("monotonic-id", false), ("shuffled-id", true)] {
            let ibsl = build_messages_ibsl(&plan, list_ty, 100_000, shuffled);
            let decoded_once = decode_ibsl_table(&plan, list_ty, &ibsl, None)
                .unwrap()
                .unwrap();
            let plan_bytes = decoded_once.to_bytes();
            drop(decoded_once);

            let mut decode_ms = Vec::new();
            let mut deliver_table_ms = Vec::new();
            let mut frame_table_ms = Vec::new();
            let mut deliver_plan_ms = Vec::new();
            let mut frame_plan_ms = Vec::new();
            let mut mounted_rows = 0usize;

            for _ in 0..5 {
                let td = Instant::now();
                let v = decode_ibsl_table(&plan, list_ty, &ibsl, None)
                    .unwrap()
                    .unwrap();
                decode_ms.push(td.elapsed().as_secs_f64() * 1000.0);
                drop(v);

                let run_engine = |reply: Reply| -> (f64, f64, usize) {
                    let vp = Viewport {
                        width: 390.,
                        height: 600.,
                        font: 16.,
                    };
                    let mut engine =
                        CoreEngine::new(&plan, 7, crate::failure_tests::test_host(vp)).unwrap();
                    engine.open("/").unwrap();
                    let mut scene = Snapshot::default();
                    if let Ok(Some(rev)) = engine.take_revision() {
                        let h = rev.header;
                        scene.apply(&rev).unwrap();
                        let _ = engine.acknowledge(Acknowledgement::new(
                            h.session,
                            h.revision,
                            h.generation,
                        ));
                    }
                    let calls = engine.take_calls();
                    assert_eq!(calls.len(), 1);
                    let t0 = Instant::now();
                    assert_eq!(
                        engine.deliver(&calls[0].capability, reply),
                        Verdict::Accepted
                    );
                    let d_ms = t0.elapsed().as_secs_f64() * 1000.0;
                    let t1 = Instant::now();
                    let rev = engine
                        .take_revision()
                        .unwrap()
                        .expect("revision after deliver");
                    let f_ms = t1.elapsed().as_secs_f64() * 1000.0;
                    scene.apply(&rev).unwrap();
                    let inbox = match engine.sync(exact_engine_api::Question::Find {
                        test_id: "inbox".into(),
                    }) {
                        Ok(exact_engine_api::Answered::Node(Some(id))) => id,
                        other => panic!("inbox: {other:?}"),
                    };
                    let rows = scene
                        .item(inbox)
                        .unwrap()
                        .children
                        .iter()
                        .filter(|&&c| scene.item(c).is_some_and(|it| !it.children.is_empty()))
                        .count();
                    (d_ms, f_ms, rows)
                };

                let (dt, ft, rows) = run_engine(Reply::CalledTable(SharedBytes::new(ibsl.clone())));
                deliver_table_ms.push(dt);
                frame_table_ms.push(ft);
                mounted_rows = rows;

                let (dp, fp, rows_p) = run_engine(Reply::Called(Ok(plan_bytes.clone())));
                assert_eq!(rows_p, rows);
                deliver_plan_ms.push(dp);
                frame_plan_ms.push(fp);
            }
            let d_med = median_ms(decode_ms);
            let dt_med = median_ms(deliver_table_ms);
            let ft_med = median_ms(frame_table_ms);
            let dp_med = median_ms(deliver_plan_ms);
            let fp_med = median_ms(frame_plan_ms);
            eprintln!(
                "[Goal4 screen 15/100k {label}] mounted_rows={mounted_rows} | decode={d_med:.3}ms | table_deliver={dt_med:.3}ms (post_decode={:.3}ms) + frame={ft_med:.3}ms = {:.3}ms | plan_deliver={dp_med:.3}ms + frame={fp_med:.3}ms = {:.3}ms",
                dt_med - d_med,
                dt_med + ft_med,
                dp_med + fp_med,
            );
        }
    }
}

//! Bit-exact parity tests for plan value codec, JSON quoting, and record-list conformance.
use exact_plan::builder::PlanBuilder;
use exact_plan::value::{quote_json, Value};
use exact_plan::{PlanError, TypeKind};

fn quote_json_reference(s: &str) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    out.push('"');
    for b in s.bytes() {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            0..=0x1f => {
                let _ = write!(out, "\\u{b:04x}");
            }
            _ => out.push(b as char),
        }
    }
    out.push('"');
    out
}

#[test]
fn quote_json_swar_matches_reference_across_alignments_and_utf8() {
    for prefix_len in 0..=16usize {
        let prefix = "a".repeat(prefix_len);
        for b in 0u8..=127 {
            let mut s = prefix.clone();
            s.push(b as char);
            s.push_str("tail0123456789");
            let mut got = String::new();
            quote_json(&s, &mut got);
            assert_eq!(
                got,
                quote_json_reference(&s),
                "prefix={prefix_len} byte={b:#04x}"
            );
        }
    }
    // Multibyte UTF-8 mixed with escapes at every byte offset 0..16.
    let specials = [
        "é", "漢字", "🚀", "\"", "\\", "\n", "\r", "\t", "\u{0000}", "\u{001f}",
    ];
    for pad in 0..=16usize {
        for &tok in &specials {
            let s = format!("{}{tok}é漢字🚀", "x".repeat(pad));
            let mut got = String::new();
            quote_json(&s, &mut got);
            let want = serde_json::to_string(&s).unwrap();
            assert_eq!(got, want, "pad={pad} tok={tok:?}");
        }
    }
}

#[test]
fn encoding_does_not_reserve_the_first_string_for_every_item() {
    let mut items = vec![Value::str(""); 4096];
    items[0] = Value::str(&"x".repeat(16 * 1024));
    let value = Value::list(items);
    let bytes = value.to_bytes();
    assert_eq!(Value::from_bytes(&bytes).unwrap(), value);
    assert!(
        bytes.capacity() <= 2 * bytes.len(),
        "reserved {} bytes",
        bytes.capacity()
    );
}

#[test]
fn value_encode_decode_roundtrip_and_limits_parity() {
    let sample = Value::list(
        (0..120)
            .map(|i| {
                Value::record(vec![
                    Value::Number(if i == 0 { -0.0 } else { (i as f64) * 1.25 }),
                    Value::Bool(i % 2 == 0),
                    Value::str("short"),
                    Value::str("a-repeated-heap-string-over-14b"),
                    Value::str(&format!("unique-long-string-value-{i:04}")),
                    Value::Unit,
                    Value::NONE,
                    if i % 3 == 0 {
                        Value::some(Value::Number(i as f64))
                    } else {
                        Value::NONE
                    },
                    Value::list(vec![Value::Number(1.0), Value::Bool(true), Value::Unit]),
                ])
            })
            .collect(),
    );
    let bytes = sample.to_bytes();
    let decoded = Value::from_bytes(&bytes).unwrap();
    assert_eq!(decoded, sample);

    // Depth 64 succeeds, depth 65 returns ValueTooDeep even for scalar-only innermost items.
    let mut v64 = Value::Unit;
    for _ in 0..64 {
        v64 = Value::list(vec![v64]);
    }
    assert_eq!(Value::from_bytes(&v64.to_bytes()), Ok(v64));

    let mut v65 = Value::Number(1.0);
    for _ in 0..65 {
        v65 = Value::list(vec![v65]);
    }
    assert_eq!(
        Value::from_bytes(&v65.to_bytes()),
        Err(PlanError::ValueTooDeep)
    );

    // Non-finite number inside list is refused.
    let bad_num = Value::list(vec![Value::Number(f64::INFINITY)]);
    assert_eq!(
        Value::from_bytes(&bad_num.to_bytes()),
        Err(PlanError::NonFiniteValue)
    );
}

#[test]
fn conforms_record_list_fast_path_accepts_valid_and_rejects_mismatches() {
    let mut pb = PlanBuilder::new(0, 1);
    let t_num = pb.primitive(TypeKind::Number);
    let t_bool = pb.primitive(TypeKind::Bool);
    let t_str = pb.primitive(TypeKind::String);
    let t_enum = pb.string_enum(&["open".into(), "closed".into()]);
    let t_rec = pb.record(
        "Row",
        &[("n", t_num), ("b", t_bool), ("s", t_str), ("state", t_enum)],
    );
    let t_list = pb.list(t_rec);
    let plan = pb.finish().unwrap();

    let ok = Value::list(vec![
        Value::record(vec![
            Value::Number(1.0),
            Value::Bool(true),
            Value::str("inline"),
            Value::str("open"),
        ]),
        Value::record(vec![
            Value::Number(-2.5),
            Value::Bool(false),
            Value::str("heap-allocated-text-value"),
            Value::str("closed"),
        ]),
    ]);
    assert!(ok.conforms(&plan, t_list));
    assert!(ok.typed(&plan, t_list));

    // Non-finite fails `conforms` but passes `typed`.
    let nan_list = Value::list(vec![Value::record(vec![
        Value::Number(f64::NAN),
        Value::Bool(true),
        Value::str("x"),
        Value::str("open"),
    ])]);
    assert!(!nan_list.conforms(&plan, t_list));
    assert!(nan_list.typed(&plan, t_list));

    // Invalid enum variant rejected.
    let bad_enum = Value::list(vec![Value::record(vec![
        Value::Number(1.0),
        Value::Bool(true),
        Value::str("x"),
        Value::str("other"),
    ])]);
    assert!(!bad_enum.conforms(&plan, t_list));

    // Wrong field count or wrong element kind rejected.
    let short_rec = Value::list(vec![Value::record(vec![Value::Number(1.0)])]);
    assert!(!short_rec.conforms(&plan, t_list));
    let wrong_kind = Value::list(vec![Value::Number(1.0)]);
    assert!(!wrong_kind.conforms(&plan, t_list));
}

#[test]
fn record_lists_keep_optional_numbers_and_bounded_enums_strict() {
    let mut b = PlanBuilder::new(0, 1);
    let number = b.primitive(TypeKind::Number);
    let optional = b.option(number);
    let status = b.string_enum(&["open".into(), "closed".into()]);
    let states = b.list_with_maximum(status, std::num::NonZeroU32::new(1));
    let row = b.record("Row", &[("amount", optional), ("states", states)]);
    let rows = b.list(row);
    let plan = b.finish().unwrap();
    for count in [1, 4, 17] {
        let page = |amount, names: &[&str]| {
            let item = Value::record(vec![
                amount,
                Value::list(names.iter().map(|name| Value::str(name)).collect()),
            ]);
            Value::list(vec![item; count])
        };
        assert!(page(Value::NONE, &["open"]).conforms(&plan, rows));
        let nonfinite = page(Value::some(Value::Number(f64::INFINITY)), &[]);
        assert!(nonfinite.typed(&plan, rows));
        assert!(!nonfinite.conforms(&plan, rows));
        for bad in [
            page(Value::some(Value::Bool(false)), &[]),
            page(Value::NONE, &["other"]),
            page(Value::NONE, &["open", "closed"]),
        ] {
            assert!(!bad.typed(&plan, rows));
            assert!(!bad.conforms(&plan, rows));
        }
    }
}

/// A list prepares its checks once for all rows. Each row must get the answer it gets
/// when it is checked alone, on both sides of the widest prepared record.
#[test]
fn wide_record_lists_check_each_field_as_a_single_record_does() {
    for width in [16usize, 17, 127, 128, 129] {
        let mut b = PlanBuilder::new(0, 1);
        let number = b.primitive(TypeKind::Number);
        let text = b.primitive(TypeKind::String);
        let status = b.string_enum(&["open".into(), "closed".into()]);
        let optional = b.option(number);
        let tags = b.list_with_maximum(text, std::num::NonZeroU32::new(1));
        let nested = b.record("Nested", &[("n", number)]);
        let flag = b.primitive(TypeKind::Bool);
        let types = [
            number,
            status,
            optional,
            tags,
            nested,
            text,
            flag,
            b.option(flag),
            b.option(text),
        ];
        let names: Vec<_> = (0..width).map(|i| format!("f{i}")).collect();
        let fields: Vec<_> = (names.iter().zip(types.into_iter().cycle()))
            .map(|(name, ty)| (name.as_str(), ty))
            .collect();
        let row = b.record("Row", &fields);
        let rows = b.list(row);
        let plan = b.finish().unwrap();

        let good = [
            Value::Number(1.0),
            Value::str("open"),
            Value::NONE,
            Value::list(vec![Value::str("a")]),
            Value::record(vec![Value::Number(1.0)]),
            Value::str("text"),
            Value::Bool(false),
            Value::some(Value::Bool(true)),
            Value::some(Value::str("present")),
        ];
        let bad = [
            Value::Number(f64::NAN),
            Value::str("other"),
            Value::some(Value::str("1")),
            Value::list(vec![Value::str("a"), Value::str("b")]),
            Value::record(vec![Value::Bool(true)]),
            Value::Unit,
            Value::Number(0.0),
            Value::some(Value::str("true")),
            Value::some(Value::Bool(false)),
        ];
        let valid: Vec<_> = good.iter().cloned().cycle().take(width).collect();
        assert!(Value::list(vec![]).conforms(&plan, rows));
        assert!(Value::list(vec![Value::record(valid.clone()); 2]).conforms(&plan, rows));
        let valid_row = Value::record(valid.clone());
        assert!(Value::list(vec![valid_row.clone(); 17]).conforms(&plan, rows));
        for at in 0..width {
            let mut fields = valid.clone();
            fields[at] = bad[at % bad.len()].clone();
            let wrong = Value::record(fields);
            assert!(!wrong.conforms(&plan, row));
            let typed = wrong.typed(&plan, row);
            for count in [1, 16] {
                let mut values = vec![valid_row.clone(); count];
                values.push(wrong.clone());
                let list = Value::list(values);
                assert!(!list.conforms(&plan, rows), "field {at} of {width}");
                assert_eq!(list.typed(&plan, rows), typed, "field {at} of {width}");
            }
        }
        for fields in [
            &valid[..width - 1],
            &[valid.clone(), valid.clone()].concat(),
        ] {
            assert!(!Value::list(vec![Value::record(fields.to_vec())]).conforms(&plan, rows));
        }
    }
}

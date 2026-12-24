use exact_core_plan::{BindingKey, LineHeights};
use exact_kernel_style::StyleId;
use exact_plan::{BindingsRow, Plan, Value};

fn height(plan: &Plan) -> BindingsRow {
    plan.bindings
        .iter()
        .find(|b| b.is_style(StyleId::LineHeight))
        .unwrap()
}

#[test]
fn shared_write_ranges_retain_closed_calculated_heights() {
    use std::fmt::Write;
    let mut source = String::from("component App:\n  state height = \"20px\"\n");
    for i in 0..15 {
        writeln!(source, "  state width{i} = 0").unwrap();
    }
    source.push_str("  action grow:\n");
    for i in 0..15 {
        writeln!(source, "    width{i} = 1").unwrap();
    }
    source.push_str(
        r#"    height = "calc(3rem + 2px)"
  view:
    text "A" line-height=height
"#,
    );
    let mut plan = contract::compile(&source).unwrap();
    let row = plan.actions[0].clone();
    assert_eq!(row.writes.len, 16);
    for _ in 1..512 {
        plan.actions.push(row.clone());
    }
    let mut plan = Plan::decode(&plan.encode()).unwrap();
    let mut values = Vec::new();
    exact_core_plan::closed_values(&plan, &height(&plan), |v| {
        values.push(v);
        Some(())
    })
    .unwrap();
    assert_eq!(values.len(), 2);
    assert_eq!(values, ["20px", "calc(3rem + 2px)"].map(Value::str));

    // A second entry point shares the suffix after the first numeric store.
    let body = &mut plan.actions[511].body;
    body.offset += 14;
    body.len -= 14;
    let plan = Plan::decode(&plan.encode()).unwrap();
    let (choices, closed) = LineHeights::known(&plan, &height(&plan));
    assert!(!closed);
    assert!(choices.contains(&Value::str("calc(3rem + 2px)")));
}

#[test]
fn action_only_fragments_supply_both_height_choices_after_mount() {
    for (fragment, expr) in [
        ("calc(2rem + ", r#"part + (tall ? "6px)" : "2px)")"#),
        (
            "px)",
            r#"(tall ? "calc(2rem + 6" : "calc(2rem + 2") + part"#,
        ),
    ] {
        let plan = contract::compile(&format!(
            r#"component App:
  state piece: string? = none
  state tall = false
  action choose:
    piece = some("{fragment}")
  action chooseAndToggle:
    piece = some("{fragment}")
    tall = !tall
  view:
    text "A" line-height=(match piece {{ case some(part) => {expr}, case none => "20px" }})
"#
        ))
        .unwrap();
        let (values, closed) = LineHeights::known(&plan, &height(&plan));
        assert!(!closed);
        assert!(values.contains(&Value::str("20px")));
        let linked = exact_core_link::emit(&plan).unwrap();
        for word in ["calc(2rem + 6px)", "calc(2rem + 2px)"] {
            assert!(values.contains(&Value::str(word)), "{expr}");
            assert!(linked.contains(word), "missing {word}");
        }
    }
}

#[test]
fn optional_prefixes_join_each_suffix_only_when_present() {
    let writes = r#"  action first:
    piece = some("calc(2rem + ")
  action second:
    piece = some("calc(3rem + ")
    tall = !tall
"#;
    for actions in [writes, ""] {
        let plan = contract::compile(&format!(
            r#"component App:
  state piece: string? = none
  state tall = false
{actions}  view:
    text "A" line-height=(match piece {{ case some(p) => p + (tall ? "4px)" : "6px)"), case none => "20px" }})
"#
        ))
        .unwrap();
        let (values, complete) = LineHeights::fragments(&plan, &height(&plan));
        assert!(complete);
        if actions.is_empty() {
            assert_eq!(values, [Value::str("20px")]);
            continue;
        }
        let linked = exact_core_link::emit(&plan).unwrap();
        let mut recorded = Vec::new();
        exact_core_link::each_uikit_style(&plan, &mut |_, key| recorded.push(key.to_owned()))
            .unwrap();
        for rem in [2, 3] {
            for px in [4, 6] {
                let word = format!("calc({rem}rem + {px}px)");
                assert!(linked.contains(&word), "missing {word}");
                assert!(
                    recorded.iter().any(|key| key.contains(&word)),
                    "unrecorded {word}"
                );
            }
        }
    }
}

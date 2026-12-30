//! A plan with a shared arithmetic `fn` links on every native host.

#[test]
fn every_native_host_links_a_shared_fn() {
    let source = r#"fn score(x: number, y: number) -> number = x * 31 + y * 17 - x % 7
component App:
  state n = 3
  action grow:
    n = score(n, 1)
  view:
    button `${score(n, 2)} ${score(n, 3)}` press=grow
"#;
    let plan = contract::compile(source).unwrap();
    assert_eq!(plan.functions.len(), 1);
    assert!(!plan.uses_components_format());
    use exact_plan::{table_id, Plan};
    let bytes = plan.encode();
    assert!(Plan::decode_admitted::<{ table_id::BASE_MASK }>(&bytes).is_err());
    Plan::decode_admitted::<{ table_id::BASE_MASK | table_id::FUNCTION_MASK }>(&bytes).unwrap();
    for (host, links) in [
        (
            "AppKit",
            exact_core_link::emit_appkit(&plan, false, false, true, true),
        ),
        (
            "UIKit",
            exact_core_link::emit_uikit(&plan, false, false, true, true),
        ),
        ("Android", exact_core_link::emit(&plan)),
    ] {
        let source = links.unwrap_or_else(|e| panic!("{host}: {e}"));
        assert!(source.contains(".with_functions()"), "{host}");
        assert!(source.contains("op::call_fn"), "{host}");
        assert!(
            !source.contains("op::local,"),
            "{host} linked unused function steps"
        );
    }
    let plain = contract::compile(&source.replace("score(n, 3)", "n")).unwrap();
    assert!(plain.functions.is_empty());
    let links = exact_core_link::emit(&plain).unwrap();
    assert!(!links.contains(".with_functions()"));
    assert!(!links.contains("op::call_fn"));
}

#[test]
fn shared_arithmetic_and_field_defaults_have_independent_readers() {
    let p = contract::compile(
        r#"type Row = { pin: bool = true }
fn score(x: number, y: number) -> number = x * 31 + y * 17 - x % 7
component App:
  resource item = read() as shape Row
  state n = 3
  view:
    text `${score(n, 1)} ${score(n, 2)} ${score(n, 3)}`
"#,
    )
    .unwrap();
    let links = exact_core_link::emit(&p).unwrap();
    assert!(links.contains(".with_field_defaults()"));
    assert!(links.contains(".with_functions()"));
    exact_core_link::DYNAMIC.admit(&p).unwrap();
    let bytes = p.encode();
    let decoded = exact_plan::Plan::decode(&bytes).unwrap();
    assert_eq!(decoded.encode(), bytes);
}

#[test]
fn only_scalar_counts_link_the_string_iterator() {
    for (receiver, selected) in [("Array.from(draft)", true), ("draft", false)] {
        let plan = contract::compile(&format!(
            r#"component App:
  state draft = ""
  view:
    text ({receiver}.length <= 500).toString()
"#
        ))
        .unwrap();
        assert_eq!(plan.scalar_counts.len(), usize::from(selected));
        exact_core_link::DYNAMIC.admit(&plan).unwrap();
        for links in [
            exact_core_link::emit_appkit(&plan, false, false, true, true),
            exact_core_link::emit_uikit(&plan, false, false, true, true),
            exact_core_link::emit(&plan),
        ] {
            assert_eq!(links.unwrap().contains("op::count_scalars"), selected);
        }
    }
}

#[test]
fn scalar_counts_guard_numeric_and_named_rotations() {
    let plan = contract::compile(
        r#"component App:
  state draft = "𠮷"
  view:
    column:
      text "Turn" rotate=(Array.from(draft).length <= 500 ? 0 : 15)
      text "Reset" rotate=(Array.from(draft).length <= 500 ? "none" : "15deg")
"#,
    )
    .unwrap();
    exact_core_link::emit_appkit(&plan, false, false, true, true).unwrap();
    exact_core_link::emit_uikit(&plan, false, false, true, true).unwrap();
    exact_core_link::emit_android(&plan).unwrap();
}

/// Compile for a host, where a repeated general `fn` is one body.
fn compile_for(name: &str, target: &str, source: &str) -> exact_plan::Plan {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("fns-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("app.contract");
    std::fs::write(&path, source).unwrap();
    match contract::compile_path_ported_for_target(&path, target) {
        Ok(contract::PortCompiled::Ordinary(plan, _)) => plan,
        Ok(_) => panic!("{name}: no collection was declared"),
        Err(e) => panic!("{name}: {e:?}"),
    }
}

/// A `fn` over text, long enough that three calls are worth one body.
fn weight() -> String {
    let arms: Vec<_> = (0..60)
        .map(|i| format!("(kind.toLowerCase() == \"k{i}\" && tier != \"t{i}\" ? amount * {i} : 1)"))
        .collect();
    format!(
        "fn weight(kind: string, tier: string, amount: number) -> number = {}\nfn heavy(kind: string, tier: string, amount: number) -> bool = {} > 70\n",
        arms.join(" + "),
        arms.join(" + ")
    )
}

/// Every place that takes a computed number or boolean takes a shared `fn` where it takes
/// the same `fn` written out.
#[test]
fn a_shared_general_fn_links_wherever_its_expansion_does() {
    let views = [
        "column width=N height=N",
        "column opacity=(N / 70)",
        "column z-index=N flex-grow=N",
        "column rotate=N scale=(N / 70)",
        "column min-width=N max-height=N top=N aspect-ratio=N",
        "text \"a\" font-size=N line-height=N letter-spacing=N",
        "text \"a\" font-weight=N line-clamp=N",
        "column background-color=(B ? \"red\" : \"blue\")",
        "column display=(B ? \"flex\" : \"none\")",
        "column border-style=\"solid\" border-width=(B ? 2 : 1)",
        "text \"a\" font-weight=(B ? 700 : 400)",
        "column flex-direction=(B ? \"row\" : \"column\")",
        "column filter=(B ? \"blur(2px)\" : \"none\")",
        "column rotate=(B ? \"15deg\" : \"none\")",
        "column visibility=(B ? \"hidden\" : \"visible\")",
        "column pointer-events=(B ? \"none\" : \"auto\") aria-hidden=B",
        "button \"Go\" disabled=B aria-pressed=B press=go",
        "progress value=N max=100 aria-label=\"p\"",
        "if B:\n        text \"shown\"",
        "for i in range(N) key=i:\n        text `${i}`",
    ];
    let mut linked = 0;
    for (i, view) in views.iter().enumerate() {
        let form = if view.contains('B') {
            "heavy"
        } else {
            "weight"
        };
        let call = |kind: &str| format!("{form}(\"{kind}\", tier, amount)");
        let fill = |kind: &str| view.replace(['N', 'B'], &call(kind));
        let source = format!(
            "{}component App:\n  state tier = \"t1\"\n  state amount = 3\n  state last = \"\"\n  action go:\n    last = `${{{}}}`\n    amount = amount + 1\n  view:\n    column:\n      {}\n      {}\n      text last\n",
            weight(), call("k3"), fill("k1"), fill("k2")
        );
        let inline = contract::compile(&source).unwrap();
        assert!(inline.functions.is_empty());
        let shared = compile_for(&i.to_string(), "ios", &source);
        assert_eq!(shared.functions.len(), 1, "{view}");
        assert!(shared.encode().len() * 2 < inline.encode().len(), "{view}");
        use exact_core_link::{emit_android, emit_appkit, emit_uikit, DYNAMIC};
        let links = |p| {
            [
                emit_appkit(p, false, false, true, true).err(),
                emit_uikit(p, false, false, true, true).err(),
                emit_android(p).err(),
                DYNAMIC.admit(p).err().map(|e| format!("{e:?}")),
            ]
        };
        for (before, after) in links(&inline).into_iter().zip(links(&shared)) {
            linked += usize::from(before.is_none());
            assert!(before.is_some() || after.is_none(), "{view}: {after:?}");
        }
    }
    assert!(linked > 3 * views.len(), "{linked} links");
}

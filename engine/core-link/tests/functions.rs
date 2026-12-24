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
    }
    let plain = contract::compile(&source.replace("score(n, 3)", "n")).unwrap();
    assert!(plain.functions.is_empty());
    let links = exact_core_link::emit(&plain).unwrap();
    assert!(!links.contains(".with_functions()"));
    assert!(!links.contains("op::call_fn"));
}

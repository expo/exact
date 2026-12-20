//! A plan with a shared arithmetic `fn` links on every native host.

/// Each host refused every `table.functions` row.
#[test]
fn every_native_host_links_a_shared_fn() {
    let plan = contract::compile(
        "fn sq(x: number) -> number = x * x\ncomponent App:\n  state n = 3\n  action grow:\n    n = sq(n)\n  view:\n    button `${sq(n)}` press=grow\n",
    )
    .unwrap();
    assert_eq!(plan.functions.len(), 1);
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
        assert!(links.is_ok(), "{host}: {links:?}");
    }
}

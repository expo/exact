//! The admission table's `guards` block is held by a product whose plan has a guard that
//! calls, and by no other.
use super::*;

/// The function that knows the block's rows.
const BLOCK: &[&str] = &["exact_core_plan", "code", "guard_call"];

/// The engine's Hello has no guard and holds no byte of the block. The carried product with
/// the block selected, whose plan computes a value but has no guard that calls, is refused by
/// the block's name.
#[test]
#[ignore = "links release products and reads their maps"]
fn the_guards_block_is_held_only_where_it_is_selected() {
    let hello = engine_product("adapter_hello");
    assert_eq!(
        hello.family(BLOCK),
        0,
        "engine hello holds the guards block"
    );
    let scope = &["exact_core_plan", "display_scope", "display_in_scope"];
    let colour = engine_product("adapter_colour");
    let panel = PRODUCTS.iter().find(|p| p.name == "panel").unwrap();
    let guarded = product("product_panel", &plan(panel.contract).encode());
    assert_ne!(
        guarded.family(scope),
        0,
        "panel lacks the display scope check"
    );
    assert_eq!(colour.family(scope), 0, "colour has no bound display");
    // The route panel and virtualized list have keyed regions without component calls.
    let list = engine_product("adapter_list");
    for (product, map) in [("panel", &guarded), ("list", &list)] {
        for name in ["use_frames", "component_scopes", "reachable_outlets"] {
            assert_eq!(
                map.family(&["exact_core_regions", "template", "components", name]),
                0,
                "{product} holds the component frame lookup {name}"
            );
        }
    }
    // A button is laid out as HTML's only where the plan has one with a box.
    let button = &["exact_layout_block", "button"];
    assert_eq!(guarded.family(button), 0, "panel has no button");
    assert_ne!(list.family(button), 0, "list lacks its button's layout");
    let carried = PRODUCTS.iter().find(|p| p.name == "carried").unwrap();
    let seeded = product("seed_carried_guards", &plan(carried.contract).encode());
    println!(
        "seeded carried: {} B of the guards block",
        seeded.family(BLOCK)
    );
    let refused = refusals("carried", &seeded);
    let held = "carried holds exact_core_plan::code::guard_call ";
    assert!(refused.iter().any(|r| r.starts_with(held)), "{refused:#?}");
}

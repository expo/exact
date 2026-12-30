//! A store can return a word that the app never writes. It costs the styles that read it, and
//! the app opens.
use super::*;
use exact_core_plan::RootSettings;
use exact_plan::{SlotsId, Value};
use std::sync::Arc;

struct Words;
impl RootSettings for Words {
    fn load(&self, plan: &Plan, id: SlotsId) -> Option<Value> {
        let name = plan.str(plan.slot(id).name);
        Some(Value::str(if name == "mode" { "grid" } else { "nope" }))
    }
    fn save(&self, _: &Plan, _: SlotsId, _: &Value) {}
}

fn accept(engine: &mut impl Engine, press: &str, name: &str) {
    let node = find(engine, press);
    assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
    assert_eq!(engine.run(), Verdict::Accepted, "{name}: {press}");
}

fn check(mut engine: impl Engine, name: &str) {
    engine.open("/").unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let mut scene = Snapshot::default();
    // The words stay unreadable while another state changes, then the app writes its own.
    for (press, hidden) in [("", false), ("add", false), ("hide", true)] {
        if !press.is_empty() {
            accept(&mut engine, press, name);
        }
        drain_scene(&mut engine, &mut scene);
        for id in ["plain", "keyed"] {
            let node = find(&mut engine, id);
            assert_eq!(scene.display_none(node), hidden, "{name}: {id} {press}");
            let height = scene.item(node).unwrap().node.height;
            assert_eq!(height > 0., !hidden, "{name}: {id} {press}");
        }
    }
}

macro_rules! products {
    ($check:ident, $fixture:literal, $column:ident: $($name:literal)*) => {{
        let plan = include_bytes!(concat!(env!("OUT_DIR"), "/", $fixture, ".plan"));
        let plan = Plan::decode(plan).unwrap();
        $({
            const L: Links =
                include!(concat!(env!("OUT_DIR"), "/", $fixture, ".", $name, ".rs"));
            let mut product = CoreEngine::<
                { L.data.is_some() },
                { edits(&L) },
                { routes(&L) },
                { L.selection() },
            >::product(&plan, 7, measured(), L.in_column(StyleColumn::$column))
            .unwrap();
            product.set_root_settings(Arc::new(Words));
            $check(product, $name);
        })*
        plan
    }};
    ($check:ident, $fixture:literal) => {{
        let plan = products!($check, $fixture, Web: "generic" "android" "ios" "mac");
        let mut full = CoreEngine::new(&plan, 7, measured()).unwrap();
        full.set_root_settings(Arc::new(Words));
        $check(full, "full");
    }};
}

#[test]
fn an_unknown_saved_word_costs_its_style_and_not_the_app() {
    products!(check, "saved-word");
}

/// The row has no paint, so its product has no table of mounted styles.
#[test]
fn a_saved_display_without_a_solver_is_left_unset_in_a_row_without_paint() {
    products!(check, "saved-display");
}

/// A text needs no flex solver, so this product links none and the app still writes `flex`.
#[test]
fn a_text_takes_a_flex_display_in_a_product_without_the_flex_solver() {
    fn check(mut engine: impl Engine, name: &str) {
        engine.open("/").unwrap();
        let mut scene = Snapshot::default();
        for (press, hidden) in [("hide", true), ("show", false)] {
            accept(&mut engine, press, name);
            drain_scene(&mut engine, &mut scene);
            for id in ["plain", "keyed"] {
                let node = find(&mut engine, id);
                assert_eq!(scene.display_none(node), hidden, "{name}: {id} {press}");
            }
        }
    }
    products!(check, "saved-text");
}

/// The iOS colour reader clears a border to a transparent one. A build with
/// `--cfg exact_no_scene_colours` has that reader on every host.
#[test]
fn an_unreadable_colour_after_a_cleared_one_is_left_unset() {
    fn check(mut engine: impl Engine, name: &str) {
        engine.open("/").unwrap();
        accept(&mut engine, "toggle", name);
        accept(&mut engine, "toggle", name);
    }
    products!(check, "cleared-style");
}

#[cfg(exact_native)]
#[test]
fn an_unreadable_symbol_level_after_none_is_left_unset() {
    fn check(mut engine: impl Engine, name: &str) {
        engine.open("/").unwrap();
        for press in ["spoil", "set"] {
            accept(&mut engine, press, name);
        }
        let node = find(&mut engine, "spoil");
        assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
        assert_eq!(engine.run(), Verdict::CommitRefused, "{name}");
    }
    products!(check, "cleared-level", Ios: "ios");
}

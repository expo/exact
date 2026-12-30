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

fn check(mut engine: impl Engine, name: &str) {
    engine.open("/").unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let mut scene = Snapshot::default();
    // The words stay unreadable while another state changes, then the app writes its own.
    for (press, hidden) in [("", false), ("add", false), ("hide", true)] {
        if !press.is_empty() {
            let node = find(&mut engine, press);
            assert_eq!(engine.post(Event::Press { node }), Verdict::Queued);
            assert_eq!(engine.run(), Verdict::Accepted, "{name}: {press}");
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
    ($fixture:literal: $($name:literal)*) => {{
        let plan = include_bytes!(concat!(env!("OUT_DIR"), "/", $fixture, ".plan"));
        let plan = Plan::decode(plan).unwrap();
        let mut full = CoreEngine::new(&plan, 7, measured()).unwrap();
        full.set_root_settings(Arc::new(Words));
        check(full, "full");
        $({
            const L: Links =
                include!(concat!(env!("OUT_DIR"), "/", $fixture, ".", $name, ".rs"));
            let mut product = CoreEngine::<
                { L.data.is_some() },
                { edits(&L) },
                { routes(&L) },
                { L.selection() },
            >::product(&plan, 7, measured(), L.in_column(StyleColumn::Web))
            .unwrap();
            product.set_root_settings(Arc::new(Words));
            check(product, $name);
        })*
    }};
}

#[test]
fn an_unknown_saved_word_costs_its_style_and_not_the_app() {
    products!("saved-word": "generic" "android" "ios" "mac");
}

/// The row has no paint, so its product has no table of mounted styles.
#[test]
fn a_saved_display_without_a_solver_is_left_unset_in_a_row_without_paint() {
    products!("saved-display": "generic" "android" "ios" "mac");
}

use exact_core_plan::{literal_text, node_bindings, BindingKey};
use exact_plan::Plan;
use exact_schema::{NodeType, PropId};
use std::collections::BTreeSet;

pub fn single_date(plan: &Plan, node: &exact_plan::NodesRow) -> bool {
    node.node_type == NodeType::Control as u8
        && literal_text(plan, node, PropId::Type) == Some("date")
        && !node_bindings(plan, node).any(|b| b.is_prop(PropId::Multiple))
}

pub fn date_button(plan: &Plan) -> bool {
    plan.nodes.iter().any(|node| single_date(plan, &node))
}

pub fn date_languages(plan: &Plan) -> BTreeSet<String> {
    let mut languages = BTreeSet::new();
    if date_button(plan) {
        // The request carries the tag as the style keeps it.
        let mut capture = |tag: &str| {
            let tag = exact_schema::Language::parse(tag).tag().to_owned();
            languages.insert(tag);
        };
        capture("");
        for table in &plan.locales {
            capture(plan.str(table.name));
        }
        for binding in plan.bindings.iter().filter(|b| b.is_prop(PropId::Lang)) {
            exact_core_plan::closed_string_words(plan, &binding, &mut capture);
        }
    }
    languages
}

pub use exact_core_plan::control_limits;

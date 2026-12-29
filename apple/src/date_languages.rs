use exact_core_plan::{literal_text, node_bindings, BindingKey};
use exact_plan::{NodesId, Plan};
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

/// A limit can reach a control on the control itself or through any of its mounts.
pub fn control_limits(
    plan: &Plan,
    mounts: &exact_core_plan::Mounts<'_>,
    measured: impl Fn(usize, &exact_plan::NodesRow) -> bool,
) -> BTreeSet<u8> {
    use exact_schema::MaxTextSize;
    let mut limits = BTreeSet::new();
    let limit = exact_schema::StyleId::MaxTextSize;
    if !plan.bindings.iter().any(|b| b.is_style(limit)) {
        return limits;
    }
    let mut owners = BTreeSet::new();
    for (i, node) in plan.nodes.iter().enumerate() {
        if measured(i, &node) {
            owners.insert(NodesId(i as u32));
            owners.extend(mounts.ancestors(&node));
        }
    }
    let bindings = owners
        .into_iter()
        .flat_map(|id| node_bindings(plan, &plan.node(id)));
    for binding in bindings.filter(|b| b.is_style(limit)) {
        let closed = exact_core_plan::closed_string_words(plan, &binding, |word| {
            limits.extend(MaxTextSize::from_name(word).map(|size| size as u8));
        });
        if !closed {
            limits.extend(MaxTextSize::ALL.map(|size| size as u8));
        }
    }
    limits.remove(&0);
    limits
}

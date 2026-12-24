//! Keyboard activation uses the same click as a pointer (LLP 1172.011 E6).
use crate::{
    plan::Plan,
    projection::{nodes, props},
};
use exact_kernel_style::{NodeType, PropId};
use exact_plan::{EventKind, NodesId, NodesRow};

pub(crate) fn widget(plan: &Plan, node: &NodesRow) -> bool {
    node.node_type != NodeType::Pressable as u8
        && plan.events(node).any(|e| e == EventKind::Press)
        && crate::plan::first_prop(plan, node, PropId::Href).is_none()
        && nodes::plan_element(plan, node).is_ok_and(|(tag, _)| {
            !matches!(
                tag.as_str(),
                "button" | "a" | "input" | "textarea" | "select" | "option" | "summary"
            )
        })
}

pub(crate) fn selected(plan: &Plan) -> bool {
    plan.view_nodes().any(|(_, node)| {
        widget(plan, &node) && crate::regions::included(plan, node.parent, node.arm)
    })
}

pub(crate) fn install(root: &str) -> String {
    let mut out: String = include_str!("press-keys.js")
        .lines()
        .map(str::trim)
        .collect();
    out.push_str(&format!("({root});"));
    out
}

const STOPS: &[&str] = &["button", "link", "checkbox", "switch"];

pub(crate) fn applied(role: &str) -> Option<&'static str> {
    role.split_ascii_whitespace().find_map(|word| {
        exact_kernel_style::ARIA_ROLES
            .iter()
            .copied()
            .find(|r| r.eq_ignore_ascii_case(word))
    })
}

pub(crate) fn auto_index(plan: &Plan, site: usize) -> bool {
    !props::has_prop(plan, site, PropId::TabIndex) && widget(plan, &plan.node(NodesId(site as u32)))
}

pub(crate) fn tab_stop(role: Option<&str>) -> bool {
    role.is_some_and(|r| STOPS.contains(&r))
}

// Only a live role needs the lookup table in the page.
pub(crate) fn live_role() -> String {
    format!(
        "const $knownRole=/^({})$/i,$tabStop=/^({})$/;{}",
        exact_kernel_style::ARIA_ROLES.join("|"),
        STOPS.join("|"),
        crate::expr::Helper::PressRole.source()
    )
}

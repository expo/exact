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

const STOPS: &[&str] = &["button", "link", "checkbox", "switch"];

pub(crate) fn tab_stop(role: &str) -> bool {
    role.split_ascii_whitespace()
        .find(|word| {
            exact_kernel_style::ARIA_ROLES
                .iter()
                .any(|r| r.eq_ignore_ascii_case(word))
        })
        .is_some_and(|role| STOPS.iter().any(|stop| role.eq_ignore_ascii_case(stop)))
}

pub(crate) fn auto_index(plan: &Plan, site: usize) -> bool {
    !props::has_prop(plan, site, PropId::TabIndex) && widget(plan, &plan.node(NodesId(site as u32)))
}

pub(crate) fn live_stop() -> String {
    format!(r"/^\s*({})(?:\s|$)/i.test(role)", STOPS.join("|"))
}

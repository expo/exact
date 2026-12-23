//! Native action callbacks that carry no touch must not look like keyboard presses.
use exact_core_plan::{ancestor_nodes, closed_string_words, node_bindings, BindingKey};
use exact_kernel_style::PropId;
use exact_plan::{ActionsId, EventKind, NodesRow, Plan};

pub(super) fn unsupported(
    plan: &Plan,
    readers: &[ActionsId],
    target: &str,
) -> Option<(usize, &'static str)> {
    let has = |node: &NodesRow, prop| node_bindings(plan, node).any(|b| b.is_prop(prop));
    let can_be = |node: &NodesRow, prop, word: &str| {
        node_bindings(plan, node)
            .filter(|b| b.is_prop(prop))
            .any(|b| {
                let mut found = false;
                !closed_string_words(plan, &b, |s| found |= s == word) || found
            })
    };
    for (id, node) in exact_core_plan::native_tables::listeners(plan, EventKind::Press) {
        let handlers = node.handlers.iter().map(|h| plan.handler(h));
        if !plan.takes_event_record_in(handlers, EventKind::Press, 0, |id| readers.contains(&id)) {
            continue;
        }
        let parents = ancestor_nodes(plan, node.parent, node.arm);
        for parent in &parents {
            let root = plan.node(*parent);
            let role = |word| can_be(&root, PropId::AccessibilityRole, word);
            let popover = has(&root, PropId::Popover);
            let kind = if (popover || can_be(&root, PropId::SemanticTag, "dialog"))
                && role("alertdialog")
            {
                "alert action"
            } else if target != "ios" {
                continue;
            } else if popover && role("menu") {
                "menu action"
            } else if can_be(&root, PropId::ToolbarPlacement, "bottom") && role("toolbar") {
                "toolbar item"
            } else if can_be(&root, PropId::SemanticTag, "header")
                && parents
                    .iter()
                    .map(|&id| plan.node(id))
                    .find(|route| has(route, PropId::NavigationKey))
                    .is_some_and(|route| {
                        !has(&route, PropId::NavigationBar)
                            || can_be(&route, PropId::NavigationBar, "auto")
                            || can_be(&route, PropId::NavigationBar, "transparent")
                    })
            {
                "navigation item"
            } else {
                continue;
            };
            return Some((id.0 as usize, kind));
        }
    }
    None
}

//! What a plan reads or holds, for the selection beside it.

use super::*;

pub(crate) fn mac_combobox(plan: &Plan) -> bool {
    plan.nodes.iter().any(|node| {
        node.node_type == NodeType::TextInput as u8 && can_have_role(plan, &node, "combobox")
    })
}

pub(crate) fn mac_access_sets(plan: &Plan) -> bool {
    selection::has_role(plan, &["tree", "treeitem"])
        || selection::native_property(
            plan,
            &[
                PropId::AccessibilityRowCount,
                PropId::AccessibilityColCount,
                PropId::AccessibilityRowIndex,
            ],
        )
}

pub(crate) fn embeds_routes(plan: &Plan) -> bool {
    local::mounts_routes(plan)
        || plan.bindings.iter().any(|b| {
            b.kind == exact_plan::BindingKind::Prop
                && b.id == PropId::NativeViewModuleName as u16
                && selection::literal_string(plan, b.expr) == Some("route-panel")
        })
}

pub(crate) fn url_replies(plan: &Plan) -> bool {
    exact_core_plan::any_command(plan, |name, n| name == "openURL" && n == 2)
}

pub(crate) fn uses_page_zoom(plan: &Plan) -> bool {
    exact_core_plan::calls_command(plan, exact_core_plan::PAGE_ZOOM_COMMAND)
}

pub(super) fn only_blank_links(plan: &Plan) -> bool {
    use exact_apple_stamp::popovers::last_prop;
    plan.nodes.iter().all(|node| {
        last_prop(plan, &node, PropId::Href).is_none()
            || (!exact_core_plan::handles(plan, &node, EventKind::Press)
                && last_prop(plan, &node, PropId::Target)
                    .and_then(|b| selection::literal_string(plan, b.expr))
                    .is_some_and(|target| target.eq_ignore_ascii_case("_blank")))
    })
}

pub(super) fn handles(plan: &Plan, events: &[EventKind]) -> bool {
    plan.handlers.iter().any(|h| events.contains(&h.event))
}

/// Whether an element without a press listens for a double-click. It then takes the pointer
/// itself.
pub(super) fn double_clicks_unpressed(plan: &Plan) -> bool {
    exact_core_plan::native_tables::listeners(plan, EventKind::Dblclick).any(|(_, node)| {
        node.node_type != NodeType::Pressable as u8
            && !exact_core_plan::handles(plan, &node, EventKind::Press)
    })
}

/// The world of a `canvas` that names none. An app lists this name for its updates, so a plan
/// whose canvases all name a world keeps one name whatever `app.json` declares.
pub(super) fn default_world<'a>(plan: &Plan, config: &'a MacosAppConfig) -> &'a str {
    let unnamed =
        |n: exact_plan::NodesRow| n.node_type == NodeType::Canvas as u8 && n.surface.is_none();
    let world = config.default_world.as_deref();
    world
        .filter(|_| plan.nodes.iter().any(unnamed))
        .unwrap_or("world")
}

pub(super) fn has_style(plan: &Plan, id: StyleId) -> bool {
    plan.bindings.iter().any(|b| b.is_style(id))
}

/// Whether a button can have a style that AppKit draws as `look`.
pub(super) fn uses_button(plan: &Plan, look: &str) -> bool {
    plan.bindings
        .iter()
        .filter(|b| b.is_prop(PropId::ButtonStyle))
        .any(|b| {
            let mut accent = false;
            let closed = exact_core_plan::closed_words(plan, &b, |name| {
                accent |= exact_schema::button_style(name)
                    .is_some_and(|style| style.macos.trim_start_matches('~') == look);
            });
            accent || !closed
        })
}

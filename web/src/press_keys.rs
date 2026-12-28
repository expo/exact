//! Button press ownership and keyboard activation of widgets (LLP 1172.011 E6).
use crate::{
    control_emission::pick,
    plan::Plan,
    projection::{nodes, props},
};
use exact_kernel_style::{NodeType, PropId};
use exact_plan::{Code, EventKind, NodesId, NodesRow};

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

/// What the press of a `label` asks first. The browser answers a click on the text of a label with
/// a second click on its control, which reaches the label too
/// (https://html.spec.whatwg.org/multipage/forms.html#the-label-element). Only that one counts.
pub(crate) fn label(plan: &Plan, node: &NodesRow) -> &'static str {
    let label = nodes::plan_element(plan, node).is_ok_and(|(tag, _)| tag == "label");
    let controls = || {
        let mut nodes = plan.nodes.iter();
        nodes.any(|n| matches!(n.node_type, t if t == NodeType::Control as u8 || t == NodeType::TextInput as u8))
    };
    pick(
        label && controls(),
        "{const l=e.target.closest('label'),c=l?.control;if(c&&l.contains(c)&&!c.contains(e.target)&&!c.onclick&&!c.matches(':disabled'))return;}",
    )
}

pub(crate) fn install(root: &str) -> String {
    let mut out = crate::events::compact_script(include_str!("press-keys.js"));
    out.push_str(&format!("({root});"));
    out
}

/// A button in a changing branch or row can replace the one under a held pointer.
/// Include the callers of a shared component when looking for such a branch.
pub(crate) fn held(plan: &Plan, embedded: bool) -> Option<String> {
    let mut buttons = Vec::new();
    let mut disable = false;
    for (site, node) in plan.view_nodes() {
        if plan.events(&node).any(|e| e == EventKind::Press)
            && crate::regions::included(plan, node.parent, node.arm)
            && nodes::plan_element(plan, &node).is_ok_and(|(tag, _)| tag == "button")
        {
            buttons.push(site);
            disable |= props::binding(plan, site, PropId::Disabled)
                .is_some_and(|b| crate::active::inputs_change(plan, vec![b.expr]));
        }
    }
    if buttons.is_empty() || plan.regions.is_empty() {
        return None;
    }
    let changing = crate::leaving::changing_arms(plan);
    let movable = plan
        .places_of(&buttons)
        .0
        .into_iter()
        .any(|(_, arm)| plan.arm_path(arm).any(|(id, _)| changing.contains(&id)));
    movable.then(|| {
        let js = crate::routes::select_template(include_str!("held-press.js"), "disable", disable);
        let capture = if embedded {
            "{capture:true,signal:routeEmbedAc.signal}"
        } else {
            "true"
        };
        crate::events::compact_script(&js).replace("/*capture*/", capture)
    })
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

/// Whether the page can give a box that takes presses a tab stop. A role that changes can name one.
pub(crate) fn can_stop(plan: &Plan, site: usize) -> bool {
    use PropId::AccessibilityRole;
    auto_index(plan, site)
        && props::has_prop(plan, site, AccessibilityRole)
        && props::literal(plan, site, AccessibilityRole).is_none_or(|role| tab_stop(applied(&role)))
}

pub(crate) fn role_props(plan: &Plan, site: usize, code: Code, value: &str) -> Option<String> {
    // A grouped list puts listitem on the wrapper, even when the inner role changes.
    let wrapped = crate::grouped::part(plan, site).wrapper.is_some();
    if let Some(role) = crate::plan::literal_string(plan, code) {
        return (wrapped && role == "listitem").then(|| "...{}".into());
    }
    let inner = wrapped.then(|| format!("(v=>v==='listitem'?null:v)({value})"));
    if !widget(plan, &plan.node(NodesId(site as u32))) {
        return inner.map(|role| format!("role:{role}"));
    }
    crate::expr::Helper::PressRole.require(plan);
    let role = inner.as_deref().unwrap_or(value);
    let index = !props::has_prop(plan, site, PropId::TabIndex);
    Some(format!("...$pressRole({role},{index})"))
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

//! Plan predicates for AppKit products, independent of host and archive configuration.
use super::{node_props, node_styles};
pub use exact_core_plan::native_tables::{
    node_has, plan_uses_menu_placement, plan_uses_window_links,
};
use exact_core_plan::BindingKey;
use exact_core_plan::{literal_value, presentation};
use exact_plan::{EventKind, NodesId, Plan, Value};
use exact_schema::{NodeType, PropId, StyleId};

pub fn plan_uses_form_controls(plan: &Plan) -> bool {
    plan.nodes.iter().any(|n| {
        n.node_type == NodeType::Control as u8
            && !matches!(
                crate::admit::last_prop(plan, &n, PropId::Type)
                    .and_then(|b| super::literal_string(plan, b.expr)),
                Some("button" | "progress")
            )
    })
}

// The scene carries the role and selection, but no per-node appearance override.
// A custom face excludes only its own family, so custom radios can coexist with plain tabs.
pub fn plan_uses_segments(plan: &Plan, group: &str, item: &str, state: PropId) -> bool {
    if !super::native_property(plan, &[state]) {
        return false;
    }
    let mut has_group = false;
    for node in plan.nodes.iter() {
        for role in node_props(plan, &node).filter(|b| b.id == PropId::AccessibilityRole as u16) {
            let name = super::literal_string(plan, role.expr);
            if name.is_none_or(|r| r == group || r == item) {
                let custom = node_styles(plan, &node).any(|b| {
                    b.id == StyleId::Appearance as u16
                        && super::literal_string(plan, b.expr) != Some("auto")
                });
                if custom {
                    return false;
                }
                has_group |= name != Some(item);
            }
        }
    }
    has_group
}

pub fn motion(plan: &Plan) -> (bool, bool, bool) {
    let uses_timing = |id: StyleId| {
        plan.bindings.iter().any(|b| {
            b.is_style(id)
                && !literal_value(plan, &b)
                    .is_some_and(|v| v.as_str().is_some_and(|s| s.trim() == "none"))
        })
    };
    let layout = uses_timing(StyleId::LayoutTransition);
    let transitions = layout || uses_timing(StyleId::Transition);
    let transform = transitions
        || exact_core_link::plan_uses_translate(plan)
        || plan.bindings.iter().any(|b| {
            presentation::planar_rotation(plan, &b).map_or_else(
                || presentation::rotates(&b) && literal_value(plan, &b).is_none(),
                |angle| angle % 360. != 0.,
            ) || (b.is_style(StyleId::Scale)
                && !matches!(literal_value(plan, &b), Some(Value::Number(n)) if n as f32 == 1.0))
        });
    (layout, transitions, transform)
}

// An empty set requests the full range for computed weights. For literals
// include body and heading defaults, and bound the amount of work at launch.
pub fn worker_font_weights(plan: &Plan) -> Vec<u32> {
    let mut weights = std::collections::BTreeSet::from([400, 700]);
    for b in plan
        .bindings
        .iter()
        .filter(|b| b.is_style(StyleId::FontWeight))
    {
        let Some(choices) = exact_core_plan::literal_numbers(plan, &b) else {
            return Vec::new();
        };
        weights.extend(choices.into_iter().map(|n| (n as u32).clamp(100, 900)));
        if weights.len() > 9 {
            return Vec::new();
        }
    }
    weights.into_iter().collect()
}

pub fn uses_shared_editor(plan: &Plan) -> bool {
    super::fields::inputs(plan).any(|node| {
        !node_props(plan, &node).any(|b| {
            let literal = || super::literal_string(plan, b.expr);
            match PropId::from_wire(b.id) {
                Some(PropId::SemanticTag) => literal() == Some("textarea"),
                Some(PropId::Type) => literal() == Some("password"),
                Some(PropId::Multiple) => true,
                _ => false,
            }
        })
    })
}

/// A rectangular workspace page (LLP 1115.002). A scroll keeps the button-list
/// projection. A table has a fixed header and one keyed row template.
pub fn workspace_columns(p: &Plan, table: NodesId) -> Result<Vec<String>, &'static str> {
    use exact_core_plan::{enclosing_row, handles, has_press_action, node_bindings};
    let root = p.node(table);
    if root.node_type == NodeType::ScrollView as u8 {
        return Ok(Vec::new());
    }
    let literal = |id, prop| crate::admit::last_prop(p, &p.node(id), prop)?.direct_text(p);
    let tag = |id| literal(id, PropId::SemanticTag);
    let mut children = vec![Vec::new(); p.nodes.len()];
    for (index, node) in p.nodes.iter().enumerate() {
        if let Some(parent) = enclosing_row(p, &node) {
            children[parent.0 as usize].push(NodesId(index as u32));
        }
    }
    for siblings in &mut children {
        siblings.sort_by_key(|&id| p.node(id).order);
    }
    let children = |parent: NodesId| children[parent.0 as usize].as_slice();
    let Some(scroll) = root
        .parent
        .filter(|&id| p.node(id).node_type == NodeType::ScrollView as u8)
    else {
        return Err("name a scroll or a table directly inside a scroll");
    };
    if tag(table) != Some("table") || children(scroll) != [table] {
        return Err("give the workspace table its own scroll");
    }
    let &[head, body] = children(table) else {
        return Err("supply one thead and one tbody");
    };
    let (&[header], &[row]) = (children(head), children(body)) else {
        return Err("supply one header row and one keyed body row template");
    };
    if tag(head) != Some("thead")
        || tag(body) != Some("tbody")
        || tag(header) != Some("tr")
        || tag(row) != Some("tr")
        || [table, head, body, header, row]
            .iter()
            .any(|&id| has_press_action(p, &p.node(id)))
        || [head, body, header]
            .iter()
            .any(|&id| p.node(id).arm != root.arm)
        || !p.node(row).arm.is_some_and(|a| {
            let region = p.region(p.arm(a).region);
            region.kind == exact_plan::RegionKind::Each
                && region.parent == Some(body)
                && region.key.len != 0
        })
    {
        return Err("use a fixed thead and a keyed for directly inside tbody");
    }
    let headers = children(header);
    let cells = children(row);
    if headers.is_empty() || cells.len() != headers.len() {
        return Err("give each header one matching body cell");
    }
    let buttons = |cell| {
        let mut count = 0;
        let mut pending = children(cell).to_vec();
        while let Some(child) = pending.pop() {
            let node = p.node(child);
            if has_press_action(p, &node) {
                if node.parent != Some(cell) || !handles(p, &node, EventKind::Press) {
                    return Err("put each button directly inside its cell");
                }
                count += 1;
            }
            pending.extend_from_slice(children(child));
        }
        Ok(count)
    };
    let mut ids = Vec::new();
    let mut actions = 0;
    for (&th, &td) in headers.iter().zip(cells) {
        for (id, parent, kind) in [(th, header, "th"), (td, row, "td")] {
            let cell = p.node(id);
            if cell.parent != Some(parent)
                || tag(id) != Some(kind)
                || has_press_action(p, &cell)
                || node_bindings(p, &cell)
                    .any(|b| b.is_prop(PropId::ColSpan) || b.is_prop(PropId::RowSpan))
            {
                return Err("use fixed th and td cells without spans");
            }
        }
        let name = literal(th, PropId::Id)
            .filter(|s| !s.trim().is_empty() && !s.contains(char::is_control) && !ids.contains(s))
            .ok_or("give each th a distinct, nonempty literal id")?;
        ids.push(name);
        if buttons(th)? > 1 {
            return Err("give a sortable th a single button");
        }
        actions += buttons(td)?;
    }
    if actions != 1 {
        return Err("put one selection button in a body cell");
    }
    Ok(ids.into_iter().map(String::from).collect())
}

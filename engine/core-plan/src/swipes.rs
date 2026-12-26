//! The swipe actions of a row (LLP 1263.004). The plan alone answers, also without std.
use crate::{
    sites::{node_bindings, BindingKey},
    vocab::PropId,
};
use exact_plan::{BindingsRow, NodesRow, Plan};

/// The policy word of the Delete that `delete=` gives a card.
const CARD_DELETE: &str = "delete";

/// Whether `b` is a group that its author wrote with `SwipeActions`.
pub fn authored_swipe_group(plan: &Plan, b: &BindingsRow) -> bool {
    let policy = |b| Some(BindingsRow::direct_text(b, plan)?.split_once(' ')?.0);
    swipe_group(plan, b).is_some() && policy(b) != Some(CARD_DELETE)
}

pub fn swipe_group(plan: &Plan, b: &BindingsRow) -> Option<u32> {
    if b.written || !(b.is_prop(PropId::SwipeLeading) || b.is_prop(PropId::SwipeTrailing)) {
        return None;
    }
    // Lowering orders the buttons around the content. A list row's generated Delete
    // has a single id without a policy and keeps its own release rule.
    let (policy, ids) = b.direct_text(plan)?.split_once(' ')?;
    let full = matches!(policy, "full" | CARD_DELETE);
    let edge = if b.is_prop(PropId::SwipeLeading) {
        ((ids.split_whitespace().count() as u32) << 11) | (u32::from(full) << 9)
    } else {
        u32::from(full) << 10
    };
    Some(256 | edge)
}

/// Whether `node` is the scroll of a row's swipe actions.
pub fn has_swipe(plan: &Plan, node: &NodesRow) -> bool {
    node_bindings(plan, node).any(|b| b.is_prop(PropId::SwipeContent))
}

/// The place of the content among the children of a row's swipe, whose leading buttons come first.
pub fn swipe_content(plan: &Plan, id: exact_plan::NodesId) -> Option<usize> {
    let node = plan.node(id);
    has_swipe(plan, &node).then(|| {
        let groups = node_bindings(plan, &node).filter_map(|b| swipe_group(plan, &b));
        groups.map(|group| group as usize >> 11).sum()
    })
}

/// Whether a row hears its swipe actions open and close.
pub fn has_swipe_toggles(plan: &Plan) -> bool {
    let hears = |n: &NodesRow| {
        let toggle = exact_plan::EventKind::Toggle;
        n.handlers.iter().any(|h| plan.handler(h).event == toggle)
    };
    plan.nodes.iter().any(|n| hears(&n) && has_swipe(plan, &n))
}

pub fn has_swipe_groups(plan: &Plan) -> bool {
    plan.bindings
        .iter()
        .any(|b| swipe_group(plan, &b).is_some())
}

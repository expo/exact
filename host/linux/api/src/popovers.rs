//! Popovers that an action opens or closes, and the `toggle` that a popover hears (LLP 1231.000).
use exact_core_plan::{
    any_command, has_role_token, native_tables::binding_uses_menu_placement, node_bindings,
    BindingKey,
};
use exact_plan::{bytecode::instructions_of, EventKind, NodesRow, Opcode, Plan, StrId};
use exact_schema::PropId;

pub(super) const REFUSAL: &str = "This Linux window cannot open or close a popover from an action. A window that shows a collection, live activities, server regions or a game has none, and one with signed updates needs compiled app code such as `app.rs`. Open the popover from a button with `popovertarget`, close it with `popovertargetaction=\"hide\"`, and remove `toggle`.";

const TARGET: &str = "On Linux, give `showPopover`, `togglePopover` and `hidePopover` the `id` of an element with `popover=\"auto\"` or `popover=\"manual\"`. They do not act on a `dialog`, a hint or the menu of a status item.";

const SOURCE: &str = "No element has the `id` that `source` names. Give the element beside which the popover opens that `id`.";

const PART_OF_SOURCE: &str = "Linux opens a popover beside the whole element that `source` names. Remove `sourceRect`, `selectionStart` and `selectionEnd`, or put the `id` on a smaller element.";

const TOGGLE: &str = "Linux sends `toggle` to a panel or a menu of the page. Remove it from a `dialog`, a hint, the menu of a status item and an element without `popover`.";

fn command(name: &str) -> bool {
    matches!(name, "showPopover" | "togglePopover" | "hidePopover")
}

fn text<'a>(plan: &'a Plan, node: &NodesRow, prop: PropId) -> Option<&'a str> {
    let bound = node_bindings(plan, node).find(|b| b.is_prop(prop));
    bound?.direct_text(plan)
}

fn has(plan: &Plan, node: &NodesRow, prop: PropId) -> bool {
    node_bindings(plan, node).any(|b| b.is_prop(prop))
}

pub(super) fn used(plan: &Plan) -> bool {
    let mut bindings = plan.bindings.iter();
    any_command(plan, |name, _| command(name))
        || plan.handlers.iter().any(|h| h.event == EventKind::Toggle)
        || bindings
            .any(|b| b.is_prop(PropId::Popovertargetaction) && b.direct_text(plan) != Some("hide"))
}

/// The literal target and source of each command. `None` is a computed name, or no source.
fn commands(plan: &Plan) -> Result<Vec<[Option<&str>; 2]>, String> {
    let mut found = Vec::new();
    for row in plan.actions.iter() {
        // The texts that the last instructions put on the stack. Any other instruction can compute
        // a value, and so can a jump that lands between them.
        let mut last = Vec::new();
        let mut joins = std::collections::BTreeSet::new();
        for ins in instructions_of(plan.code_at(row.body)) {
            let ins = ins.map_err(|e| format!("{e:?}"))?;
            if joins.remove(&ins.pc) {
                last.clear();
            }
            let word = || plan.str(StrId(ins.args[0] as u32));
            match ins.op {
                Opcode::Str => {
                    last.push(Some(word()));
                    continue;
                }
                Opcode::None => {
                    last.push(None);
                    continue;
                }
                Opcode::Jump | Opcode::JumpIfFalse | Opcode::JumpIfNone => {
                    joins.insert(ins.args[0] as usize);
                }
                Opcode::Command if command(word()) => {
                    let mut name = || last.pop().flatten();
                    // The two names come last, after the part of the source.
                    found.push(match ins.args[1] {
                        1 => [name(), None],
                        2 => {
                            let source = name();
                            [name(), source]
                        }
                        _ => return Err(PART_OF_SOURCE.into()),
                    });
                }
                _ => {}
            }
            last.clear();
        }
    }
    Ok(found)
}

/// Whether each command names a popover and an element of the page, and each `toggle` is on a
/// popover. `hints` holds the names that an `interestfor` has.
pub(super) fn check(plan: &Plan, hints: &std::collections::BTreeSet<&str>) -> Result<(), String> {
    let status = |node: &NodesRow| {
        node_bindings(plan, node).any(|b| binding_uses_menu_placement(plan, &b, "status"))
    };
    let status: Vec<_> = plan.nodes.iter().filter(status).collect();
    let placed = |id| {
        let mut names = status.iter().map(|n| text(plan, n, PropId::Popovertarget));
        names.any(|name| name == Some(id))
    };
    let opens = |node: &NodesRow| {
        let id = text(plan, node, PropId::Id);
        let role = text(plan, node, PropId::AccessibilityRole);
        has(plan, node, PropId::Popover)
            && text(plan, node, PropId::SemanticTag) != Some("dialog")
            && text(plan, node, PropId::Popover) != Some("hint")
            && !role.is_some_and(|role| has_role_token(role, "tooltip"))
            && !id.is_some_and(|id| hints.contains(id) || placed(id))
    };
    // A computed `id` can be any name.
    let named = |node: &NodesRow, name: Option<&str>| match text(plan, node, PropId::Id) {
        Some(id) => name.is_none_or(|name| name == id),
        None => has(plan, node, PropId::Id),
    };
    for [target, source] in commands(plan)? {
        if !plan.nodes.iter().any(|n| opens(&n) && named(&n, target)) {
            return Err(TARGET.into());
        }
        if source.is_some() && !plan.nodes.iter().any(|n| named(&n, source)) {
            return Err(SOURCE.into());
        }
    }
    let hears = |node: &NodesRow| {
        let mut handlers = node.handlers.iter().map(|id| plan.handler(id));
        handlers.any(|h| h.event == EventKind::Toggle)
    };
    match plan.nodes.iter().any(|n| hears(&n) && !opens(&n)) {
        true => Err(TOGGLE.into()),
        false => Ok(()),
    }
}

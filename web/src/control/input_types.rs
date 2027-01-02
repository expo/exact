//! The fixed `type` of a text field, and the spaces that a browser drops from an address.
use super::{optional, Hooks};
use crate::{plan::Plan, projection::props};
use exact_kernel_style::{NodeType, PropId};
use exact_plan::{bytecode::instructions, ActionsId, EventKind, Opcode, SlotsId, StrId};
use std::borrow::Cow;

#[derive(Default)]
pub(crate) struct InputTypes {
    pub(crate) password: bool,
    pub(super) number: bool,
    pub(super) selectable: bool,
    /// Some type is `url` or `email`.
    address: bool,
    /// Some type gives the spaces that a person types. An `email` drops them.
    spaced: bool,
}

pub(crate) fn fixed_input_types(plan: &Plan, site: usize) -> Option<InputTypes> {
    let binding = props::binding(plan, site, PropId::Type)?;
    let mut types = InputTypes::default();
    let mut include = |kind: &str| {
        let number = kind.eq_ignore_ascii_case("number");
        types.number |= number;
        types.password |= kind.eq_ignore_ascii_case("password");
        types.selectable |= !number && !kind.eq_ignore_ascii_case("email");
        types.address |= address(kind);
        types.spaced |= !kind.eq_ignore_ascii_case("email");
    };
    if let Some(kind) = props::literal(plan, site, PropId::Type) {
        include(&kind);
    } else {
        for value in crate::known_values::at_calls(plan, binding.expr)? {
            include(value.as_str()?);
        }
    }
    Some(types)
}

fn address(kind: &str) -> bool {
    kind.eq_ignore_ascii_case("url") || kind.eq_ignore_ascii_case("email")
}

/// What a browser keeps of `text` in a field of type `kind` (HTML, value sanitization algorithm).
pub(crate) fn kept_address<'t>(kind: Option<&str>, several: bool, text: &'t str) -> Cow<'t, str> {
    if !kind.is_some_and(address) || !text.contains(|c: char| c.is_ascii_whitespace()) {
        return text.into();
    }
    let strip = |part: &str| {
        let line = part.replace(['\n', '\r'], "");
        line.trim_matches(|c: char| c.is_ascii_whitespace())
            .to_owned()
    };
    if several && kind.is_some_and(|kind| kind.eq_ignore_ascii_case("email")) {
        let parts: Vec<_> = text.split(',').map(strip).collect();
        return parts.join(",").into();
    }
    strip(text).into()
}

/// Whether the field at `site` is a `url` or `email` that can be given a text with spaces. A field
/// whose state only ever takes its own input and plain literals needs no helper.
pub(super) fn drops_spaces(plan: &Plan, site: usize) -> bool {
    let Some(binding) = props::binding(plan, site, PropId::Value) else {
        return false;
    };
    if !fixed_input_types(plan, site).is_some_and(|types| types.address) {
        return false;
    }
    if let Some(text) = props::literal(plan, site, PropId::Value) {
        return spaced(&text);
    }
    match crate::bindings::stops::slot_text(plan, binding.expr) {
        Some((slot, false)) => !holds_addresses(plan, site, SlotsId(slot)),
        _ => true,
    }
}

fn spaced(text: &str) -> bool {
    text.contains(|c: char| c.is_ascii_whitespace())
}

/// Whether every write to `slot` stores a literal without spaces or a text that the field at
/// `site` already shows or can show.
fn holds_addresses(plan: &Plan, site: usize, slot: SlotsId) -> bool {
    let row = plan.slot(slot);
    if row.owner.is_some()
        || row.persist
        || [plan.router, plan.locale, plan.format].contains(&Some(slot))
        || plan.mutations.iter().any(|row| row.slot == slot)
        || !crate::plan::literal_string(plan, row.init).is_some_and(|text| !spaced(text))
    {
        return false;
    }
    plan.actions.iter().enumerate().all(|(id, action)| {
        if !action.writes.iter().any(|w| plan.write(w).slot == slot) {
            return true;
        }
        let Ok(ops) = instructions(plan.code(action.body)).collect::<Result<Vec<_>, _>>() else {
            return false;
        };
        // A store that a branch joins takes its value from either arm.
        let joined = |pc: usize| {
            ops.iter().any(|op| {
                matches!(
                    op.op,
                    Opcode::Jump | Opcode::JumpIfFalse | Opcode::JumpIfNone
                ) && op.args[0] as usize == pc
            })
        };
        ops.iter().enumerate().all(|(at, op)| {
            if op.op != Opcode::StoreSlot || op.args[0] != u64::from(slot.0) {
                return true;
            }
            let Some(load) = at.checked_sub(1).map(|at| ops[at]) else {
                return false;
            };
            !joined(op.pc)
                && match load.op {
                    Opcode::Str => !spaced(plan.str(StrId(load.args[0] as u32))),
                    Opcode::LoadParam => {
                        typed_address(plan, site, ActionsId(id as u32), load.args[0] as u32)
                    }
                    _ => false,
                }
        })
    })
}

/// Whether `parameter` only ever takes the text of an `input` or `change` of an `email` field, or
/// of the field at `own`. A field that is mounted again is given its typed spaces by the script.
fn typed_address(plan: &Plan, own: usize, action: ActionsId, parameter: u32) -> bool {
    // A component, a command, a mutation or a tool can call the action with any text.
    if !plan.component_defs.is_empty()
        || plan.result_actions().contains(&action)
        || plan.reveal_actions().contains(&action)
        || plan.selection_actions().contains(&action)
        || !plan.mutations.is_empty()
    {
        return false;
    }
    plan.nodes.iter().enumerate().all(|(site, node)| {
        let mut calls = node.handlers.iter().map(|id| plan.handler(id));
        calls.all(|handler| {
            handler.action != action
                || handler.args.len == parameter
                    && matches!(handler.event, EventKind::Input | EventKind::Change)
                    && node.node_type == NodeType::TextInput as u8
                    && (site == own && super::facts::unconditional(plan, &node)
                        || fixed_input_types(plan, site).is_some_and(|types| !types.spaced))
        })
    })
}

impl Hooks {
    /// The text of `value` that the browser keeps in `node`. The state can hold more.
    pub(crate) fn kept_text(&self, node: &str, value: String) -> String {
        if self.addresses {
            format!("controlText({node},{value})")
        } else {
            value
        }
    }

    pub(super) fn kept_script(&self) -> String {
        optional(self.addresses, || {
            crate::events::compact_script(include_str!("kept-text.js"))
        })
    }
}

//! Android colour scopes and the names reachable from an open colour declaration.
use super::{
    fixed_role_pair, parse_in_column, roles, set_binding_style, supports_colour_roles, BindingKey,
    BindingsRow, ColorValue, Column, Declaration, Plan, StyleId, StyleProps, Value,
};

/// A computed colour can return a system role through an optional argument
/// or its fallback. Resolve those names before the product's sRGB reader runs.
pub(crate) fn open_roles(
    plan: &Plan,
    binding: &BindingsRow,
    parse: exact_core_plan::StyleLink,
    arm: &mut impl FnMut(&Value, Declaration) -> Option<()>,
    android: bool,
) -> Option<()> {
    use exact_plan::{bytecode, Opcode, StrId};
    if android {
        let mut result = Some(());
        open_words(plan, binding, |word| {
            if roles::role(word).is_some()
                || plan
                    .theme
                    .iter()
                    .any(|row| plan.str(row.name).eq_ignore_ascii_case(word))
                || word.starts_with("-exact-platform-color(")
            {
                let value = Value::str(word);
                result = result.and_then(|_| arm(&value, parse(plan, binding, &value)?));
            }
        });
        return result;
    }
    let mut word = None;
    for step in bytecode::transitive_instructions(plan, &plan.code_at(binding.expr)) {
        let step = step.ok()?;
        if let Some(id) = word.take() {
            if matches!(
                step.op,
                Opcode::Return | Opcode::Jump | Opcode::DropLocal | Opcode::Some
            ) {
                let name = plan.str(id);
                if roles::role(name).is_some() {
                    let value = Value::str(name);
                    arm(&value, parse(plan, binding, &value)?)?;
                }
            }
        }
        if step.op == Opcode::Str {
            word = Some(StrId(step.args[0] as u32));
        }
    }
    Some(())
}

/// Android resolves a system caret at the field, where the palette and
/// any local accent are known. A fixed theme override still supplies a pair.
pub(crate) fn android(plan: &Plan, binding: &BindingsRow, value: &Value) -> Option<Declaration> {
    if binding.is_style(StyleId::CaretColor) && supports_colour_roles(None) {
        if let Some(role) = caret_role(plan, binding, value) {
            return Some(Declaration::Paint(
                exact_core_plan::paint::PaintOp::caret_role(role),
            ));
        }
    }
    parse_in_column(plan, binding, value, Column::Web)
}

fn caret_role(plan: &Plan, binding: &BindingsRow, value: &Value) -> Option<u8> {
    let mut patch = StyleProps::default();
    set_binding_style(&mut patch, binding, value, plan).ok()?;
    let ColorValue::Role(id) = patch.caret_color? else {
        return None;
    };
    fixed_role_pair(plan, roles::role_of(id)?.name)
        .is_none()
        .then_some(id + 1)
}

pub(crate) fn caret_follows_host(plan: &Plan, binding: &BindingsRow) -> bool {
    let mut found = false;
    let closed = exact_core_plan::binding_closed_values(plan, binding, |value| {
        found |= caret_role(plan, binding, &value).is_some();
        Some(())
    });
    if closed.is_none() {
        open_words(plan, binding, |word| {
            found |= caret_role(plan, binding, &Value::str(word)).is_some();
        });
    }
    found
}

/// Check a projected literal without treating another field or a predicate
/// in the initializer as the colour. Computed inputs stay with the reader.
pub(crate) fn invalid_initial_colour(plan: &Plan, binding: &BindingsRow) -> bool {
    use exact_kernel_style::StyleCodec::{ColorValue, KeywordColor, Paint};
    use exact_plan::{
        bytecode::instructions,
        Opcode::{Field, LoadSlot, Record, Return, Str},
        StrId, TypesId,
    };
    if !matches!(
        binding.style_id().map(StyleId::codec),
        Some(ColorValue | KeywordColor | Paint)
    ) {
        return false;
    }
    let code = plan.code_at(binding.expr);
    let mut steps = instructions(&code).flatten();
    let (Some(slot), Some(field), Some(end)) = (steps.next(), steps.next(), steps.next()) else {
        return false;
    };
    if (slot.op, field.op, end.op) != (LoadSlot, Field, Return) {
        return false;
    }
    let code = plan.code_at(plan.slots[slot.args[0] as usize].init);
    let entries: Vec<_> = instructions(&code).flatten().collect();
    let [values @ .., record, end] = entries.as_slice() else {
        return false;
    };
    if record.op != Record
        || end.op != Return
        || plan.type_(TypesId(record.args[0] as u32)).fields.len as usize != values.len()
        || !values.iter().all(|step| step.op == Str)
    {
        return false;
    }
    let Some(value) = values.get(field.args[0] as usize) else {
        return false;
    };
    let word = plan.str(StrId(value.args[0] as u32));
    matches!(
        parse_in_column(plan, binding, &Value::str(word), Column::Web),
        None | Some(Declaration::Invalid(_))
    )
}

/// The words an open value can take from its expression, from the state it reads, from the
/// actions that set that state and from the arguments of their handlers. A word that only a
/// predicate reads is not one of them. A word that a local keeps may be.
fn open_words(plan: &Plan, binding: &BindingsRow, mut word: impl FnMut(&str)) {
    use exact_plan::{Opcode, StrId};
    let mut bodies = vec![(binding.expr, None)];
    let mut seen = std::collections::BTreeSet::new();
    while let Some((body, slot)) = bodies.pop() {
        if !seen.insert((body.offset, slot)) {
            continue;
        }
        let code = plan.code_at(body);
        // A record constructor consumes every field. Include its inputs even
        // when another field is pushed before the record is assembled.
        let record = exact_plan::bytecode::instructions(&code)
            .any(|step| step.is_ok_and(|i| i.op == Opcode::Record));
        let mut reader = exact_plan::bytes::Reader::new(&code);
        while let Ok((op, args)) = exact_core_eval::instruction(&mut reader) {
            if !record && !becomes(&code, reader.position(), slot) {
                continue;
            }
            let id = args[0] as u32;
            match op {
                Opcode::Str => word(plan.str(StrId(id))),
                Opcode::LoadDerive => {
                    bodies.extend(plan.derives.get(id as usize).map(|row| (row.body, None)));
                }
                Opcode::LoadSlot => {
                    bodies.extend(plan.slots.get(id as usize).map(|row| (row.init, None)));
                    let sets = |i| plan.write(i).slot.0 == id;
                    for (at, action) in plan.actions.iter().enumerate() {
                        if action.writes.iter().any(sets) {
                            bodies.push((action.body, Some(id)));
                            action_arguments(plan, exact_plan::ActionsId(at as u32), |arg| {
                                bodies.push((arg, None));
                            });
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

// A shared component's handler names an action parameter. Each use supplies
// its target and may bind some arguments before the handler supplies the rest.
fn action_arguments(
    plan: &Plan,
    target: exact_plan::ActionsId,
    mut visit: impl FnMut(exact_plan::Code),
) {
    let mut actions = vec![target];
    let mut seen = std::collections::BTreeSet::new();
    while let Some(action) = actions.pop() {
        if !seen.insert(action) {
            continue;
        }
        for handler in plan.handlers.iter().filter(|h| h.action == action) {
            for arg in handler.args.iter() {
                visit(plan.arg(arg).expr);
            }
        }
        for frame in plan.component_use_frames.iter() {
            let def = plan.component_use(frame.use_id).def;
            let Some(params) = plan.def_frame(def) else {
                continue;
            };
            for (param, arg) in params.action_props.iter().zip(frame.action_args.iter()) {
                let supplied = plan.component_use_action(arg);
                if supplied.target == action {
                    actions.push(param);
                    for arg in supplied.curried.iter() {
                        visit(plan.arg(arg).expr);
                    }
                }
            }
        }
    }
}

/// Whether the value just loaded is what the code returns, or what it stores in `slot`.
fn becomes(code: &[u8], mut at: usize, slot: Option<u32>) -> bool {
    use exact_plan::Opcode;
    while let Some(rest) = code.get(at..) {
        let mut reader = exact_plan::bytes::Reader::new(rest);
        let Ok((op, args)) = exact_core_eval::instruction(&mut reader) else {
            return false;
        };
        match op {
            Opcode::Return => return slot.is_none(),
            Opcode::BindLocal => return true,
            Opcode::StoreSlot => return slot.map(u64::from) == Some(args[0]),
            Opcode::DropLocal | Opcode::Some | Opcode::JumpIfNone | Opcode::Field => {
                at += reader.position()
            }
            Opcode::Jump if args[0] > at as u64 => at = args[0] as usize,
            _ => return false,
        }
    }
    false
}

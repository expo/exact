use super::*;

// The some arm discards the bound payload. The none arm pops the option
// that JumpIfNone inspected. Both leave just their literal at Return.
pub(super) fn match_words(
    p: &Plan,
    b: &BindingsRow,
    steps: &[Step],
    ret: u64,
) -> Option<[Value; 2]> {
    use Opcode::{BindLocal, DropLocal, Jump, JumpIfNone, LoadSlot, Pop, Str, Unwrap};
    let [ref guard @ .., (decision, JumpIfNone, other), (_, Unwrap, _), (_, BindLocal, _), (_, Str, yes), (_, DropLocal, _), (_, Jump, end), (none, Pop, _), (_, Str, no)] =
        *steps
    else {
        return None;
    };
    if other != none || end != ret {
        return None;
    }
    let pair = [literal(p, Str, yes)?, literal(p, Str, no)?];
    if b.is_style(StyleId::PositionType) {
        // No edge in the scrutinee may skip the match and supply its own result.
        return guard
            .iter()
            .all(|&(_, op, to)| match op {
                Jump | JumpIfNone | Opcode::JumpIfFalse | Opcode::Filter | Opcode::Map => {
                    to <= decision
                }
                Opcode::Return => false,
                _ => true,
            })
            .then_some(pair);
    }
    let [(_, LoadSlot, slot)] = *guard else {
        return None;
    };
    let row = p.slot(SlotsId(slot as u32));
    let ty = p.type_(row.ty);
    if row.owner.is_some()
        || row.late
        || ty.kind != exact_plan::TypeKind::Option
        || ty.elem.is_none()
    {
        return None;
    }
    // Region arms use a separate table of baked alternatives.
    if !p.regions.is_empty()
        && p.nodes
            .iter()
            .filter(|n| n.arm.is_some())
            .any(|n| n.bindings.iter().any(|id| p.binding(id) == *b))
    {
        return None;
    }
    (pair[0] != pair[1]).then_some(pair)
}

pub(super) fn keyword_stores(
    p: &Plan,
    b: &BindingsRow,
    slot: SlotsId,
    code: &[u8],
) -> Option<Vec<Value>> {
    use Opcode::{Eq, Jump, JumpIfFalse, LoadSlot, StoreSlot, Str};
    if p.type_(p.slot(slot).ty).kind != exact_plan::TypeKind::String {
        return None;
    }
    let (steps, _) = decode(code)?;
    if b.is_style(StyleId::Display) {
        if external_slot(p, slot)
            || p.nodes.iter().filter(|n| n.arm.is_some()).any(|n| {
                node_bindings(p, &n).any(|b| {
                    b.is_style(StyleId::Display)
                        && direct(&p.code_at(b.expr), LoadSlot) == Some(slot.0)
                })
            })
        {
            return None;
        }
        let [(_, LoadSlot, read), (_, Str, _), (_, Eq, _), (_, JumpIfFalse, _), (_, Str, _), (_, Jump, _), (_, Str, _), (_, StoreSlot, write)] =
            steps[..]
        else {
            return None;
        };
        if read != u64::from(slot.0) || write != read {
            return None;
        }
    }
    // Each assignment must consume a complete expression. A branch from an
    // earlier assignment could otherwise enter a store with an unknown value.
    let mut values = Vec::new();
    let mut start = 0;
    for (i, &(pc, op, id)) in steps.iter().enumerate() {
        if op != StoreSlot {
            continue;
        }
        let rhs = &steps[start..i];
        if id == u64::from(slot.0) {
            branch::<0>(p, b, rhs, pc, &mut values, &mut BTreeSet::new(), 0)?;
        } else if rhs.iter().any(|&(_, op, to)| {
            matches!(
                op,
                Jump | JumpIfFalse | Opcode::JumpIfNone | Opcode::Filter | Opcode::Map
            ) && to > pc
        }) {
            return None;
        }
        start = i + 1;
    }
    Some(values)
}
pub(in crate::code) fn positions<const SELECT: u32>(
    p: &Plan,
    b: &BindingsRow,
    add: impl FnMut(Value) -> Option<()>,
) -> Option<()> {
    let mut found = Vec::new();
    let (steps, ret) = decode(&p.code_at(value_expr(p, b)?))?;
    branch::<SELECT>(p, b, &steps, ret, &mut found, &mut BTreeSet::new(), 0)?;
    found.into_iter().try_for_each(add)
}

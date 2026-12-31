use super::*;

// A short comparison against a literal costs less than keeping the slot
// in every row's scope. An empty list tests length without visiting elements.
pub(super) fn state_test(plan: &Plan, body: Code) -> bool {
    use Opcode::*;
    let mut ops = instructions(plan.code(body)).map(Result::unwrap);
    if !ops
        .next()
        .is_some_and(|i| i.op == LoadSlot && plan.slots[i.args[0] as usize].owner.is_none())
    {
        return false;
    }
    ops.enumerate().all(|(at, i)| {
        at < 8
            && match i.op {
                Field | Bool | Number | Record | None | Eq | Ne | Not | Return => true,
                Str => plan.str(exact_plan::StrId(i.args[0] as u32)).len() <= 32,
                List => i.args[0] == 0,
                _ => false,
            }
    })
}

// An aggregate like pending(add) || pending(remove) can stay true while
// either request settles. Even a conditional reader can test the aggregate
// directly when it does no list work, owns no state and cannot refuse.
pub(crate) fn pending_group(plan: &Plan, id: u32) -> bool {
    fn flags(plan: &Plan, id: u32, left: &mut usize, reads: &mut usize) -> bool {
        use Opcode::*;
        let d = &plan.derives[id as usize];
        settled_root(plan, id as usize)
            && plan.type_(d.ty).kind == TypeKind::Bool
            && instructions(plan.code(d.body))
                .map(Result::unwrap)
                .all(|op| {
                    if *left == 0 {
                        return false;
                    }
                    *left -= 1;
                    match op.op {
                        PendingMutation => {
                            *reads += 1;
                            let slot = plan.mutations[op.args[0] as usize].slot;
                            plan.slots[slot.0 as usize].owner.is_none()
                        }
                        LoadDerive => flags(plan, op.args[0] as u32, left, reads),
                        BindLocal | LoadLocal | DropLocal | Bool | Not | Jump | JumpIfFalse
                        | Return => true,
                        _ => false,
                    }
                })
    }
    if plan.facts.development
        || plan.facts.test_hooks
        || plan.mutations.len() + plan.resources.len() < 2
    {
        return false;
    }
    *checks(plan, id).pending_group.get_or_init(|| {
        let d = &plan.derives[id as usize];
        if settled_root(plan, id as usize)
            && plan.type_(d.ty).kind == TypeKind::Bool
            && status_test(plan, d.body, true)
        {
            return true;
        }
        let mut reads = 0;
        // Count each occurrence, including repeated references to a shared child.
        flags(plan, id, &mut 128, &mut reads) && reads >= 2
    })
}

/// A read of the first item or of a literal position. A negative position counts from the end.
pub(crate) fn fixed_lookup(read: &[u8]) -> Option<String> {
    fixed_position(&mut instructions(read).map(Result::unwrap).peekable())
}

pub(super) fn fixed_position(
    ops: &mut std::iter::Peekable<impl Iterator<Item = Instruction>>,
) -> Option<String> {
    let calls = |i: &Instruction, f: Stdlib| i.op == Opcode::Call && i.args[0] == f as u64;
    if ops.next_if(|i| calls(i, Stdlib::First)).is_some() {
        return Some("?.[0]".into());
    }
    let mut n = ops.next_if(|i| i.op == Opcode::Number)?.number;
    // A release can already have folded the negation into the number.
    if ops.next_if(|i| i.op == Opcode::Neg).is_some() {
        n = -n;
    }
    ops.next_if(|i| calls(i, Stdlib::At))?;
    Some(if n == f64::from(n as u32) {
        format!("?.[{}]", n as u32)
    } else {
        format!("?.at({})", exact_plan::bytecode::js_number(n))
    })
}

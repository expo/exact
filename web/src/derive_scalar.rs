use super::*;

// A present item has no dependency on the fallback. The fallback derive
// tracks its own inputs when the item is absent.
pub(super) fn item_or_derive(plan: &Plan, body: Code) -> bool {
    use Opcode::*;
    instructions(plan.code(body)).map(|i| i.unwrap().op).eq([
        LoadItem, JumpIfNone, Unwrap, BindLocal, LoadLocal, DropLocal, Jump, Pop, LoadDerive,
        Return,
    ])
}

// A short status test reads the same flags as its cache key.
pub(super) fn status_test(plan: &Plan, body: Code) -> bool {
    use Opcode::*;
    let mut flag = false;
    for (i, op) in instructions(plan.code(body)).enumerate() {
        if i >= 16 {
            return false;
        }
        match op.unwrap().op {
            PendingResource | FailedResource | PendingMutation | FailedMutation => flag = true,
            Bool | Not | JumpIfFalse | Jump | BindLocal | LoadLocal | DropLocal | Return => {}
            _ => return false,
        }
    }
    flag
}

// A single source checks its own inputs. A projection or comparison
// with a bounded literal can read that source without a second cache.
pub(super) fn row_field(plan: &Plan, body: Code) -> bool {
    use Opcode::{Eq, Field, Ge, Gt, Le, LoadDerive, Lt, Ne, Number, Return, Str};
    let mut ops = instructions(plan.code(body)).map(Result::unwrap);
    if !plan.facts.derive_cache.get() || !ops.next().is_some_and(|i| i.op == LoadDerive) {
        return false;
    }
    let mut tail = ops.peekable();
    let field = tail.next_if(|i| i.op == Field).is_some();
    while tail.next_if(|i| i.op == Field).is_some() {}
    if let Some(literal) = tail.next_if(|i| matches!(i.op, Str | Number | Opcode::None)) {
        if literal.op == Str
            && (!field || plan.str(exact_plan::StrId(literal.args[0] as u32)).len() > 32)
        {
            return false;
        }
        if !tail.next().is_some_and(|i| {
            matches!(i.op, Eq | Ne) || literal.op == Number && matches!(i.op, Lt | Le | Gt | Ge)
        }) {
            return false;
        }
    } else if !field {
        return false;
    }
    // Neither arm introduces a second read.
    if tail.next_if(|i| i.op == Opcode::JumpIfFalse).is_some() {
        let literal = |i: Instruction| matches!(i.op, Str | Opcode::Bool | Number);
        if !tail.next().is_some_and(literal)
            || !tail.next().is_some_and(|i| i.op == Opcode::Jump)
            || !tail.next().is_some_and(literal)
        {
            return false;
        }
    }
    tail.next().is_some_and(|i| i.op == Return)
        && tail.next().is_none()
        && !effects(plan, body).instance
}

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
    if plan.facts.development || plan.facts.test_hooks || plan.mutations.len() < 2 {
        return false;
    }
    *checks(plan, id).pending_group.get_or_init(|| {
        let mut reads = 0;
        // Count each occurrence, including repeated references to a shared child.
        flags(plan, id, &mut 128, &mut reads) && reads >= 2
    })
}

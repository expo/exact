//! Derive bodies that cost less to run than to look up in the cache.
use super::effects;
use crate::plan::Plan;
use exact_plan::bytecode::{instructions, Instruction};
use exact_plan::{Code, Opcode, Stdlib, TypeKind};

// A present item must not read the fallback to build a cache key. A derive
// tracks its own inputs. A resource holds its value unless a read joins pages.
pub(super) fn item_or_fallback(plan: &Plan, body: Code, joined: bool) -> bool {
    use Opcode::{
        BindLocal, DropLocal, Jump, JumpIfNone, LoadDerive, LoadItem, LoadLocal, LoadResource, Pop,
        Return, Unwrap,
    };
    let mut ops = instructions(plan.code(body)).map(Result::unwrap);
    for op in [
        LoadItem, JumpIfNone, Unwrap, BindLocal, LoadLocal, DropLocal, Jump, Pop,
    ] {
        if !ops.next().is_some_and(|i| i.op == op) {
            return false;
        }
    }
    let Some(next) = ops.next() else {
        return false;
    };
    let fallback = match next.op {
        LoadResource => plan
            .pagination(exact_plan::ResourcesId(next.args[0] as u32))
            .is_none(),
        LoadDerive => {
            let d = &plan.derives[next.args[0] as usize];
            joined
                || d.owner.is_none()
                    && crate::plan::direct(plan, d.body).is_some_and(|i| i.op == LoadResource)
        }
        _ => false,
    };
    fallback && ops.map(|i| i.op).eq([Return])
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

// A short scalar expression can cost less than comparing its enclosing list.
// An ordering can read two long strings unless one operand is numeric. A prefix,
// suffix or equality test reads no more characters than its literal has.
pub(super) fn row_scalar(plan: &Plan, body: Code, remaining: &mut usize) -> bool {
    use Opcode::*;
    let mut numeric = false;
    let mut short_text = false;
    let mut joins = Vec::new();
    instructions(plan.code(body)).all(|i| {
        if *remaining == 0 {
            return false;
        }
        *remaining -= 1;
        let i = i.unwrap();
        // The literal at the end of one arm says nothing about the other arm.
        short_text &= !joins.contains(&(i.pc as u64));
        let cheap = match i.op {
            LoadSlot | LoadItem | LoadIndex | Field | Bool | Number | Str | Not | BindLocal
            | LoadLocal | DropLocal | Jump | JumpIfFalse | Return => true,
            // A plain resource holds its value. Reading pages can assemble a list.
            LoadResource => {
                let id = exact_plan::ResourcesId(i.args[0] as u32);
                plan.pagination(id).is_none()
                    && plan.resource(id).each.is_empty()
                    && !effects(plan, body).instance
            }
            Neg | Add | Sub | Mul => !effects(plan, body).instance,
            Eq | Ne => numeric || short_text,
            Lt | Gt | Le | Ge => numeric,
            Call => {
                short_text
                    && matches!(
                        Stdlib::from_wire(i.args[0] as u8),
                        Option::Some(Stdlib::StartsWith | Stdlib::EndsWith)
                    )
            }
            LoadDerive => {
                let child = &plan.derives[i.args[0] as usize];
                child.owner.is_some()
                    && (matches!(plan.type_(child.ty).kind, TypeKind::Bool | TypeKind::String)
                        || plan.type_(child.ty).kind == TypeKind::Number
                            && !effects(plan, child.body).instance)
                    && row_scalar(plan, child.body, remaining)
            }
            _ => false,
        };
        if matches!(i.op, Jump | JumpIfFalse) {
            joins.push(i.args[0]);
        }
        numeric = matches!(i.op, Number | LoadIndex);
        short_text = i.op == Str && plan.str(exact_plan::StrId(i.args[0] as u32)).len() <= 32;
        cheap
    })
}

// A single source checks its own inputs. A projection or comparison
// with a bounded literal can read that source without a second cache.
pub(super) fn row_field(plan: &Plan, body: Code) -> bool {
    use Opcode::{Eq, Field, Ge, Gt, Le, LoadDerive, Lt, Ne, Number, Return, Str};
    let mut ops = instructions(plan.code(body)).map(Result::unwrap);
    if !plan.facts.derive_cache.get() {
        return false;
    }
    let Some(source) = ops.next().filter(|i| i.op == LoadDerive) else {
        return false;
    };
    let mut tail = ops.peekable();
    let field = tail.next_if(|i| i.op == Field).is_some();
    while tail.next_if(|i| i.op == Field).is_some() {}
    let mut text = false;
    if let Some(literal) = tail.next_if(|i| matches!(i.op, Str | Number | Opcode::None)) {
        text = literal.op == Str;
        if text && plan.str(exact_plan::StrId(literal.args[0] as u32)).len() > 32 {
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
    if !tail.next().is_some_and(|i| i.op == Return) || tail.next().is_some() {
        return false;
    }
    // An eager source registers its own local slots on every read.
    let local = effects(plan, body).instance;
    if text && (!field || local) {
        return super::eager_input(plan, source.args[0] as u32);
    }
    !local
}

// Follow the false path of an initial field test. A lowered conjunction
// can pass that false value through a local to the next test.
pub(super) fn row_guard(plan: &Plan, scope: &crate::expr::Scope, code: Code) -> Option<String> {
    use Opcode::{BindLocal, Bool, DropLocal, Field, JumpIfFalse, LoadItem, LoadLocal, Return};
    let bytes = plan.code(code);
    let mut ops = instructions(bytes).map(Result::unwrap);
    let (item, field) = (ops.next()?, ops.next()?);
    if (item.op, field.op) != (LoadItem, Field) || effects(plan, code).instance {
        return None;
    }
    let mut value = ops.next()?;
    loop {
        let bound = value.op == BindLocal;
        if bound {
            let read = ops.next()?;
            if read.op != LoadLocal || read.args[0] != 0 {
                return None;
            }
            value = ops.next()?;
        }
        if value.op != JumpIfFalse {
            return None;
        }
        let target = value.args[0] as usize;
        let saved = ops.find(|i| i.pc == target)?;
        let expected = if bound { LoadLocal } else { Bool };
        if saved.op != expected || saved.args[0] != 0 {
            return None;
        }
        if bound && ops.next()?.op != DropLocal {
            return None;
        }
        value = ops.next()?;
        if value.op == Return {
            let row = scope.item(plan, item.args[0])?;
            return Some(format!("if(!{row}[{}])return false;", field.args[0]));
        }
    }
}

//! Read the operands of a returned template without evaluating its numeric input.
use super::{calc, math, LengthTemplate};
use exact_plan::{
    bytecode::Instruction, ArmsId, Opcode as Op, Plan, Stdlib, StrId, TypeKind, TypesId,
};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Scope {
    Binding,
    Arm(Option<ArmsId>),
    Action(usize),
}

impl Scope {
    fn element(self, plan: &Plan, index: usize, op: Op, depth: u64) -> Option<TypesId> {
        let arm = match self {
            Self::Arm(arm) => arm,
            Self::Binding => {
                plan.nodes
                    .iter()
                    .find(|n| n.bindings.iter().any(|b| b.0 as usize == index))?
                    .arm
            }
            Self::Action(_) => return None,
        };
        let region = exact_core_plan::guard_source::<true>(plan, arm, depth, op)?;
        let code = plan.code_at(region.subject);
        let ty = if let Some(id) = exact_core_plan::direct(&code, Op::LoadSlot) {
            plan.slots[id as usize].ty
        } else {
            plan.derives[exact_core_plan::direct(&code, Op::LoadDerive)? as usize].ty
        };
        plan.type_(ty).elem
    }
}

#[derive(Clone, Copy)]
enum Input {
    Typed(TypesId),
    Number,
    Digits,
    Literal(StrId),
    Prefix(StrId),
    Complete(StrId, StrId),
    Invalid(StrId),
    Other,
}

pub(super) fn template<'a>(
    plan: &'a Plan,
    index: usize,
    scope: Scope,
    code: &[Instruction],
    font: bool,
) -> Result<Option<LengthTemplate<'a>>, &'static str> {
    use Input::*;
    let typed = |ty: Option<TypesId>| ty.map_or(Other, Typed);
    let mut locals = Vec::new();
    let mut stack = Vec::new();
    let mut branches = std::collections::BTreeMap::new();
    let mut callback_end = 0;
    for step in code {
        if step.pc < callback_end {
            continue;
        }
        // The other arm starts at the same depth. Contract gives both arms
        // the same type. Each returned concatenation is checked separately.
        if let Some(depth) = branches.remove(&step.pc) {
            stack.resize(depth, Other);
        }
        let id = step.args[0] as usize;
        let op = step.op;
        let call = || Stdlib::from_wire(id as u8);
        let pop = match op {
            Op::JumpIfFalse | Op::JumpIfNone => {
                if op == Op::JumpIfFalse {
                    stack.pop();
                }
                branches.insert(id, stack.len());
                continue;
            }
            Op::Jump => continue,
            Op::Pop | Op::StoreSlot => {
                stack.pop();
                continue;
            }
            Op::BindLocal => {
                locals.push(stack.pop().unwrap_or(Other));
                continue;
            }
            Op::DropLocal => {
                locals.pop();
                continue;
            }
            Op::Map | Op::Filter => {
                callback_end = id;
                1
            }
            Op::Call => call().map_or(0, |f| f.arity()),
            Op::List => id,
            Op::Record => plan.types[id].fields.len as usize,
            _ => exact_core_eval::fixed_inputs(op).unwrap_or(0),
        };
        let start = stack.len().saturating_sub(pop);
        let last = stack.last().copied().unwrap_or(Other);
        let input = match op {
            Op::Number
            | Op::Add
            | Op::Sub
            | Op::Mul
            | Op::Div
            | Op::Rem
            | Op::Neg
            | Op::LoadIndex => Number,
            Op::LoadSlot => Typed(plan.slots[id].ty),
            Op::LoadDerive => Typed(plan.derives[id].ty),
            Op::LoadResource => Typed(plan.resources[id].ty),
            Op::Record => Typed(TypesId(id as u32)),
            Op::LoadLocal => locals.get(id).copied().unwrap_or(Other),
            Op::LoadItem | Op::LoadBound => typed(scope.element(plan, index, op, step.args[0])),
            Op::LoadParam => match scope {
                Scope::Action(i) => typed(
                    plan.actions[i]
                        .params
                        .iter()
                        .nth(id)
                        .map(|p| plan.param(p).ty),
                ),
                _ => Other,
            },
            Op::Field => match last {
                Typed(ty) => typed(
                    plan.type_(ty)
                        .fields
                        .iter()
                        .nth(id)
                        .map(|f| plan.field(f).ty),
                ),
                _ => Other,
            },
            Op::Unwrap => match last {
                Typed(ty) => typed(plan.type_(ty).elem),
                _ => Other,
            },
            Op::Call if call() == Some(Stdlib::ToString) => match last {
                Number => Digits,
                Typed(ty) if plan.type_(ty).kind == TypeKind::Number => Digits,
                _ => Other,
            },
            Op::Call if call().is_some_and(|f| f.returns() == "number") => Number,
            Op::Str => Literal(StrId(id as u32)),
            Op::Concat => match (stack.get(start).copied(), last) {
                (Some(Literal(head)), right) if font || matches!(right, Digits) => Prefix(head),
                (Some(Prefix(head)), Literal(tail)) => Complete(head, tail),
                (Some(Literal(head) | Prefix(head) | Complete(head, _) | Invalid(head)), _) => {
                    Invalid(head)
                }
                _ => Other,
            },
            _ => Other,
        };
        stack.truncate(start);
        stack.push(input);
    }
    let (head, tail) = match stack.pop() {
        Some(Complete(head, tail)) => (head, Some(plan.str(tail))),
        Some(Prefix(head) | Invalid(head)) => (head, None),
        _ => return Ok(None),
    };
    let prefix = plan.str(head);
    let Some(name) = calc::math_function(prefix) else {
        return Ok(None);
    };
    if let Some(suffix) = tail {
        let tree = if font {
            calc::font_size_template(prefix, suffix)
        } else {
            math::link_segments();
            calc::box_template(prefix, suffix)
        };
        if let Some(tree) = tree {
            return Ok(Some((prefix, suffix, math::Source::Template(tree))));
        }
    }
    if font {
        Ok(None)
    } else {
        Err(name)
    }
}

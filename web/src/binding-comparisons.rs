use super::{Plan, Scope, Version};
use exact_plan::{ArmsId, Code, Opcode};

#[derive(PartialEq)]
pub(super) enum ModeTest {
    Comparison(String),
    Position(Vec<exact_plan::StrId>),
}

impl ModeTest {
    pub(super) fn is_text(&self) -> bool {
        matches!(self, Self::Comparison(test) if test.starts_with("===\""))
    }
}

// A leading list of literals cannot take its items from another branch.
// For both includes and indexOf keep the first match, so a hit at a
// different position still checks the new amount of list work.
pub(super) fn mode_test(
    plan: &Plan,
    field: bool,
    before: &[u8],
    ops: &mut std::iter::Peekable<impl Iterator<Item = exact_plan::bytecode::Instruction>>,
) -> Option<ModeTest> {
    use exact_plan::{
        Opcode::{Call, List, Number, Str},
        Stdlib, StrId,
    };
    let next = ops.peek()?;
    // Reading a numeric field can check finiteness, so retain its value.
    if matches!(next.op, Str | Opcode::None) || (!field && next.op == Number) {
        return comparison_key(plan, ops.next()?, *ops.peek()?).map(ModeTest::Comparison);
    }
    if next.op != Call
        || !matches!(
            Stdlib::from_wire(next.args[0] as u8),
            Some(Stdlib::Includes | Stdlib::IndexOf)
        )
    {
        return None;
    }
    let mut items = exact_plan::bytecode::instructions(before)
        .map(Result::unwrap)
        .peekable();
    let mut words = Vec::new();
    while let Some(word) = items.next_if(|i| i.op == Str) {
        if words.len() == 4 {
            return None;
        }
        words.push(StrId(word.args[0] as u32));
    }
    let list = items.next()?;
    (list.op == List && list.args[0] as usize == words.len() && items.next().is_none())
        .then_some(ModeTest::Position(words))
}

// Equality and inequality change together. Keep the direction and boundary
// of an ordered comparison so distinct tests fall back to the input.
fn comparison_key(
    plan: &Plan,
    literal: exact_plan::bytecode::Instruction,
    next: exact_plan::bytecode::Instruction,
) -> Option<String> {
    use exact_plan::bytecode::{js_binary_operator, js_number_literal};
    use exact_plan::Stdlib;
    use Opcode::{Eq, Ge, Gt, Le, Lt, Ne, Number, Str};
    let op = next.op;
    match (literal.op, op) {
        (Opcode::None, Eq | Ne) => Some("===null".into()),
        (Str, Eq | Ne | Opcode::Call) => {
            let text = crate::resource::quote(plan.str(exact_plan::StrId(literal.args[0] as u32)));
            if op != Opcode::Call {
                return Some(format!("==={text}"));
            }
            let method = Stdlib::from_wire(next.args[0] as u8)?;
            matches!(method, Stdlib::StartsWith | Stdlib::EndsWith)
                .then(|| format!(".{}({text})", method.name()))
        }
        (Number, Eq | Ne | Lt | Le | Gt | Ge) => {
            let operator = js_binary_operator(op).unwrap_or("===");
            Some(format!("{operator}{}", js_number_literal(literal.number)?))
        }
        _ => None,
    }
}

/// Compare the leading selections separately, keeping the guard and all
/// remaining reads as inputs. A test cannot take operands across a join.
pub(super) fn row_choices(
    plan: &Plan,
    scope: &Scope,
    derive: &exact_plan::DerivesRow,
    kind: Version,
    choices: &mut Vec<(String, String)>,
    pending: &mut Vec<(Code, Option<ArmsId>)>,
) -> Option<Code> {
    use Opcode::{Bool, Jump, JumpIfFalse, LoadDerive, LoadSlot};
    if !super::projects_rows(plan, scope, kind) {
        return None;
    }
    let arm = derive.owner?;
    let mut ops = exact_plan::bytecode::instructions(plan.code(derive.body))
        .map(Result::unwrap)
        .peekable();
    let mut end = u64::from(derive.body.len);
    let mut first = ops.next()?;
    if let Some(branch) =
        ops.next_if(|i| matches!(first.op, LoadSlot | LoadDerive) && i.op == JumpIfFalse)
    {
        end = branch.args[0];
        first = ops.next()?;
    }
    let start = first.pc as u32;
    let mut consumed = None;
    while let Some(choice) = super::row_choice(plan, scope, arm, first, &mut ops) {
        let next = ops.peek()?.pc;
        if next as u64 > end {
            break;
        }
        choices.push(choice);
        consumed = Some(next as u32);
        // A disjunction skips a literal arm before its next comparison.
        let Some(branch) = ops.next_if(|i| i.op == JumpIfFalse) else {
            break;
        };
        let jump = if ops.next_if(|i| i.op == Bool).is_some() {
            let Some(jump) = ops.next_if(|i| i.op == Jump) else {
                break;
            };
            if ops.peek()?.pc as u64 != branch.args[0] {
                break;
            }
            jump
        } else {
            branch
        };
        end = end.min(jump.args[0]);
        first = ops.next()?;
    }
    let n = consumed?;
    if start != 0 {
        pending.push((
            Code {
                len: start,
                ..derive.body
            },
            derive.owner,
        ));
    }
    Some(Code {
        offset: derive.body.offset + n,
        len: derive.body.len - n,
    })
}

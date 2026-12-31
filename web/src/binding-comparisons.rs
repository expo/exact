use crate::plan::Plan;
use exact_plan::Opcode;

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
        return comparison_key(plan, ops.next()?, ops.peek()?.op).map(ModeTest::Comparison);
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
    op: Opcode,
) -> Option<String> {
    use exact_plan::bytecode::{js_binary_operator, js_number_literal};
    use Opcode::{Eq, Ge, Gt, Le, Lt, Ne, Number, Str};
    match (literal.op, op) {
        (Opcode::None, Eq | Ne) => Some("===null".into()),
        (Str, Eq | Ne) => {
            let text = plan.str(exact_plan::StrId(literal.args[0] as u32));
            Some(format!("==={}", crate::resource::quote(text)))
        }
        (Number, Eq | Ne | Lt | Le | Gt | Ge) => {
            let operator = js_binary_operator(op).unwrap_or("===");
            Some(format!("{operator}{}", js_number_literal(literal.number)?))
        }
        _ => None,
    }
}

pub(super) fn derived_label<'a>(
    plan: &'a Plan,
    id: u32,
    ops: &mut std::iter::Peekable<impl Iterator<Item = exact_plan::bytecode::Instruction>>,
) -> Option<&'a str> {
    let text = ops.next_if(|i| i.op == Opcode::Str)?;
    let label = plan.str(exact_plan::StrId(text.args[0] as u32));
    (!label.is_empty()
        && matches!(ops.peek()?.op, Opcode::Eq | Opcode::Ne)
        && plan.type_(plan.derives[id as usize].ty).kind == exact_plan::TypeKind::String
        && crate::derive::validates(plan, id))
    .then_some(label)
}

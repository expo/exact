use crate::{expr::Scope, plan::Plan};
use exact_plan::{ArmsId, NodesId, Opcode};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Version<'a> {
    Full,
    Row(NodesId, exact_plan::RegionsId),
    Text,
    Visit { text: bool },
    Membership(&'a [String]),
    Resource,
}

impl Version<'_> {
    pub(super) fn is_view(self) -> bool {
        matches!(
            self,
            Self::Full | Self::Row(..) | Self::Text | Self::Visit { .. }
        )
    }
}

pub(super) fn projects_rows(plan: &Plan, scope: &Scope, kind: Version) -> bool {
    kind.is_view()
        && !plan.facts.development
        && scope.flat
        && !scope.root_text
        && scope.component_def.is_none()
}

// A row that reads a root list near its own position compares just that entry.
pub(super) fn row_entry(
    plan: &Plan,
    scope: &Scope,
    arm: Option<ArmsId>,
    kind: Version,
    read: &[u8],
) -> Option<String> {
    if !projects_rows(plan, scope, kind) {
        return None;
    }
    let mut read = exact_plan::bytecode::instructions(read).map(Result::unwrap);
    let index = read.next().filter(|i| i.op == Opcode::LoadIndex)?;
    let offset = crate::derive::row_offset(&mut read)?;
    let owner = scope.owner(plan, Some(arm?)).ok()?;
    if plan.region(owner.frame_region(index.args[0])?).kind != exact_plan::RegionKind::Each {
        return None;
    }
    Some(crate::derive::row_lookup(
        &owner.index(plan, index.args[0])?,
        offset,
    ))
}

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

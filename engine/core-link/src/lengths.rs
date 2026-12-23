//! Follow the strings that can reach a binding, including through state writes.
use super::{calc, math, LengthTemplate};
use exact_plan::{
    bytecode::{
        stack::{Detail, Input, StackTypes},
        Instruction,
    },
    ArmsId, Code, Opcode as Op, Plan, Stdlib, StrId, TypeKind,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Scope {
    Binding,
    Arm(Option<ArmsId>),
    Action(usize),
}

impl Scope {
    fn read(self, plan: &Plan, index: usize, step: Instruction, depth: usize) -> Option<Input> {
        let load = |op, id: u32| {
            Some(Input::Declared(match op {
                Op::LoadSlot => plan.slots.get(id as usize)?.ty,
                Op::LoadDerive => plan.derives.get(id as usize)?.ty,
                Op::LoadResource => plan.resources.get(id as usize)?.ty,
                _ => return None,
            }))
        };
        let id = step.args[0] as u32;
        match step.op {
            Op::LoadItem | Op::LoadBound => {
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
                let region =
                    exact_core_plan::guard_source::<true>(plan, arm, step.args[0], step.op)?;
                if let Some(input) = Input::direct_payload(plan, region, step.op, load) {
                    return Some(input);
                }
                let remaining = depth.checked_sub(1)?;
                let mut types = StackTypes::<0>::default();
                let (_, items) = types.trace(
                    plan,
                    &plan.code_at(region.subject),
                    |s| Self::Arm(region.arm).read(plan, index, s, remaining),
                    |_, _| {},
                )?;
                // The subject's local origins belong to its own walk.
                match types.element(plan, items)? {
                    (TypeKind::Record, Detail::Typed(ty)) => Some(Input::Declared(ty)),
                    (kind @ (TypeKind::Number | TypeKind::String | TypeKind::Bool), _) => {
                        Some(Input::Known((kind, Detail::Plain)))
                    }
                    _ => None,
                }
            }
            Op::LoadIndex => Some(Input::Known((TypeKind::Number, Detail::Plain))),
            Op::LoadParam => {
                let Self::Action(i) = self else { return None };
                let param = plan.actions[i].params.iter().nth(id as usize)?;
                Some(Input::Declared(plan.param(param).ty))
            }
            op if op != Op::LoadResource && exact_core_eval::reads_resource(op) => {
                Some(Input::Known((TypeKind::Bool, Detail::Plain)))
            }
            op => load(op, id),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Source {
    Literal(StrId),
    Load(Op, u32),
    Digits,
    Prefix(StrId),
    Template(StrId, Option<StrId>),
    Other,
}

pub(super) fn open_results(plan: &Plan, expr: Code, index: usize, font: bool) -> Vec<Source> {
    use Source::*;
    let mut output = Vec::new();
    let mut bodies = vec![(expr, None, Scope::Binding)];
    let mut seen = BTreeSet::new();
    while let Some((body, slot, scope)) = bodies.pop() {
        if !seen.insert((body.offset, slot, scope)) {
            continue;
        }
        let code = plan.code_at(body);
        let mut types = StackTypes::<0>::default();
        let mut origins = BTreeMap::new();
        let mut results = Vec::new();
        let value = types.trace(
            plan,
            &code,
            |s| scope.read(plan, index, s, exact_plan::MAX_SITE_DEPTH),
            |step, stack| {
                let id = step.args[0] as u32;
                let origin = match (step.op, stack) {
                    (Op::LoadDerive | Op::LoadSlot | Op::LoadParam, _) => Load(step.op, id),
                    (Op::StoreSlot, [.., value]) if slot == Some(id) => {
                        results.push(*value);
                        return;
                    }
                    (Op::Call, [.., (TypeKind::Number, _)])
                        if Stdlib::from_wire(id as u8) == Some(Stdlib::ToString) =>
                    {
                        Digits
                    }
                    (Op::Concat, [.., (_, left), (_, right)]) => {
                        match (source(*left, &origins), source(*right, &origins)) {
                            (Literal(head), right) if font || matches!(right, Digits) => {
                                Prefix(head)
                            }
                            (Prefix(head), Literal(tail)) => Template(head, Some(tail)),
                            (Literal(head) | Prefix(head) | Template(head, _), _) => {
                                Template(head, None)
                            }
                            _ => Other,
                        }
                    }
                    _ => return,
                };
                origins.insert(step.pc, origin);
            },
        );
        if slot.is_none() {
            results.extend(value);
        }
        let mut visited = BTreeSet::new();
        while let Some((kind, detail)) = results.pop() {
            if kind == TypeKind::Option {
                results.extend(types.element(plan, detail));
                continue;
            }
            if let Detail::Choice(i) = detail {
                if visited.insert(i) {
                    let (a, b) = types.choice(i);
                    results.extend([(kind, a), (kind, b)]);
                }
                continue;
            }
            match source(detail, &origins) {
                Load(Op::LoadDerive, id) => {
                    let row = &plan.derives[id as usize];
                    if let Some((def, prop)) = plan.component_prop(id) {
                        for site in plan.component_uses.iter().filter(|site| site.def == def) {
                            if let Some(arg) = site.args.iter().nth(prop as usize) {
                                bodies.push((plan.arg(arg).expr, None, Scope::Arm(site.arm)));
                            }
                        }
                    } else {
                        bodies.push((row.body, None, Scope::Arm(row.owner)));
                    }
                }
                Load(Op::LoadSlot, id) => {
                    let row = plan.slot(exact_plan::SlotsId(id));
                    bodies.push((row.init, None, Scope::Arm(row.owner)));
                    for (at, action) in plan.actions.iter().enumerate() {
                        if action.writes.iter().any(|i| plan.write(i).slot.0 == id) {
                            bodies.push((action.body, Some(id), Scope::Action(at)));
                        }
                    }
                }
                Load(Op::LoadParam, id) => {
                    for node in plan.nodes.iter() {
                        for h in node.handlers.iter() {
                            let handler = plan.handler(h);
                            if Scope::Action(handler.action.0 as usize) != scope {
                                continue;
                            }
                            if let Some(arg) = handler.args.iter().nth(id as usize) {
                                bodies.push((plan.arg(arg).expr, None, Scope::Arm(node.arm)));
                            }
                        }
                    }
                }
                origin => output.push(origin),
            }
        }
    }
    output
}

fn source(detail: Detail, origins: &BTreeMap<usize, Source>) -> Source {
    match detail {
        Detail::Literal(id) => Source::Literal(id),
        Detail::Source(pc) => origins.get(&pc).copied().unwrap_or(Source::Other),
        _ => Source::Other,
    }
}

pub(super) fn template(
    plan: &Plan,
    source: Source,
    font: bool,
) -> Result<Option<LengthTemplate<'_>>, &'static str> {
    let (head, tail) = match source {
        Source::Template(head, tail) => (head, tail.map(|id| plan.str(id))),
        Source::Prefix(head) => (head, None),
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

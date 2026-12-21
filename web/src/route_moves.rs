use crate::plan::Plan;
use exact_plan::{Opcode, Stdlib};

fn shortens(f: Stdlib) -> bool {
    use Stdlib::{Back, Go, Open, Reset, Select};
    matches!(f, Back | Go | Open | Select | Reset)
}

pub(crate) fn moves_router(f: Stdlib) -> bool {
    matches!(f, Stdlib::Push | Stdlib::Replace) || shortens(f)
}

#[derive(Default)]
pub(crate) struct Operations {
    pub(super) back: bool,
    pub(super) replace: bool,
    pub(super) select: bool,
    pub(crate) reset: bool,
    pub(super) shorten: bool,
    pub(super) saved: bool,
    pub(super) store: bool,
    pub(crate) top: bool,
    pub(crate) depth: bool,
    pub(crate) stack: bool,
    pub(crate) tab: bool,
    pub(crate) record: bool,
    pub(super) moves: bool,
}

fn authored<'a>(plan: &'a Plan) -> &'a Operations {
    plan.facts.route_ops.get_or_init(|| {
        let mut ops = Operations::default();
        let Some(slot) = plan.router else { return ops };
        let router = u64::from(slot.0);
        let ty = plan.slot(slot).ty;
        crate::active::visit_turns(plan, |instructions| {
            use Opcode as O;
            for (at, op) in instructions.iter().enumerate() {
                let prev = instructions[..at].last();
                let direct = prev.is_some_and(|p| p.op == O::LoadSlot && p.args[0] == router);
                // Only a direct top(nav) reads the short entry projection.
                // Field numbers also occur on unrelated records.
                if op.op != O::Call {
                    if direct
                        || prev.is_some_and(|p| match p.op {
                            O::LoadDerive => plan.derives[p.args[0] as usize].ty == ty,
                            O::Call => Stdlib::from_wire(p.args[0] as u8).is_some_and(moves_router),
                            _ => false,
                        })
                    {
                        match op.op {
                            O::Field if op.args[0] == 0 => ops.tab = true,
                            O::Field | O::BindLocal | O::Jump | O::Some | O::List | O::Record => {
                                ops.record = true
                            }
                            _ => {}
                        }
                    }
                    continue;
                }
                let Some(f) = Stdlib::from_wire(op.args[0] as u8) else {
                    continue;
                };
                ops.moves |= moves_router(f);
                ops.top |= f == Stdlib::Top && direct;
                ops.stack |= f == Stdlib::Stack || f == Stdlib::Top && !direct;
                ops.depth |= f == Stdlib::Depth;
                ops.back |= f == Stdlib::Back;
                ops.replace |= f == Stdlib::Replace;
                ops.select |= f == Stdlib::Select;
                ops.reset |= f == Stdlib::Reset;
                ops.shorten |= shortens(f);
            }
            if instructions
                .iter()
                .any(|op| op.op == O::StoreSlot && op.args[0] == router)
            {
                ops.store = true;
                ops.shorten |=
                    !ops.shorten && stores_live(plan, instructions, router, false).is_none();
                ops.saved |= !ops.saved && stores_live(plan, instructions, router, true).is_none();
            }
        });
        ops
    })
}

pub(crate) fn back_or_select(plan: &Plan) -> bool {
    let ops = authored(plan);
    ops.back || ops.select || ops.reset
}

pub(crate) fn operations(plan: &Plan) -> Operations {
    let calls = authored(plan);
    // Development can invoke route operations without an authored call.
    let dev = plan.facts.development;
    Operations {
        back: dev || calls.back,
        replace: dev || calls.replace,
        select: dev || calls.select,
        reset: dev || calls.reset,
        ..*calls
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RouterOperand {
    Other,
    Live,
    LiveMove,
}

fn merge_router_operands(values: &mut [RouterOperand], other: &[RouterOperand]) -> Option<()> {
    (values.len() == other.len()).then_some(())?;
    for (value, other) in values.iter_mut().zip(other) {
        if value != other {
            *value = RouterOperand::Other;
        }
    }
    Some(())
}

// Track only the origin of the router argument and statically join alternatives.
#[rustfmt::skip]
pub(super) fn stores_live(
    plan: &Plan,
    code: &[exact_plan::bytecode::Instruction],
    router: u64,
    allow_shrinking: bool,
) -> Option<()> {
    use RouterOperand::*;
    use exact_plan::Opcode as O;
    let mut stack: Option<Vec<RouterOperand>> = Some(Vec::new());
    let mut destinations = std::collections::BTreeMap::<usize, Vec<RouterOperand>>::new();
    for inst in code {
        if let Some(branch) = destinations.remove(&inst.pc) {
            if let Some(values) = &mut stack {
                merge_router_operands(values, &branch)?;
            } else {
                stack = Some(branch);
            }
        }
        let Some(values) = &mut stack else { continue };
        let id = inst.args[0];
        let (pop, produces) = plan.stack_effect(inst)?;
        let first = values.len().checked_sub(pop)?;
        let push = match inst.op {
            O::Call => {
                let f = Stdlib::from_wire(id as u8)?;
                let direct = values.get(first) == Some(&Live)
                    && moves_router(f)
                    && (allow_shrinking || !shortens(f));
                Some(if direct { LiveMove } else { Other })
            }
            O::LoadSlot if id == router => Some(Live),
            _ => produces.then_some(Other),
        };
        if inst.op == O::StoreSlot
            && id == router
            && values.last() != Some(&LiveMove)
            && !(allow_shrinking && values.last() == Some(&Live))
        {
            return None;
        }
        values.truncate(first);
        values.extend(push);
        if matches!(inst.op, O::StoreSlot | O::Command | O::CallActionProp | O::Send | O::Refresh | O::MoreResource | O::RetryResource) {
            values.fill(Other);
        }
        if matches!(
            inst.op,
            O::Jump | O::JumpIfFalse | O::JumpIfNone | O::Map | O::Filter
        ) {
            let target = id as usize;
            (target > inst.pc).then_some(())?;
            if let Some(incoming) = destinations.get_mut(&target) {
                merge_router_operands(incoming, values)?;
            } else {
                destinations.insert(target, values.clone());
            }
        }
        if matches!(inst.op, O::Jump | O::Map | O::Filter | O::Return) {
            stack = None;
        }
    }
    Some(())
}

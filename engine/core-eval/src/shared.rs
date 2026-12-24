//! An at-read derive runs in the frame that owns it. Its value is the same for
//! every reader there while the frame's cells, slots and items stand.
//!
//! Only [`op::load_shared_derive`] reaches this code. A scope holds the storage alone, so
//! a product whose plan has nothing to share links [`op::load_derive`] and leaves this out.
use super::*;
use alloc::{collections::BTreeSet, rc::Rc};
use core::cell::RefCell;

/// What a derive's body can read besides cells, through the derives it reads too.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Inputs {
    /// It can read an item, an index, a component prop or a slot that an arm owns.
    /// Without one, every frame of a render reads the same value.
    framed: bool,
    /// It can read an item or an index.
    pub payload: bool,
    /// The component props it can read, by derive.
    pub props: Vec<u32>,
    slots: Vec<u32>,
}

/// The inputs of a derive whose value readers can share. `None` leaves the body to each
/// read: its answer can change within one evaluation or be reported at each read, or it
/// calls nothing and costs no more than finding a kept value.
fn inputs(plan: &Plan, derive: u32) -> Option<Inputs> {
    let mut inputs = Inputs::default();
    let mut calls = false;
    let mut seen = BTreeSet::from([derive]);
    let mut pending = Vec::from([derive]);
    while let Some(id) = pending.pop() {
        let row = plan.unsettled_body(id)?;
        for step in exact_plan::bytecode::instructions_of(plan.code_at(row.body)) {
            let step = step.ok()?;
            let operand = u32::try_from(step.args[0]).ok()?;
            match step.op {
                Opcode::LoadItem | Opcode::LoadIndex | Opcode::LoadBound => {
                    inputs.framed = true;
                    inputs.payload = true;
                }
                Opcode::LoadSlot if plan.slot(SlotsId(operand)).owner.is_some() => {
                    inputs.framed = true;
                    add(&mut inputs.slots, operand);
                }
                Opcode::LoadDerive if plan.unsettled_body(operand).is_some() => {
                    if plan.component_prop(operand).is_some() {
                        inputs.framed = true;
                        add(&mut inputs.props, operand);
                    } else if seen.insert(operand) {
                        pending.push(operand);
                    }
                }
                Opcode::Call if !repeatable(Stdlib::from_wire(operand as u8)?) => return None,
                Opcode::Call | Opcode::Map | Opcode::Filter => calls |= id == derive,
                Opcode::LoadParam
                | Opcode::StoreSlot
                | Opcode::Command
                | Opcode::Send
                | Opcode::Refresh
                | Opcode::MoreResource
                | Opcode::RetryResource
                | Opcode::CallActionProp => return None,
                _ => {}
            }
        }
    }
    let owned = plan.unsettled_body(derive)?.owner.is_some();
    (calls && (owned || !inputs.framed)).then_some(inputs)
}

fn add(ids: &mut Vec<u32>, id: u32) {
    if !ids.contains(&id) {
        ids.push(id);
    }
}

/// A route verb journals each refusal, and a measured box marks its reader for the next
/// render.
fn repeatable(call: Stdlib) -> bool {
    use Stdlib::*;
    calls::pure(call)
        || matches!(
            call,
            T | Top | Stack | Depth | Params | SearchParam | Fragment | PerformanceNow
        )
}

/// Whether a plan has a derive whose value readers can share.
pub fn shares(plan: &Plan) -> bool {
    (0..plan.derives.len() as u32).any(|derive| inputs(plan, derive).is_some())
}

/// What each derive of a plan reads, by derive, found when a reader first asks.
#[derive(Default)]
pub struct Shareable(RefCell<Vec<Option<Found>>>);
type Found = Option<Rc<Inputs>>;

impl Shareable {
    fn get(&self, plan: &Plan, derive: u32) -> Found {
        let mut found = self.0.borrow_mut();
        if found.is_empty() {
            found.resize(plan.derives.len(), None);
        }
        found
            .get_mut(derive as usize)?
            .get_or_insert_with(|| inputs(plan, derive).map(Rc::new))
            .clone()
    }
}

/// A derive's value with what its evaluation read and spent.
struct Kept {
    value: Value,
    cells: BTreeSet<usize>,
    lists: usize,
    calls: usize,
    levels: usize,
}

/// The values one frame holds, in the order of their derives.
#[derive(Default)]
pub struct Shared(Vec<(u32, Rc<Kept>)>);

impl Shared {
    fn find(&self, derive: u32) -> Result<usize, usize> {
        self.0.binary_search_by_key(&derive, |(id, _)| *id)
    }
}

/// Run `body`, or answer with the value an earlier reader of the same frame left. The
/// reader subscribes to the same cells and spends the same steps either way.
pub(crate) fn read(
    f: &mut Frame<'_>,
    derive: u32,
    region: Option<u32>,
    body: impl FnOnce(&mut Frame<'_>) -> Result<Value, Trap>,
) -> Result<Value, Trap> {
    let Some(inputs) = (f.scope.shareable()).and_then(|found| found.get(f.plan, derive)) else {
        return body(f);
    };
    let frame = region.filter(|_| inputs.framed);
    if let Some(value) = kept(f, derive, frame, &inputs) {
        return Ok(value);
    }
    let (lists, calls) = (f.fuel.lists, f.fuel.calls);
    let deepest = core::mem::replace(&mut f.fuel.deepest, f.depth);
    let earlier = f.scope.reads().map(core::mem::take);
    let result = body(f);
    let cells = match (f.scope.reads(), earlier) {
        (Some(reads), Some(earlier)) => {
            let cells = core::mem::replace(reads, earlier);
            reads.extend(&cells);
            cells
        }
        _ => BTreeSet::new(),
    };
    let value = result?;
    let levels = f.fuel.deepest - f.depth;
    f.fuel.deepest = f.fuel.deepest.max(deepest);
    let kept = Kept {
        value: value.clone(),
        cells,
        lists: f.fuel.lists - lists,
        calls: f.fuel.calls - calls,
        levels,
    };
    if let Some(values) = f.scope.values(frame) {
        if let Err(at) = values.find(derive) {
            values.0.insert(at, (derive, Rc::new(kept)));
        }
    }
    Ok(value)
}

fn kept(f: &mut Frame<'_>, derive: u32, frame: Option<u32>, inputs: &Inputs) -> Option<Value> {
    let values = f.scope.values(frame)?;
    let kept = values.0[values.find(derive).ok()?].1.clone();
    // Past a limit the body runs, so the trap names the instruction that passed it.
    if f.depth + kept.levels > MAX_CALL_DEPTH
        || f.fuel.calls + kept.calls > MAX_CALLS
        || f.fuel.lists + kept.lists > MAX_LISTS
    {
        return None;
    }
    // A slot keeps its value while its frame stands. Reading it subscribes a window row
    // to it, as the body's own read does.
    for &slot in &inputs.slots {
        f.scope.slot(SlotsId(slot), 0).ok()?;
    }
    f.scope.answered(frame, inputs);
    f.fuel.lists += kept.lists;
    f.fuel.calls += kept.calls;
    f.fuel.deepest = f.fuel.deepest.max(f.depth + kept.levels);
    if let Some(reads) = f.scope.reads() {
        reads.extend(&kept.cells);
    }
    Some(kept.value.clone())
}

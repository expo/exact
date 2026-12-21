//! Android omits playback. Its dynamic paint reader still needs a parser
//! arm for each string a mounted binding can produce.
use exact_core_eval::{self as eval, Scope, Step, Trap};
use exact_plan::{BindingsId, BindingsRow, Opcode, Plan, RegionKind, SlotsId, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Arms(BTreeMap<(u16, bool), BTreeSet<String>>);

impl Arms {
    pub(super) fn insert(&mut self, p: &Plan, b: &BindingsRow, v: &Value) {
        if let Some(raw) = v.as_str() {
            let (word, alias) = super::style::guard_words(p, raw);
            let words = self.0.entry((b.id, b.written)).or_default();
            words.insert(word.into());
            if let Some(alias) = alias {
                words.insert(alias.into());
            }
        }
    }

    pub(super) fn covers(&self, p: &Plan, id: BindingsId) -> bool {
        let b = p.binding(id);
        let Some(words) = self.0.get(&(b.id, b.written)) else {
            return false;
        };
        let accepts = |v: Value| {
            matches!(v, Value::Option(None)) || v.as_str().is_some_and(|s| words.contains(s))
        };
        exact_core_plan::binding_closed_values(p, &b, |v| accepts(v).then_some(())).is_some()
            || reachable(p, id, accepts).is_some()
    }
}

// Project actions onto just the state that feeds this value. An unrelated
// counter can grow forever even when the animation alternates between two delays.
#[derive(Default, Clone)]
struct Inputs {
    slots: BTreeMap<SlotsId, Value>,
    item: Option<(usize, Value)>,
}

impl Scope for Inputs {
    fn slot(&mut self, id: SlotsId, pc: usize) -> Result<Value, Trap> {
        self.slots.get(&id).cloned().ok_or(Trap::Malformed { pc })
    }
    fn item(&self, depth: u16, pc: usize) -> Result<Value, Trap> {
        self.item
            .as_ref()
            .filter(|_| depth == 0)
            .map(|(_, v)| v.clone())
            .ok_or(Trap::BadScope { pc, depth })
    }
    fn index(&self, depth: u16, pc: usize) -> Result<Value, Trap> {
        self.item
            .as_ref()
            .filter(|_| depth == 0)
            .map(|(i, _)| Value::Number(*i as f64))
            .ok_or(Trap::BadScope { pc, depth })
    }
    fn executable(&self, _: u32) -> Option<std::rc::Rc<[Step]>> {
        None
    }
    fn cut(&self, _: Option<u32>) -> Option<u16> {
        None
    }
}

fn expression(code: &[u8], reads: &mut BTreeSet<SlotsId>) -> Option<(Vec<Step>, bool)> {
    let steps = eval::lower(code).ok()?;
    let mut row = false;
    for step in &steps {
        match Opcode::from_wire(code[step.pc])? {
            Opcode::LoadSlot => {
                reads.insert(SlotsId(step.operand as u32));
            }
            Opcode::LoadItem | Opcode::LoadIndex => row = true,
            _ => {}
        }
    }
    Some((steps, row))
}

fn reachable(p: &Plan, id: BindingsId, accepts: impl Fn(Value) -> bool) -> Option<()> {
    let expr = exact_core_plan::value_expr(p, &p.binding(id))?;
    let mut pending = BTreeSet::new();
    let (value, uses_row) = expression(&p.code_at(expr), &mut pending)?;
    let rows = if uses_row {
        let node = p
            .nodes
            .iter()
            .find(|n| n.bindings.iter().any(|i| i == id))?;
        let region = p.region(p.arm(node.arm?).region);
        if region.kind != RegionKind::Each {
            return None;
        }
        Some(expression(&p.code_at(region.subject), &mut pending)?.0)
    } else {
        None
    };

    let mut start = Inputs::default();
    let mut actions = BTreeMap::<usize, Vec<_>>::new();
    while let Some(slot) = pending.pop_first() {
        if start.slots.contains_key(&slot) {
            continue;
        }
        let row = p.slot(slot);
        if row.owner.is_some()
            || Some(slot) == p.router
            || Some(slot) == p.route_hold_slot()
            || exact_core_plan::external_slot(p, slot)
        {
            return None;
        }
        let init = eval::lower(&p.code_at(row.init)).ok()?;
        let first = eval::run(&init, p, &mut Inputs::default()).ok()?;
        start.slots.insert(slot, first);
        for (i, action) in p.actions.iter().enumerate() {
            if action.writes.iter().any(|w| p.write(w).slot == slot) {
                let rhs = assignment(&p.code_at(action.body), slot, &mut pending)?;
                actions.entry(i).or_default().push((slot, rhs));
            }
        }
    }

    // Exhaust the graph or decline the proof. Never accept a sampled prefix.
    const MAX_STATES: usize = 256;
    let mut size = eval::ValueSize::container();
    let mut states = vec![start];
    let mut cursor = 0;
    while cursor < states.len() {
        let mut input = states[cursor].clone();
        cursor += 1;
        if let Some(subject) = &rows {
            let Value::List(items) = eval::run(subject, p, &mut input).ok()? else {
                return None;
            };
            for (i, item) in items.iter().enumerate() {
                input.item = Some((i, item.clone()));
                accepts(eval::run(&value, p, &mut input).ok()?).then_some(())?;
            }
            input.item = None;
        } else {
            accepts(eval::run(&value, p, &mut input).ok()?).then_some(())?;
        }
        for writes in actions.values() {
            let mut next = input.clone();
            for (slot, expr) in writes {
                next.slots
                    .insert(*slot, eval::run(expr, p, &mut input).ok()?);
            }
            if !states.iter().any(|state| {
                state
                    .slots
                    .iter()
                    .all(|(k, v)| eval::equivalent(v, &next.slots[k]))
            }) {
                if states.len() == MAX_STATES {
                    return None;
                }
                for value in next.slots.values() {
                    size.add_value(value, 0).ok()?;
                }
                states.push(next);
            }
        }
    }
    Some(())
}

// Each assignment reads the pre-action snapshot. Isolate its expression only
// when no branch can cross an earlier store or bypass this one.
fn assignment(code: &[u8], slot: SlotsId, reads: &mut BTreeSet<SlotsId>) -> Option<Vec<Step>> {
    let mut steps = eval::lower(code).ok()?;
    let mut start = 0;
    let mut target = 0;
    let mut range = None;
    for (i, step) in steps.iter_mut().enumerate() {
        match Opcode::from_wire(code[step.pc])? {
            Opcode::Jump | Opcode::JumpIfFalse | Opcode::JumpIfNone => {
                target = target.max(step.operand as usize);
                step.operand -= start as u64;
            }
            Opcode::Map | Opcode::Filter => return None,
            Opcode::StoreSlot => {
                if target > i {
                    return None;
                }
                if step.operand == u64::from(slot.0) {
                    if range.is_some() {
                        return None;
                    }
                    range = Some(start..=i);
                    step.run = eval::op::finish;
                }
                start = i + 1;
            }
            _ => {}
        }
    }
    let rhs = steps.drain(range?).collect::<Vec<_>>();
    for step in &rhs {
        if Opcode::from_wire(code[step.pc])? == Opcode::LoadSlot {
            reads.insert(SlotsId(step.operand as u32));
        }
    }
    Some(rhs)
}

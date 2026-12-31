//! A row can ignore a changed slot only if every use compares it to this loop's key.
use super::*;
use alloc::collections::{BTreeMap, BTreeSet};
use exact_plan::{
    bytecode::{instructions_of, Instruction},
    ArmsId, Code,
};

pub(super) type Cache = RefCell<BTreeMap<(u32, usize), Option<Selection>>>;

#[derive(Default)]
pub(super) struct Deferred {
    pub defs: BTreeSet<u32>,
    pub entered: Vec<u32>,
    pub cold: Vec<u32>,
    pub args: Vec<(Code, Option<ArmsId>)>,
}

impl Forest {
    /// Which keys a change to this slot can reach. Any other read
    /// or an incomplete proof returns `None` and keeps ordinary invalidation.
    fn selects(&self, p: &Plan, region: u32, slot: usize) -> Option<Selection> {
        let r = &p.regions[region as usize];
        let key = instructions_of(p.code_at(r.key))
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        let (ret, key) = key.split_last()?;
        let (load, fields) = key.split_first()?;
        if ret.op != Opcode::Return
            || load.args[0] != 0
            || !matches!(load.op, Opcode::LoadItem | Opcode::LoadIndex)
            || !fields.iter().all(|i| i.op == Opcode::Field)
        {
            return None;
        }

        let mut late = Deferred::default();
        let mut found = Selection::default();
        let mut seen = BTreeSet::new();
        let mut pending = Vec::new();
        let mut ops = Vec::new();
        let mut props = BTreeSet::new();
        let mut check = |code: Code, owner| {
            pending.push((code, owner));
            while let Some((code, owner)) = pending.pop() {
                let depth = p.frame_cut(owner, Some(ArmsId(r.arms.start)));
                // At a different depth the same load may name a different item.
                if !seen.insert((code.offset, code.len, depth)) {
                    continue;
                }
                ops.clear();
                for op in instructions_of(p.code_at(code)) {
                    ops.push(op.map_err(|_| String::new())?);
                }
                for (i, op) in ops.iter().enumerate() {
                    let id = op.args[0] as u32;
                    match op.op {
                        Opcode::LoadDerive => {
                            if let Some((def, _)) = p.component_prop(id) {
                                props.insert(def.0);
                            } else {
                                let d = p.derives.get(id as usize).ok_or_else(String::new)?;
                                pending.push((d.body, d.owner));
                            }
                        }
                        Opcode::LoadSlot if id as usize == slot => {
                            let d = depth.ok_or_else(String::new)?;
                            if compared(&ops, i, key, d) {
                                found.equality = true;
                            } else if let Some(edge) = edge(&ops, i, key, d) {
                                found.edges.push(edge);
                            } else {
                                return Err(String::new());
                            }
                        }
                        Opcode::LoadSlot
                        | Opcode::LoadItem
                        | Opcode::LoadIndex
                        | Opcode::LoadBound => {}
                        op if jump(op) || delivered::pure(op, id) => {}
                        _ => return Err(String::new()),
                    }
                }
            }
            Ok(())
        };
        late.entered.push(r.arms.start);
        while let Some(arm) = late.entered.pop().or_else(|| late.cold.pop()) {
            self.check_group(p, Group::Arm(arm), 0, Some(&mut late), &mut check)
                .ok()?;
        }
        for (code, owner) in late.args {
            check(code, owner).ok()?;
        }
        if !found.edges.is_empty() {
            let subject = instructions_of(p.code_at(r.subject))
                .collect::<Result<Vec<_>, _>>()
                .ok()?;
            let [n, call, ret] = subject.as_slice() else {
                return None;
            };
            if n.op != Opcode::Number
                || call.op != Opcode::Call
                || call.args[0] != exact_plan::Stdlib::Range as u64
                || ret.op != Opcode::Return
            {
                return None;
            }
        }
        // Only a call inside this loop proves what a lazy prop reads.
        props.is_subset(&late.defs).then_some(found)
    }

    pub fn selected_keys(&self, p: &Plan, region: u32, scope: &dyn Scope) -> Option<Vec<String>> {
        let (slots, changes) = scope.slot_changes()?;
        let mut cache = self.selectors.get_or_init(Box::default).borrow_mut();
        let mut keys = Vec::new();
        for (&id, after) in changes {
            let read = cache
                .entry((region, id))
                .or_insert_with(|| self.selects(p, region, id))
                .as_ref()?;
            if read.equality {
                keys.push(crate::key_identity(&slots[id].value)?);
                keys.push(crate::key_identity(after)?);
            }
            for edge in &read.edges {
                let a = edge.cut(&slots[id].value)?;
                let b = edge.cut(after)?;
                // Bound lookup work even for a jump across the entire collection.
                if keys.len().saturating_add(a.abs_diff(b) as usize) > 64 {
                    return None;
                }
                for i in a.min(b)..a.max(b) {
                    keys.push(crate::key_identity(&Value::Number(f64::from(i)))?);
                }
            }
        }
        (!keys.is_empty()).then_some(keys)
    }
}

fn jump(op: Opcode) -> bool {
    matches!(op, Opcode::Jump | Opcode::JumpIfFalse | Opcode::JumpIfNone)
}

// Both operands and the comparison must be consecutive in one basic block.
// A jump into the middle could supply a different operand on the other path.
fn one_block(ops: &[Instruction], start: usize, end: usize) -> bool {
    !ops[..start]
        .iter()
        .any(|op| jump(op.op) && (ops[start].pc + 1..=end).contains(&(op.args[0] as usize)))
}

fn compared(ops: &[Instruction], slot: usize, key: &[Instruction], depth: u32) -> bool {
    let matches = |start: usize, operand: usize| {
        let end = start + key.len() + 1;
        let Some(eq) = ops.get(end) else { return false };
        let load = &ops[operand];
        matches!(eq.op, Opcode::Eq | Opcode::Ne)
            && load.op == key[0].op
            && load.args[0] == u64::from(depth)
            && ops[operand + 1..operand + key.len()]
                .iter()
                .zip(&key[1..])
                .all(|(a, b)| a.op == b.op && a.args == b.args)
            && one_block(ops, start, eq.pc)
    };
    matches(slot, slot + 1) || slot.checked_sub(key.len()).is_some_and(|i| matches(i, i))
}

#[derive(Default)]
pub(super) struct Selection {
    equality: bool,
    edges: Vec<Edge>,
}

struct Edge {
    offset: f64,
    inclusive_upper: bool,
}

impl Edge {
    // First integer on the other side of the comparison. Fall back for
    // fractional bounds and values outside the range of exact i32 arithmetic.
    fn cut(&self, value: &Value) -> Option<i32> {
        let Value::Number(n) = value else { return None };
        let bound = n + self.offset;
        let i = bound as i32;
        (f64::from(i) == bound)
            .then_some(i)?
            .checked_add(i32::from(self.inclusive_upper))
    }
}

// i >= slot - constant or i <= slot + constant, with i the range key.
fn edge(ops: &[Instruction], slot: usize, key: &[Instruction], depth: u32) -> Option<Edge> {
    let start = slot.checked_sub(1)?;
    let [load, _, amount, arithmetic, cmp] = ops.get(start..start + 5)? else {
        return None;
    };
    if key.len() != 1
        || key[0].op != Opcode::LoadItem
        || load.op != Opcode::LoadItem
        || load.args[0] != u64::from(depth)
        || amount.op != Opcode::Number
        || !one_block(ops, start, cmp.pc)
    {
        return None;
    }
    let offset = match arithmetic.op {
        Opcode::Add => amount.number,
        Opcode::Sub => -amount.number,
        _ => return None,
    };
    let inclusive_upper = match cmp.op {
        Opcode::Ge => false,
        Opcode::Le => true,
        _ => return None,
    };
    Some(Edge {
        offset,
        inclusive_upper,
    })
}

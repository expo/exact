//! Authored alternatives for a line height whose live value is not enumerable.
//! Only the existing closed-value and fixed-template proofs can close a binding.
use super::{domain, MAX_CHOICE_DEPTH};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    rc::Rc,
    vec,
    vec::Vec,
};
use exact_plan::{BindingsRow, Code, Opcode as Op, Plan, SlotsId, Stdlib, Value};

// The flag records whether a value can arrive before any action runs.
type Choices = Rc<Vec<(Value, bool)>>;

impl crate::LineHeights {
    /// Each value carries whether it can precede the first action. The final
    /// flag says whether the list covers every possible live value.
    pub fn known(p: &Plan, b: &BindingsRow) -> (Vec<(Value, bool)>, bool) {
        Self::collect::<true>(p, b)
    }

    pub(crate) fn collect<const OPEN: bool>(
        p: &Plan,
        b: &BindingsRow,
    ) -> (Vec<(Value, bool)>, bool) {
        let mut values = Vec::new();
        if super::guarded_values::<{ crate::GUARD_CALLS }>(p, b, |v| {
            values.push((v, true));
            Some(())
        })
        .is_some()
        {
            return (values, true);
        }
        if let Some(v) = crate::fixed_template(p, b) {
            return (vec![(v, true)], true);
        }
        let known = if OPEN {
            Self::fragments(p, b).0
        } else {
            Vec::new()
        };
        (known, false)
    }

    /// Only a scan that resolved every operand can account for partial words
    /// in the source. This does not close the live binding.
    pub fn fragments(p: &Plan, b: &BindingsRow) -> (Vec<(Value, bool)>, bool) {
        let mut reads = Reads {
            remaining: (p.code_len() + p.actions.len() + p.writes.len()).saturating_mul(8),
            ..Reads::default()
        };
        let Some(result) = reads.body(p, b.expr, None) else {
            return Default::default();
        };
        (
            Rc::unwrap_or_clone(result),
            !reads.partial && reads.cycles == 0,
        )
    }
}

// Keep loads lazy so testing a guard or discarding a helper argument never
// causes a walk of the writers of an unrelated slot.
#[derive(Clone)]
enum Input {
    Unknown,
    Values(Choices),
    Load(bool, u32),
}

#[derive(Default)]
struct Reads {
    remaining: usize,
    writers: Option<BTreeMap<u32, Rc<Vec<Code>>>>,
    cache: BTreeMap<(bool, u32), Choices>,
    active: BTreeSet<(bool, u32)>,
    cycles: usize,
    partial: bool,
}

impl Reads {
    fn charge(&mut self, n: usize) -> Option<()> {
        self.remaining = self.remaining.checked_sub(n)?;
        Some(())
    }

    fn writers(&mut self, p: &Plan, id: u32) -> Option<Rc<Vec<Code>>> {
        if self.writers.is_none() {
            self.charge(p.actions.len())?;
            let mut index = BTreeMap::<_, Rc<Vec<Code>>>::new();
            let mut ranges = BTreeSet::new();
            let mut seen = BTreeSet::new();
            for action in p.actions.iter() {
                let (body, writes) = (action.body, action.writes);
                if !ranges.insert((body.offset, body.len, writes.start, writes.len)) {
                    continue;
                }
                self.charge(writes.len as usize)?;
                for w in writes.iter() {
                    let slot = p.write(w).slot.0;
                    if seen.insert((slot, body.offset, body.len)) {
                        Rc::make_mut(index.entry(slot).or_default()).push(body);
                    }
                }
            }
            self.writers = Some(index);
        }
        let bodies = self.writers.as_ref()?.get(&id).cloned().unwrap_or_default();
        self.charge(bodies.len())?;
        Some(bodies)
    }

    fn resolve(&mut self, p: &Plan, input: Input) -> Option<Choices> {
        let key @ (slot, id) = match input {
            Input::Values(values) => return Some(values),
            Input::Unknown => {
                self.partial = true;
                return Some(Choices::default());
            }
            Input::Load(slot, id) => (slot, id),
        };
        if let Some(values) = self.cache.get(&key) {
            return Some(values.clone());
        }
        if self.active.len() == MAX_CHOICE_DEPTH || !self.active.insert(key) {
            self.cycles += 1;
            return Some(Choices::default());
        }
        let before = self.cycles;
        let mut values = Choices::default();
        if slot && p.router != Some(SlotsId(id)) {
            let row = p.slots.get(id as usize)?;
            self.partial |= row.owner.is_some() || domain::external_slot(p, SlotsId(id));
            values = self.body(p, row.init, None)?;
            let mut writes = Vec::new();
            for &body in self.writers(p, id)?.iter() {
                let written = self.body(p, body, Some(id))?;
                self.charge(written.len())?;
                writes.extend_from_slice(&written);
            }
            if !writes.is_empty() {
                values = self.distinct(values.iter().chain(&writes))?;
            }
        } else if let Some(body) = domain::alternative_body(p, id).filter(|_| !slot) {
            values = self.body(p, body, None)?;
        } else {
            self.partial = true;
        }
        self.active.remove(&key);
        // A read through an unfinished slot is only valid on this path.
        if before == self.cycles {
            self.cache.insert(key, values.clone());
        }
        Some(values)
    }

    // Identical writes still give a single prefix or suffix for concatenation.
    fn distinct<'a>(&mut self, values: impl Iterator<Item = &'a (Value, bool)>) -> Option<Choices> {
        let mut seen = BTreeMap::new();
        for (v, initial) in values {
            self.charge(1 + v.text_len() / 32)?;
            let key = (v.as_str(), v.as_number().map(f64::to_bits));
            seen.entry(key).or_insert_with(|| (v.clone(), false)).1 |= *initial;
        }
        Some(Rc::new(seen.into_values().collect()))
    }

    fn body(&mut self, p: &Plan, code: Code, writer: Option<u32>) -> Option<Choices> {
        self.charge(code.len as usize)?;
        let mut locals = Vec::<Input>::new();
        let mut stack = Vec::<Input>::new();
        let mut branches = BTreeMap::new();
        let mut joins = BTreeMap::<usize, Vec<(Value, bool)>>::new();
        let mut output = Vec::new();
        let bytes = p.code_at(code);
        let mut reader = exact_plan::bytes::Reader::new(&bytes);
        while !reader.is_empty() {
            let pc = reader.position();
            let (op, [arg, ..]) = exact_core_eval::instruction(&mut reader).ok()?;
            if let Some((saved, args)) = branches.remove(&pc) {
                (locals, stack) = (saved, args);
            }
            if let Some(arms) = joins.remove(&pc) {
                let last = self.resolve(p, stack.pop()?)?;
                stack.push(Input::Values(
                    self.distinct(arms.iter().chain(last.iter()))?,
                ));
            }
            let id = arg as usize;
            match op {
                Op::Str | Op::Number => {
                    let v = domain::literal(p, op, arg)?;
                    self.charge(v.text_len() / 32)?;
                    stack.push(Input::Values(Rc::new(vec![(v, true)])));
                }
                Op::LoadSlot | Op::LoadDerive => {
                    stack.push(Input::Load(op == Op::LoadSlot, id as u32))
                }
                Op::BindLocal => locals.push(stack.pop()?),
                Op::DropLocal => {
                    locals.pop()?;
                }
                Op::LoadLocal => stack.push(locals.get(id)?.clone()),
                // Match retains the payload on the present arm and pops it on the absent arm.
                Op::None => stack.push(Input::Values(Choices::default())),
                Op::Some | Op::Unwrap => {}
                Op::JumpIfFalse | Op::JumpIfNone => {
                    if op == Op::JumpIfFalse {
                        stack.pop()?;
                    }
                    self.charge(stack.len() + locals.len())?;
                    branches.insert(id, (locals.clone(), stack.clone()));
                }
                Op::Jump => {
                    if let Some(input) = stack.pop() {
                        let top = self.resolve(p, input)?;
                        self.charge(top.len())?;
                        joins.entry(id).or_default().extend_from_slice(&top);
                    }
                }
                Op::StoreSlot if writer == Some(id as u32) => {
                    let writes = self.resolve(p, stack.pop()?)?;
                    self.charge(writes.len())?;
                    output.extend(writes.iter().map(|(v, _)| (v.clone(), false)));
                }
                Op::StoreSlot | Op::Pop => {
                    stack.pop()?;
                }
                Op::Return if writer.is_none() => return self.resolve(p, stack.pop()?),
                Op::Return => break,
                Op::Command
                | Op::Send
                | Op::Refresh
                | Op::MoreResource
                | Op::RetryResource
                | Op::CallActionProp => stack.clear(),
                Op::Concat => {
                    let right = self.resolve(p, stack.pop()?)?;
                    let left = self.resolve(p, stack.pop()?)?;
                    let mut joined = Vec::new();
                    if left.len() != 1 && right.len() != 1 {
                        stack.push(Input::Unknown);
                        continue;
                    }
                    for (a, a_init) in left.iter() {
                        for (b, b_init) in right.iter() {
                            let len = a.text_len() + b.text_len();
                            self.charge(1 + len / 32)?;
                            if len > exact_plan::strings::MAX_STRING {
                                return None;
                            }
                            let text = format!("{}{}", a.as_str()?, b.as_str()?);
                            joined.push((Value::from(text), *a_init && *b_init));
                        }
                    }
                    stack.push(Input::Values(Rc::new(joined)));
                }
                op if op == Op::Neg || op == Op::Call && arg == Stdlib::ToString as u64 => {
                    let mut values = self.resolve(p, stack.pop()?)?;
                    self.charge(values.len())?;
                    for (v, _) in Rc::make_mut(&mut values) {
                        if let Value::Number(n) = v {
                            *v = if op == Op::Neg {
                                Value::Number(-*n)
                            } else {
                                Value::from(exact_num::js(*n))
                            };
                        }
                    }
                    stack.push(Input::Values(values));
                }
                op => {
                    let count = match op {
                        Op::Map | Op::Filter => {
                            reader.bytes(id.checked_sub(reader.position())?).ok()?;
                            1
                        }
                        Op::Call => Stdlib::from_wire(arg as u8)?.arity(),
                        Op::Record => p.type_(exact_plan::TypesId(id as u32)).fields.len as usize,
                        Op::List => id,
                        Op::NativeProps => id.checked_mul(2)?,
                        _ => exact_core_eval::fixed_inputs(op)?,
                    };
                    stack.truncate(stack.len().checked_sub(count)?);
                    stack.push(Input::Unknown);
                }
            }
        }
        Some(Rc::new(output))
    }
}

//! A request uses the visit's committed slots overlaid with this turn's edits.
//! A new visit has no rendered arm yet. Its inputs use the same initializers
//! and enclosing entry as the arm, in declaration order.
use super::*;
use exact_core_eval::routes::visit_id;
use exact_plan::VisitInputsRow;

#[derive(Clone, Copy)]
pub(crate) struct Edits<'a> {
    pub writes: &'a LocalWrites<Value>,
    pub only: Option<&'a Context<Value>>,
}

pub(crate) type Reader = for<'a> fn(
    &'a Plan,
    &'a [VisitInputsRow],
    &'a mut dyn Scope,
    Option<&Instances<Value>>,
    Option<Edits<'a>>,
    &'a Bodies,
    crate::RunLink,
) -> Box<dyn Scope + 'a>;

pub(crate) fn frame<'a>(
    plan: &'a Plan,
    inputs: &'a [VisitInputsRow],
    root: &'a mut dyn Scope,
    live: Option<&Instances<Value>>,
    edits: Option<Edits<'a>>,
    bodies: &'a Bodies,
    run: crate::RunLink,
) -> Box<dyn Scope + 'a> {
    // A field edit already carries its visit. Avoid scanning the mounted
    // scene on each keystroke.
    let owners = live
        .filter(|_| edits.and_then(|e| e.only).is_none())
        .into_iter()
        .flat_map(|live| live.row_owners(inputs[0].slot.0))
        .filter_map(|(entry, owner)| Some((visit_id(entry)?, owner)))
        .collect();
    Box::new(Frame {
        plan,
        inputs,
        root,
        owners,
        edits,
        bodies,
        run,
        entry: Value::Unit,
        values: BTreeMap::new(),
    })
}

struct Frame<'a> {
    plan: &'a Plan,
    inputs: &'a [VisitInputsRow],
    root: &'a mut dyn Scope,
    owners: BTreeMap<u64, Context<Value>>,
    edits: Option<Edits<'a>>,
    bodies: &'a Bodies,
    run: crate::RunLink,
    entry: Value,
    values: BTreeMap<u32, Value>,
}

impl Scope for Frame<'_> {
    fn enter_visit(&mut self, entry: &Value) -> Result<bool, Trap> {
        let missing = Trap::Malformed { pc: 0 };
        let id = visit_id(entry).ok_or_else(|| missing.clone())?;
        let owner = if let Some(context) = self.edits.and_then(|e| e.only) {
            let arm = self
                .plan
                .slot(self.inputs[0].slot)
                .owner
                .ok_or_else(|| missing.clone())?;
            let edited = context
                .cut(Some(self.plan.arm(arm).region.0))
                .and_then(|depth| context.item(depth.checked_add(1)?))
                .and_then(|(row, _)| visit_id(row))
                .ok_or_else(|| missing.clone())?;
            if edited != id {
                return Ok(false);
            }
            Some(context)
        } else {
            self.owners.get(&id)
        };
        self.entry = entry.clone();
        self.values.clear();
        if let Some(owner) = owner {
            for input in self.inputs.iter().filter(|v| !v.initial_only) {
                let slot = input.slot.0;
                let (address, value) = owner.owner_slot(slot).ok_or_else(|| missing.clone())?;
                let edit = self.edits.and_then(|e| e.writes.get(address)?.get(&slot));
                self.values.insert(slot, edit.unwrap_or(&value).clone());
            }
            return Ok(true);
        }
        let reads = self.root.reads().map(core::mem::take);
        for input in self.inputs {
            let slot = self.plan.slot(input.slot);
            let steps = self
                .bodies
                .resolve(self.plan, slot.init)
                .map_err(|_| missing.clone())?;
            let value = (self.run)(&steps, self.plan, self)?;
            if !value.conforms(self.plan, slot.ty) {
                return Err(Trap::SlotValue {
                    slot: input.slot.0 as usize,
                    typed: value.typed(self.plan, slot.ty),
                });
            }
            self.values.insert(input.slot.0, value);
        }
        if let (Some(outer), Some(saved)) = (self.root.reads(), reads) {
            *outer = saved;
        }
        Ok(true)
    }

    fn cut(&self, region: Option<u32>) -> Option<u16> {
        let mut arm = self.plan.slot(self.inputs[0].slot).owner;
        let mut depth = 0u16;
        while arm.map(|a| self.plan.arm(a).region.0) != region {
            arm = self.plan.region(self.plan.arm(arm?).region).arm;
            depth = depth.checked_add(1)?;
        }
        Some(depth)
    }

    fn item(&self, depth: u16, pc: usize) -> Result<Value, Trap> {
        // The route arm sits immediately inside the visit walk.
        if depth == 1 {
            Ok(self.entry.clone())
        } else {
            Err(Trap::BadScope { pc, depth })
        }
    }

    fn slot(&mut self, id: SlotsId, pc: usize) -> Result<Value, Trap> {
        match self.values.get(&id.0) {
            Some(value) => Ok(value.clone()),
            None => self.root.slot(id, pc),
        }
    }

    exact_core_eval::forward_scope!(root;
        derive, resource, mutation, resource_failure, mutation_failure,
        executable, clock, routes, reads,
    );
}

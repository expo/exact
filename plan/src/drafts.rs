//! Field values that can reach a request without a new edit (LLP 1212.000 D4).
use crate::{bytecode, ActionsId, Code, EventKind, MutationMode, Opcode, Plan, SlotsId};
use alloc::collections::BTreeSet;

impl Plan {
    /// A guard can reset the router by refusing a background tab's root
    /// or the peer that takes its place.
    pub fn refusable_tabs(&self) -> bool {
        self.routes
            .iter()
            .filter(|r| r.tab && !r.notfound)
            .nth(1)
            .is_some()
            && self.route_guards.iter().any(|guard| {
                let route = &self.routes[guard.route.0 as usize];
                route.tab || route.presentation == crate::RoutePresentation::Peer
            })
    }

    /// Fields read automatically, including the state to which a task
    /// copies a field after a pause.
    pub fn request_drafts(&self) -> BTreeSet<SlotsId> {
        let mut drafts = BTreeSet::new();
        if self.router.is_none() || self.resources.is_empty() && self.mutations.is_empty() {
            return drafts;
        }
        for handler in &self.handlers {
            if matches!(handler.event, EventKind::Input | EventKind::Change) {
                self.request_action(handler.action, &mut BTreeSet::new(), &mut drafts);
            }
        }
        if drafts.is_empty() {
            return drafts;
        }
        let mut automatic = BTreeSet::new();
        for resource in &self.resources {
            for arg in resource
                .args
                .iter()
                .chain(resource.gate.iter())
                .chain(resource.each.iter())
            {
                self.request_reads(self.arg(arg).expr, &mut automatic);
            }
        }
        let mut copies = alloc::vec::Vec::new();
        for timer in &self.timers {
            let mut inputs = BTreeSet::new();
            let mut writes = BTreeSet::new();
            let sends = self.request_action(timer.action, &mut inputs, &mut writes);
            self.request_reads(timer.gate, &mut inputs);
            self.request_reads(timer.key, &mut inputs);
            if sends {
                automatic.extend(&inputs);
            }
            if !inputs.is_empty() {
                copies.push((inputs, writes));
            }
        }
        // Follow a chain of tasks in both directions. A local preview
        // of a field that never reaches a request survives a reset.
        loop {
            let before = (drafts.len(), automatic.len());
            for (inputs, writes) in &copies {
                if !inputs.is_disjoint(&drafts) {
                    drafts.extend(writes);
                }
                if !writes.is_disjoint(&automatic) {
                    automatic.extend(inputs);
                }
            }
            if before == (drafts.len(), automatic.len()) {
                break;
            }
        }
        drafts.retain(|&id| automatic.contains(&id) && Some(id) != self.router);
        drafts
    }

    // An event or timer can name a placeholder. Follow each caller's
    // binding, including any arguments it supplied before the event.
    fn request_action(
        &self,
        action: ActionsId,
        inputs: &mut BTreeSet<SlotsId>,
        writes: &mut BTreeSet<SlotsId>,
    ) -> bool {
        let mut pending = alloc::vec![action];
        let mut seen = BTreeSet::new();
        let mut sends = false;
        while let Some(id) = pending.pop() {
            if !seen.insert(id) {
                continue;
            }
            let row = self.action(id);
            writes.extend(row.writes.iter().map(|w| self.write(w).slot));
            if let Some((def, index)) = self.component_action_prop(id) {
                for frame in &self.component_use_frames {
                    if self.component_use(frame.use_id).def != def {
                        continue;
                    }
                    if let Some(arg) = frame.action_args.iter().nth(index as usize) {
                        let binding = self.component_use_action(arg);
                        pending.push(binding.target);
                        for arg in binding.curried.iter() {
                            self.request_reads(self.arg(arg).expr, inputs);
                        }
                    }
                }
            }
            for op in bytecode::input_instructions(self, &self.code_at(row.body)).flatten() {
                match op.op {
                    Opcode::LoadSlot => {
                        inputs.insert(SlotsId(op.args[0] as u32));
                    }
                    Opcode::Send => sends = true,
                    Opcode::CallActionProp => pending.push(ActionsId(op.args[0] as u32)),
                    _ => {}
                }
            }
        }
        sends
    }

    fn request_reads(&self, code: Code, inputs: &mut BTreeSet<SlotsId>) {
        for op in bytecode::input_instructions(self, &self.code_at(code)).flatten() {
            if op.op == Opcode::LoadSlot {
                inputs.insert(SlotsId(op.args[0] as u32));
            }
        }
    }

    /// An ordinary queue can hold a request that has no ticket yet.
    pub fn has_waiting_sends(&self) -> bool {
        self.router.is_some()
            && self.mutations.iter().enumerate().any(|(_i, row)| {
                #[cfg(exact_kept_mutations)]
                if self
                    .kept_mutations
                    .iter()
                    .any(|k| k.mutation.0 as usize == _i)
                {
                    return false;
                }
                row.mode == MutationMode::Queue
            })
    }
}

//! Field values that can reach a request without a new edit (LLP 1212.000 D4).
use crate::{bytecode, Code, EventKind, MutationMode, Opcode, Plan, SlotsId};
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
        let writes = |action| {
            self.action(action)
                .writes
                .iter()
                .map(|w| self.write(w).slot)
        };
        for handler in &self.handlers {
            if matches!(handler.event, EventKind::Input | EventKind::Change) {
                drafts.extend(writes(handler.action));
            }
        }
        if drafts.is_empty() {
            return drafts;
        }
        let mut automatic = BTreeSet::new();
        let reads = |code: Code, slots: &mut BTreeSet<SlotsId>| {
            let mut sends = false;
            for op in bytecode::input_instructions(self, &self.code_at(code)).flatten() {
                match op.op {
                    Opcode::LoadSlot => {
                        slots.insert(SlotsId(op.args[0] as u32));
                    }
                    Opcode::Send | Opcode::CallActionProp => sends = true,
                    _ => {}
                }
            }
            sends
        };
        for resource in &self.resources {
            for arg in resource
                .args
                .iter()
                .chain(resource.gate.iter())
                .chain(resource.each.iter())
            {
                reads(self.arg(arg).expr, &mut automatic);
            }
        }
        let mut copies = alloc::vec::Vec::new();
        for timer in &self.timers {
            let mut inputs = BTreeSet::new();
            let sends = reads(self.action(timer.action).body, &mut inputs);
            reads(timer.gate, &mut inputs);
            reads(timer.key, &mut inputs);
            if sends {
                automatic.extend(&inputs);
            }
            if !inputs.is_empty() {
                copies.push((inputs, timer.action));
            }
        }
        // Follow a chain of tasks in both directions. A local preview
        // of a field that never reaches a request survives a reset.
        loop {
            let before = (drafts.len(), automatic.len());
            for (inputs, action) in &copies {
                if !inputs.is_disjoint(&drafts) {
                    drafts.extend(writes(*action));
                }
                if writes(*action).any(|id| automatic.contains(&id)) {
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

//! App resource calls that must settle before a Canvas uses their values.
#![cfg(all(exact_canvas_draw, feature = "canvas-draw", not(exact_core_no_std)))]

use exact_engine_api::Ticket;
use exact_plan::Plan;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Resources {
    drawers: BTreeMap<String, BTreeSet<String>>,
    resources: BTreeMap<String, Resource>,
    next_ticket: Ticket,
    issued: u64,
    tickets: BTreeMap<Ticket, String>,
    pub(super) ready: BTreeSet<String>,
    #[cfg(test)]
    pub(super) seed_bypass: bool,
    #[cfg(test)]
    pub(super) reads: std::cell::Cell<usize>,
    #[cfg(test)]
    pub(super) seed_resource_reads: bool,
}

#[derive(Default)]
struct Resource {
    index: usize,
    pending: usize,
    stamp: u64,
}

impl Resource {
    fn settle(&mut self, name: String, ready: &mut BTreeSet<String>) {
        self.pending -= 1;
        if self.pending == 0 {
            ready.insert(name);
        }
    }
}

impl Resources {
    pub(super) fn new(plan: &Plan, drawers: &[&str]) -> Self {
        let mut out = Self::default();
        for surface in &plan.surfaces {
            let name = plan.str(surface.name);
            if !drawers.contains(&name) {
                continue;
            }
            let reads = exact_core_plan::surface_resource_reads(
                plan,
                surface.args.iter().map(|id| plan.surface_arg(id).expr),
            );
            out.drawers
                .entry(name.to_owned())
                .and_modify(|kept| kept.retain(|resource| reads.contains(resource)))
                .or_insert(reads);
        }
        let names: BTreeSet<_> = out.drawers.values().flatten().map(String::as_str).collect();
        for (index, row) in plan.resources.iter().enumerate() {
            let name = plan.str(row.name);
            if names.contains(name) {
                out.resources.insert(
                    name.into(),
                    Resource {
                        index,
                        ..Resource::default()
                    },
                );
            }
        }
        out
    }

    // A host can pump the drawing worker before it takes the calls of this turn.
    pub(super) fn observe<const DATA: bool, const SELECT: u32>(
        &mut self,
        session: &exact_core_plan::Session<DATA, SELECT>,
    ) {
        let next = session.next_ticket();
        if next != self.next_ticket {
            self.next_ticket = next;
            for (name, resource) in &mut self.resources {
                if let Some(ticket) = session.resource_ticket(resource.index) {
                    Self::track(&mut self.tickets, &mut self.issued, resource, ticket, name);
                }
            }
        }
        // Hosts can consume cancellations from the turn without calling take_cancelled.
        let resources = &mut self.resources;
        self.tickets.retain(|&ticket, name| {
            let resource = resources.get_mut(name).unwrap();
            if session.resource_ticket(resource.index) == Some(ticket) {
                return true;
            }
            resource.settle(std::mem::take(name), &mut self.ready);
            false
        });
    }

    #[allow(dead_code)]
    pub(super) fn issued(&mut self, ticket: Ticket, target: &str) {
        if let Some(resource) = self.resources.get_mut(target) {
            Self::track(
                &mut self.tickets,
                &mut self.issued,
                resource,
                ticket,
                target,
            );
        }
    }

    fn track(
        tickets: &mut BTreeMap<Ticket, String>,
        issued: &mut u64,
        resource: &mut Resource,
        ticket: Ticket,
        target: &str,
    ) {
        if let std::collections::btree_map::Entry::Vacant(entry) = tickets.entry(ticket) {
            *issued = issued
                .checked_add(1)
                .expect("Canvas resource stamps exhausted");
            resource.pending += 1;
            resource.stamp = *issued;
            entry.insert(target.to_owned());
        }
    }

    #[allow(dead_code)]
    pub(super) fn settled(&mut self, ticket: Ticket) {
        if let Some(name) = self.tickets.remove(&ticket) {
            self.resources
                .get_mut(&name)
                .unwrap()
                .settle(name, &mut self.ready);
        }
    }

    #[allow(dead_code)]
    pub(super) fn status(&self, drawer: &str) -> (u64, Option<&str>) {
        let mut stamp = 0;
        let mut blocking = None;
        if let Some(names) = self.drawers.get(drawer) {
            let read = |name: &str| {
                #[cfg(test)]
                self.reads.update(|count| count + 1);
                &self.resources[name]
            };
            for name in names {
                let resource = read(name);
                stamp = stamp.max(resource.stamp);
                if resource.pending != 0 && blocking.is_none() {
                    blocking = Some(name.as_str());
                }
            }
            #[cfg(test)]
            if self.seed_resource_reads {
                for name in names {
                    std::hint::black_box(read(name));
                }
            }
        }
        #[cfg(test)]
        if self.seed_bypass {
            blocking = None;
        }
        (stamp, blocking)
    }
}

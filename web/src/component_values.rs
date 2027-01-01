//! Keeps the values of one use of a shared component apart from those of another
//! (LLP 1172.007.000 D5).
//!
//! The plan has one body for a shared component, so the graph has one vertex for a prop that
//! many uses fill. The body is closed (LLP 1243.002 D1): it names no state or action outside it,
//! so a value that enters through a prop leaves through the action props of the same use alone.
//! The state of a body belongs to one use too, so this also holds for a value that waits in a
//! slot of the body between two events.
use super::Graph;
use crate::plan::Plan;
use std::collections::{HashMap, HashSet};

/// How a value gets from one vertex to the next. A use is the row of its call.
#[derive(Clone, Copy)]
pub(super) enum Way {
    /// Within the app's own code, or within one use of a body.
    Direct,
    /// To any use of a body.
    Any,
    /// From the caller into a prop.
    Enter { call: usize },
    /// Through an action prop to the caller's action.
    Leave { call: usize },
}

/// The prop through which a value entered the body it is in. `None` in the app's own code, and
/// where the value can be in any use of the body.
type Entry = Option<usize>;

impl Graph {
    /// The graph links each arm to its parent. Only the children of a call read their caller's
    /// rows instead, and so do the arms inside them.
    pub(super) fn follow_fills(&mut self, plan: &Plan) {
        if plan.component_use_frames.is_empty() {
            return;
        }
        for arm in plan.component_use_frames.iter().filter_map(|f| f.slot_arm) {
            let outer = plan.lexical_arm(Some(arm), 0);
            self.scopes[arm.0 as usize] =
                outer.map_or(self.clean, |(id, _)| self.arms + id.0 as usize);
        }
        for parent in &mut self.outer_arms {
            if *parent != self.clean {
                *parent = self.scopes[*parent - self.arms];
            }
        }
    }

    /// Every vertex that a value of one of the seeds can reach.
    pub(super) fn close(&self, seeds: &[usize]) -> Vec<bool> {
        let mut marked = vec![false; self.edges.len()];
        let mut any_use = vec![false; self.edges.len()];
        let mut entered = HashSet::new();
        // By the prop and the call: how the callers' values came, and where they leave.
        let mut callers = HashMap::<(usize, usize), Vec<Entry>>::new();
        let mut exits = HashMap::<(usize, usize), Vec<usize>>::new();
        let mut pending: Vec<(Entry, usize)> = seeds.iter().map(|&seed| (None, seed)).collect();
        while let Some((entry, at)) = pending.pop() {
            let new = match entry {
                None => !std::mem::replace(&mut any_use[at], true),
                // A value in any use already goes wherever one in a known use can.
                Some(prop) => !any_use[at] && entered.insert((prop, at)),
            };
            if !new {
                continue;
            }
            marked[at] = true;
            for &(to, way) in &self.edges[at] {
                match way {
                    Way::Direct => pending.push((entry, to)),
                    Way::Any => pending.push((None, to)),
                    Way::Enter { call } => {
                        pending.push((Some(to), to));
                        callers.entry((to, call)).or_default().push(entry);
                        let known = exits.get(&(to, call)).into_iter().flatten();
                        pending.extend(known.map(|&exit| (entry, exit)));
                    }
                    Way::Leave { call } => {
                        let Some(prop) = entry else {
                            pending.push((None, to));
                            continue;
                        };
                        exits.entry((prop, call)).or_default().push(to);
                        let known = callers.get(&(prop, call)).into_iter().flatten();
                        pending.extend(known.map(|&entry| (entry, to)));
                    }
                }
            }
        }
        marked
    }
}

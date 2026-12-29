//! Which visits are not on screen, for `visitVisible()` (LLP 1212.000 D2).
use alloc::collections::BTreeMap;
use exact_core_eval::routes::{covered_visits, project_stacks_with_presentation_requests, Routes};
use exact_plan::{Plan, SlotsId, Value};

use super::State;

/// The slot that lists the covered visits and its next value, in an app that asks for it.
pub(super) type Covered =
    fn(&Plan, &State, &Routes, &BTreeMap<usize, Value>) -> Option<(SlotsId, Value)>;

pub(super) fn covered(
    plan: &Plan,
    state: &State,
    routes: &Routes,
    changes: &BTreeMap<usize, Value>,
) -> Option<(SlotsId, Value)> {
    let slot = plan.covered_slot()?;
    let at = plan.router?.0 as usize;
    let settled = || state.graph.slots.get(at).map(|slot| &slot.value);
    let router = routes.router(changes.get(&at).or_else(settled)?)?;
    let geom = state.hide_panes(plan, state.split_geometry.unwrap_or_default(), changes);
    let splits = state.split_panes(routes);
    let projected = project_stacks_with_presentation_requests(
        &routes.table,
        &router,
        routes.presentations(),
        splits,
        geom,
        |visit| splits.requests?.get(&visit)?.presentation,
    );
    let covered = covered_visits(&routes.table, &router, &projected, splits, geom);
    let ids = covered.into_iter().map(|id| Value::Number(id as f64));
    Some((slot, Value::List(ids.collect())))
}

impl State {
    /// What `changes` make of the slot that lists the covered visits.
    pub(super) fn covered(
        &self,
        plan: &Plan,
        changes: &BTreeMap<usize, Value>,
    ) -> Option<(SlotsId, Value)> {
        let (routes, link) = self.routing()?;
        (link.operations.covered)(plan, self, routes, changes)
    }

    /// [`Self::covered`] when `changes` move the router or hide a pane.
    pub(super) fn covered_by(
        &self,
        plan: &Plan,
        changes: &BTreeMap<usize, Value>,
    ) -> Option<(SlotsId, Value)> {
        let moved = |slot: SlotsId| changes.contains_key(&(slot.0 as usize));
        let moves =
            plan.router.is_some_and(moved) || plan.pane_slots().any(|(_, slot)| moved(slot));
        moves.then(|| self.covered(plan, changes)).flatten()
    }
}

impl<const DATA: bool, const SELECT: u32> super::Session<DATA, SELECT> {
    /// Whether the turn that wrote `written` asked for another presentation. A turn for the covered
    /// visits alone ends here, since a request that waits for them can ask again.
    pub(super) fn covers_anew(&self, written: &[SlotsId]) -> bool {
        self.pane_requests_changed()
            && (self.plan.covered_slot()).is_some_and(|slot| written != [slot])
    }

    /// Follow a width, or a presentation that a page asked for as its turn ended. The turn before
    /// has committed, so it does not fail with this one.
    pub(super) fn cover_visits(&mut self) {
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let Some((slot, next)) = state.covered(&self.plan, &BTreeMap::new()) else {
            return;
        };
        if state.graph.slots[slot.0 as usize].value == next {
            return;
        }
        let intents = super::ActionIntents {
            writes: alloc::vec![(slot, next)],
            ..Default::default()
        };
        let _ = self.settle_intents(intents);
    }
}

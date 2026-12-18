use super::*;
#[cfg(exact_core_no_std)]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
use exact_plan::{SlotsId, Value};

pub(super) fn initial_writes<const DATA: bool, const SELECT: u32>(
    plan: &Plan,
    session: &Session<DATA, SELECT>,
) -> Vec<Write> {
    plan.slots
        .iter()
        .enumerate()
        .filter(|(_, s)| s.owner.is_none())
        .map(|(index, _)| {
            let slot = SlotsId(index as u32);
            write(plan, slot, session.slot(slot).expect("settled root slot"))
        })
        .collect()
}

pub(super) fn write(plan: &Plan, slot: SlotsId, value: &Value) -> Write {
    let mut text = String::new();
    exact_core_plan::untyped(value, &mut text);
    Write {
        slot: plan.str(plan.slot(slot).name).into(),
        value: text,
        source: None,
    }
}

/// Record a turn at `index`, which counts the turns a host has forgotten.
pub(super) fn record_with_arrival(
    turns: &mut Vec<Turn>,
    index: u64,
    url: &str,
    cause: Cause,
    verdict: Verdict,
    writes: Vec<Write>,
    effects: exact_core_plan::WorkEvents,
    arrival: Option<Arrival>,
) {
    turns.push(Turn {
        index,
        cause,
        reads: Vec::new(),
        writes,
        verdict,
        released: effects.released,
        cancelled: effects.cancelled,
        url: url.to_owned(),
        arrival,
    });
}

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
where
    Self: DataPath,
{
    pub(super) fn record_with_arrival(
        &mut self,
        cause: Cause,
        verdict: Verdict,
        writes: Vec<Write>,
        arrival: Option<Arrival>,
    ) -> Verdict {
        let verdict = self.record_turn(cause, verdict, writes, arrival);
        #[cfg(not(exact_core_no_std))]
        if matches!(verdict, Verdict::Accepted | Verdict::CommitRefused) {
            self.timing.arm.commit_arrival(arrival);
            self.retire_clock_arm();
        }
        verdict
    }

    pub(super) fn record_turn(
        &mut self,
        cause: Cause,
        verdict: Verdict,
        writes: Vec<Write>,
        arrival: Option<Arrival>,
    ) -> Verdict {
        #[cfg(all(
            feature = "development",
            not(exact_core_no_std),
            not(exact_core_product)
        ))]
        let (verdict, write_count, writes) = {
            let mut writes = writes;
            let verdict = self.present_authored(verdict, &mut writes);
            (verdict, writes.len(), writes)
        };
        let effects = self.work_events();
        let index = self.recorded();
        journal::record_with_arrival(
            &mut self.log.turns,
            index,
            &self.url,
            cause,
            verdict,
            writes,
            effects,
            arrival,
        );
        #[cfg(all(
            feature = "development",
            not(exact_core_no_std),
            not(exact_core_product)
        ))]
        self.record_dev_detail(index, write_count);
        verdict
    }
}

//! `toggle` of a row's swipe actions (LLP 1263.004 D14).
use super::*;
use exact_core_plan::HeldCall;
use exact_plan::{EventKind::Toggle, Value};

/// A row whose actions are open, with the call that says they closed. The row can leave first.
pub(super) struct OpenSwipe {
    row: SlotId,
    generation: u32,
    closed: HeldCall,
}

fn states(open: bool) -> Value {
    let states = if open {
        ["closed", "open"]
    } else {
        ["open", "closed"]
    };
    Value::record(states.map(Value::str).into())
}

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    /// Tell a swipe row that came to rest at `offset` whether its actions opened or closed.
    pub(super) fn swipe_rested(
        &mut self,
        node: u32,
        generation: u32,
        offset: f64,
        writes: &mut Vec<Write>,
    ) -> Verdict {
        let Some(session) = self.session.as_ref() else {
            return Verdict::Ended;
        };
        let row = session.shown_target(&self.view.numbers, node, generation);
        let Some(row) = row.filter(|&row| session.handler(row, Toggle).is_some()) else {
            return Verdict::Accepted;
        };
        let Some([low, high]) = self.closed_offsets(row, node) else {
            return Verdict::Accepted;
        };
        let open = offset <= low - 1. || offset >= high + 1.;
        let held = self
            .swipes
            .iter()
            .position(|s| s.row == row && s.generation == generation);
        match held {
            None if open => {
                let closed = session.hold(row, Toggle, states(false));
                self.swipes.extend(closed.map(|closed| OpenSwipe {
                    row,
                    generation,
                    closed,
                }));
            }
            Some(at) if !open => drop(self.swipes.swap_remove(at)),
            _ => return Verdict::Accepted,
        }
        self.deliver_action(row, Toggle, Some(states(open)), writes)
    }

    /// The range of offsets at which the row shows its content and none of its actions. A drag
    /// back ends at the content. A row without leading actions starts at 0, before any inset.
    fn closed_offsets(&self, row: SlotId, node: u32) -> Option<[f64; 2]> {
        let site = self.session.as_ref()?.node_site(row)?;
        let before = exact_core_plan::presentation::swipe_content(&self.plan, site)?;
        let scene = self.view.scene.snapshot();
        let content = *scene.item(node)?.children.get(before)?;
        let content = f64::from(scene.item(content)?.node.x);
        let start = if before == 0 { 0. } else { content };
        Some([start.min(content), start.max(content)])
    }

    /// Say that the actions closed for each open row that this turn took away.
    pub(super) fn close_gone_swipes(
        &mut self,
        mut verdict: Verdict,
        writes: &mut Vec<Write>,
    ) -> Verdict {
        if self.session.is_none() {
            self.swipes.clear();
        }
        while verdict == Verdict::Accepted {
            let gone = |s: &OpenSwipe| self.slot_generation(s.row) != Some(s.generation);
            let Some(at) = self.swipes.iter().position(gone) else {
                break;
            };
            let swipe = self.swipes.swap_remove(at);
            let now = self.prepare_input();
            let session = self.session.as_mut().expect("committed session");
            let (action, result) = session.run_held(swipe.closed, now);
            verdict = self.finish_input(swipe.row, Toggle, Some(action), result, writes);
        }
        verdict
    }
}

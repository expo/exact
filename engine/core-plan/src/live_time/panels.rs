//! The authored target stays in the graph. The scene column carries the value
//! presented at this instant, so paint and input cannot observe different phases.
use super::*;
use crate::visibility::{changing_panel, timing, word, VISIBILITY_COLUMN};
use crate::vocab::StyleId;
use exact_core::scene_delta::{
    columns::{Kind, Value},
    Operand,
};
use exact_plan::{NodesId, Plan};

#[derive(Default, Clone, Copy)]
struct Panel {
    choice: Option<u32>,
    target: Option<bool>,
    due: Option<f64>,
}

#[derive(Clone, Default)]
pub(super) struct Panels {
    // Fixed sites have no repeated-row declaration. Only retain the timed ones.
    fixed: Rc<BTreeMap<SlotId, u32>>,
    timings: Rc<BTreeMap<(u32, Option<u32>), [f64; 2]>>,
    pub(super) reduced: bool,
    active: Ordered<SlotId, Panel>,
    // Nonnegative clock samples have the same order as their bits.
    pending: Ordered<(u64, SlotId), ()>,
}

impl Panels {
    pub(super) fn new(
        p: &Plan,
        order: &[NodesId],
        paint: Option<&crate::paint::PaintRows>,
    ) -> Result<Self, &'static str> {
        let mut timings = BTreeMap::new();
        for (index, node) in p.nodes.iter().enumerate() {
            let declaration = index as u32;
            if let Some(b) = changing_panel(p, &node) {
                let fixed = crate::literal_value(p, &b).is_some();
                crate::binding_closed_values(p, &b, |v| {
                    // Only none cancels a running change. A list without a delay
                    // applies immediately to the next target.
                    if !crate::presentation::transition_text(&v)?.eq_ignore_ascii_case("none") {
                        let pair = timing(&v).unwrap_or([0., 0.]);
                        let choice = if fixed {
                            None
                        } else {
                            Some(paint?.choice_index(p, declaration, b.id, &v)?)
                        };
                        timings.insert((declaration, choice), pair);
                    }
                    Some(())
                })
                .ok_or("Use a literal transition or choose between literal lists on the panel.")?;
            }
        }
        let fixed = order
            .iter()
            .enumerate()
            .filter_map(|(slot, id)| {
                timings
                    .range((id.0, None)..=(id.0, Some(u32::MAX)))
                    .next()?;
                Some((SlotId::initial(slot as u32), id.0))
            })
            .collect();
        Ok(Self {
            fixed: Rc::new(fixed),
            timings: Rc::new(timings),
            ..Default::default()
        })
    }

    pub(super) fn stage(
        &mut self,
        turn: &mut Turn<'_>,
        columns: &'static crate::ColumnLink,
        now: f64,
        still: bool,
    ) -> Result<bool, CoreFault> {
        let mut values = BTreeMap::new();
        let mut choices = BTreeMap::new();
        let mut removed = Vec::new();
        turn.transition_writes(
            VISIBILITY_COLUMN,
            StyleId::Transition as u16,
            |id, value| {
                if let Some(Value::Str(t)) = value {
                    if let Some(v) = t.with_str(word) {
                        values.insert(id, v);
                    }
                }
            },
            |id, choice| {
                choices.insert(id, choice);
            },
            |id| removed.push(id),
        );
        let mut changed: alloc::collections::BTreeSet<_> =
            values.keys().chain(choices.keys()).copied().collect();
        for id in removed {
            changed.remove(&id);
            if let Some(panel) = self.active.get(&id) {
                if let Some(at) = panel.due {
                    self.pending.remove(&(at.to_bits(), id));
                }
                self.active.remove(&id);
            }
        }
        for (&(bits, id), _) in self.pending.iter() {
            if !self.reduced && f64::from_bits(bits) > now {
                break;
            }
            changed.insert(id);
        }
        let mut mutated = false;
        for id in changed {
            let Some(d) = self
                .fixed
                .get(&id)
                .copied()
                .or_else(|| turn.declaration(id))
            else {
                continue;
            };
            if self
                .timings
                .range((d, None)..=(d, Some(u32::MAX)))
                .next()
                .is_none()
            {
                continue;
            }
            let mut panel = self.active.get(&id).copied().unwrap_or_default();
            if let Some(at) = panel.due {
                self.pending.remove(&(at.to_bits(), id));
            }
            if let Some(choice) = choices.get(&id) {
                panel.choice = *choice;
            }
            let timing = self
                .timings
                .get(&(d, panel.choice))
                .filter(|_| !self.reduced && !(still && values.contains_key(&id)));
            if let Some(&target) = values.get(&id) {
                let before = panel.target.replace(target);
                if before != Some(target) {
                    // Reversing a pending change returns to the value still on screen.
                    if panel.due.take().is_none() && before.is_some() {
                        if let Some(&[delay, duration]) = timing {
                            let wait = if target { delay } else { delay + duration };
                            if wait > 0. {
                                panel.due = Some((now + wait).min(crate::MAX_CLOCK));
                            }
                        }
                    }
                }
            }
            if let Some(at) = panel.due {
                let waiting = at > now && timing.is_some();
                if waiting {
                    self.pending.insert((at.to_bits(), id), ());
                } else {
                    panel.due = None;
                }
                if !waiting || values.contains_key(&id) {
                    let show = panel.target.unwrap() != waiting;
                    let text = if show { "visible" } else { "hidden" };
                    turn.set_column(
                        columns.store,
                        id,
                        VISIBILITY_COLUMN,
                        Kind::Str,
                        Some(Operand::Text(text)),
                    )?;
                    mutated = true;
                }
            }
            self.active.insert(id, panel);
        }
        Ok(mutated)
    }

    pub(super) fn due(&self) -> Option<f64> {
        self.pending
            .keys()
            .next()
            .map(|&(at, _)| f64::from_bits(at))
    }
}

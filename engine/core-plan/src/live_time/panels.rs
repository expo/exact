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
    #[cfg(exact_visibility_keyframes)]
    mount: Option<f64>,
    #[cfg(exact_visibility_keyframes)]
    projected: Option<bool>,
    choice: Option<u32>,
    target: Option<bool>,
    due: Option<f64>,
}

enum Timing {
    Transition([f64; 2]),
    #[cfg(exact_visibility_keyframes)]
    Fade(exact_motion::Animation),
}

#[derive(Clone, Default)]
pub(super) struct Panels {
    // Fixed sites have no repeated-row declaration. Only retain the timed ones.
    fixed: Rc<BTreeMap<SlotId, u32>>,
    timings: Rc<BTreeMap<(u32, Option<u32>), Timing>>,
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
            #[cfg(exact_visibility_keyframes)]
            if let Some(track) =
                crate::node_bindings(p, &node).find_map(|b| crate::visibility::track(p, &b))
            {
                timings.insert((declaration, None), Timing::Fade(track));
            }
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
                        timings.insert((declaration, choice), Timing::Transition(pair));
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
        let mut mounted = alloc::collections::BTreeSet::<SlotId>::new();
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
            |id| {
                if cfg!(exact_visibility_keyframes) {
                    mounted.insert(id);
                }
            },
            |id| removed.push(id),
        );
        let mut changed = mounted;
        changed.extend(values.keys().chain(choices.keys()).copied());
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
            let timing = self.timings.get(&(d, panel.choice));
            let running = timing.is_some() && !self.reduced && !(still && values.contains_key(&id));
            #[cfg(exact_visibility_keyframes)]
            if let Some(Timing::Fade(track)) = timing {
                if panel.mount.is_none() && crate::visibility::needs_opacity_start(track) {
                    // Reuse the session start read by both layer players. A reveal
                    // can create a new layer long after the slot was mounted.
                    if let Some(start) = crate::paint::session_ms(now) {
                        turn.set_style_choice(id, StyleId::AnimationStartTime as u16, start)?;
                        mutated = true;
                    }
                }
                let mount = *panel.mount.get_or_insert(now);
                if let Some(value) = values.get(&id) {
                    panel.target = Some(*value);
                }
                let finished =
                    self.reduced || panel.due.is_none() && self.active.get(&id).is_some();
                let (show, due) = sample(track, mount, now, finished);
                panel.due = due;
                if let Some(at) = due {
                    self.pending.insert((at.to_bits(), id), ());
                }
                let projected = show.or(panel.target);
                // A binding write already staged this turn takes precedence over
                // the previous column when deciding whether to write again.
                if values.get(&id).copied().or(panel.projected) != projected {
                    let text =
                        projected.map(|v| Operand::Text(if v { "visible" } else { "hidden" }));
                    turn.set_column(columns.store, id, VISIBILITY_COLUMN, Kind::Str, text)?;
                    mutated = true;
                }
                panel.projected = projected;
                self.active.insert(id, panel);
                continue;
            }
            let wrote = {
                let target = values.get(&id).copied();
                if let Some(target) = target {
                    let before = panel.target.replace(target);
                    // A reversal returns to the value still on screen.
                    if before != Some(target) && panel.due.take().is_none() && before.is_some() {
                        if let Some(&Timing::Transition([delay, duration])) = timing {
                            let wait = if target { delay } else { delay + duration };
                            if wait > 0. {
                                panel.due = Some((now + wait).min(crate::MAX_CLOCK));
                            }
                        }
                    }
                }
                target.is_some()
            };
            if let Some(at) = panel.due {
                let waiting = at > now && running;
                if waiting {
                    self.pending.insert((at.to_bits(), id), ());
                } else {
                    panel.due = None;
                }
                if !waiting || wrote {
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

#[cfg(exact_visibility_keyframes)]
fn sample(
    a: &exact_motion::Animation,
    mount: f64,
    now: f64,
    reduced: bool,
) -> (Option<bool>, Option<f64>) {
    use crate::visibility::{ms, shows};
    use exact_motion::{Direction, FillMode};
    let start = mount + ms(a.delay);
    let duration = ms(a.duration);
    let end = start + duration * a.iterations;
    let done = reduced || now >= end || now >= crate::MAX_CLOCK;
    let frames = &a.keyframes.0;
    let iteration = if done {
        a.iterations - 1.
    } else {
        let index = ((now - start) / duration)
            .floor()
            .clamp(0., a.iterations - 1.);
        // Subtracting a fractional mount can round across a boundary.
        // Compare against the same absolute times used to schedule wakes.
        if index + 1. < a.iterations && now >= start + duration * (index + 1.) {
            index + 1.
        } else if index > 0. && now < start + duration * index {
            index - 1.
        } else {
            index
        }
    };
    let odd = iteration % 2. == 1.;
    let reverse = match a.direction {
        Direction::Normal => false,
        Direction::Reverse => true,
        Direction::Alternate => odd,
        Direction::AlternateReverse => !odd,
    };
    let frame = |i: usize| &frames[if reverse { frames.len() - 1 - i } else { i }];
    let last = frames.len() - 1;
    if done {
        return (
            if matches!(a.fill, FillMode::Both | FillMode::Forwards) {
                shows(frame(last))
            } else {
                None
            },
            None,
        );
    }
    let wait = |at: f64| Some(at.min(crate::MAX_CLOCK));
    if now < start && !matches!(a.fill, FillMode::Both | FillMode::Backwards) {
        return (None, wait(start));
    }
    // Visibility changes at the first positive eased progress toward visible
    // and at full progress toward hidden. Reverse playback crosses the same
    // step strictly after its boundary.
    let mut visible = shows(frame(0)).unwrap();
    for i in 0..last {
        let left = frame(i);
        let right = frame(i + 1);
        let offset =
            |f: &exact_motion::animation::Keyframe| if reverse { 1. - f.offset } else { f.offset };
        let at = |t| start + duration * (iteration + t);
        let next = shows(right).unwrap();
        let boundary = at(offset(right));
        let jump = match a.easing {
            exact_motion::Easing::Steps { count, .. } => {
                let span = (offset(right) - offset(left)) / f64::from(count);
                Some(at(if reverse {
                    offset(right) - span
                } else {
                    offset(left) + span
                }))
            }
            _ => None,
        };
        if !visible && next {
            let reveal =
                if reverse { None } else { jump }.unwrap_or_else(|| at(offset(left)).next_up());
            if now < reveal {
                return (Some(false), wait(reveal));
            }
            visible = true;
        }
        if visible && !next && reverse {
            if let Some(edge) = jump {
                if now <= edge {
                    return (Some(true), wait(edge.next_up()));
                }
                visible = false;
            }
        }
        if now < boundary && (visible != next || i + 1 == last) {
            return (Some(visible), wait(boundary));
        }
        visible = next;
    }
    (Some(visible), wait(now.next_up()))
}

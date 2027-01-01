//! Compare the answers a later boundary revalidation reads, across arenas.
//! A standing sizing question can outlive the run that asked it. Replay that
//! actual question on the fresh tree, including its original constraint space.
use crate::incremental::{finished, parent_summary_eq, ObservedEntry};
#[cfg(exact_core_no_std)]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
use crate::*;

impl LayoutJob {
    /// The accepted fragment and its run, and whether the solver saved its children.
    /// A different saved fragment with the same serial completed a resumed layout.
    /// Public for tests.
    pub fn accepted_child_layout(&self, node: NodeKey) -> Option<(FragmentId, u64, bool)> {
        let obs = self.state.caches.observation(&node)?;
        let fragment = obs.accepted()?;
        let saved = self
            .state
            .bookmarks
            .get(&node)
            .is_some_and(|b| b.fragment == fragment && b.serial == obs.run_serial);
        Some((fragment, obs.run_serial, saved))
    }

    /// How many of the questions `node`'s parent asked it `fresh` answers alike for
    /// `other`, or the one that differs. Public for tests.
    pub fn compare_observations(
        &self,
        node: NodeKey,
        fresh: &mut Self,
        other: NodeKey,
    ) -> Result<usize, String> {
        finished!(fresh, "compare_observations", "turn");
        // An edit of a box first writes what waits about it and the boxes around it.
        let mut around = core::iter::successors(Some(node), |&at| self.tree.parent(at));
        if around.any(|at| self.state.deferred.waits(at)) {
            return Ok(0);
        }
        let Some(obs) = self.state.caches.observation(&node) else {
            return Ok(0);
        };
        if obs.parent().is_none()
            || !obs.missed.nothing_but_height()
            || !self.asked_by_accepted_layout(node, obs, false)
        {
            return Ok(0);
        }
        for answer in obs.questions.iter() {
            let solver = answer.solver();
            let question = match answer {
                ObservedEntry::Box(CacheKind::Layout, ..) => {
                    QuestionKind::Layout(answer.space(self.arena()).unwrap())
                }
                ObservedEntry::Box(..) => {
                    QuestionKind::Measure(answer.space(self.arena()).unwrap())
                }
                ObservedEntry::Intrinsic(_, a) | ObservedEntry::Allows(_, a) => {
                    QuestionKind::Intrinsic(IntrinsicInput {
                        epoch: fresh.tree().epoch(other),
                        ..a.input()
                    })
                }
            };
            let actual = {
                let slices = LayoutCheckpoints::default();
                let mut counts = RevalidationResult::default();
                let mut task = core::pin::pin!(fresh.run_isolated(
                    other,
                    solver,
                    question,
                    None,
                    &slices,
                    &mut counts
                ));
                loop {
                    if let core::task::Poll::Ready(answer) =
                        slices.poll(task.as_mut(), &mut Budget::new(4096))
                    {
                        break answer.map_err(|e| format!("fresh sizing refusal {e:?}"))?;
                    }
                }
            };
            let equal = match (actual, answer) {
                (FrameAnswer::Layout(id), ObservedEntry::Box(_, _, _, fragment)) => {
                    let equal = parent_summary_eq(
                        self.tree().style(node),
                        &self.arena().get(*fragment),
                        &fresh.arena().get(id),
                        || !baseline_is_read(self.tree(), node),
                    );
                    fresh.arena().release(id);
                    equal
                }
                (FrameAnswer::Intrinsic(sizes), ObservedEntry::Intrinsic(_, a)) => a.agrees(sizes),
                (FrameAnswer::Intrinsic(sizes), ObservedEntry::Allows(_, a)) => a.allows(sizes),
                _ => false,
            };
            if !equal {
                return Err(format!(
                    "{solver:?} {answer:?} differs from fresh {actual:?}"
                ));
            }
        }
        Ok(obs.questions.len())
    }
}

/// Whether a box around `node` can place one by the baseline of `node`, or the host is given it, as
/// that of a text is. It uses nothing of [`crate::leaf::Unread`], which it checks. Public for tests.
pub fn baseline_is_read(tree: &dyn LayoutTree, node: NodeKey) -> bool {
    use Display::{Block, Flex, FlowRoot, Grid, InlineBlock, InlineFlex, InlineGrid};
    let flex = |align| matches!(align, AlignItems::Baseline | AlignItems::LastBaseline);
    let own = |align| matches!(align, AlignSelf::Baseline | AlignSelf::LastBaseline);
    let grid = |align| match align {
        GridAlignment::Standard(a) | GridAlignment::Safe(a) | GridAlignment::Unsafe(a) => own(a),
        _ => false,
    };
    let mut around = core::iter::successors(Some(node), |&at| tree.parent(at));
    tree.has_measured_leaf(node)
        || around.any(|at| {
            let Some(above) = tree.parent(at).map(|above| tree.style(above)) else {
                return false;
            };
            let style = tree.style(at);
            if !matches!(style.display, Block | FlowRoot | Flex | Grid) {
                return true;
            }
            let items = &above.grid_container;
            let item = &style.grid_item;
            match above.display {
                Block | FlowRoot | InlineBlock => false,
                Flex | InlineFlex => flex(above.align_items) || own(style.align_self),
                Grid | InlineGrid => {
                    flex(above.align_items)
                        || own(style.align_self)
                        || [
                            items.align_items,
                            items.justify_items,
                            item.align_self,
                            item.justify_self,
                        ]
                        .into_iter()
                        .any(grid)
                }
                _ => true,
            }
        })
}

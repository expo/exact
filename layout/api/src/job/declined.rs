//! What a job knows of the boxes that the fast path declined.
use super::*;

/// A box that the fast path declined in runs that record. The general solver answers it at once
/// for `left` more layouts: that costs time at most, never an answer.
#[derive(Clone, Copy, Default)]
pub(crate) struct Declined {
    /// The declines in a row, counted to 7.
    pub(super) streak: u8,
    pub(super) left: u8,
    /// The generation of the styles that make the fast path decline the box in every resize.
    pub(super) misfit: Option<u64>,
    /// Whether it declines the box only at a height that it is given.
    pub(super) at_given_height: bool,
}

impl JobState {
    /// Whether `node`, or a box in it, was noted and no style or child has changed since.
    #[inline(never)]
    pub(super) fn is_misfit(&self, tree: &dyn LayoutTree, node: NodeKey) -> bool {
        self.deferred.resizes
            && (self.declined.get(&node)).is_some_and(|d| {
                d.misfit.is_some() && d.misfit == tree.natural_gen() && !d.at_given_height
            })
    }

    /// Whether the fast path leaves out the box that `q` asks. A long list may still be patched,
    /// and what is in a box that keeps its width, as in `prev`, often needs no layout.
    pub(super) fn leaves_out(
        &mut self,
        tree: &dyn LayoutTree,
        q: &Question,
        prev: Option<FragmentId>,
    ) -> bool {
        let node = q.node;
        if self.declined.is_empty() {
            return false;
        }
        if let QuestionKind::Layout(space) = &q.kind {
            let keeps_width = |prev| {
                let (id, epoch) = self.arena.with(prev, |f| f.key);
                let old = self.arena.space(id);
                epoch == tree.epoch(node)
                    && (old.fixed[0], old.available[0]) == (space.fixed[0], space.available[0])
            };
            if self.is_misfit(tree, node) && !prev.is_some_and(keeps_width) {
                return true;
            }
        }
        let Some(declined) = self.declined.get_mut(&node) else {
            return false;
        };
        let left_out = declined.left > 0 && tree.children(node).len() < 16;
        declined.left -= u8::from(left_out);
        left_out
    }

    /// From the fourth decline in a row on, 1, 3, 7 and then 15 layouts are left out. The box,
    /// or what it holds, may have changed since.
    pub(super) fn note_decline(&mut self, node: NodeKey) {
        let declined = self.declined.get_or_insert_with(node, Declined::default);
        let streak = (declined.streak + 1).min(7);
        let left = (1 << streak.saturating_sub(3)) - 1;
        (declined.streak, declined.left) = (streak, left);
    }

    /// Whether an answer may hold a layout that a boundary has replaced.
    #[inline]
    pub(crate) fn any_patched(&self) -> bool {
        !self.deferred.follows() && (self.any_patched_descendant || !self.patched_live.is_empty())
    }

    /// `asked` was declined for `misfit` in it. The boxes between them would be tried in turn,
    /// in this resize and the next, each time as far as `misfit`.
    #[cold]
    pub(super) fn note_misfit(&mut self, tree: &dyn LayoutTree, misfit: NodeKey, asked: NodeKey) {
        let gen = tree.natural_gen();
        self.declined_under = gen;
        let mut at = Some(misfit);
        while let Some(node) = at {
            let declined = self.declined.get_or_insert_with(node, Declined::default);
            (declined.misfit, declined.at_given_height) = (gen, false);
            at = tree.parent(node).filter(|_| node != asked);
        }
    }
}

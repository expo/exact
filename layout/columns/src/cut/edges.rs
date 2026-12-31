use super::margins::{collapsed_end_margin, end_margin, with_end_strut, SiblingCut};
use super::*;

pub(super) fn sole_child_at_start(ctx: &StepContext<'_>, frag: &Fragment) -> Option<FragmentId> {
    if frag.lines.is_some() || ctx.tree.style(frag.node).display != Display::Block {
        return None;
    }
    let mut children = frag
        .children
        .iter()
        .filter(|c| !positioned(ctx.tree.style(ctx.arena.borrow(c.fragment).node)));
    let c = children.next()?;
    (c.offset.y == Z && in_flow(ctx, c.fragment) && children.next().is_none()).then_some(c.fragment)
}

/// Only the end decoration can break away from a single indivisible
/// child that fills its block from the column start.
pub(super) fn indivisible_contents(ctx: &StepContext<'_>, frag: &Fragment) -> bool {
    sole_child_at_start(ctx, frag).is_some_and(|id| {
        let child = ctx.arena.borrow(id);
        child.size.height + frag.padding.bottom + frag.border.bottom == frag.size.height
            && monolithic(ctx.tree, child.node)
    })
}

/// The end edge can also belong to an enclosing block. A margin
/// between that edge and the whole box can fall at the break.
pub(super) fn starts_with_whole(ctx: &StepContext<'_>, frag: &Fragment) -> bool {
    let mut next = sole_child_at_start(ctx, frag);
    for _ in 0..MAX_DEPTH {
        let Some(id) = next else { break };
        let child = ctx.arena.borrow(id);
        if monolithic(ctx.tree, child.node) {
            return true;
        }
        next = sole_child_at_start(ctx, &child);
    }
    false
}

/// A forced sibling break can leave just one empty leaf in an automatic
/// block. Its unbroken margin strut still includes the previous sibling.
pub(super) fn final_empty<'a>(
    ctx: &StepContext<'_>,
    frag: &'a Fragment,
    at: Break,
) -> Option<&'a PlacedChild> {
    if !at.forced || at.owner != frag.node || at.ordinal == u32::MAX {
        return None;
    }
    let last = frag.children.get(at.ordinal as usize)?;
    let tree = ctx.tree;
    let style = tree.style(frag.node);
    let empty = ctx.arena.borrow(last.fragment);
    (empty.self_collapsing
        && empty.children.is_empty()
        && in_flow(ctx, last.fragment)
        && last_box_child(tree, frag.node) == Some(empty.node)
        && frag.lines.is_none()
        && style.display == Display::Block
        && style.size[1].is_auto()
        && style.min_size[1].is_auto()
        && frag.padding.bottom + frag.border.bottom == Z)
        .then_some(last)
}

impl Cutter<'_, '_> {
    /// Outside a constrained band, only the outermost open containing
    /// block can have spent part of its definite height in earlier columns.
    fn remaining_end(&self, frag: &Fragment) -> Option<(BlockEnd, U)> {
        if self.band.is_some() || self.used <= Z {
            return None;
        }
        let open = self.open.last()?;
        (open.node == frag.node && definite_container(self.ctx.tree.style(frag.node)))
            .then(|| (open.end, self.start + (frag.size.height - self.used).max(Z)))
    }

    /// The last child can still need a cut after a definite block has
    /// used its entire height. Its overflow affects fit alone.
    fn resumed_fit(&self, frag: &Fragment, top: U) -> Option<U> {
        let (kind, end) = self.remaining_end(frag)?;
        let direct = kind == BlockEnd::Following
            || self.after.is_some_and(|at| at.owner == frag.node)
                && self.row.uses_remaining_height(frag.node, kind)
                && !has_out_of_flow_tail(self.ctx, frag.node, true);
        let Some(last) = last_in_flow(self.ctx, frag) else {
            return direct.then_some(end);
        };
        let child = self.ctx.arena.borrow(last.fragment);
        let inside = self.row.last == Some(frag.node)
            && match kind {
                BlockEnd::InFlow => self.after.is_some_and(|at| {
                    !at.forced
                        && at.ordinal == u32::MAX
                        && (end == self.start && at.owner == child.node
                            || self.row.split && at.in_last_child(self.ctx, frag.node))
                }),
                // The child's unbroken end measures the deferred edges only
                // when the innermost edge still starts at this break.
                BlockEnd::Placed => {
                    end == self.start
                        && self
                            .open
                            .first()
                            .is_some_and(|b| b.end == BlockEnd::Deferred)
                        && break_before_end(self.ctx, frag.node, *last) == Some(self.start - top)
                }
                BlockEnd::Deferred | BlockEnd::Following => false,
            };
        (direct || inside).then(|| end.max(bottom(&child, top + last.offset.y)))
    }

    /// A maximum limits the block's pieces. Its last in-flow child
    /// can still need further columns after a forced break or a cut
    /// through the child itself.
    fn capped_overflow(&self, frag: &Fragment, top: U) -> Option<U> {
        let open = self.open.last()?;
        if self.row.last != Some(frag.node)
            || open.node != frag.node
            || open.end != BlockEnd::InFlow
        {
            return None;
        }
        let at = self.after?;
        let division = !at.forced && at.ordinal == u32::MAX;
        let sibling = at.forced_sibling();
        if !(division || sibling) {
            return None;
        }
        if open.remaining_max.is_none() {
            if !self.open.iter().any(|b| b.remaining_max.is_some()) {
                return None;
            }
            let end = top + nested_overflow(self.ctx, frag, at)?;
            return (end > self.end).then_some(end);
        }
        if at.owner != frag.node && !at.in_last_child(self.ctx, frag.node) {
            return None;
        }
        let last = last_in_flow(self.ctx, frag)?;
        let end = bottom(&self.ctx.arena.borrow(last.fragment), top + last.offset.y);
        (end > self.end && end > bottom(frag, top)).then_some(end)
    }

    /// The end that must fit can fall on either side of the unbroken
    /// block end after a margin is discarded or a child moves.
    pub(super) fn fit_end(&self, frag: &Fragment, top: U) -> U {
        // The discarded margin can lift the empty leaf above the
        // unbroken block end. Only the leaf has to fit in this piece.
        if self.row.last == Some(frag.node) {
            if let Some(last) = self.after.and_then(|at| final_empty(self.ctx, frag, at)) {
                return (top + last.offset.y).max(self.start);
            }
            // A forced break can move the last child past the original end.
            if let Some(end) = self.resumed_end {
                return end;
            }
        }
        if let Some(end) = self
            .resumed_fit(frag, top)
            .or_else(|| self.capped_overflow(frag, top))
        {
            return end;
        }
        let end = bottom(frag, top);
        // A deferred edge that fills the column overflows in one piece.
        // A negative margin can still lift the next sibling into this column.
        if end > self.end
            && end - frag.padding.bottom - frag.border.bottom <= self.start
            && self
                .open
                .iter()
                .any(|b| b.node == frag.node && b.end == BlockEnd::Deferred)
        {
            return self.end;
        }
        // A forced break after a divisible child must wait for its last
        // piece, even when it overflows a definite containing block.
        let ctx = self.ctx;
        if frag.size.height > Z
            && box_parent(ctx.tree, frag.node) == Some(ctx.node)
            && !ctx.tree.style(frag.node).size[1].is_auto()
            && has_out_of_flow_tail(ctx, frag.node, true)
        {
            if let Some(last) = last_in_flow(ctx, frag) {
                let child = ctx.arena.borrow(last.fragment);
                let child_end = bottom(&child, top + last.offset.y);
                if child_end > end
                    && !monolithic(ctx.tree, child.node)
                    && self.break_after_piece(last.fragment, end) == ColumnBreak::Force
                {
                    return child_end;
                }
            }
        }
        if top == self.start
            && end > self.end
            && frag.padding.bottom == Z
            && frag.border.bottom == Z
            && indivisible_contents(self.ctx, frag)
        {
            self.end
        } else {
            end
        }
    }

    pub(super) fn block_end(
        &mut self,
        frag: &Fragment,
        top: U,
        content_end: U,
        avoid: bool,
    ) -> Result<(), LayoutRefusal> {
        if let Some(band) = self.band.filter(|b| b.node == frag.node) {
            if let Some(pos) = band.split {
                self.push_division(frag.node, pos, avoid);
            }
            return Ok(());
        }
        // A lifted sibling can bring the previous piece's end inside
        // this band. Only out-of-flow children remain to be placed.
        let continuing = self.open.iter().find(|b| b.node == frag.node);
        let open = continuing.map(|b| b.end);
        if frag.node == self.ctx.node
            || open == Some(BlockEnd::Placed)
            || self.adjoining_tail(bottom(frag, top)).is_some()
        {
            return Ok(());
        }
        let floor = (top + frag.border.top + frag.padding.top).max(self.start);
        let (end, resumed_split) = match self.remaining_end(frag) {
            Some((kind, end)) if self.row.uses_remaining_height(frag.node, kind) => {
                // A pending forced break already carries the end decoration.
                (
                    end,
                    kind == BlockEnd::Following || self.pending_tail.is_none(),
                )
            }
            _ => (bottom(frag, top), false),
        };
        let limit = continuing.and_then(|b| b.remaining_max);
        let descendant_limit = self
            .after
            .filter(|at| {
                at.forced_sibling()
                    && self.ctx.tree.style(frag.node).size[1].is_auto()
                    && at.in_last_child(self.ctx, frag.node)
            })
            .and_then(|_| margins::nested_max(self.ctx, frag, self.open));
        let end = limit
            .or(descendant_limit)
            .map_or(end, |rest| end.min(self.start + rest));
        let resumed = if continuing.is_some() {
            self.resumed_child_end(frag, top, limit, end)?
        } else {
            None
        };
        if self.row.last == Some(frag.node) {
            self.resumed_end = resumed.as_ref().and_then(|r| r.fit);
        }
        let (content_end, end) = resumed.map_or((content_end, end), |r| (r.content, r.block));
        let ceiling = end - frag.border.bottom - frag.padding.bottom;
        // A gap after the last child offers a cut even in the first
        // piece. A pending forced break already owns the decoration.
        let fresh_gap = open.is_none()
            && content_end < ceiling
            && self.pending_tail.is_none()
            && self.row.last == Some(frag.node)
            && definite_container(self.ctx.tree.style(frag.node))
            && last_in_flow(self.ctx, frag).is_some();
        // With an earlier cut available, try to reach the end of the
        // content before moving the entire block. Free space below a
        // size-contained child or a block ending in a whole box can divide.
        if self.end < content_end
            && content_end < ceiling
            && !self.candidates.is_empty()
            && definite_container(self.ctx.tree.style(frag.node))
            && box_parent(self.ctx.tree, frag.node) == Some(self.ctx.node)
            && last_in_flow(self.ctx, frag).is_some_and(|c| {
                let child = self.ctx.arena.borrow(c.fragment);
                self.ctx.tree.style(child.node).size_containment().is_some()
                    || indivisible_contents(self.ctx, &child)
                    || self.row.last == Some(frag.node)
                        && ceiling == end
                        && last_whole_start(self.ctx, &child).is_some()
            })
        {
            self.push_division(frag.node, content_end, avoid);
            return Ok(());
        }
        if floor >= self.end {
            // A later forced break can be the only candidate even
            // though the first block had no room to start. Include its
            // shortage when choosing the next balanced height.
            if self.candidates.is_empty()
                && self.started
                && top >= self.end
                && end > top
                && leading::divisible(self.ctx, frag)
            {
                // At the boundary the child starts in a fresh column.
                // If it spans several, the last slice is the shortage
                // at the final break inside the child.
                let limit = self.end - self.start;
                let growth = if top == self.end && limit > Z && frag.size.height > limit {
                    last_slice(frag.size.height, limit)
                } else {
                    end - self.end
                };
                self.required_growth = Some(growth);
            }
            return Ok(());
        }
        // A column can end in the margin before the end decoration.
        // A forced break after the child already owns that space.
        let margin_break = self.after.filter(|at| {
            self.end < ceiling
                && ceiling < end
                && self.start >= top
                && (at.forced_sibling() || !at.forced && at.ordinal == u32::MAX)
                && at.owner != frag.node
                && at.in_last_child(self.ctx, frag.node)
                && last_in_flow(self.ctx, frag).is_some_and(|c| {
                    let child = self.ctx.arena.borrow(c.fragment);
                    // A decorated child traps its own end margin. Only
                    // the space outside it can carry the outer edge.
                    let carries_edge = child.padding.bottom + child.border.bottom == Z
                        || end - ceiling <= ceiling - content_end;
                    carries_edge && edge_break(self.ctx, c.fragment, 1) != ColumnBreak::Force
                })
        });
        // After a break inside an automatic block, prefer to grow the
        // column over leaving only the end decoration for another piece.
        // A definite column limit can still require that last cut.
        if (ceiling <= self.end || margin_break.is_some())
            && self.end < end
            && self.start < content_end
            && content_end <= self.end
            && self.ctx.tree.style(frag.node).size[1].is_auto()
            && self
                .after
                .is_some_and(|at| at.boundary(self.ctx, frag).is_some())
            && self.cleared_block != Some(frag.node)
            && (self.candidates.iter().all(|c| c.appeal == LAST_RESORT)
                || content_end == self.end
                    && open == Some(BlockEnd::InFlow)
                    && sole_child_at_start(self.ctx, frag)
                        .is_some_and(|id| self.only_inner_breaks(&self.ctx.arena.borrow(id))))
        {
            // A soft cut can discard the rest of the margin.
            self.required_growth = Some(if margin_break.is_some_and(|at| !at.forced) {
                end - ceiling
            } else {
                end - self.end
            });
        }
        if content_end <= self.end && self.end < ceiling {
            let (pos, fit) = self.margin_break(frag, ceiling..end);
            self.push_division_with_fit(frag.node, pos, fit, avoid);
        } else if (resumed_split || fresh_gap)
            && self.start < ceiling
            && content_end <= self.end
            && self.end < end
        {
            // Before separating the end edge, try to fit it with the
            // child that moved or the sibling that reached the padding.
            if open == Some(BlockEnd::InFlow) || content_end >= ceiling {
                self.required_growth = Some(end - self.end);
            }
            self.push_division(frag.node, ceiling, avoid);
        } else if end > ceiling
            && self.candidates.is_empty()
            && (self.end == ceiling && content_end <= self.end
                || open == Some(BlockEnd::InFlow)
                    && self.row.can_defer_edge(frag.node)
                    && self.start < ceiling
                    && content_end <= ceiling
                    && ceiling < self.end
                    && self.end < end
                || open == Some(BlockEnd::Deferred)
                    && self.start < ceiling
                    // In the last block an oversized inner edge can
                    // overflow alone, leaving the outer edge for later.
                    && (ceiling < self.end
                        || self.open.last().is_some_and(|b| Some(b.node) == self.row.last))
                    && self.end < end
                || top == self.start
                    && content_end > self.end
                    && (indivisible_contents(self.ctx, frag)
                        || content_end <= ceiling
                            && self.ctx.tree.style(frag.node).size[1].is_auto()
                            && self.ctx.tree.style(frag.node).min_size[1].is_auto()
                            && starts_with_whole(self.ctx, frag)))
        {
            // Leave the end decoration for the next piece only when no
            // earlier break can keep it with the rest of the block.
            self.push_division(frag.node, ceiling, avoid);
        }
        Ok(())
    }
}

/// The last divisible child of a capped block can outlive both the
/// block and its automatic parent. Include it in the run after the
/// forced break and keep its later cuts available at the trial height.
pub(super) fn nested_overflow(ctx: &StepContext<'_>, parent: &Fragment, at: Break) -> Option<U> {
    if !ctx.tree.style(parent.node).size[1].is_auto() {
        return None;
    }
    let placed = last_in_flow(ctx, parent)?;
    let block = ctx.arena.borrow(placed.fragment);
    let style = ctx.tree.style(block.node);
    if last_box_child(ctx.tree, parent.node) != Some(block.node)
        || !style.size[1].is_auto()
        || style.max_size[1].is_auto()
        || !style.margin[2].is_zero_px()
    {
        return None;
    }
    let index = last_in_flow_index(ctx, &block)?;
    let last = block.children.get(index)?;
    let leaf = ctx.arena.borrow(last.fragment);
    if monolithic(ctx.tree, leaf.node)
        || !leaf.children.is_empty()
        || leaf.lines.is_some()
        || leaf.size.height == Z
    {
        return None;
    }
    if at.owner == block.node {
        // In the unbroken block, the preceding sibling must meet the
        // last child. The measured continuation already starts there.
        if block.index == 0 {
            let before = block.children.get(index.checked_sub(1)?)?;
            let previous = ctx.arena.borrow(before.fragment);
            if !at.forced
                || at.ordinal as usize != index
                || bottom(&previous, before.offset.y) != last.offset.y
            {
                return None;
            }
        }
    } else if at.owner != leaf.node
        && ctx.tree.style(leaf.node).column_style().breaks[1] != ColumnBreak::Force
    {
        return None;
    }
    let extent = bottom(&leaf, last.offset.y);
    (extent > block.size.height).then_some(placed.offset.y + extent)
}

impl Column {
    /// A forced break discards the preceding margin during placement, but
    /// the unbounded run still includes it in the balancing estimate.
    pub(crate) fn run_height(
        &self,
        ctx: &StepContext<'_>,
        content: &Fragment,
        from: &Resume,
        overflow: crate::balance::RowOverflow,
    ) -> Result<U, LayoutRefusal> {
        let direct = self
            .next
            .as_ref()
            .filter(|next| next.after.is_some_and(|at| at.owner == content.node));
        let mut height = margins::run_height(
            ctx,
            content,
            &self.children,
            (self.next.is_none() || direct.is_some()).then_some(U::MAX),
            Some((from, overflow)),
        )?;
        if let (Some(at), Some(last)) = (
            from.after.filter(|at| at.forced_sibling()),
            self.children.last(),
        ) {
            let parent = ctx.arena.borrow(last.fragment);
            if last_box_child(ctx.tree, ctx.node) == Some(parent.node) {
                if let Some(end) = at.run_overflow(ctx, &parent) {
                    height = height.max(last.offset.y + end);
                }
            }
        }
        if self.tail_only {
            if let Some(last) = self.children.last() {
                let block = ctx.arena.borrow(last.fragment);
                let own = end_margin(ctx, content, block.node)?;
                let collapsed = with_end_strut(own, &block);
                // The last child can overflow a definite block. Its end
                // contributes to the run shared across columns.
                let extent = last_in_flow(ctx, &block).map_or(Z, |p| {
                    let child = ctx.arena.borrow(p.fragment);
                    p.offset.y + before_float(ctx, &child, None)
                });
                return Ok(height.max(last.offset.y + (block.size.height + collapsed).max(extent)));
            }
        }
        let Some(next) = direct else {
            return Ok(height);
        };
        let mut height = height.max(next.start - from.start);
        if let Some(last) = self.children.last() {
            let block = ctx.arena.borrow(last.fragment);
            if definite_container(ctx.tree.style(block.node)) {
                if let Some(end) = deferred_overflow(ctx, &block, block.size.height) {
                    height = height.max(last.offset.y + end);
                }
            }
        }
        Ok(height)
    }
}

pub(super) fn in_flow(ctx: &StepContext<'_>, id: FragmentId) -> bool {
    let s = ctx.tree.style(ctx.arena.borrow(id).node);
    s.float == FloatSide::None && !positioned(s)
}

pub(super) fn last_in_flow_index(ctx: &StepContext<'_>, frag: &Fragment) -> Option<usize> {
    (0..frag.children.len()).rev().find(|&i| {
        frag.children
            .get(i)
            .is_some_and(|c| in_flow(ctx, c.fragment))
    })
}

pub(super) fn last_in_flow<'a>(
    ctx: &StepContext<'_>,
    frag: &'a Fragment,
) -> Option<&'a PlacedChild> {
    frag.children.get(last_in_flow_index(ctx, frag)?)
}

/// A float resumes at the preceding block's border edge. A maximum
/// or a negative margin can leave a divisible child past that edge.
pub(super) fn before_float(ctx: &StepContext<'_>, block: &Fragment, remaining: Option<U>) -> U {
    let style = ctx.tree.style(block.node);
    let height = block.size.height;
    if !style.size[1].is_auto()
        || style.display != Display::Block
        || monolithic(ctx.tree, block.node)
    {
        return height;
    }
    let Some(last) = last_in_flow(ctx, block) else {
        return height;
    };
    let child = ctx.arena.borrow(last.fragment);
    let whole = monolithic(ctx.tree, child.node);
    let extent = bottom(&child, last.offset.y);
    if let Some(rest) = remaining.filter(|&rest| rest < height) {
        return if whole { rest } else { rest.max(extent) };
    }
    if whole || !child.children.is_empty() {
        return height;
    }
    height.max(extent)
}

/// A definite block can keep unused space before the decoration.
/// The first piece needs positive height and the last child must
/// finish within the border box, even if it extends into the padding.
fn can_slice_end(frag: &Fragment, end: U) -> bool {
    let edge = frag.padding.bottom + frag.border.bottom;
    edge > Z && frag.size.height > edge && end <= frag.size.height
}

pub(super) fn can_defer_end(ctx: &StepContext<'_>, frag: &Fragment) -> bool {
    last_in_flow(ctx, frag).is_some_and(|last| {
        can_slice_end(
            frag,
            last.offset.y + ctx.arena.borrow(last.fragment).size.height,
        )
    })
}

/// An absolute child can be placed on an ancestor of its static position.
/// Follow the last in-flow path to measure the break from the block start.
fn break_before_end(
    ctx: &StepContext<'_>,
    mut parent: NodeKey,
    mut item: PlacedChild,
) -> Option<U> {
    let mut top = Z;
    for _ in 0..MAX_DEPTH {
        top = top + item.offset.y;
        let child = ctx.arena.borrow(item.fragment);
        // A maximum can shorten the piece without moving the static
        // position back across a forced break.
        if tail_fits(ctx, parent, true, absolute_tail(ctx, parent)) {
            return (edge_break(ctx, item.fragment, 1) == ColumnBreak::Force)
                .then(|| bottom(&child, top));
        }
        if monolithic(ctx.tree, child.node) || child.lines.is_some() {
            break;
        }
        let Some(last) = last_in_flow(ctx, &child) else {
            break;
        };
        parent = child.node;
        item = *last;
    }
    None
}

/// The unbounded run includes the overflowing end. In a finite column
/// the nested break must fit both the block and the space left in the column.
fn deferred_overflow(ctx: &StepContext<'_>, block: &Fragment, space: U) -> Option<U> {
    let last = last_in_flow(ctx, block)?;
    let end = bottom(&ctx.arena.borrow(last.fragment), last.offset.y);
    if end <= space {
        return None;
    }
    let at = break_before_end(ctx, block.node, *last)?;
    (at <= block.size.height.min(space)).then_some(end)
}

#[derive(Clone, Copy)]
pub(super) struct AttachedEnd {
    pub index: usize,
    pub space: U,
    pub limit: Option<U>,
}

/// The last child carries its block's trailing margin space and decorations
/// only when there is no break or free block space to divide after it.
pub(super) fn attached_end(
    ctx: &StepContext<'_>,
    frag: &Fragment,
) -> Result<Option<AttachedEnd>, LayoutRefusal> {
    let mut children = (0..frag.children.len()).rev().filter_map(|i| {
        let c = frag.children.get(i)?;
        let child = ctx.arena.borrow(c.fragment);
        let s = ctx.tree.style(child.node);
        (!positioned(s)).then_some((i, c, child.size.height))
    });
    let Some((index, last, height)) = children.next() else {
        return Ok(None);
    };
    let style = ctx.tree.style(frag.node);
    let decoration = frag.padding.bottom + frag.border.bottom;
    let bottom = last.offset.y + height;
    if decoration > Z
        && (style.size[1].is_auto() || can_slice_end(frag, bottom))
        && break_before_end(ctx, frag.node, *last).is_some()
    {
        return Ok(None);
    }
    let end = frag.size.height - bottom;
    // A break before the last child can truncate adjoining margins and
    // change the space left in a block with a definite height.
    let alone = children.next().is_none();
    let limit = if !alone && decoration > Z {
        automatic_max(ctx, frag)?
    } else {
        None
    };
    if !alone {
        if let Some(margin) = collapsed_end_margin(ctx, frag, last.fragment)? {
            return Ok(Some(AttachedEnd {
                index,
                space: decoration + margin,
                limit,
            }));
        }
    }
    if !alone && end < decoration {
        return Ok(None);
    }
    if end > decoration && (!style.size[1].is_auto() || style.aspect_ratio.is_some()) {
        return Ok(None);
    }
    if end > decoration && !style.min_size[1].is_auto() {
        let edges = frag.border.top + frag.padding.top + decoration;
        let Some(minimum) = resolve_length(style.min_size[1], None, ctx.tree.calc_table())? else {
            return Ok(None);
        };
        let required = if alone {
            bottom + decoration
        } else {
            height + edges
        };
        if style.box_sizing.border_size(minimum, edges) > required {
            return Ok(None);
        }
    }
    // Overflow can occupy some or all of an ancestor's trailing edge.
    // Keep the signed distance until the whole path has been measured.
    Ok(Some(AttachedEnd {
        index,
        space: end,
        limit,
    }))
}

pub(super) fn absolute_tail(ctx: &StepContext<'_>, node: NodeKey) -> bool {
    last_box_child(ctx.tree, node).is_some_and(|n| ctx.tree.style(n).position == Position::Absolute)
}

/// A trailing float or absolute child keeps a place after a forced
/// break. An absolute fragment can live on an ancestor, so consult
/// the box tree even when no such child appears on the fragment.
pub(super) fn has_out_of_flow_tail(ctx: &StepContext<'_>, node: NodeKey, fits_end: bool) -> bool {
    tail_fits(ctx, node, fits_end, false)
}

fn tail_fits(ctx: &StepContext<'_>, node: NodeKey, fits_end: bool, fits_max: bool) -> bool {
    let tree = ctx.tree;
    if node == ctx.node {
        return false;
    }
    let Some(last) = last_box_child(tree, node) else {
        return false;
    };
    let style = tree.style(last);
    let float = style.float != FloatSide::None && !positioned(style);
    if !float && style.position != Position::Absolute {
        return false;
    }
    let mut current = node;
    while let Some(parent) = box_parent(tree, current) {
        let s = tree.style(current);
        if s.display != Display::Block
            || !s.min_size[1].is_auto()
            || !s.max_size[1].is_auto() && (!s.size[1].is_auto() || !fits_max)
            || !fits_end && !s.size[1].is_auto()
        {
            return false;
        }
        if parent == ctx.node {
            return if float {
                s.display == Display::Block
                    && !s.is_scroll_container()
                    && !s.establishes_columns()
                    && s.float == FloatSide::None
            } else {
                crate::positioned_flow::can_place(s, tree.style(parent))
            };
        }
        current = parent;
    }
    false
}

/// The break property a box carries at its block-start (`side` 0) or
/// block-end edge, with what its first or last in-flow child carries there
/// (CSS Fragmentation 3 §3.1): a forced value wins, then avoid.
pub(crate) fn edge_break(ctx: &StepContext<'_>, id: FragmentId, side: usize) -> ColumnBreak {
    edge_break_until(ctx, id, side, None)
}

fn edge_break_until(
    ctx: &StepContext<'_>,
    id: FragmentId,
    side: usize,
    through: Option<NodeKey>,
) -> ColumnBreak {
    let mut value = ColumnBreak::Auto;
    let mut enclosed = true;
    let mut frag = ctx.arena.borrow(id);
    let mut current = Some(frag.node);
    for _ in 0..MAX_DEPTH {
        let Some(node) = current else { break };
        let own = ctx.tree.style(node).column_style().breaks[side];
        value = match (value, own) {
            (ColumnBreak::Force, _) | (_, ColumnBreak::Force) => ColumnBreak::Force,
            (ColumnBreak::Avoid, _) | (_, ColumnBreak::Avoid) => ColumnBreak::Avoid,
            _ => ColumnBreak::Auto,
        };
        current = None;
        if through == Some(node) || frag.lines.is_some() || monolithic(ctx.tree, node) {
            break;
        }
        let edge = {
            let edge = if side == 0 {
                frag.children.iter().find(|c| in_flow(ctx, c.fragment))
            } else {
                last_in_flow(ctx, &frag)
            };
            if let Some(edge) = edge {
                let style = ctx.tree.style(node);
                if matches!(style.display, Display::Flex | Display::Grid) {
                    let one_row = style.display == Display::Flex
                        && !style.flex_direction.is_column()
                        && style.flex_wrap == FlexWrap::Nowrap;
                    // A forced edge on any parallel item at this row edge
                    // is an edge of the row as a whole.
                    if ctx.tree.parent(node) == Some(ctx.node)
                        && frag
                            .children
                            .iter()
                            .filter(|c| in_flow(ctx, c.fragment))
                            .any(|item| {
                                (one_row || item.offset.y == edge.offset.y)
                                    && ctx
                                        .tree
                                        .style(ctx.arena.borrow(item.fragment).node)
                                        .column_style()
                                        .breaks[side]
                                        == ColumnBreak::Force
                            })
                    {
                        return ColumnBreak::Force;
                    }
                }
            }
            edge.copied()
        };
        if let Some(child) = edge {
            let next = ctx.arena.borrow(child.fragment);
            if side == 1 {
                // An out-of-flow child takes the break inside
                // the block only while its content fits the ancestors.
                enclosed &= child.offset.y + next.size.height <= frag.size.height;
                if has_out_of_flow_tail(ctx, node, enclosed) {
                    break;
                }
            }
            frag = next;
            current = Some(frag.node);
        }
    }
    value
}

impl Resume {
    /// The outermost open box owns the height spent in earlier columns.
    /// Both fitting and placement must deduct the same gap after a soft break.
    pub(super) fn divides_last(&self, ctx: &StepContext<'_>, frag: &Fragment, limit: U) -> bool {
        if !self
            .open
            .last()
            .is_some_and(|b| b.node == frag.node && b.end == BlockEnd::InFlow)
        {
            return false;
        }
        // A previous piece can already include part of the end decoration.
        if self.used > Z && self.used >= frag.size.height - frag.padding.bottom - frag.border.bottom
        {
            return true;
        }
        let Some(at) = self.after else {
            return false;
        };
        let free_end = frag.padding.bottom + frag.border.bottom == Z
            && !has_out_of_flow_tail(ctx, frag.node, true);
        if at.forced {
            // The unused space before a forced sibling break also
            // counts toward the containing block's height.
            let index = at.ordinal as usize;
            return at.owner == frag.node
                && frag.lines.is_none()
                && free_end
                && index > 0
                && last_in_flow_index(ctx, frag) == Some(index)
                && frag
                    .children
                    .get(index)
                    .is_some_and(|c| c.offset.y < self.used);
        }
        if last_in_flow(ctx, frag).is_some_and(|c| {
            let child = ctx.arena.borrow(c.fragment);
            monolithic(ctx.tree, child.node) || last_whole_start(ctx, &child).is_some()
        }) {
            return true;
        }
        if at.owner != frag.node {
            return self.used > Z
                && free_end
                && at.ordinal == u32::MAX
                && at.in_last_child(ctx, frag.node);
        }
        if frag.lines.is_some() {
            return false;
        }
        // Without an end decoration or a trailing static position, the
        // gap also counts across later cuts through the block's free space.
        if at.ordinal == u32::MAX {
            return free_end;
        }
        let Some(c) = frag.children.get(at.ordinal as usize) else {
            return false;
        };
        // A child taller than a column overflows whole.
        let child = ctx.arena.borrow(c.fragment);
        c.offset.y < self.used
            && child.size.height <= limit
            && (free_end || child.size.height >= frag.size.height - self.used)
            && in_flow(ctx, c.fragment)
            && (monolithic(ctx.tree, child.node)
                || indivisible_contents(ctx, &child)
                || last_whole_start(ctx, &child).is_some())
    }
}

/// A chain of automatic blocks can share the same end edge.
fn ends_with_decoration(ctx: &StepContext<'_>, mut id: FragmentId) -> bool {
    for _ in 0..MAX_DEPTH {
        let frag = ctx.arena.borrow(id);
        if monolithic(ctx.tree, frag.node) || frag.lines.is_some() {
            return false;
        }
        let Some(c) = last_in_flow(ctx, &frag) else {
            return false;
        };
        let end = bottom(&ctx.arena.borrow(c.fragment), c.offset.y);
        if frag.padding.bottom + frag.border.bottom > Z {
            return can_slice_end(&frag, end);
        }
        if end != frag.size.height || !ctx.tree.style(frag.node).size[1].is_auto() {
            return false;
        }
        id = c.fragment;
    }
    false
}

fn last_whole_start(ctx: &StepContext<'_>, frag: &Fragment) -> Option<U> {
    if frag.padding.bottom + frag.border.bottom > Z || !ctx.tree.style(frag.node).size[1].is_auto()
    {
        return None;
    }
    let last = last_in_flow(ctx, frag)?;
    let item = ctx.arena.borrow(last.fragment);
    (bottom(&item, last.offset.y) == frag.size.height && monolithic(ctx.tree, item.node))
        .then_some(last.offset.y)
}

impl Cutter<'_, '_> {
    pub(super) fn can_break_in_child(
        &self,
        parent: &Fragment,
        top: U,
        child: &Fragment,
        child_top: U,
    ) -> bool {
        let end = bottom(parent, top);
        let child_end = bottom(child, child_top);
        if parent.node == self.ctx.node || child_end <= end {
            return self.fits_before_tail(child, child_top);
        }
        // The last child can fill the column even when the parent ends
        // earlier. Its break can divide the parent's remaining decoration.
        let edge = parent.border.bottom + parent.padding.bottom;
        if let Some((_, rest)) = self.remaining_end(parent) {
            return rest - self.start >= edge
                && (rest <= self.end || self.fits_deferred_end(parent, top, rest))
                && self.fits_before_tail(child, child_top);
        }
        // Without a following sibling, this is the only break that
        // exposes the child's overflow to the unbounded measurement.
        if self.end == U::MAX
            && self.row.last == Some(parent.node)
            && definite_container(self.ctx.tree.style(parent.node))
            && deferred_overflow(self.ctx, parent, parent.size.height).is_some()
        {
            return true;
        }
        if edge > Z || !definite_container(self.ctx.tree.style(parent.node)) {
            return false;
        }
        if child_end == self.end && indivisible_contents(self.ctx, child) {
            return true;
        }
        // When the last whole box straddles its parent's end, a finite
        // column can leave an earlier sibling behind. The balance floor
        // and unbounded measurement runs have no such cut.
        self.row.last == Some(parent.node)
            && self.end != U::MAX
            && end <= self.end
            && last_whole_start(self.ctx, child).is_some_and(|start| {
                child_top + start < end && (start > Z || child_end <= self.end)
            })
    }

    // With a sibling still to place, a partial edge must reach this
    // column and the overflowing child must fit in the next one.
    fn fits_deferred_end(&self, frag: &Fragment, top: U, rest: U) -> bool {
        let space = self.end - top;
        let edge = frag.padding.bottom + frag.border.bottom;
        deferred_overflow(self.ctx, frag, space).is_some_and(|extent| {
            rest <= self.end
                || self.row.last == Some(frag.node)
                || rest - edge <= self.end && extent - space <= self.end - self.start
        })
    }

    fn fits_before_tail(&self, frag: &Fragment, top: U) -> bool {
        // Earlier pieces can exhaust a definite height before the last
        // child finishes. A soft break can also leave a gap that counts
        // toward that height when only the end decoration must move.
        let rest = self.remaining_end(frag);
        let end = rest
            .filter(|(_, end)| {
                (*end <= self.end || !self.after.is_some_and(|at| at.forced))
                    && last_in_flow(self.ctx, frag).is_some_and(|c| {
                        top + c.offset.y + self.ctx.arena.borrow(c.fragment).size.height <= self.end
                    })
            })
            .map_or_else(|| bottom(frag, top), |(_, end)| end);
        if end <= self.end {
            return true;
        }
        let automatic = self.used > Z
            && self.band.is_none()
            && self.ctx.tree.style(frag.node).size[1].is_auto()
            && self.open.iter().any(|b| b.node == frag.node);
        if rest.is_some_and(|(_, end)| self.fits_deferred_end(frag, top, end))
            || automatic && deferred_overflow(self.ctx, frag, self.end - top).is_some()
        {
            return true;
        }
        let edge = frag.padding.bottom + frag.border.bottom;
        if edge > Z {
            if !can_defer_end(self.ctx, frag) {
                return false;
            }
            if end - edge <= self.end {
                return true;
            }
        }
        // A forced break can divide the space before the end padding.
        // A following sibling needs a column that can hold the whole edge.
        let can_divide =
            self.row.last == Some(frag.node) || edge > Z && edge <= self.end - self.start;
        definite_container(self.ctx.tree.style(frag.node))
            && box_parent(self.ctx.tree, frag.node) == Some(self.ctx.node)
            && last_in_flow(self.ctx, frag).is_some_and(|c| {
                let child = self.ctx.arena.borrow(c.fragment);
                let child_end = bottom(&child, top + c.offset.y);
                if child_end > self.end {
                    // A resumed containing block can finish its own piece
                    // while the automatic child defers just its end edge.
                    return rest.is_some()
                        && self.ctx.tree.style(child.node).size[1].is_auto()
                        && child_end - child.padding.bottom - child.border.bottom <= self.end
                        && ends_with_decoration(self.ctx, c.fragment);
                }
                edge == Z && rest.is_some() && ends_with_decoration(self.ctx, c.fragment)
                    || can_divide
                        && (indivisible_contents(self.ctx, &child)
                            || last_whole_start(self.ctx, &child).is_some())
            })
    }

    fn adjoining_tail(&self, edge: U) -> Option<usize> {
        self.pending_tail
            .filter(|&i| self.candidates[i].pos == edge)
    }

    fn break_before_tail(&mut self, owner: NodeKey, pos: U, fit: U, holds_content: bool) {
        self.push(
            Candidate {
                whole_end: None,
                pos,
                fit,
                appeal: PERFECT,
                forced: true,
                at: Break {
                    owner,
                    ordinal: u32::MAX,
                    forced: true,
                },
            },
            holds_content,
        );
    }

    /// An indivisible child can move whole or overflow its column and
    /// still leave the static position within every enclosing maximum.
    fn fits_static_break(
        &self,
        frag: &Fragment,
        id: FragmentId,
        fit: U,
        end: U,
        limit: U,
    ) -> Result<bool, LayoutRefusal> {
        let ctx = self.ctx;
        let edge = frag.padding.bottom + frag.border.bottom;
        if limit == U::MAX || fit + edge > limit {
            return Ok(false);
        }
        let child = ctx.arena.borrow(id);
        if child.size.height <= self.end - self.start {
            return Ok(true);
        }
        // A positive margin is discarded at the break. A negative one
        // can lift a following sibling above the child's overflow.
        let margin = end_margin(ctx, frag, child.node)?;
        let separate = self
            .open
            .last()
            .map_or(edge > Z, |b| Some(b.node) != self.row.last);
        // A lifted edge at the column end has a definite restart
        // position even when another block follows the break.
        let at_edge = edge > Z && fit + margin == self.end;
        Ok((margin >= Z || !separate || at_edge) && (edge == Z || end - edge <= self.end))
    }

    pub(super) fn trailing_break(
        &mut self,
        frag: &Fragment,
        top: U,
        previous: Previous,
        fits_end: bool,
        limit: U,
    ) -> Result<(), LayoutRefusal> {
        let ctx = self.ctx;
        let Previous { id, fit, .. } = previous;
        let end = bottom(frag, top);
        let style = ctx.tree.style(frag.node);
        let direct = box_parent(ctx.tree, frag.node) == Some(ctx.node);
        let whole = monolithic(ctx.tree, ctx.arena.borrow(id).node);
        // An oversized child can leave its static break inside the
        // enclosing maximum. A negative margin lifts the end padding
        // without moving the break to the next sibling.
        let edge = frag.padding.bottom + frag.border.bottom;
        let whole_tail = whole && absolute_tail(ctx, frag.node);
        let first_tail = whole_tail && self.candidates.is_empty();
        let edge_start = end - edge;
        let lifted = !direct
            && first_tail
            && limit != U::MAX
            && fit + edge <= limit
            && edge > Z
            && top == self.start
            && fit > self.end
            && (end < fit || edge_start < fit && edge_start > self.end)
            && style.size[1].is_auto();
        let whole_overflows = end <= self.end
            && fit > self.end
            && whole
            && (direct
                || lifted
                || self
                    .open
                    .iter()
                    .any(|b| b.node == frag.node && b.remaining_max.is_some()));
        // A block can fit before its last whole child does.
        // Keep the forced break pending if an earlier cut can move that child.
        let enclosed = whole_overflows || fit <= end || direct && fit <= self.end;
        let fit = if whole_overflows && self.candidates.is_empty() {
            end
        } else {
            fit
        };
        // Prefer an earlier break, even between children of this block.
        // Without one the last child can leave the end decoration alone.
        // A single whole child can extend past the start of the
        // padding when the maximum is smaller than that child.
        let overflows_edge =
            fit > edge_start && frag.children.len() == 1 && !style.max_size[1].is_auto() && whole;
        // A positive margin can separate the child from the padding.
        // Defer the padding alone only if the gap also fits here.
        let defer = frag.node != ctx.node
            && self.candidates.is_empty()
            && (fit <= edge_start || overflows_edge)
            && edge_start <= self.end
            && self
                .open
                .iter()
                .find(|b| b.node == frag.node)
                .and_then(|b| b.remaining_max)
                .is_none_or(|r| self.start + r > self.end)
            && fit <= self.end
            && self.end < end
            && style.display == Display::Block
            && style.size[1].is_auto();
        // A whole child at the column start can overflow its maximum.
        // The next sibling uses the unbroken edge, but only the unused
        // part of the maximum counts when fitting the enclosing padding.
        let capped = first_tail
            && (whole_overflows || fit > end && end == limit && top == self.start && edge == Z);
        let fits_max = capped
            || lifted
            || fit <= self.end
            || whole_tail && self.fits_static_break(frag, id, fit, end, limit)?;
        // Keep the innermost break when several static positions share
        // an edge. It carries the remaining height under the maximum.
        if self.adjoining_tail(fit).is_none()
            && (defer || tail_fits(ctx, frag.node, fits_end && enclosed, fits_max))
            && self.break_after_piece(id, end) == ColumnBreak::Force
        {
            let overflowing = whole_tail && fit > self.end;
            let (pos, extent) = if capped {
                (end, end.min(limit))
            } else if overflowing
                && edge > Z
                && edge_start > self.end
                && limit == U::MAX
                && style.size[1].is_auto()
                && style.min_size[1].is_auto()
            {
                // Resume at the deferred decoration. The child's end
                // margin separates it from the unbroken border edge.
                (edge_start, fit)
            } else if overflowing && (lifted || edge == Z || edge_start == self.end) {
                (
                    margins::lifted_end(ctx, frag, &ctx.arena.borrow(id), fit)?,
                    fit,
                )
            } else {
                (fit, fit)
            };
            self.break_before_tail(frag.node, pos, extent, previous.holds_content);
        }
        // Keep the end edge here if it fits. Otherwise resume before
        // the edge, even when the break is in a descendant.
        if frag.node == ctx.node {
            return Ok(());
        }
        if fit > self.end
            && self
                .adjoining_tail(fit)
                .is_none_or(|i| self.candidates[i].fit > self.end)
        {
            // The following sibling measures from the containing block's
            // end. Reserve its remaining height, including any deferred edge.
            if let (Some((_, rest)), Some(i)) = (self.remaining_end(frag), self.pending_tail) {
                let cut = &mut self.candidates[i];
                if rest <= self.end {
                    // With no following sibling, the inner break is the
                    // origin for another cut between the deferred edges.
                    if self.row.last != Some(frag.node) || fit - cut.pos <= self.end - self.start {
                        cut.pos = end;
                    }
                } else if self.row.last != Some(frag.node)
                    && cut.fit <= self.end
                    && edge <= self.end - self.start
                {
                    cut.pos = end - (rest - self.end);
                }
            }
            return Ok(());
        }
        let Some(index) = self.adjoining_tail(fit) else {
            return Ok(());
        };
        let rest = self.remaining_end(frag);
        let cut = &mut self.candidates[index];
        // A capped child can finish earlier than its unbroken edge.
        // Its enclosing block keeps the distance from that edge to
        // its own end, including the margin before the trailing float.
        let remaining = match rest {
            Some((_, rest)) => rest,
            None if cut.at.owner == frag.node && whole && absolute_tail(ctx, frag.node) => {
                // Only this block's own maximum shortens its piece.
                // Overflow can still extend past an ancestor's maximum.
                self.open
                    .iter()
                    .find(|b| b.node == frag.node)
                    .and_then(|b| b.remaining_max)
                    .map_or(end, |left| end.min(self.start + left))
            }
            None if cut.fit < fit
                && (cut.at.owner == frag.node || absolute_tail(ctx, cut.at.owner))
                && ctx.tree.style(frag.node).size[1].is_auto() =>
            {
                cut.fit + (end - fit)
            }
            None => end,
        };
        self.tallest = self.tallest.max(edge);
        if end <= self.end || remaining <= self.end {
            // Siblings meet at the unbroken edge. Only the part left
            // by the preceding columns has to fit in this one.
            cut.pos = end;
            if cut.fit <= fit {
                cut.fit = remaining.min(self.end);
            }
        } else if edge == Z && rest.is_some() && self.row.last != Some(frag.node)
            || edge > Z
                && remaining - edge > self.end
                && definite_container(ctx.tree.style(frag.node))
        {
            // A following sibling starts after the space still owed
            // to this block, measured from its unbroken end.
            cut.pos = end - (remaining - self.end);
        } else if edge > Z
            && (ctx.tree.style(frag.node).size[1].is_auto() || can_slice_end(frag, fit - top))
        {
            cut.pos = end - edge;
            cut.fit = self.end.min(cut.pos);
        }
        Ok(())
    }

    /// A cut in trailing space leaves descendant breaks behind once the
    /// block fits. Deferring any enclosing edge consumes the child's break,
    /// even when the child's own block has finished.
    fn break_after_piece(&self, id: FragmentId, end: U) -> ColumnBreak {
        let through = self
            .after
            .filter(|at| at.ordinal == u32::MAX)
            .filter(|at| {
                if at.forced {
                    self.open.iter().any(|b| {
                        b.end == BlockEnd::Deferred
                            || b.end == BlockEnd::Placed && b.remaining_max == Some(Z)
                    })
                } else {
                    end <= self.end
                }
            })
            .map(|at| at.owner);
        edge_break_until(self.ctx, id, 1, through)
    }

    /// Resolve adjoining break properties once, even when the preceding
    /// block leaves a static position in the new column (CSS Break 3 §3.1).
    /// Return the retained start margin and, for a forced break, the
    /// previous sibling's end relative to the new run.
    pub(super) fn between_siblings(
        &mut self,
        parent: &Fragment,
        previous: Previous,
        next: &Sibling,
        avoid: bool,
        measuring: bool,
    ) -> Result<(U, Option<U>), LayoutRefusal> {
        let ctx = self.ctx;
        let Previous { id, fit, .. } = previous;
        let child = ctx.arena.borrow(next.fragment);
        let style = ctx.tree.style(child.node);
        let float = style.float != FloatSide::None;
        let at = Break {
            owner: parent.node,
            ordinal: next.index as u32,
            forced: false,
        };
        // Overlapping edges can expose the preceding child's forced
        // break again after this sibling has already moved.
        if self.after == Some(at) && next.top == self.start {
            return Ok((Z, None));
        }
        // The overflowing child and the next sibling need separate
        // breaks. Using the child's end as a shared origin would lift
        // the sibling above the next column.
        if !float
            && next.top < fit
            && (fit > self.end || bottom(&child, next.top) > self.end)
            && self
                .remaining_end(&ctx.arena.borrow(id))
                .is_some_and(|(kind, end)| kind == BlockEnd::Following && fit > end)
        {
            return Err(refuse("overflow across a following column sibling"));
        }
        let before = self.break_after_piece(id, fit);
        let after = if float {
            ColumnBreak::Auto
        } else {
            edge_break(ctx, next.fragment, 0)
        };
        let shared = if float {
            None
        } else {
            // Clearance belongs below the float in the new column.
            // It cannot move the break the float already crossed.
            let index = self
                .adjoining_tail(fit)
                .filter(|_| next.preceding_float.is_none());
            self.pending_tail = None;
            index
        };
        let forced =
            shared.is_some() || before == ColumnBreak::Force || after == ColumnBreak::Force;
        if !float {
            self.check_lifted_sibling(parent, previous, next, forced)?;
        }
        let mut leading = (next.top - self.run_start).min(Z);
        // A forced break before trailing floats also consumes the
        // last in-flow child's break at the enclosing block's edge.
        if forced
            && float
            && last_in_flow(ctx, parent).is_some_and(|last| last.fragment == id)
            && tail_fits(
                ctx,
                parent.node,
                true,
                self.float_fits_maximum(parent, id, fit)?,
            )
        {
            // A descendant may already have forced this break before
            // end padding that will move with the float.
            if self.pending_tail.is_none() {
                let top = previous.top;
                let fragment = ctx.arena.borrow(id);
                let remaining = self
                    .open
                    .iter()
                    .find(|b| b.node == fragment.node)
                    .and_then(|b| b.remaining_max)
                    .map(|r| self.start - top + r);
                let extent = top + before_float(ctx, &fragment, remaining);
                let origin = bottom(&fragment, top);
                self.break_before_tail(parent.node, origin, extent, previous.holds_content);
            }
            return Ok((leading, None));
        }
        if forced {
            let (kept, minimum) = following_margin(ctx, parent, next.fragment)?.after_break(
                next.top - fit,
                fit - self.run_start,
                (!measuring).then_some(self.end - self.start),
                || self.forced_floor(parent),
            )?;
            self.tallest = self.tallest.max(minimum);
            self.run_start = next.top - kept;
            self.after_forced = true;
            leading = kept;
            if (!measuring || float || style.size_containment().is_none())
                && monolithic(ctx.tree, child.node)
            {
                self.tallest = self.tallest.max(kept + child.size.height);
            }
            if let Some(index) = shared {
                if measuring
                    && parent.node != ctx.node
                    && definite_container(ctx.tree.style(parent.node))
                {
                    self.tallest = self
                        .tallest
                        .max(parent.border.bottom + parent.padding.bottom);
                }
                self.candidates[index].pos = self.run_start;
            } else {
                self.push_forced_sibling(parent, previous, at);
            }
        }
        // A static position and the next sibling can share a forced
        // break. Both use the same retained start margin.
        let boundary = (leading, forced.then_some(fit - self.run_start));
        // At the column end, keep a leading empty child with its block
        // when the break before the block occupies the same position.
        if !forced
            && fit == self.end
            && next.top == fit
            && self.row.last == Some(parent.node)
            && ctx.arena.borrow(id).size.height == Z
            && self
                .candidates
                .last()
                .is_some_and(|c| c.pos == fit && c.at.owner == ctx.node)
            && definite_container(ctx.tree.style(parent.node))
        {
            return Ok(boundary);
        }
        if !float && (!forced || leading > Z) {
            let (pos, fit) = match self.sibling_cut(parent, previous, next, Break { forced, ..at })
            {
                SiblingCut::KeepTogether => return Ok(boundary),
                SiblingCut::ShareStart => {
                    self.row.separate_end = true;
                    return Ok(boundary);
                }
                SiblingCut::Cut { pos, fit } => (pos, fit),
            };
            let avoided = avoid || before == ColumnBreak::Avoid || after == ColumnBreak::Avoid;
            // A float on the edge moves with its sibling. In the final
            // balanced row, a sibling that needs the whole column can
            // still force an earlier cut inside the preceding block.
            let mut at = at;
            if !forced
                && pos == self.end
                && fit == pos
                && next.top == pos
                && (self.row.kind.moves_edge_float()
                    || leading::divisible(ctx, &child) && child.size.height < self.end - self.start)
            {
                if let Some(float) = next.preceding_float.filter(|f| f.top == pos && f.end > pos) {
                    at.ordinal = float.ordinal;
                }
            }
            self.push(
                Candidate {
                    whole_end: None,
                    pos,
                    fit,
                    appeal: if avoided && !forced {
                        VIOLATES_AVOID
                    } else {
                        PERFECT
                    },
                    forced: false,
                    at,
                },
                previous.holds_content,
            );
        }
        Ok(boundary)
    }
}

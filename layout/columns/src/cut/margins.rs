//! Adjoining margins across column breaks and spanners (CSS Fragmentation 3 §5.2).
use super::*;
use edges::in_flow;

pub(super) enum SiblingCut {
    KeepTogether,
    ShareStart,
    /// The next column's origin and the extent that must fit here.
    Cut {
        pos: U,
        fit: U,
    },
}

/// A partial first piece can be followed by one or more full columns.
/// Balancing and placement must charge the same gap to the maximum.
pub(super) fn after_full_column(top: U, column: std::ops::Range<U>) -> bool {
    column.start - top >= column.end - column.start
}

/// If the end decoration starts in this column, the final child,
/// its margin and that decoration can fill the next column together.
/// Keep the same break when measuring and resuming.
pub(super) fn fills_next_column(
    column: std::ops::Range<U>,
    tail: std::ops::Range<U>,
    edge: U,
) -> bool {
    tail.end - edge <= column.end && tail.end - tail.start == column.end - column.start
}

pub(super) fn content_width(frag: &Fragment) -> U {
    frag.size.width - frag.padding.left - frag.padding.right - frag.border.left - frag.border.right
}

pub(super) fn end_margin(
    ctx: &StepContext<'_>,
    frag: &Fragment,
    node: NodeKey,
) -> Result<U, LayoutRefusal> {
    let width = content_width(frag);
    let s = ctx.tree.style(node);
    Ok(resolve_length(s.margin[2], Some(width), ctx.tree.calc_table())?.unwrap_or_default())
}

pub(super) fn with_end_strut(own: U, block: &Fragment) -> U {
    let strut = block.end_margin_strut;
    own.max(strut.positive) + own.min(strut.negative)
}

/// Follow the last child to its remaining maximum, adding each
/// intervening end edge. A definite height already counted in the
/// first run leaves only the edges outside it. Open boxes are stored
/// from the innermost break to the row.
pub(super) fn nested_max(ctx: &StepContext<'_>, block: &Fragment, open: &[OpenBox]) -> Option<U> {
    let index = open.iter().position(|b| b.node == block.node)?;
    if open[index].remaining_max.is_some() {
        return None;
    }
    let path = &open[..index];
    let cap = path.iter().rposition(|b| b.remaining_max.is_some())?;
    let mut decoration = Z;
    let mut part = block;
    let mut child;
    for next in path[cap..].iter().rev() {
        let style = ctx.tree.style(part.node);
        if !style.size[1].is_auto() {
            return Some(decoration);
        }
        if !style.min_size[1].is_auto() || style.aspect_ratio.is_some() {
            return None;
        }
        decoration = decoration + part.padding.bottom + part.border.bottom;
        if let Some(rest) = next.remaining_max {
            return Some(decoration + rest);
        }
        let last = edges::last_in_flow(ctx, part)?;
        child = ctx.arena.borrow(last.fragment);
        if child.node != next.node {
            return None;
        }
        part = &child;
    }
    None
}

pub(super) fn run_height(
    ctx: &StepContext<'_>,
    frag: &Fragment,
    children: &[PlacedChild],
    margin_limit: Option<U>,
    row: Option<(&Resume, crate::balance::RowOverflow)>,
) -> Result<U, LayoutRefusal> {
    let mut end = Z;
    for (i, c) in children.iter().enumerate() {
        let child = ctx.arena.borrow(c.fragment);
        let trailing = if let Some(limit) = margin_limit.filter(|_| i + 1 == children.len()) {
            let own = end_margin(ctx, frag, child.node)?;
            // At the row level unbroken flow includes collapsed margins.
            // Inside a block, end padding keeps the child's strut in this
            // run. A static position alone adds no further margin.
            let previous =
                row.and_then(|(from, _)| from.open.iter().find(|b| b.node == child.node));
            let margin = match previous.map(|b| b.end) {
                Some(BlockEnd::Placed) => Z,
                None if row.is_some() => own,
                _ => with_end_strut(own, &child),
            };
            // A margin follows the capped border, even when the
            // measured run must also fit content overflowing that border.
            let cap = row.filter(|_| margin > Z).and_then(|(from, _)| {
                let at = from.after?;
                let limit = nested_max(ctx, &child, &from.open)?;
                (at.forced_sibling() && at.in_last_child(ctx, child.node)).then_some(limit)
            });
            let overflow = cap.map_or(Z, |m| (child.size.height - m).max(Z));
            (margin - overflow)
                .min(limit - bottom(&child, c.offset.y))
                .max(Z)
        } else {
            Z
        };
        let mut height = child.size.height + trailing;
        if let Some((_, overflow)) = row {
            height = height.max(overflow.in_flow_height(&child, ctx.tree.style(child.node)));
            // A continuing block's float can extend the last run beyond
            // the block's end. Earlier pieces include it in their height.
            if child.index > 0 {
                for placed in child.children.iter() {
                    let item = ctx.arena.borrow(placed.fragment);
                    let style = ctx.tree.style(item.node);
                    if style.float != FloatSide::None && !positioned(style) {
                        height = height.max(placed.offset.y + item.size.height);
                    }
                }
            }
        }
        end = end.max(c.offset.y + height);
    }
    Ok(end)
}

impl Pieces<'_, '_> {
    pub(super) fn empty_after_break(
        &self,
        frag: &Fragment,
        children: &[PlacedChild],
        cut: ChildCut,
    ) -> Result<Option<(U, MarginStrut)>, LayoutRefusal> {
        let ([last], Some(at)) = (children, self.after) else {
            return Ok(None);
        };
        if cut.continues
            || !cut.open.is_some_and(|b| b.end == BlockEnd::InFlow)
            || edges::final_empty(self.ctx, frag, at).is_none_or(|c| c.fragment != last.fragment)
        {
            return Ok(None);
        }
        let tree = self.ctx.tree;
        let node = self.ctx.arena.borrow(last.fragment).node;
        let end = end_margin(self.ctx, frag, node)?;
        // Chromium collapses the preserved start margin through an
        // auto-height leaf. An explicit zero height separates the two.
        let top = if tree.style(node).size[1].is_auto() {
            last.offset.y
        } else {
            Z
        };
        let strut = MarginStrut {
            positive: end.max(top).max(Z),
            negative: end.min(top).min(Z),
        };
        // The run includes the leading space. The piece keeps it only
        // when a preceding static position also moved across the break.
        let moves_position = tree
            .children(frag.node)
            .iter()
            .nth_back(1)
            .is_some_and(|&node| positioned(tree.style(node)))
            && at
                .ordinal
                .checked_sub(1)
                .and_then(|i| frag.children.get(i as usize))
                .is_some_and(|p| edge_break(self.ctx, p.fragment, 1) == ColumnBreak::Force);
        let height = if self.purpose.measuring() || moves_position {
            last.offset.y.max(Z)
        } else {
            Z
        };
        Ok(Some((height, strut)))
    }

    /// End decoration stops the last child's negative margin from
    /// collapsing through the break. Earlier pieces count toward the
    /// minimum height, even when this piece keeps the end edge.
    pub(super) fn margin_before_break(
        &self,
        frag: &Fragment,
        children: &[PlacedChild],
        room: U,
        cut: ChildCut,
        keep_edge: bool,
    ) -> Result<U, LayoutRefusal> {
        let edge = frag.padding.bottom + frag.border.bottom;
        if edge == Z {
            return Ok(Z);
        }
        let Some(c) = children.iter().rfind(|c| in_flow(self.ctx, c.fragment)) else {
            return Ok(Z);
        };
        let child = self.ctx.arena.borrow(c.fragment);
        let own = end_margin(self.ctx, frag, child.node)?;
        let extent = room.max(c.offset.y + child.size.height);
        let kept = if keep_edge { edge } else { Z };
        let decoration = cut.remaining_edges(frag).max(kept);
        let margin = with_end_strut(own, &child);
        Ok((margin + kept).min(Z).max(decoration.min(room) - extent))
    }
}

impl ChildCut {
    pub(super) fn remaining_edges(self, frag: &Fragment) -> U {
        self.open.map_or_else(
            || frag.border.top + frag.padding.top + frag.border.bottom + frag.padding.bottom,
            |b| b.remaining_edges,
        )
    }

    /// Earlier children can overflow past a lifted sibling. Measure
    /// the run to their furthest edge, but spend the maximum only to
    /// the last child at the break. A child split between descendants
    /// keeps its end margin for its final piece.
    pub(super) fn measured_remainder(
        self,
        ctx: &StepContext<'_>,
        frag: &Fragment,
        children: &[PlacedChild],
        height: U,
        child_ended: bool,
    ) -> Result<Option<U>, LayoutRefusal> {
        let limit = match self.open {
            Some(open) => open.remaining_max,
            None => automatic_max(ctx, frag)?,
        };
        let Some(limit) = limit else {
            return Ok(None);
        };
        let used = if let Some(last) = children.iter().rfind(|c| in_flow(ctx, c.fragment)) {
            let child = ctx.arena.borrow(last.fragment);
            let margin = if child_ended && frag.border.bottom + frag.padding.bottom > Z {
                with_end_strut(end_margin(ctx, frag, child.node)?, &child)
            } else {
                Z
            };
            (bottom(&child, last.offset.y) + margin).max(self.remaining_edges(frag))
        } else {
            height
        };
        Ok(Some((limit - used).max(Z)))
    }
}

/// Only a negative margin can bring the end decoration inside the child.
pub(super) fn lifted_end(
    ctx: &StepContext<'_>,
    parent: &Fragment,
    child: &Fragment,
    end: U,
) -> Result<U, LayoutRefusal> {
    let margin = with_end_strut(end_margin(ctx, parent, child.node)?, child);
    Ok(end + margin.min(Z))
}

/// The extent past the cut that shifts a later inset origin. The
/// first whole child can extend beyond the column. In a later piece
/// the child's margin can leave part of the end decoration there.
pub(crate) fn inset_overhang(
    ctx: &StepContext<'_>,
    parent: &Fragment,
    source: &Fragment,
    available: U,
) -> Result<U, LayoutRefusal> {
    let Some(last) = edges::last_in_flow(ctx, parent) else {
        return Ok(Z);
    };
    let child = ctx.arena.borrow(last.fragment);
    let edge = source.padding.bottom + source.border.bottom;
    if parent.index == 0 && parent.size.height > edge {
        return Ok(if overflowing_child_offset(ctx, source, &child).is_some() {
            (bottom(&child, last.offset.y) - available).max(Z)
        } else {
            Z
        });
    }
    let margin = with_end_strut(end_margin(ctx, parent, child.node)?, &child);
    // A forced sibling break uses the rest of the column. A break
    // before a trailing static position can leave room for padding.
    let last_child = edges::last_in_flow(ctx, source)
        .is_some_and(|c| ctx.arena.borrow(c.fragment).node == child.node);
    let room = if last_child && parent.padding.bottom + parent.border.bottom > Z {
        available - bottom(&child, last.offset.y)
    } else {
        Z
    };
    Ok((edge + margin - room).clamp(Z, edge))
}

struct LiftedBlock {
    whole: std::ops::Range<U>,
    edge: U,
}

impl LiftedBlock {
    fn new(ctx: &StepContext<'_>, child: &Fragment, top: U) -> Option<Self> {
        let style = ctx.tree.style(child.node);
        let edge = child.padding.bottom + child.border.bottom;
        if edge <= Z
            || !style.size[1].is_auto()
            || !style.max_size[1].is_auto()
            || style.display != Display::Block
            || monolithic(ctx.tree, child.node)
        {
            return None;
        }
        let last = edges::last_in_flow(ctx, child)?;
        let whole = ctx.arena.borrow(last.fragment);
        ctx.tree.style(whole.node).size_containment()?;
        let start = top + last.offset.y;
        Some(Self {
            whole: start..bottom(&whole, start),
            edge,
        })
    }
}

/// A maximum can leave the first whole child extending past the
/// block's end. The forced break still follows the child.
pub(super) fn overflowing_child_offset(
    ctx: &StepContext<'_>,
    parent: &Fragment,
    child: &Fragment,
) -> Option<U> {
    let first = parent.children.get(0)?;
    let block = ctx.tree.style(parent.node);
    let style = ctx.tree.style(child.node);
    (parent.padding.top + parent.border.top > Z
        && parent.size.height < bottom(child, first.offset.y)
        && block.display == Display::Block
        && block.size[1].is_auto()
        && !block.max_size[1].is_auto()
        && style.size_containment().is_some()
        && style.column_style().breaks[1] == ColumnBreak::Force
        && ctx.arena.borrow(first.fragment).node == child.node)
        .then_some(first.offset.y)
}

/// A forced break can move the last child past its block's remaining
/// height. All three edges use unbroken coordinates.
pub(super) struct ResumedEnd {
    pub content: U,
    pub block: U,
    pub fit: Option<U>,
}

impl Cutter<'_, '_> {
    pub(super) fn end_at_margin(
        &mut self,
        frag: &Fragment,
        top: U,
        previous: Previous,
        mut content_end: U,
        measuring: bool,
    ) -> Result<U, LayoutRefusal> {
        let ctx = self.ctx;
        let edge = frag.padding.bottom + frag.border.bottom;
        let ceiling = bottom(frag, top) - edge;
        // A negative margin can leave only the padding above a
        // forced break. The padding must still fit in one column.
        if measuring
            && frag.node != ctx.node
            && edge > self.tallest
            && (ceiling == top && edge_break(ctx, previous.id, 1) == ColumnBreak::Force
                || self.run_start >= ceiling
                    && self.run_start > top
                    && self.row.last == Some(frag.node)
                    && ctx.tree.style(frag.node).size[1].is_auto()
                    && ceiling < content_end)
        {
            self.tallest = edge;
        }
        // Only the margin can move this soft break inside a whole
        // child. A maximum can shorten the block independently.
        if top == self.start
            && edge > Z
            && self.end <= ceiling
            && ceiling < content_end
            && self.candidates.is_empty()
            && ctx.tree.style(frag.node).size[1].is_auto()
            && edges::starts_with_whole(ctx, frag)
            && edge_break(ctx, previous.id, 1) != ColumnBreak::Force
        {
            let child = ctx.arena.borrow(previous.id);
            if lifted_end(ctx, frag, &child, content_end)? == ceiling {
                content_end = ceiling;
            }
        }

        Ok(content_end)
    }

    pub(super) fn resumed_child_end(
        &self,
        frag: &Fragment,
        top: U,
        limit: Option<U>,
        mut end: U,
    ) -> Result<Option<ResumedEnd>, LayoutRefusal> {
        let Some(at) = self.after.filter(|at| at.forced) else {
            return Ok(None);
        };
        let Some(index) = edges::last_in_flow_index(self.ctx, frag) else {
            return Ok(None);
        };
        let final_block = self.row.last == Some(frag.node);
        let direct = at.owner == frag.node && at.ordinal as usize == index;
        let capped = final_block && limit.is_some() && at.owner != frag.node;
        if !direct && !capped {
            return Ok(None);
        }
        let Some(last) = frag.children.get(index) else {
            return Ok(None);
        };
        let y = top + last.offset.y;
        let child = self.ctx.arena.borrow(last.fragment);
        let content = bottom(&child, y);
        let before_last = capped
            && matches!(at.boundary(self.ctx, frag), Some(Boundary::Inside(i)) if i + 1 == index);
        let nested = capped
            && at.forced_sibling()
            && (at.in_last_child(self.ctx, frag.node) || before_last && content <= self.end);
        // An unfinished edge before the static position can need a
        // column of its own. Only a finished block shares the origin.
        let shared = before_last
            && at.leaves_tail()
            && self
                .open
                .iter()
                .any(|b| b.node == at.owner && b.end == BlockEnd::Placed);
        if !direct && !nested && !shared {
            return Ok(None);
        }
        let fit = final_block
            && (nested || y > self.start || limit.is_some() && can_break_in_flow(self.ctx, &child))
            && child.size.height > Z
            && self.ctx.tree.style(frag.node).size[1].is_auto();
        if !fit && limit.is_none() {
            return Ok(None);
        }
        if direct {
            if let Some(margin) = collapsed_end_margin(self.ctx, frag, last.fragment)? {
                let placed =
                    (content + margin).max(self.start) + frag.border.bottom + frag.padding.bottom;
                end = end.min(placed);
            } else if !fit {
                return Ok(None);
            }
        }
        Ok(Some(ResumedEnd {
            content,
            block: end,
            fit: fit.then_some(content.max(end)),
        }))
    }

    fn has_capped_end(&self, mut node: NodeKey) -> bool {
        while let Some(parent) = box_parent(self.ctx.tree, node) {
            if parent == self.ctx.node {
                break;
            }
            let style = self.ctx.tree.style(parent);
            if !style.size[1].is_auto() {
                break;
            }
            if !style.max_size[1].is_auto() {
                return true;
            }
            node = parent;
        }
        false
    }

    pub(super) fn attached_space(
        &mut self,
        block: &Fragment,
        top: U,
        last: &PlacedChild,
        edge: edges::AttachedEnd,
        [lead, after]: [U; 2],
        overlap: Option<U>,
    ) -> U {
        let full = edge.space + after;
        let decoration = block.padding.bottom + block.border.bottom;
        let Some(limit) = edge.limit else {
            // A forced overlap below the row start can spend the enclosing
            // block's maximum before the whole child moves. Only the inner
            // margin is inseparable from that child.
            if decoration == Z
                && after > Z
                && top == self.start
                && self.run_start > top
                && overlap.is_some_and(|amount| amount > Z)
                && self.has_capped_end(block.node)
            {
                return edge.space;
            }
            return full;
        };
        let child = self.ctx.arena.borrow(last.fragment);
        if self.ctx.tree.style(child.node).size_containment().is_none() {
            // After a forced break the outer block can exhaust its
            // maximum before the last descendant reaches its column.
            let Some(overlap) = overlap.filter(|_| can_break_in_flow(self.ctx, &child)) else {
                return full;
            };
            self.tallest = self.tallest.max(decoration);
            if !edges::indivisible_contents(self.ctx, &child) {
                return after;
            }
            let height = lead + child.size.height;
            let previous = if overlap > Z {
                let end = self.run_start + overlap - top;
                let edges = block.border.top + block.padding.top + decoration;
                PreviousPiece::Lifted { end, edges }
            } else {
                PreviousPiece::Full
            };
            self.capped_ends.push(CappedEnd {
                previous,
                decorated: height + full,
                limit: limit + after,
            });
            return after;
        }
        let height = child.size.height;
        let adjoining = resume::adjoining_leaf(self.ctx, block, edge.index).is_some();
        let start = block.padding.top + block.border.top;
        let below_limit = block.size.height < limit;
        let offset = top - self.run_start;
        let mut decorated = lead + height + full.max(Z);
        let mut allowance = lead;
        if let Some(overlap) = overlap {
            // A new run measures its own end padding. When the break
            // overlaps the start edge, only the available content height
            // can carry decoration past the first piece.
            let content = limit - start - decoration;
            if height > content || self.run_start > self.start && last.offset.y >= start {
                return after;
            }
            if self.run_start <= self.start {
                decorated = decorated.min(content + after);
                if lead > Z {
                    allowance = lead.max(overlap);
                }
            }
        } else if edge.space > decoration {
            // A fresh column can divide the preceding leaf. If the
            // second cut falls inside the whole child, both the child
            // and the remaining limit must fit in the next column.
            let moves = self.balance_limits.is_some_and(|(share, _)| {
                let cut = share + share;
                let shifts = block.size.height - decoration < cut && cut < limit - decoration;
                let moves_whole = !below_limit
                    && height <= share
                    && limit - cut <= share
                    && last.offset.y < cut
                    && cut < last.offset.y + height;
                offset + start > share
                    && last.offset.y > share
                    && (height + decoration <= share || shifts || moves_whole)
            });
            return if adjoining && moves { after } else { full };
        }
        let leaf_end = if !adjoining {
            Z
        } else if !below_limit {
            offset + last.offset.y
        } else if offset > Z && start > Z {
            // A leaf starting beside the preceding sibling can extend
            // beyond two cuts. Let the last slice determine the shortage.
            if self.balance_limits.is_some_and(|(share, _)| {
                offset + start < share && offset + last.offset.y > share + share
            }) {
                return after;
            }
            last.offset.y
        } else {
            Z
        };
        self.capped_ends.push(CappedEnd {
            previous: PreviousPiece::Leaf {
                end: leaf_end,
                below_limit,
            },
            decorated,
            limit: limit + allowance + after,
        });
        after
    }

    /// The next column's origin and the extent that must fit here.
    pub(super) fn margin_break(&self, block: &Fragment, decoration: std::ops::Range<U>) -> (U, U) {
        let cut = (self.end, self.end);
        let Some(at) = self.after.filter(|b| b.ordinal == u32::MAX) else {
            return cut;
        };
        let edge = decoration.end - decoration.start;
        let style = self.ctx.tree.style(block.node);
        if edge == Z || !style.min_size[1].is_auto() || style.aspect_ratio.is_some() {
            return cut;
        }
        if at.forced {
            // A trailing static position moved to this column. At a
            // later soft break the rest of the margin is discarded.
            if style.size[1].is_auto() && edges::absolute_tail(self.ctx, at.owner) {
                return (decoration.start, self.end);
            }
            return cut;
        }
        if !self.row.kind.balances() {
            return cut;
        }
        // Keep the earlier break before a moving child and measure
        // the shortage to the end of the decoration.
        let moves = self.candidates.last().is_some_and(|candidate| {
            candidate
                .at
                .moved_child(self.ctx, block)
                .is_some_and(|i| resume::adjoining_leaf(self.ctx, block, i) == Some(at.owner))
        });
        if moves {
            (self.end, self.end + edge)
        } else {
            cut
        }
    }

    pub(super) fn forced_floor(&mut self, parent: &Fragment) -> WholeFloor {
        let Some((share, _)) = self.balance_limits.filter(|_| parent.node == self.ctx.node) else {
            return WholeFloor {
                piece: self.tallest,
                decorated: Z,
            };
        };
        // A forced run sees the same whole siblings on either side of it.
        // The last edge of an enclosing block can break away from its child.
        *self.whole_floor.get_or_insert_with(|| {
            let mut floor = WholeFloor {
                piece: share,
                decorated: Z,
            };
            for i in self.segment.clone() {
                let Some(c) = parent.children.get(i) else {
                    continue;
                };
                if c.offset.y >= self.start && in_flow(self.ctx, c.fragment) {
                    floor.include(self.ctx, c.fragment);
                }
            }
            floor
        })
    }

    pub(super) fn push_forced_sibling(&mut self, parent: &Fragment, previous: Previous, at: Break) {
        let mut fit = previous.fit;
        if fit > self.end
            && at.ordinal == 1
            && self.row.last == Some(parent.node)
            && self.candidates.is_empty()
            && self.row.kind.balances()
        {
            let child = self.ctx.arena.borrow(previous.id);
            if let Some(offset) = overflowing_child_offset(self.ctx, parent, &child) {
                // Once the block and the child's start fit, the child can
                // overflow. Until then, later runs can need less growth.
                let top = previous.top - offset;
                if previous.top > self.end || bottom(parent, top) > self.end {
                    self.required_growth = Some(fit - self.end);
                }
                fit = self.end;
            }
        }
        self.push(
            Candidate {
                whole_end: None,
                pos: self.run_start,
                fit,
                appeal: PERFECT,
                forced: true,
                at: Break { forced: true, ..at },
            },
            previous.holds_content,
        );
    }

    /// When a resumed child fills the column, only breaks inside that
    /// child can make room for the outer padding. Overlapping siblings
    /// can lift the preceding piece and leave a different origin.
    pub(super) fn only_inner_breaks(&self, frag: &Fragment) -> bool {
        let Some(at) = self.after.filter(|b| !b.forced && b.owner == frag.node) else {
            return false;
        };
        let i = at.ordinal as usize;
        let Some(next) = frag.children.get(i) else {
            return false;
        };
        let Some(previous) = i.checked_sub(1).and_then(|j| frag.children.get(j)) else {
            return false;
        };
        in_flow(self.ctx, previous.fragment)
            && in_flow(self.ctx, next.fragment)
            && next.offset.y >= bottom(&self.ctx.arena.borrow(previous.fragment), previous.offset.y)
            && self
                .candidates
                .iter()
                .all(|c| !c.forced && c.at.owner == frag.node)
    }

    // A preserved negative margin can leave some start padding visible
    // in this column. A first child that crosses the end can move whole.
    pub(super) fn first_whole_after_break(
        &mut self,
        parent: &Fragment,
        top: U,
        child: std::ops::Range<U>,
        avoid: bool,
    ) {
        if self.row.last != Some(parent.node)
            || !self.after.is_some_and(|b| b.owner == self.ctx.node)
            || !self.candidates.is_empty()
            || top > self.start
            || !self.open.is_empty()
            || LiftedBlock::new(self.ctx, parent, top).is_none()
        {
            return;
        }
        if child.start > self.start && child.start <= self.end && child.end > self.end {
            self.push(
                Candidate {
                    whole_end: None,
                    pos: child.start,
                    fit: child.start,
                    appeal: if avoid { VIOLATES_AVOID } else { PERFECT },
                    forced: false,
                    at: Break {
                        owner: parent.node,
                        ordinal: 0,
                        forced: false,
                    },
                },
                false,
            );
        } else if child.end > self.start
            && child.end < self.end
            && child.end + parent.padding.bottom + parent.border.bottom == bottom(parent, top)
            && bottom(parent, top) > self.end
            && ends_block(self.ctx, parent, 0)
        {
            self.row.separate_end = true;
            self.push_division(parent.node, child.end, avoid);
        }
    }

    fn leading_growth(&self, next: &Sibling, following: FollowingMargin) -> Option<U> {
        let limit = self.end - self.start;
        let gap = next.top - self.start;
        // Only the preserved margin can exhaust a column on its own.
        // The gap after a float can include clearance as well.
        let margin = next
            .preceding_float
            .map_or(gap, |_| gap.min(following.full));
        if margin < limit {
            return None;
        }
        let child = self.ctx.arena.borrow(next.fragment);
        if !leading::divisible(self.ctx, &child) {
            return following
                .first_whole
                .map(|height| margin + height - limit)
                .filter(|&needed| needed > Z);
        }
        let height = child.size.height;
        let mut target = leading::fit(margin, height, limit);
        if let Some(float) = next
            .preceding_float
            .filter(|f| f.end > self.end && limit > Z)
        {
            // Beside the block, the float's last slice can fit with
            // less growth. A cleared block follows the entire float.
            let extent = float.end - self.start;
            if gap > margin {
                target = target.min(extent);
            } else if height > Z {
                target = target.min(limit + last_slice(extent, limit).min(height));
            }
        }
        (target > limit).then_some(target - limit)
    }

    pub(super) fn after_forced_break(
        &mut self,
        parent: &Fragment,
        next: &Sibling,
        avoid: bool,
    ) -> Result<(), LayoutRefusal> {
        if next.top >= self.end || next.preceding_float.is_some() {
            let following = following_margin(self.ctx, parent, next.fragment)?;
            if next.preceding_float.is_some()
                && next.top > self.start + following.full.max(Z)
                && !avoid
                && edge_break(self.ctx, next.fragment, 0) != ColumnBreak::Avoid
            {
                self.cleared_block = Some(parent.node);
            }
            if next.top >= self.end {
                self.required_growth = self.leading_growth(next, following);
            }
        }
        // The preceding box can end above the resumed scan. The
        // remaining margin may still take a column of its own.
        self.push(
            Candidate {
                whole_end: None,
                pos: next.top,
                fit: self.start,
                appeal: LAST_RESORT,
                forced: false,
                at: Break {
                    owner: parent.node,
                    ordinal: next.index as u32,
                    forced: false,
                },
            },
            false,
        );
        Ok(())
    }

    /// A resumed automatic block can leave its decoration for another
    /// piece. With a maximum, a full column must have been spent
    /// and the end edge must fit in the next one.
    fn can_defer_decoration(
        &self,
        frag: &Fragment,
        top: U,
        index: usize,
        child_start: U,
        adjoining: bool,
    ) -> bool {
        if frag.node == self.ctx.node || !self.ctx.tree.style(frag.node).size[1].is_auto() {
            return false;
        }
        let edge = frag.padding.bottom + frag.border.bottom;
        let Some(open) = self.open.iter().find(|b| b.node == frag.node) else {
            return (self.open.is_empty() || top >= self.start) && adjoining && edge > Z;
        };
        if open.remaining_max.is_none() {
            return true;
        }
        let height = self.end - self.start;
        adjoining
            && after_full_column(top, self.start..self.end)
            && edge > Z
            && edge <= height
            && self.after.is_some_and(|at| {
                !at.forced
                    && at.ordinal == u32::MAX
                    && resume::adjoining_leaf(self.ctx, frag, index) == Some(at.owner)
            })
            && !fills_next_column(self.start..self.end, child_start..bottom(frag, top), edge)
    }

    /// The start of the last child can precede the bottom of the leaf
    /// above it. Keep the leaf's full height for fit, but start the
    /// next column at the child when the end padding traps this margin.
    pub(super) fn before_whole_child(
        &mut self,
        parent: &Fragment,
        top: U,
        previous: Option<Previous>,
        index: usize,
        child: std::ops::Range<U>,
        limit: U,
    ) {
        let edge = parent.padding.bottom + parent.border.bottom;
        if child.end + edge <= self.end {
            return;
        }
        let adjoining = previous.is_some_and(|p| p.fit == child.start);
        let overlap = self.after.is_none()
            && self.row.kind.balances()
            && child.start >= top.max(self.start)
            && limit != U::MAX
            && limit > self.end.max(bottom(parent, top))
            && previous.is_some_and(|Previous { id, fit, .. }| {
                let leaf = self.ctx.arena.borrow(id);
                let whole = self.row.last == Some(parent.node)
                    && self.ctx.tree.style(leaf.node).size_containment().is_some();
                fit > child.start
                    && fit <= self.end
                    && (whole || leading::divisible(self.ctx, &leaf))
            });
        if child.end <= self.end && !overlap
            || !self.can_defer_decoration(parent, top, index, child.start, adjoining || overlap)
        {
            return;
        }
        let Some(cut) = self.candidates.last_mut().filter(|c| {
            c.at.owner == parent.node && !c.at.forced && c.at.ordinal as usize == index
        }) else {
            return;
        };
        if overlap {
            cut.pos = child.start;
        }
        cut.whole_end = Some(WholeEnd {
            bottom: child.end,
            holds_margin: overlap && child.start < cut.fit,
        });
    }

    // A negative margin can lift the last child to the start of
    // the preceding leaf's final slice. Try that slice before charging
    // the end decoration to every column.
    pub(super) fn lifted_decoration(
        &self,
        parent: NodeKey,
        previous: Option<Previous>,
        child: &PlacedChild,
        top: U,
    ) -> U {
        let Some(Previous {
            id,
            fit,
            top: previous_top,
            ..
        }) = previous
        else {
            return Z;
        };
        let ctx = self.ctx;
        if parent != ctx.node || top >= fit || !self.row.kind.balances() {
            return Z;
        }
        let preceding = ctx.arena.borrow(id);
        if previous_top != self.start
            || !leading::divisible(ctx, &preceding)
            || edge_break(ctx, id, 1) == ColumnBreak::Force
            || edge_break(ctx, child.fragment, 0) == ColumnBreak::Force
        {
            return Z;
        }
        let block = ctx.arena.borrow(child.fragment);
        let Some(LiftedBlock { whole, edge }) = LiftedBlock::new(ctx, &block, top) else {
            return Z;
        };
        let visible = whole.end - whole.start.max(self.start);
        let trial = self.tallest.max(visible).max(edge);
        if whole.end + edge == bottom(&block, top)
            && trial < preceding.size.height
            && whole.start <= fit - last_slice(preceding.size.height, trial)
        {
            edge
        } else {
            Z
        }
    }

    fn lifted_sibling(
        &mut self,
        child: &Fragment,
        top: U,
        previous_top: U,
        fit: U,
    ) -> Option<SiblingCut> {
        let LiftedBlock { whole, edge } = LiftedBlock::new(self.ctx, child, top)?;
        let end = bottom(child, top);
        // The child fits beside the preceding leaf's continuation.
        // Offer a cut before the padding so the next column can also
        // contribute its shortage to the balancing trial.
        if whole.start <= self.start
            && self.start < whole.end
            && whole.end <= self.end
            && self.end < end
            && fit <= self.end
            && whole.end + edge == end
        {
            self.required_growth = Some(end - self.end);
            self.push_division(child.node, whole.end, false);
            return Some(SiblingCut::KeepTogether);
        }
        let start_edge = child.padding.top + child.border.top;
        // If the last child starts inside the preceding sibling,
        // the earlier content fits beside that sibling's last piece.
        if (top > self.start || previous_top == self.start)
            && whole.start < fit
            && whole.start > top + start_edge
            && fit <= self.end
            && end > self.end
        {
            return Some(SiblingCut::KeepTogether);
        }

        // A soft break discards the negative start margin. A break
        // inside the preceding sibling already has its own origin.
        if top <= self.start || previous_top < self.start {
            return None;
        }
        let covered = top + start_edge <= fit.min(self.end);
        let room = fit < self.end
            && start_edge <= edge
            && whole.end - whole.start + start_edge < self.end - self.start;
        (covered || room).then_some(SiblingCut::Cut { pos: top, fit })
    }

    pub(super) fn sibling_cut(
        &mut self,
        parent: &Fragment,
        previous: Previous,
        next: &Sibling,
        at: Break,
    ) -> SiblingCut {
        let top = next.top;
        let fit = previous.fit;
        if at.forced || top >= fit {
            return SiblingCut::Cut { pos: top, fit };
        }
        let ctx = self.ctx;
        let child = ctx.arena.borrow(next.fragment);
        let end = bottom(&child, top);
        let previous_top = previous.top;
        let previous = ctx.arena.borrow(previous.id);
        let edge = parent.padding.bottom + parent.border.bottom;
        let whole = monolithic(ctx.tree, previous.node);
        let starts_here = previous_top == self.start;
        let leaf = leading::divisible(ctx, &child);
        let balancing = parent.node == ctx.node && self.row.kind.balances();
        let oversized = whole && starts_here && fit > self.end;
        // A break before a lifted sibling can outrank the later break
        // after it, even when the sibling takes no extra space. A split
        // in the preceding block still needs its own origin.
        if balancing
            && (fit <= self.end || oversized)
            && (top >= self.start || previous_top >= self.start)
            && (end <= fit.min(self.end) || top <= self.start)
            && (leaf || monolithic(ctx.tree, child.node))
        {
            return SiblingCut::KeepTogether;
        }
        // A leaf can start beside the overflow and split. At the
        // column end it moves instead and loses the negative margin.
        if oversized && leaf && top >= self.start {
            if top < self.end {
                return SiblingCut::KeepTogether;
            }
            if balancing {
                return SiblingCut::Cut { pos: top, fit };
            }
        }
        // A negative margin can lift the entire sibling above the
        // column. A split leaf or a maximum can still need a break
        // at the preceding edge.
        let unsplit = next.limit == U::MAX && previous_top >= self.start;
        if parent.node != ctx.node
            && (top >= self.start || unsplit)
            && end <= fit.min(self.end)
            && monolithic(ctx.tree, child.node)
        {
            // A divisible leaf can keep its full height while the
            // enclosing piece ends at the adjoining negative margin.
            if fit <= self.end && leading::divisible(ctx, &previous) {
                return if top >= self.start && end + edge > self.end {
                    SiblingCut::Cut { pos: top, fit: top }
                } else {
                    SiblingCut::KeepTogether
                };
            }
            // The end decoration follows the lifted sibling. It can
            // overlap the preceding box without exceeding the maximum.
            if whole
                && fit <= next.limit
                && end + edge <= next.limit
                && (fit <= self.end || starts_here)
                && (fit > self.end || end + edge <= self.end)
            {
                return SiblingCut::KeepTogether;
            }
        }
        if parent.node != ctx.node
            && ends_block(ctx, parent, next.index)
            && leading::divisible(ctx, &child)
            && self
                .after
                .is_some_and(|at| at.moved_child(ctx, &previous).is_some())
        {
            // If both siblings start here, a break between them would
            // discard usable space. The outer padding can still move.
            if top == self.start
                && end + edge <= self.end
                && self
                    .row
                    .last
                    .is_some_and(|last| parent.node == last || at.in_last_child(ctx, last))
            {
                return SiblingCut::ShareStart;
            }
            return SiblingCut::Cut { pos: top, fit };
        }
        if balancing && (top > self.start || leading::divisible(ctx, &previous)) {
            if let Some(cut) = self.lifted_sibling(&child, top, previous_top, fit) {
                return cut;
            }
        }
        if parent.node == ctx.node
            && starts_here
            && top > self.start
            && edges::indivisible_contents(ctx, &previous)
            && LiftedBlock::new(ctx, &child, top).is_some()
        {
            return SiblingCut::Cut { pos: top, fit };
        }
        let style = ctx.tree.style(child.node);
        let moves_whole = style.size_containment().is_some() && top > self.start && end > self.end;
        let deferred = self
            .open
            .iter()
            .any(|b| b.node == previous.node && b.end == BlockEnd::Deferred);
        SiblingCut::Cut {
            pos: if moves_whole || deferred { top } else { fit },
            fit,
        }
    }

    /// An oversized child ends the scan before the next sibling. Its
    /// margin can collapse with the sibling's start margin in unbroken
    /// flow. Only the latter survives the forced break (CSS Break 3 §5.2).
    pub(super) fn share_static_break(
        &mut self,
        parent: &Fragment,
        top: U,
        index: usize,
        margin: MarginStrut,
        child_bottom: U,
    ) -> Result<(), LayoutRefusal> {
        let ctx = self.ctx;
        let Some(cut) = self.candidates.last_mut().filter(|cut| {
            cut.at.leaves_tail() && cut.fit > self.end && edges::absolute_tail(ctx, cut.at.owner)
        }) else {
            return Ok(());
        };
        // At the column end the negative margin can bring an oversized
        // child exactly to the break. Only a deferred edge separates
        // the following sibling from its own start margin.
        let lifted = cut.pos < cut.fit
            && (child_bottom + margin.negative <= self.end
                || margin.negative < Z && cut.pos != self.end);
        let collapsed = cut.pos == cut.fit && margin.positive > Z;
        if !lifted && !collapsed {
            return Ok(());
        }
        let end = if parent.node == ctx.node {
            self.segment.end
        } else {
            parent.children.len()
        };
        let next = parent
            .children
            .iter()
            .take(end)
            .skip(index + 1)
            .find(|c| in_flow(ctx, c.fragment));
        if let Some(next) = next {
            let kept = following_margin(ctx, parent, next.fragment)?.full;
            cut.pos = top + next.offset.y - kept;
        } else if collapsed
            && parent.padding.bottom + parent.border.bottom > Z
            && ctx.tree.style(parent.node).size[1].is_auto()
        {
            // Resume at the enclosing decoration. The discarded margin
            // is in the unbroken offset, outside the placed piece.
            cut.pos = bottom(parent, top) - parent.padding.bottom - parent.border.bottom;
        }
        Ok(())
    }
}

fn can_break_in_flow(ctx: &StepContext<'_>, child: &Fragment) -> bool {
    !monolithic(ctx.tree, child.node) && edges::last_in_flow(ctx, child).is_some()
}

pub(super) fn collapsed_to_edges(
    ctx: &StepContext<'_>,
    frag: &Fragment,
) -> Result<bool, LayoutRefusal> {
    let edges = frag.border.top + frag.padding.top + frag.border.bottom + frag.padding.bottom;
    Ok(frag.size.height == edges
        && ctx.tree.style(frag.node).size[1].is_auto()
        && automatic_max(ctx, frag)? != Some(frag.size.height))
}

pub(super) fn collapsed_end_margin(
    ctx: &StepContext<'_>,
    frag: &Fragment,
    child: FragmentId,
) -> Result<Option<U>, LayoutRefusal> {
    if !collapsed_to_edges(ctx, frag)? {
        return Ok(None);
    }
    Ok(Some(if frag.border.bottom + frag.padding.bottom > Z {
        end_margin(ctx, frag, ctx.arena.borrow(child).node)?
    } else {
        Z
    }))
}

#[derive(Clone, Copy)]
pub(super) struct WholeFloor {
    piece: U,
    decorated: U,
}

impl WholeFloor {
    /// Follow a single child that fills each enclosing block up to its
    /// end decoration. Each edge can break away from the whole box.
    fn include(&mut self, ctx: &StepContext<'_>, id: FragmentId) {
        let mut part = ctx.arena.borrow(id);
        let height = part.size.height;
        let mut largest_edge = Z;
        for _ in 0..MAX_DEPTH {
            if monolithic(ctx.tree, part.node)
                || ctx.tree.style(part.node).column_style().avoid_inside
            {
                self.piece = self.piece.max(largest_edge).max(part.size.height);
                self.decorated = self.decorated.max(height);
                return;
            }
            let Some(id) = edges::sole_child_at_start(ctx, &part) else {
                return;
            };
            let child = ctx.arena.borrow(id);
            let edge = part.padding.bottom + part.border.bottom;
            if child.size.height + edge != part.size.height {
                return;
            }
            largest_edge = largest_edge.max(edge);
            part = child;
        }
    }
}

/// A break at an empty child can discard the positive margin that
/// collapsed through it. Negative margins still lift the whole block.
pub(super) struct FollowingMargin {
    pub(super) full: U,
    through_empty: U,
    height: U,
    decoration: U,
    /// Height of the first size-contained box after a collapsed empty child.
    first_whole: Option<U>,
}

impl FollowingMargin {
    pub(super) fn after_spanner(self) -> U {
        // A spanner starts a new row. The end decoration can take the
        // space of the margin when the content ends exactly at the cut,
        // or when the remaining margin lifts the box across it.
        if self.full == self.decoration || self.full < self.decoration && self.through_empty < Z {
            self.through_empty
        } else {
            self.full
        }
    }

    /// The preserved margin and the height needed to reach the end
    /// of the content when the decoration can break away.
    pub(super) fn after_break(
        self,
        gap: U,
        previous: U,
        limit: Option<U>,
        floor: impl FnOnce() -> WholeFloor,
    ) -> Result<(U, U), LayoutRefusal> {
        let keep = Ok((self.full, Z));
        if self.full == self.through_empty || gap != self.full {
            return keep;
        }
        let end = self.height + self.full;
        let content = end - self.decoration;
        // An end edge spanning both runs sets the floor even for a
        // negative margin. At a finite cut the preceding run can be
        // a shorter continuation, so test a lifted box against that cut.
        if previous + content <= self.decoration && (limit.is_none() || self.full > Z) {
            return keep;
        }
        if let Some(limit) = limit {
            return if (content..end).contains(&limit) {
                Ok((self.through_empty, Z))
            } else {
                keep
            };
        }
        if previous + gap <= Z || content > self.height {
            return keep;
        }
        if let Some(whole) = self.first_whole.filter(|_| self.full <= Z) {
            let floor = floor();
            let mut trial = floor.piece.max(content).max(self.decoration);
            if trial >= end {
                return keep;
            }
            // Only the last slice adjoins the lifted block. Its shortage
            // competes with the space to keep each whole box and end edge.
            for _ in 0..crate::balance::MAX_PASSES {
                let last = last_slice(previous, trial);
                if last + gap > Z && last + content > trial {
                    return Ok((self.through_empty, trial));
                }
                let mut next = trial + last;
                for edge in [whole, floor.decorated] {
                    if trial < edge {
                        next = next.min(edge);
                    }
                }
                if next >= end {
                    return Ok((self.through_empty, end));
                }
                trial = next;
            }
            return Err(refuse("column balancing that does not settle"));
        }
        if previous < end {
            Ok((self.through_empty, content))
        } else {
            keep
        }
    }
}

/// An empty block's stored strut can include the preceding sibling.
/// Rebuild only the part that adjoins the new column start.
fn adjoin_empty(
    ctx: &StepContext<'_>,
    parent: &Fragment,
    block: &Fragment,
    depth: u32,
    kept: &mut MarginStrut,
) -> Result<(), LayoutRefusal> {
    if depth >= MAX_DEPTH {
        return Err(refuse("boxes nested deeper than a cut visits"));
    }
    let m = sides(
        ctx.tree.style(block.node).margin,
        Some(content_width(parent)),
        ctx.tree.calc_table(),
    )
    .map_err(|_| refuse("margin across a break"))?;
    kept.positive = kept.positive.max(m.top).max(m.bottom);
    kept.negative = kept.negative.min(m.top).min(m.bottom);
    for c in block.children.iter().filter(|c| in_flow(ctx, c.fragment)) {
        let child = ctx.arena.borrow(c.fragment);
        if c.offset.y != Z || !child.self_collapsing {
            break;
        }
        adjoin_empty(ctx, block, &child, depth + 1, kept)?;
    }
    Ok(())
}

/// A forced break discards the preceding sibling's margin. Collapse
/// the adjoining margins on the following side again (CSS Break 3 §5.2).
pub(super) fn following_margin(
    ctx: &StepContext<'_>,
    parent: &Fragment,
    id: FragmentId,
) -> Result<FollowingMargin, LayoutRefusal> {
    let mut frag = ctx.arena.borrow(id);
    let own = sides(
        ctx.tree.style(frag.node).margin,
        Some(content_width(parent)),
        ctx.tree.calc_table(),
    )
    .map_err(|_| refuse("margin across a break"))?
    .top;
    let mut kept = MarginStrut {
        positive: own.max(Z),
        negative: own.min(Z),
    };
    let height = frag.size.height;
    let end_edge = frag.padding.bottom + frag.border.bottom;
    let mut through_positive = Z;
    let mut first_whole = None;
    for depth in 0..MAX_DEPTH {
        let style = ctx.tree.style(frag.node);
        if style.display != Display::Block
            || monolithic(ctx.tree, frag.node)
            || style.align_content != AlignContent::Normal
            || frag.padding.top != Z
            || frag.border.top != Z
            || frag.lines.is_some()
        {
            break;
        }
        let mut next = None;
        let mut empty = None;
        for c in frag.children.iter().filter(|c| in_flow(ctx, c.fragment)) {
            if c.offset.y != Z {
                break;
            }
            let child = ctx.arena.borrow(c.fragment);
            if child.self_collapsing {
                adjoin_empty(ctx, &frag, &child, depth + 1, &mut kept)?;
                empty = Some(c.fragment);
                continue;
            }
            let style = ctx.tree.style(child.node);
            let margin = resolve_length(
                style.margin[0],
                Some(content_width(&frag)),
                ctx.tree.calc_table(),
            )
            .map_err(|_| refuse("margin across a break"))?
            .unwrap_or_default();
            if empty.is_some() {
                through_positive = through_positive.max(margin);
            } else {
                kept.positive = kept.positive.max(margin);
            }
            kept.negative = kept.negative.min(margin);
            if child.size.height > Z
                && style.size_containment().is_some()
                && empty.is_some_and(|id| edge_break(ctx, id, 1) != ColumnBreak::Force)
                && edge_break(ctx, c.fragment, 0) != ColumnBreak::Force
            {
                first_whole = Some(child.size.height);
            }
            next = Some(child);
            break;
        }
        let Some(child) = next else {
            break;
        };
        frag = child;
    }
    let full = kept.positive.max(through_positive) + kept.negative;
    Ok(FollowingMargin {
        full,
        first_whole,
        through_empty: if end_edge == Z {
            full
        } else {
            kept.positive + kept.negative
        },
        height,
        decoration: end_edge,
    })
}

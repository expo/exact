//! Build the fragments on the chosen side of each column break.
use super::*;

#[derive(Clone, Copy)]
struct EmptyPiece {
    shift: U,
    /// A spent maximum can leave part of a sibling in the preceding
    /// column. This bound tests for overlap before margins are discarded.
    overlap_shift: Option<U>,
}

impl Pieces<'_, '_> {
    /// A float or positioned box, whose place is not in flow order.
    fn beside(&self, c: &PlacedChild) -> bool {
        let style = self.ctx.tree.style(self.ctx.arena.borrow(c.fragment).node);
        style.float != FloatSide::None || positioned(style)
    }

    pub(super) fn deferred(&self, node: NodeKey) -> bool {
        self.open
            .iter()
            .any(|b| b.node == node && b.end == BlockEnd::Deferred)
    }

    fn spent_maximum(&self, piece: &Fragment) -> bool {
        // Moving a sibling whole can spend more height than its
        // unbroken offset. A later piece can use the rest of the limit.
        let moved = self
            .after
            .is_some_and(|at| !at.forced && at.ordinal != u32::MAX && at.owner == piece.node);
        (piece.size.height == Z || moved)
            && self.open.iter().any(|b| {
                b.node == piece.node
                    && b.end == BlockEnd::InFlow
                    && b.remaining_max == Some(piece.size.height)
            })
    }

    /// A forced break discards the adjoining margin. A deferred edge
    /// separates the child's end margin from the break, so a following
    /// float keeps the space between them.
    fn float_origin(
        &self,
        frag: &Fragment,
        piece_top: U,
        index: usize,
        placed: Option<&PlacedChild>,
    ) -> Result<Option<U>, LayoutRefusal> {
        let Some(last) = index.checked_sub(1).and_then(|i| frag.children.get(i)) else {
            return Ok(None);
        };
        let resumes = self
            .open
            .iter()
            .any(|b| b.node == frag.node && matches!(b.end, BlockEnd::Placed | BlockEnd::Deferred));
        let child = self.ctx.arena.borrow(last.fragment);
        let origin = |end: U, empty: bool| -> Result<Option<U>, LayoutRefusal> {
            // An empty continuation leaves the preceding margin at
            // the break. The float still keeps its own start margin.
            let discarded = if empty {
                let margin = margins::end_margin(self.ctx, frag, child.node)?;
                margins::with_end_strut(margin, &child)
            } else {
                Z
            };
            Ok(Some(end - bottom(&child, last.offset.y) - discarded))
        };
        if !resumes {
            let Some(p) = placed else { return Ok(None) };
            let piece = self.ctx.arena.borrow(p.fragment);
            if piece.node != child.node
                || piece.index == 0
                || !frag.children.get(index).is_some_and(|p| {
                    let style = self.ctx.tree.style(self.ctx.arena.borrow(p.fragment).node);
                    style.float != FloatSide::None && !positioned(style)
                })
            {
                return Ok(None);
            }
            // A float follows the placed border edge. While the block
            // still divides, a float can need its own continuation.
            let divides = self
                .stop_at
                .is_some_and(|at| at.boundary(self.ctx, frag).is_some());
            if self.spent_maximum(&piece) && (piece.size.height == Z || !divides) {
                // Earlier pieces may have spent the limit before the
                // last whole child moved. The float can start beside
                // the preceding piece while the child continues alone.
                if self.purpose.placing()
                    && piece.index > 1
                    && piece.size.height == Z
                    && self
                        .after
                        .is_some_and(|at| at.moved_child(self.ctx, &child).is_some())
                {
                    return Err(refuse("overflow across a following column sibling"));
                }
                let end = bottom(&piece, piece_top + p.offset.y);
                return origin(end, piece.size.height == Z);
            }
            let edge = piece.border.bottom + piece.padding.bottom;
            if self.purpose.placing()
                && self.after.is_some_and(|at| {
                    at.owner == child.node && !at.forced && at.ordinal == u32::MAX
                })
                && edge > Z
                && piece.size.height > edge
                && piece.children.is_empty()
                && self.ctx.tree.style(child.node).size[1].is_auto()
                && edges::last_in_flow(self.ctx, &child).is_some_and(|last| {
                    let end = bottom(&self.ctx.arena.borrow(last.fragment), last.offset.y);
                    end < child.size.height - edge
                })
            {
                return Err(refuse("a float after a split end margin"));
            }
            return Ok(None);
        }
        // A single piece can hold the end decorations of several nested blocks.
        let extent = if self.deferred(child.node) {
            placed
                .and_then(|p| {
                    let piece = self.ctx.arena.borrow(p.fragment);
                    (piece.node == child.node).then_some(p.offset.y + piece.size.height)
                })
                .unwrap_or(Z)
        } else {
            Z
        };
        origin(piece_top + extent, extent <= Z)
    }

    // A negative margin inside the resumed block can put its unbroken
    // end above the column start. The next sibling follows the empty
    // piece and any end decoration left there.
    fn after_empty_piece(
        &self,
        frag: &Fragment,
        top: U,
        start: Option<Boundary>,
        placed: Option<&PlacedChild>,
    ) -> Result<Option<EmptyPiece>, LayoutRefusal> {
        if frag.node != self.ctx.node
            || !self
                .after
                .is_some_and(|at| !at.forced && at.ordinal == u32::MAX)
        {
            return Ok(None);
        }
        let (Some(Boundary::Inside(j)), Some(placed)) = (start, placed) else {
            return Ok(None);
        };
        let Some(prev) = frag.children.get(j) else {
            return Ok(None);
        };
        let piece = self.ctx.arena.borrow(placed.fragment);
        let mut before = self.ctx.arena.borrow(prev.fragment);
        if piece.node != before.node
            || piece.index == 0
            || piece.size.height > piece.padding.bottom + piece.border.bottom
            || !self.ctx.tree.style(piece.node).size[1].is_auto()
        {
            return Ok(None);
        }
        let mut origin = top + prev.offset.y;
        let unbroken = bottom(&before, origin);
        let mut end =
            automatic_max(self.ctx, &before)?.map_or(self.start, |m| self.start.min(origin + m));
        // A later break can still leave a sibling beside this piece.
        // Count any decoration past the unbroken end unless an earlier
        // maximum already fixed the sibling's position.
        let shift = (end + piece.size.height - unbroken).max(Z);
        if piece.size.height > Z && (end < self.start || shift == Z) {
            return Ok(None);
        }
        let spent = self.open.iter().any(|b| b.remaining_max == Some(Z));
        // Only the final column height fixes which siblings belong to
        // the preceding column. A nested maximum can end there even
        // when the outer block has no limit of its own.
        if self.purpose.placing() && spent {
            for open in self.open.iter().rev().skip(1) {
                let Some(child) = before
                    .children
                    .iter()
                    .find(|c| self.ctx.arena.borrow(c.fragment).node == open.node)
                else {
                    break;
                };
                origin = origin + child.offset.y;
                before = self.ctx.arena.borrow(child.fragment);
                if open.remaining_max == Some(Z) {
                    if let Some(limit) = automatic_max(self.ctx, &before)? {
                        end = end.min(origin + limit);
                    }
                }
            }
        }
        Ok(Some(EmptyPiece {
            shift,
            overlap_shift: spent.then_some((end - unbroken).max(Z)),
        }))
    }

    pub(super) fn children(
        &mut self,
        frag: &Fragment,
        top: U,
        piece_top: U,
        segment: std::ops::Range<usize>,
    ) -> Result<Vec<PlacedChild>, LayoutRefusal> {
        let start = self.after.and_then(|at| at.boundary(self.ctx, frag));
        let moved = self.after.and_then(|at| at.moved_child(self.ctx, frag));
        let stop = self.stop_at.and_then(|at| {
            at.boundary(self.ctx, frag).or_else(|| {
                // A forced break can start above the end of an earlier
                // subtree. Keep its children in tree order even when
                // a negative margin lifts the float that follows them.
                let resumed = start.is_some() && self.after.is_some_and(Break::leaves_tail);
                (resumed || at.forced || at.ordinal != u32::MAX)
                    .then_some(Boundary::Before(frag.children.len()))
            })
        });
        let first = if self.first || self.lifted {
            0
        } else {
            first_reaching(self.ctx, frag, top, self.start, start)
        };
        let mut children = Vec::new();
        let mut float_origin = None;
        let mut empty = None;
        let mut shift = Z;
        for (i, c) in frag
            .children
            .iter()
            .enumerate()
            .take(segment.end)
            .skip(first.max(segment.start))
        {
            if start.is_some_and(|b| i == b.end()) {
                float_origin = self.float_origin(frag, piece_top, i, children.last())?;
                empty = self.after_empty_piece(frag, top, start, children.last())?;
                if let Some(piece) = empty {
                    float_origin = Some(top + piece.shift);
                }
            }
            let mut y = top + c.offset.y;
            if self.purpose.placing() && y < self.start && !self.beside(c) {
                self.check_lifted_start(frag, i, [start, stop], moved == Some(i))?;
            }
            if moved == Some(i) {
                y = y.max(self.start);
            }
            // Only the first in-flow sibling can lose its margin when
            // the preceding block has spent its maximum.
            if let Some(piece) = empty.take_if(|_| !self.beside(c)) {
                shift = if let Some(offset) = piece.overlap_shift {
                    let next = self.ctx.arena.borrow(c.fragment);
                    // An overlapping divisible sibling can have a piece
                    // in the preceding column alongside this one.
                    let overlaps = y + offset < self.start && !monolithic(self.ctx.tree, next.node);
                    if overlaps
                        || self.purpose.placing()
                            && y < self.start
                            && bottom(&next, y) <= self.start
                    {
                        return Err(refuse("overflow across a following column sibling"));
                    }
                    self.start - y
                } else {
                    piece.shift
                };
            }
            // A shifted sibling can fit before the chosen break even
            // when the float after it still needs a separate column.
            if self.purpose.placing()
                && shift != Z
                && stop == Some(Boundary::Before(i))
                && !self.stop_forced
            {
                let next = self.ctx.arena.borrow(c.fragment);
                let moved = y + shift;
                if moved <= self.start
                    || bottom(&next, moved) <= self.end
                    || moved < self.end && !monolithic(self.ctx.tree, next.node)
                {
                    return Err(refuse("overflow across a following column sibling"));
                }
            }
            if shift != Z && stop.is_none_or(|b| i < b.end()) && !self.beside(c) {
                y = y + shift;
                let next = self.ctx.arena.borrow(c.fragment);
                let excess = bottom(&next, y) - self.end;
                let overflow =
                    excess > Z && (y > self.start || !monolithic(self.ctx.tree, next.node));
                if self.purpose.placing() && (stop == Some(Boundary::Inside(i)) || overflow) {
                    return Err(refuse("overflow across a following column sibling"));
                }
                // Growing an earlier column can skip a better break.
                // Placement refuses a shift that needs a different cut.
                if matches!(self.purpose, CutPurpose::Balance { last: true, .. })
                    && overflow
                    && stop.is_none()
                {
                    self.required_growth = Some(
                        self.required_growth
                            .map_or(excess, |other| other.min(excess)),
                    );
                }
            }
            if let Some(origin) = float_origin {
                let style = self.ctx.tree.style(self.ctx.arena.borrow(c.fragment).node);
                if style.float != FloatSide::None && !positioned(style) {
                    if self.purpose.placing()
                        && empty
                            .and_then(|piece| piece.overlap_shift)
                            .is_some_and(|offset| y + offset < self.start)
                    {
                        return Err(refuse("overflow across a following column sibling"));
                    }
                    y = origin + c.offset.y;
                } else if !positioned(style) {
                    // Later floats follow this block after any start
                    // margin was discarded, keeping their own margins.
                    float_origin = (shift != Z).then_some(top + shift);
                }
            }
            if self.stop.is_some_and(|end| y > end)
                && start.is_none_or(|bound| i >= bound.start())
                && stop.is_none_or(|bound| i >= bound.end())
                && !self.beside(c)
            {
                break;
            }
            if let Some(placed) = self.child(c, (frag, i as u32), y, piece_top, [start, stop])? {
                children.push(placed);
            }
        }
        if self.tail_only && frag.node != self.ctx.node {
            if let Some(Boundary::Inside(i)) = stop {
                self.tail_only = !frag
                    .children
                    .iter()
                    .skip(i + 1)
                    .any(|c| edges::in_flow(self.ctx, c.fragment));
            }
        }
        Ok(children)
    }

    /// A negative margin can leave an automatic block with no content
    /// height. Only the in-flow children set the end of its last piece.
    fn last_piece_end(
        &self,
        frag: &Fragment,
        children: &[PlacedChild],
        piece: std::ops::Range<U>,
        open: OpenBox,
        lifted_into_start: bool,
    ) -> Result<U, LayoutRefusal> {
        let ctx = self.ctx;
        let decoration = frag.border.bottom + frag.padding.bottom;
        if let Some(c) = children.iter().rfind(|c| edges::in_flow(ctx, c.fragment)) {
            let child = ctx.arena.borrow(c.fragment);
            let end = c.offset.y + child.size.height;
            let nested = self.after.is_some_and(|at| {
                at.forced_sibling() && at.owner != frag.node && at.in_last_child(ctx, frag.node)
            });
            // Measure a nested gap with the outer padding only when the
            // child has no end edge of its own. A break lifted into start
            // padding still needs the unbroken estimate.
            let nested_gap = nested
                && decoration > Z
                && child.padding.bottom + child.border.bottom == Z
                && !lifted_into_start;
            let capped = piece.start + end + decoration > piece.end
                && (nested_gap
                    || self.after.is_some_and(|at| {
                        if at.ordinal == u32::MAX {
                            !at.forced && at.owner != frag.node && !at.in_last_child(ctx, frag.node)
                        } else {
                            at.owner == frag.node && (!at.forced || !self.purpose.measuring())
                        }
                    }))
                && automatic_max(ctx, frag)? == Some(frag.size.height);
            // The run must fit overflow, but padding follows the capped
            // border. A margin between them still needs to be resolved.
            let cap = if nested
                && (decoration == Z
                    || ctx.tree.style(child.node).margin[2].is_zero_px()
                        && child.end_margin_strut == MarginStrut::default())
            {
                margins::nested_max(ctx, frag, self.open)
            } else {
                None
            };
            if let Some(limit) = cap.filter(|_| self.purpose.measuring()) {
                return Ok(piece.start + (end + decoration).min(limit).max(end));
            }
            let lifted = nested
                && (cap.is_some()
                    || piece.start < piece.end - frag.size.height
                    || self.open.iter().any(|b| {
                        b.node == child.node && b.remaining_max == Some(child.size.height)
                    }));
            // A soft sibling break can spend the last of a maximum
            // through several enclosing blocks on the same path.
            let spent = self.spent_maximum(&child)
                || self.after.is_some_and(|at| {
                    !at.forced
                        && at.ordinal != u32::MAX
                        && at.in_last_child(ctx, frag.node)
                        && self.open.iter().any(|b| {
                            b.remaining_max == Some(child.size.height)
                                && (b.node == at.owner || at.in_last_child(ctx, b.node))
                        })
                });
            // From the third piece on, a cut before the forced
            // break can already have consumed part of the child's
            // offset. A definite or finished parent can shift any break.
            let shifted = open.end == BlockEnd::Deferred
                && self.after.is_some_and(Break::leaves_tail)
                && (open.index > 1
                    || self.open.last().is_some_and(|b| {
                        b.end == BlockEnd::Placed || definite_container(self.ctx.tree.style(b.node))
                    }));
            let margin = if (shifted || spent || capped || lifted)
                && ctx.tree.style(frag.node).size[1].is_auto()
            {
                // Once the maximum is spent the remaining run measures
                // the overflow, without shortening it by the end margin.
                let keep_margin = self.deferred(child.node)
                    || spent && child.size.height > Z
                    || capped
                        && nested
                        && (!self.purpose.measuring() || open.remaining_max.is_some_and(|m| m > Z));
                Some(if decoration > Z && keep_margin {
                    margins::with_end_strut(margins::end_margin(ctx, frag, child.node)?, &child)
                } else {
                    Z
                })
            } else {
                let own = margins::collapsed_end_margin(ctx, frag, c.fragment)?;
                if decoration > Z && child.index > 0 && self.after.is_some_and(Break::leaves_tail) {
                    own.map(|m| margins::with_end_strut(m, &child))
                } else {
                    own
                }
            };
            if let Some(margin) = margin {
                return Ok(piece.start + (end + margin).max(Z) + decoration);
            }
        }
        Ok(piece.end.max(piece.start + decoration))
    }

    /// A capped run needs the larger of the end decoration and
    /// the distance to the furthest child edge.
    fn measured_run_end(
        &self,
        frag: &Fragment,
        children: &[PlacedChild],
        run: std::ops::Range<U>,
        leading: std::ops::Range<U>,
        rest: U,
    ) -> U {
        let mut extent = frag.border.bottom + frag.padding.bottom;
        for c in children {
            extent = extent.max(bottom(&self.ctx.arena.borrow(c.fragment), c.offset.y));
        }
        // A lifted run can straddle the start padding yet fit in the
        // space above it. Only the cut tells how much the first piece uses.
        if run.start < leading.end
            && run.start + extent > leading.end
            && extent <= leading.end - leading.start
        {
            return run.end;
        }
        run.end.min(run.start + rest.max(extent))
    }

    fn piece_end(
        &self,
        frag: &Fragment,
        children: &[PlacedChild],
        lines: &[LineRecord],
        top: U,
        piece: std::ops::Range<U>,
        (cut, shared_margin): (ChildCut, Option<U>),
    ) -> Result<U, LayoutRefusal> {
        let ChildCut {
            open, continues, ..
        } = cut;
        if let Some(band) = self.band.filter(|b| b.node == frag.node) {
            let end = if continues {
                band.piece_end
            } else {
                band.border_end
            };
            return Ok(end.max(piece.start));
        }
        if !continues {
            if let Some(open) =
                open.filter(|_| self.ctx.tree.style(frag.node).display == Display::Block)
            {
                // A break through a capped block can leave just its
                // end decoration beside the float.
                if open.end == BlockEnd::InFlow
                    && open.remaining_max.is_some()
                    && self
                        .after
                        .is_some_and(|at| at.forced && at.owner == frag.node)
                    && children.iter().all(|c| self.beside(c))
                {
                    return Ok(piece.start + frag.padding.bottom + frag.border.bottom);
                }
                if open.end == BlockEnd::Placed {
                    return Ok(piece.start);
                }
                if open.end == BlockEnd::Following {
                    return Ok(piece.end);
                }
                // A sibling can move the break origin above this edge.
                // The block that deferred it has only the decoration left.
                if open.end == BlockEnd::Deferred
                    && self.after.is_some_and(|at| at.owner == frag.node)
                {
                    return Ok(piece.start + frag.padding.bottom + frag.border.bottom);
                }
                let start = piece.start;
                let start_edge = frag.border.top + frag.padding.top;
                let leading = top + start_edge;
                let lifted_into_start = start_edge > Z && start < leading;
                let end = self.last_piece_end(frag, children, piece, open, lifted_into_start)?;
                if let (CutPurpose::Measure { row_start }, Some(rest)) =
                    (self.purpose, open.remaining_max)
                {
                    return Ok(self.measured_run_end(
                        frag,
                        children,
                        start..end,
                        row_start..leading,
                        rest,
                    ));
                }
                return Ok(end);
            }
            return Ok(piece.end);
        }
        if self.purpose.measuring() {
            let start_edge = if open.is_none() {
                frag.border.top + frag.padding.top
            } else {
                Z
            };
            let end_edge = frag.border.bottom + frag.padding.bottom;
            let keeps = end_edge > Z && self.stop_at.is_some_and(|at| at.owner == frag.node);
            // End padding traps the margin inside the remaining border
            // box. The unbroken offset includes any discarded margins.
            let margin_limit = if keeps {
                Some(match open.and_then(|b| b.remaining_max) {
                    Some(rest) => rest,
                    None => {
                        automatic_max(self.ctx, frag)?.map_or(U::MAX, |m| m - (piece.start - top))
                    }
                })
            } else {
                None
            };
            let height = margins::run_height(self.ctx, frag, children, margin_limit, None)?;
            return Ok(piece.start + (start_edge + end_edge).max(height));
        }
        // The inner decoration can fit while the outer one still needs
        // another column. Stop at the cut between the two edges.
        let divides = open.is_some_and(|b| self.row.uses_remaining_height(b.node, b.end));
        // The cut already checked whether the gap before the end edge
        // can divide. Only a chosen division of this block sets its end.
        let fresh = open.is_none()
            && self.row.last == Some(frag.node)
            && definite_container(self.ctx.tree.style(frag.node));
        let own_division = self
            .stop_at
            .is_some_and(|at| at.owner == frag.node && at.ordinal == u32::MAX && !at.forced);
        let end = if own_division
            && (fresh
                || divides
                || self.row.can_defer_edge(frag.node)
                || open.is_some_and(|b| b.end == BlockEnd::Deferred))
        {
            self.stop.unwrap_or(piece.end)
        } else {
            piece.end
        };
        // At a division inside a descendant, the column edge ends
        // this piece even if a preceding whole child overflows it.
        let inner_division = self.stop == Some(self.end)
            && self
                .stop_at
                .is_some_and(|at| !at.forced && at.ordinal == u32::MAX && at.owner != frag.node);
        // A break before the first child used only the start edge.
        // The next piece can still overflow with the whole child.
        let before_first = self
            .after
            .is_some_and(|at| at.owner == frag.node && at.ordinal == 0 && !at.forced);
        if inner_division
            || divides && shared_margin.is_none() && !before_first && self.break_margin == Z
        {
            return Ok(end.min(piece.end));
        }
        let held = children
            .iter()
            .map(|p| p.offset.y + self.ctx.arena.borrow(p.fragment).size.height)
            .chain(lines.iter().map(|line| line.origin.y + line.height))
            .max()
            .map_or(piece.start, |end| piece.start + end);
        if let Some(margin) = shared_margin {
            // A continuing child can overflow the column even when
            // its end margin belongs to a later piece.
            return Ok((end.max(held) + margin).max(piece.start));
        }
        if self.break_margin < Z && self.ctx.tree.style(frag.node).size[1].is_auto() {
            // The break owner holds the margin after its child. The
            // enclosing pieces already include the shortened child.
            let floor = if self.stop_at.is_some_and(|at| at.owner == frag.node) {
                held + self.break_margin
            } else {
                held
            };
            return Ok((end + self.break_margin).max(floor).max(piece.start));
        }
        // A margin can lift the deferred edge into a whole child's
        // overflow. Its border box keeps its full height.
        if own_division
            && frag.border.bottom + frag.padding.bottom > Z
            && self.ctx.tree.style(frag.node).size[1].is_auto()
        {
            if let Some(stop) = self.stop.filter(|&stop| self.end <= stop && stop < held) {
                return Ok(stop);
            }
        }
        Ok(end.max(held))
    }

    fn child(
        &mut self,
        c: &PlacedChild,
        (container, index): (&Fragment, u32),
        top: U,
        parent_top: U,
        [start, stop]: [Option<Boundary>; 2],
    ) -> Result<Option<PlacedChild>, LayoutRefusal> {
        let frag = self.ctx.arena.borrow(c.fragment);
        let style = self.ctx.tree.style(frag.node);
        let parent = container.node;
        let absolute = positioned(style);
        if absolute
            && (parent == self.ctx.node
                || !self.purpose.placing()
                || box_parent(self.ctx.tree, parent) == Some(self.ctx.node)
                    && crate::positioned_flow::can_place(
                        self.ctx.tree.style(parent),
                        self.ctx.tree.style(self.ctx.node),
                    ))
        {
            return Ok(None);
        }
        let open = self.open.iter().copied().find(|b| b.node == frag.node);
        let bottom = if open.is_some_and(|b| b.end == BlockEnd::Placed) {
            self.start
        } else {
            bottom(&frag, top)
        };
        // The unbroken containing block has already resolved the child's
        // insets. A fragment of that block carries the part of the child in
        // its own band. An independently laid out subtree can move whole.
        if absolute {
            let stop = self.stop.unwrap_or(U::MAX);
            if top >= stop || (top < self.start && bottom <= self.start) {
                return Ok(None);
            }
            if (top >= self.start || self.first) && bottom <= stop {
                return Ok(Some(PlacedChild {
                    fragment: c.fragment,
                    offset: point(c.offset.x, top - parent_top),
                }));
            }
            if (!frag.children.is_empty()
                && crate::positioned_flow::aligned_leaf(self.ctx, &frag).is_none())
                || frag.lines.is_some()
                || monolithic(self.ctx.tree, frag.node)
                || style.column_style().clone_decorations
            {
                return Err(refuse("positioned contents across a column boundary"));
            }
        }
        let holds_break = stop == Some(Boundary::Inside(index as usize));
        // A negative margin can lift the following leaf into this
        // column. It owns the cut, but the float at the column edge
        // starts alongside the leaf's continuation.
        let beside_division = |at: Option<Break>, i: usize| {
            style.float != FloatSide::None
                && bottom > top
                && (index as usize) + 1 == i
                && self.row.kind.moves_edge_float()
                && at.is_some_and(|at| {
                    !at.forced
                        && at.ordinal == u32::MAX
                        && container.children.get(i).is_some_and(|c| {
                            let leaf = self.ctx.arena.borrow(c.fragment);
                            leaf.node == at.owner && leading::divisible(self.ctx, &leaf)
                        })
                })
        };
        let later = !absolute
            && match stop {
                Some(Boundary::Inside(i))
                    if top == self.end
                        && self.stop == Some(top)
                        && self.next_start == top
                        && beside_division(self.stop_at, i) =>
                {
                    true
                }
                Some(bound) => index as usize >= bound.end(),
                None => self.stop.is_some_and(|end| top >= end),
            };
        let earlier = !absolute
            && match start {
                Some(Boundary::Inside(i))
                    if top == self.start && beside_division(self.after, i) =>
                {
                    false
                }
                Some(bound) => (index as usize) < bound.start(),
                None => bottom <= self.start && top < self.start && !self.first && !self.lifted,
            };
        let after_break = !absolute && start.is_some_and(|bound| index as usize >= bound.end());
        // A forced break after the last piece keeps a lifted sibling
        // in the following column. An unforced cut through the block
        // can leave that sibling beside its continuation.
        if self.purpose.placing()
            && later
            && !earlier
            && top < self.start
            && !self.first
            && !self.lifted
            && self.stop_at.is_some_and(|at| at.owner == parent)
        {
            let sibling = self.after.is_some_and(|at| at.ordinal != u32::MAX);
            let forced = self.stop_forced
                && (style.float != FloatSide::None
                    || !self.holds_split_margin(container, start)?);
            if !after_break || !(sibling || forced) {
                return Err(refuse("a box that starts beside the rest of a cut one"));
            }
        }
        // A box of a class the cutter cannot divide, moved whole to the
        // next column only because it crosses this one's end, is divided
        // there by the browser: refused by name.
        let pushed = later && !self.stop_forced && top >= self.start && top < self.end;
        if self.purpose.placing()
            && pushed
            && bottom > self.end
            && !(style.establishes_columns() && style.column_style().avoid_inside)
        {
            self.refuse_crossing(&frag, style, false)?;
        }
        if self.purpose.placing() && !earlier && !absolute {
            self.check_boundary(&frag, (parent, index), top, [start, stop], later)?;
        }
        if later || earlier {
            return Ok(None);
        }
        // A box the chosen break is inside has content after it, whatever
        // its own block size.
        let continues = holds_break
            || ((stop.is_none() || absolute) && self.stop.is_some_and(|end| bottom > end));
        // A box no break enters is placed whole in the column it starts in,
        // even where a float beside it divides at the column end.
        let whole = monolithic(self.ctx.tree, frag.node);
        let lifted = self.first || self.lifted || after_break;
        let before_start = top < self.start && !lifted;
        if whole && before_start {
            return Ok(None);
        }
        let cut = ChildCut {
            open,
            whole,
            continues,
        };
        if self.purpose.placing()
            && bottom > self.end
            && (top < self.end || style.float != FloatSide::None && bottom > top)
        {
            self.check_column_end(&frag, style, (parent, index), top, cut)?;
        }
        if !before_start && (whole || !continues) && open.is_none() {
            if self.purpose.placing() && whole && style.float != FloatSide::None {
                self.check_whole_float(container, &frag, style, top)?;
            }
            if self.purpose.placing()
                && self.end != U::MAX
                && !whole
                && !absolute
                && style.float == FloatSide::None
                && style.display == Display::Block
            {
                self.check_uncut_flow(&frag, top, self.depth, false)?;
            }
            if self.purpose.placing()
                && parent == self.ctx.node
                && self.displaced_positioned_overflow(&frag)
            {
                return Err(refuse(
                    "positioned inline overflow in a later scrolling column",
                ));
            }
            let fragment = if self.purpose.placing()
                && parent == self.ctx.node
                && style.establishes_columns()
                && style.column_style().fill == ColumnFill::Auto
                && style.size[1] == LengthValue::Auto
                && !style.is_scroll_container()
            {
                drop(frag);
                self.inner_track(c.fragment, top)?
            } else {
                c.fragment
            };
            return Ok(Some(PlacedChild {
                offset: point(c.offset.x, top - parent_top),
                fragment,
            }));
        }
        if self.purpose.placing() {
            self.check_piece(&frag, parent, top..bottom, cut)?;
        }
        let piece_top = if lifted {
            top
        } else if open.is_some() {
            self.start
        } else {
            top.max(self.start)
        };
        // Recursive cuts insert fragments, so release the arena borrow first.
        let piece = (*frag).clone();
        drop(frag);
        let frag = piece;
        if open.is_none() && before_start {
            return Err(refuse("stale block continuation"));
        }
        if self.depth >= MAX_DEPTH {
            return Err(refuse("boxes nested deeper than a cut visits"));
        }
        self.depth += 1;
        let outer = std::mem::replace(&mut self.lifted, lifted);
        let pending = self.next.len();
        let children = self.children(&frag, top, piece_top, 0..frag.children.len());
        self.depth -= 1;
        self.lifted = outer;
        let children = children?;
        // A break in a later sibling cannot resume a descendant of a
        // block that has finished. That needs two parallel continuations.
        if self.purpose.placing() && !continues && self.next.len() != pending {
            return Err(refuse("overflow across a following column sibling"));
        }
        let id = self.finish_piece(
            frag,
            children,
            (top, piece_top),
            cut,
            holds_break && self.tail_only,
        )?;
        if holds_break {
            self.resume_after_break(container, index as usize, bottom);
        }
        Ok(Some(PlacedChild {
            offset: point(c.offset.x, piece_top - parent_top),
            fragment: id,
        }))
    }

    /// The empty inner track consumes the rest of this outer fragmentainer
    /// for overflow only. Its border box stays natural.
    fn inner_track(&mut self, id: FragmentId, top: U) -> Result<FragmentId, LayoutRefusal> {
        let frag = self.ctx.arena.borrow(id);
        let extent = (self.end.max(self.start + U::from_raw(64)) - top).max(Z);
        let filled = frag.overflow.y + frag.overflow.height >= extent;
        if inner_flow(self.ctx.tree, frag.node) {
            if !filled {
                return Err(refuse(
                    "unfilled sequential track inside a populated column",
                ));
            }
        } else if extent <= frag.size.height && extent > frag.size.height - frag.border.bottom {
            return Err(refuse(
                "an inner column track ending in its block-end border",
            ));
        }
        if filled {
            return Ok(id);
        }
        let mut piece = (*frag).clone();
        drop(frag);
        piece.overflow.height = extent - piece.overflow.y;
        let id = self.ctx.arena.insert(piece);
        self.inserted.push(id);
        Ok(id)
    }

    fn piece_overflow(
        &self,
        size: LayoutSize,
        lines: &[LineRecord],
        children: &[PlacedChild],
        baselines: &mut Baselines,
    ) -> LayoutRect {
        let mut overflow = LayoutRect {
            width: size.width,
            height: size.height,
            ..LayoutRect::default()
        };
        for line in lines {
            overflow = union(overflow, line.bounds());
        }
        for placed in children {
            let child = self.ctx.arena.borrow(placed.fragment);
            let style = self.ctx.tree.style(child.node);
            crate::include_baselines(baselines, &child, style, placed.offset.y);
            let rect = child.overflow_for_parent(style);
            overflow = union(
                overflow,
                LayoutRect {
                    x: rect.x + placed.offset.x,
                    y: rect.y + placed.offset.y,
                    ..rect
                },
            );
        }
        overflow
    }

    // Open boxes are recorded from the inside out. A deferred edge
    // can pass through a block with no padding.
    fn child_defers_end(&self) -> bool {
        self.next
            .last()
            .is_some_and(|b| b.end == BlockEnd::Deferred)
    }

    /// At a forced break before trailing floats or static positions,
    /// the block can keep its end, defer it or still have space to divide.
    fn tail_edge(
        &self,
        frag: &Fragment,
        children: &[PlacedChild],
        piece: std::ops::Range<U>,
        open: Option<OpenBox>,
        fixed: bool,
        limit: Option<U>,
    ) -> Option<(BlockEnd, U)> {
        let edge = frag.padding.bottom + frag.border.bottom;
        let automatic = self.ctx.tree.style(frag.node).size[1].is_auto();
        let deferred = self.child_defers_end();
        // A negative margin can pull the unbroken end back into this
        // column. A resumed automatic block must still follow its child.
        let last = if automatic {
            children
                .iter()
                .rfind(|c| edges::in_flow(self.ctx, c.fragment))
        } else {
            None
        };
        let capped_child = !deferred
            && edge == Z
            && last.is_some_and(|c| {
                let style = self.ctx.tree.style(self.ctx.arena.borrow(c.fragment).node);
                style.size[1].is_auto() && !style.max_size[1].is_auto()
            });
        if open.is_some() && automatic && (deferred && piece.end <= self.end || capped_child) {
            let height = last.map_or(Z, |c| {
                c.offset.y + self.ctx.arena.borrow(c.fragment).size.height
            });
            // A whole child can exceed the column height without
            // reaching its maximum. Its parent keeps the same extent.
            let below_maximum = capped_child
                && last.zip(self.next.last()).is_some_and(|(c, b)| {
                    b.node == self.ctx.arena.borrow(c.fragment).node
                        && b.remaining_max.is_some_and(|v| v > Z)
                });
            let end = if below_maximum {
                piece.start + height
            } else {
                (piece.start + height).min(self.end)
            }
            .max(piece.start);
            if capped_child || limit.is_some_and(|max| max <= self.end) {
                return Some((BlockEnd::Placed, end + edge));
            }
            return Some((BlockEnd::Deferred, end));
        }
        // The enclosing block can overflow with a whole child. Its
        // trailing margin still sets the start of the deferred edge.
        let held = |end| {
            last.is_some_and(|c| {
                let child = self.ctx.arena.borrow(c.fragment);
                piece.start + c.offset.y + child.size.height >= end
                    && (monolithic(self.ctx.tree, child.node)
                        || edges::starts_with_whole(self.ctx, &child))
            })
        };
        if edge == Z && !deferred && piece.end > self.end && held(piece.end) {
            return Some((BlockEnd::Placed, piece.end));
        }
        // A resumed definite block can use part of its end decoration
        // while a descendant defers its own.
        let inner_break = fixed
            && open.is_some()
            && deferred
            && self.stop_at.is_some_and(|at| at.owner != frag.node);
        let reaches_edge = edge > Z && (!fixed || piece.end - edge <= self.end);
        if piece.end > self.end
            && !inner_break
            && (reaches_edge || deferred)
            && (automatic || edges::can_defer_end(self.ctx, frag))
        {
            let end = if !fixed && deferred && edge <= self.end - self.start {
                // The break's resume offset can already include the
                // deferred padding. Follow the child's placed edge.
                last.filter(|c| {
                    self.next
                        .last()
                        .is_some_and(|b| self.ctx.arena.borrow(c.fragment).node == b.node)
                })
                .map_or(self.stop.unwrap_or(self.end), |c| {
                    piece.start + c.offset.y + self.ctx.arena.borrow(c.fragment).size.height
                })
            } else {
                piece.end - edge
            };
            let end = if end > self.end && !held(end) {
                // A discarded margin can put the unbroken edge beyond
                // the whole child. Its break still sets the placed edge.
                self.stop
                    .filter(|&stop| stop > self.end && stop < end && held(stop))
                    .unwrap_or(self.end)
            } else {
                end
            };
            return Some((BlockEnd::Deferred, end.max(piece.start)));
        }
        if piece.end <= self.end || self.stop.is_some_and(|stop| stop >= piece.end) {
            // Earlier columns can consume part of a definite height's
            // end padding. The unbounded estimate still needs the full edge.
            let keep = if self.purpose.measuring() || automatic {
                edge
            } else {
                Z
            };
            return Some((BlockEnd::Placed, piece.end.max(piece.start + keep)));
        }
        None
    }

    // A gap before a child that moved whole counts toward max-height.
    // The unbounded balancing pass still needs the child's full extent.
    fn remaining_max(
        &self,
        frag: &Fragment,
        open: Option<OpenBox>,
    ) -> Result<Option<U>, LayoutRefusal> {
        if self.purpose.measuring() {
            return Ok(None);
        }
        if let Some(open) = open {
            return Ok(open.remaining_max);
        }
        automatic_max(self.ctx, frag)
    }

    /// When a last child spends its maximum, further pieces can carry
    /// overflow alone. The enclosing automatic block keeps the distance
    /// from the child's border edge to its own end, including margins.
    fn capped_child_end(
        &self,
        frag: &Fragment,
        children: &[PlacedChild],
        piece: std::ops::Range<U>,
        tail_break: bool,
    ) -> Option<U> {
        let last = children
            .iter()
            .rfind(|c| edges::in_flow(self.ctx, c.fragment))?;
        let child = self.ctx.arena.borrow(last.fragment);
        let spent = self.next.last().is_some_and(|b| {
            b.node == child.node && b.remaining_max == Some(Z) && b.end == BlockEnd::InFlow
        });
        let remaining = self
            .open
            .iter()
            .find(|b| b.node == child.node)
            .and_then(|b| b.remaining_max);
        // A break before a sibling or a static position can pass through
        // several enclosing blocks after the innermost spends its maximum.
        let nested = self.stop_at.is_some_and(|at| {
            self.next.iter().any(|b| {
                (b.remaining_max == Some(Z) || b.end == BlockEnd::Placed && at.forced_sibling())
                    && (at.owner == b.node
                        || at.ordinal != u32::MAX && at.in_last_child(self.ctx, b.node))
            }) && (at.ordinal != u32::MAX || edges::absolute_tail(self.ctx, at.owner))
                && at.in_last_child(self.ctx, frag.node)
        });
        if !spent && !nested && !(tail_break && remaining == Some(child.size.height)) {
            return None;
        }
        let original = frag
            .children
            .get(edges::last_in_flow_index(self.ctx, frag)?)?;
        let unbroken = self.ctx.arena.borrow(original.fragment);
        if unbroken.node != child.node {
            return None;
        }
        if remaining == Some(Z) {
            // The earlier piece already took the child's end margin.
            let edge = if self.start >= piece.end {
                Z
            } else {
                frag.padding.bottom + frag.border.bottom
            };
            return Some(piece.start + edge);
        }
        let end = piece.start + last.offset.y + child.size.height;
        let mut extra = frag.size.height - bottom(&unbroken, original.offset.y);
        let edge = frag.padding.bottom + frag.border.bottom;
        if tail_break && end >= self.end && self.stop == Some(end) {
            extra = extra.min(edge);
        } else if spent && !tail_break && end <= self.end {
            // The margin can use the rest of this column. Only the
            // enclosing decoration can continue in the next one.
            extra = extra.min(self.end - end + edge);
        }
        Some((end + extra).max(piece.start))
    }

    fn finish_piece(
        &mut self,
        frag: Fragment,
        children: Vec<PlacedChild>,
        (top, piece_top): (U, U),
        cut: ChildCut,
        tail_break: bool,
    ) -> Result<FragmentId, LayoutRefusal> {
        let ChildCut {
            open, continues, ..
        } = cut;
        let index = open.map_or(0, |b| b.index);
        let style = self.ctx.tree.style(frag.node);
        let definite = self.depth == 0 && self.band.is_none() && definite_container(style);
        let fixed = definite && !self.purpose.measuring();
        let following = open.is_some_and(|b| b.end == BlockEnd::Following);
        let leaves_tail = self.stop_at.is_some_and(Break::leaves_tail);
        let nested_break = definite && continues && leaves_tail && !tail_break;
        let used = if fixed && open.is_some() {
            self.used
        } else {
            Z
        };
        let unbroken_end = bottom(&frag, top);
        let resumed = fixed
            && open.is_some_and(|b| {
                b.end == BlockEnd::Placed
                    || leaves_tail
                    || self.row.uses_remaining_height(b.node, b.end)
            });
        let bottom = if resumed {
            piece_top + (frag.size.height - used).max(Z)
        } else {
            unbroken_end
        };
        let maximum = self.remaining_max(&frag, open)?;
        let room = self.end - piece_top;
        let mut spent_here = false;
        let mut shared_margin = None;
        let child_ended = !continues
            || self
                .stop_at
                .is_some_and(|at| at.ends_child(self.ctx, frag.node, &children));
        let shared = leaves_tail
            && self.stop_at.is_some_and(|at| {
                at.owner != frag.node && edges::absolute_tail(self.ctx, at.owner)
            });
        let sibling = !leaves_tail
            && self.stop_at.is_some_and(|at| {
                at.owner == frag.node
                    && (at.forced
                        || self.whole_end.is_some_and(|w| w.holds_margin)
                            && at.moved_child(self.ctx, &frag).is_some())
            });
        if !self.purpose.measuring()
            && continues
            && style.size[1].is_auto()
            && (shared || sibling && style.display == Display::Block)
        {
            // A negative margin can shorten a piece after the maximum
            // has been spent. Keep its decoration here without giving
            // the next child any of that height back.
            let keep_edge = maximum.is_some_and(|m| m <= room);
            let margin = if child_ended {
                self.margin_before_break(&frag, &children, room, cut, keep_edge)?
            } else {
                Z
            };
            spent_here = keep_edge && margin < Z;
            if shared {
                shared_margin = Some(margin);
            } else {
                self.break_margin = margin;
            }
        }
        let forced_sibling = self.stop_at.filter(|at| at.forced_sibling());
        // A forced break inside a capped child can leave the rest of
        // the content in overflow after a definite height has been spent.
        let definite_over_cap = continues
            && !style.size[1].is_auto()
            && forced_sibling.is_some_and(|at| at.in_last_child(self.ctx, frag.node))
            && self.next.iter().any(|b| b.remaining_max.is_some());
        let capped_end = if definite_over_cap && unbroken_end <= self.end {
            Some(unbroken_end.max(piece_top))
        } else if !self.purpose.measuring()
            && continues
            && style.size[1].is_auto()
            && maximum.is_none()
            && !self.after.is_some_and(Break::leaves_tail)
        {
            self.capped_child_end(&frag, &children, piece_top..unbroken_end, tail_break)
        } else {
            None
        };
        let tail = if tail_break {
            let limit = maximum.map(|v| piece_top + v);
            let end = limit.map_or(bottom, |m| m.min(bottom).max(piece_top));
            if let Some(end) = capped_end.filter(|&v| v <= self.end && !self.child_defers_end()) {
                Some((BlockEnd::Placed, end))
            } else {
                self.tail_edge(&frag, &children, piece_top..end, open, fixed, limit)
            }
        } else {
            None
        };
        let mut baselines = Baselines::default();
        let records = frag.lines.map(|lines| {
            let (records, kept) = line_output::cut_lines_with_baselines(
                &self.ctx.arena.lines(lines),
                self.start - top,
                self.stop.map_or(U::MAX, |stop| stop - top),
                top - piece_top,
            );
            baselines = kept;
            records
        });
        // The first run accounts for the definite height. Each later
        // run contributes its in-flow content, including overflow.
        let placed = self.row.last == Some(frag.node)
            && style.size[1].is_auto()
            && open.is_some_and(|b| b.end == BlockEnd::Placed);
        let piece_bottom = if placed && !tail_break {
            piece_top
        } else if self.purpose.measuring() && nested_break {
            piece_top + frag.size.height
        } else if self.purpose.measuring() && following {
            let margin =
                (child_ended && self.after.is_some_and(Break::leaves_tail)).then_some(U::MAX);
            piece_top + margins::run_height(self.ctx, &frag, &children, margin, None)?
        } else if let Some(end) = capped_end {
            if end <= self.end {
                end
            } else {
                (end - frag.padding.bottom - frag.border.bottom).max(piece_top)
            }
        } else if let Some((_, end)) = tail {
            end
        } else {
            // A definite height can continue past the child's break.
            let end = if !continues {
                bottom
            } else if !fixed && leaves_tail && self.child_defers_end() {
                self.stop.unwrap_or(self.end).min(self.end)
            } else if resumed || fixed && nested_break {
                bottom.min(self.end)
            } else {
                self.end
            };
            let drawn = self.piece_end(
                &frag,
                &children,
                records.as_deref().unwrap_or_default(),
                top,
                piece_top..end.max(piece_top),
                (cut, shared_margin),
            )?;
            // A sibling can move to the next column even when the
            // entire containing block fits in this one.
            let first_cut = open.is_none() && continues && !leaves_tail;
            if resumed || fixed && (nested_break || first_cut) {
                drawn.min(bottom)
            } else {
                drawn
            }
        };
        let band = self.band.filter(|b| b.node == frag.node);
        let strut = if continues
            && !self
                .stop_at
                .is_some_and(|at| at.ends_flow(self.ctx, frag.node))
        {
            MarginStrut::default()
        } else {
            frag.end_margin_strut
        };
        let (height, end_margin_strut) = self
            .empty_after_break(&frag, &children, cut)?
            .unwrap_or((piece_bottom - piece_top, strut));
        let size = LayoutSize {
            width: frag.size.width,
            height: maximum.map_or(height, |limit| height.min(limit)),
        };
        if self.purpose.placing()
            && !continues
            && open.is_some_and(|b| b.end == BlockEnd::InFlow)
            && self.band.is_none()
            && style.display == Display::Block
            && style.size[1].is_auto()
        {
            self.check_resumed_end(
                &frag,
                &children,
                piece_top..piece_top + size.height,
                unbroken_end,
                maximum,
            )?;
        }
        // A trapped negative margin shortens this piece. A trailing
        // absolute can need a different origin even with a top inset.
        if self.purpose.placing()
            && continues
            && maximum.is_some_and(|m| m > size.height)
            && self
                .stop_at
                .is_some_and(|at| at.before_last_whole(self.ctx, &frag).is_some())
            && (self.purpose == CutPurpose::Place(ColumnPlacement::DefiniteSequential)
                || edges::absolute_tail(self.ctx, frag.node))
            && self.margin_before_break(&frag, &children, room, cut, false)? < Z
        {
            return Err(refuse(
                "a negative margin before a moved child in a padded column block",
            ));
        }
        if fixed {
            self.used = if continues { used + size.height } else { Z };
        }
        let measured = self.stop_at.is_some_and(|at| {
            if !self.purpose.measuring() || !continues {
                return false;
            }
            if at.leaves_tail() {
                // At a shared static position the discarded margin can
                // lift the next run above the end that spent the limit.
                self.stop.is_some_and(|end| self.next_start < end)
                    && !at.in_last_child(self.ctx, frag.node)
            } else {
                // If a nested break lifts the next run above the first,
                // only placement can tell how much of the limit it spent.
                at.forced
                    && (at.owner == frag.node || self.next_start >= self.start || open.is_some())
            }
        });
        let remaining_max = if measured {
            cut.measured_remainder(self.ctx, &frag, &children, size.height, child_ended)?
        } else {
            maximum.map(|limit| {
                if spent_here {
                    Z
                } else {
                    (limit - size.height).max(Z)
                }
            })
        };
        let overflow = self.piece_overflow(
            size,
            records.as_deref().unwrap_or_default(),
            &children,
            &mut baselines,
        );
        let lines = records.map(|records| {
            // Cutting is outside the bound on a run: a piece's lines are interned whole.
            let (mut lookup, arena) = (LineIntern::of(records), &self.ctx.arena);
            loop {
                if let Some(id) = arena.poll_lines(&mut lookup, &mut Budget::new(u32::MAX)) {
                    break id;
                }
            }
        });
        let mut border = frag.border;
        let mut padding = frag.padding;
        if index > 0 {
            (border.top, padding.top) = (Z, Z);
        }
        let empty_tail =
            index > 0 && size.height == Z && self.after.is_some_and(Break::leaves_tail);
        // A deeper maximum can be exhausted while the immediate
        // child still owes its end decoration to the next column.
        let finished = if forced_sibling.is_some() {
            definite_over_cap
                || self
                    .next
                    .last()
                    .is_some_and(|b| b.remaining_max == Some(Z) || b.end == BlockEnd::Placed)
        } else {
            self.row.last == Some(frag.node)
        };
        let capped = finished
            && !leaves_tail
            && capped_end.is_some_and(|end| end <= self.end)
            && self
                .stop_at
                .is_some_and(|at| at.forced || at.ordinal == u32::MAX);
        // Only placement spends the edge. The unbounded run measurement
        // can reach the same maximum before a column height is known.
        let ends_here = maximum.is_some() && remaining_max == Some(Z)
            || capped
            || matches!(tail, Some((BlockEnd::Placed, _)));
        if maximum == Some(Z)
            || empty_tail
            || band.map_or(continues && !ends_here, |b| {
                b.exhausted || (continues && piece_bottom < b.border_end)
            })
        {
            (border.bottom, padding.bottom) = (Z, Z);
        }
        if continues {
            self.next.push(OpenBox {
                node: frag.node,
                index: index + 1,
                remaining_max,
                remaining_edges: (cut.remaining_edges(&frag) - size.height).max(Z),
                end: if let Some((state, _)) = tail {
                    state
                } else if capped {
                    BlockEnd::Placed
                } else if nested_break || following || fixed && leaves_tail {
                    BlockEnd::Following
                } else {
                    BlockEnd::InFlow
                },
            });
        }
        let id = self.ctx.arena.insert(Fragment {
            index,
            size,
            children: children.into(),
            end_margin_strut,
            lines,
            overflow,
            border,
            padding,
            baselines,
            break_token: None,
            scroll: None,
            ..frag
        });
        if let Some(lines) = lines {
            self.ctx.arena.release_lines(lines);
        }
        self.inserted.push(id);
        Ok(id)
    }
}

//! Cases where a column cut needs an independent layout offer.
use super::*;

/// A flex or grid container can break like a block when each item
/// starts at or below the preceding item’s end.
fn stacked(arena: &FragmentArena, frag: &Fragment) -> bool {
    let mut previous: Option<(U, U)> = None;
    frag.children.iter().all(|c| {
        let child = arena.borrow(c.fragment);
        let (top, end) = (c.offset.y, c.offset.y + child.size.height);
        // An item at the top of an empty one before it stands beside it.
        let below = previous.is_none_or(|(t, e)| top >= e && (top > t || e > t));
        previous = Some((top, end));
        below
    })
}

/// A direct flex row may divide in parallel only among empty blocks.
/// Even a sibling beyond the current column can introduce a competing
/// break, so a retained cut must check the same sequence.
pub(crate) fn parallel_row(tree: &dyn LayoutTree, container: NodeKey) -> Option<NodeKey> {
    let mut row = None;
    for &node in tree.children(container) {
        let style = tree.style(node);
        if style.display == Display::Flex && row.is_none() {
            row = Some(node);
        } else if style.display != Display::Block
            || style.float != FloatSide::None
            || !tree.children(node).is_empty()
            || !tree.text(node).is_empty()
            || style.column_style().breaks != [ColumnBreak::Auto; 2]
        {
            return None;
        }
    }
    row
}

fn displaced_empty_scroller(
    ctx: &StepContext<'_>,
    parent: &Fragment,
    previous: Option<Previous>,
    child: &Fragment,
    top: U,
) -> bool {
    child.size.height == Z
        && child.children.is_empty()
        && previous.is_some_and(|Previous { id, fit: end, .. }| {
            let before = ctx.arena.get(id);
            let style = ctx.tree.style(before.node);
            before.size.height == Z
                && style.is_scroll_container()
                && style.margin[0].is_percentage()
                && end == top
                && top > Z
                && (before.lines.is_some()
                    || parent
                        .children
                        .iter()
                        .find(|p| {
                            let s = ctx.tree.style(ctx.arena.get(p.fragment).node);
                            !positioned(s) && s.float == FloatSide::None
                        })
                        .is_none_or(|first| first.fragment != id))
        })
}

impl Pieces<'_, '_> {
    /// End decoration can keep a divided child's negative margin
    /// inside the piece before a forced break. A −5 px margin can
    /// shorten that piece to 15 px in a 20 px column.
    pub(super) fn holds_split_margin(
        &self,
        parent: &Fragment,
        start: Option<Boundary>,
    ) -> Result<bool, LayoutRefusal> {
        let Some(Boundary::Inside(i)) = start else {
            return Ok(false);
        };
        if parent.node == self.ctx.node || parent.padding.bottom + parent.border.bottom == Z {
            return Ok(false);
        }
        let child = self
            .ctx
            .arena
            .borrow(parent.children.get(i).unwrap().fragment);
        Ok(child.end_margin_strut.negative < Z
            || self.after.is_some_and(|at| at.owner == child.node)
                && margins::end_margin(self.ctx, parent, child.node)? < Z)
    }

    /// A soft break truncates adjoining margins (CSS Fragmentation 3 §5.2).
    /// Only a moved child whose remaining block fits in this column
    /// has a separate origin for the first piece and the resumed child.
    pub(super) fn check_lifted_start(
        &self,
        parent: &Fragment,
        index: usize,
        [start, stop]: [Option<Boundary>; 2],
        moved: bool,
    ) -> Result<(), LayoutRefusal> {
        if parent.node == self.ctx.node
            || !self.row.kind.balances()
            || self.after.is_some_and(|b| b.forced)
        {
            return Ok(());
        }
        // Balancing can raise the cut into a leaf. When the block
        // needs more than a column, its next sibling can then start
        // beside the continuation with a margin from the first piece.
        match start {
            Some(Boundary::Before(i)) if i == index => {}
            Some(Boundary::Inside(i))
                if i < index
                    && stop.is_none_or(|cut| index < cut.end())
                    && parent.size.height > self.end - self.start =>
            {
                let prev = parent.children.get(i).unwrap().fragment;
                let next = parent.children.get(index).unwrap().fragment;
                if !leading::divisible(self.ctx, &self.ctx.arena.borrow(prev))
                    || edge_break(self.ctx, prev, 1) == ColumnBreak::Force
                    || edge_break(self.ctx, next, 0) == ColumnBreak::Force
                {
                    return Ok(());
                }
            }
            _ => return Ok(()),
        }
        if moved
            && self.open.iter().any(|b| {
                b.node == parent.node
                    && b.remaining_max
                        .is_some_and(|limit| limit <= self.end - self.start)
            })
        {
            return Ok(());
        }
        Err(refuse("a box that starts beside the rest of a cut one"))
    }

    pub(super) fn check_boundary(
        &self,
        frag: &Fragment,
        (parent, index): (NodeKey, u32),
        top: U,
        [start, stop]: [Option<Boundary>; 2],
        later: bool,
    ) -> Result<(), LayoutRefusal> {
        let style = self.ctx.tree.style(frag.node);
        let bottom = bottom(frag, top);
        let holds_break = stop == Some(Boundary::Inside(index as usize));
        if !later && self.overlapping_forced_flex_items(frag, style) {
            return Err(refuse("forced break between overlapping column flex items"));
        }
        if parent == self.ctx.node
            && !later
            && !holds_break
            && start != Some(Boundary::Inside(index as usize))
            && top > self.start
            && top >= self.end
            && bottom > top
        {
            return Err(refuse("leading margin beyond an unbroken column"));
        }
        if later
            && !self.stop_forced
            && self.stop == Some(top)
            && top > self.end
            && matches!(style.display, Display::Flex | Display::Grid)
            && self.ctx.tree.text(frag.node).is_empty()
            && frag
                .children
                .iter()
                .all(|c| monolithic(self.ctx.tree, self.ctx.arena.borrow(c.fragment).node))
            && self
                .stop_at
                .is_some_and(|b| b.owner == parent && b.ordinal == index)
        {
            return Err(refuse("flex or grid box after a discarded column margin"));
        }
        if self.stop_forced
            && holds_break
            && style.display == Display::Block
            && self.purpose == CutPurpose::Place(ColumnPlacement::NaturalSequential)
            && self.ctx.tree.parent(self.ctx.node).is_some_and(|n| {
                matches!(
                    self.ctx.tree.style(n).display,
                    Display::Flex | Display::Grid
                )
            })
        {
            return Err(refuse(
                "forced break within an intrinsically sized sequential column item",
            ));
        }
        if self.stop_forced && holds_break && style.display == Display::Flex {
            return Err(refuse(
                "forced break inside a fragmented flex item container",
            ));
        }
        if self.stop_forced
            && later
            && top < self.end
            && self.end < bottom
            && matches!(style.display, Display::Grid | Display::Flex)
            && !stacked(&self.ctx.arena, frag)
            && frag.children.iter().any(|p| {
                let item = self.ctx.arena.borrow(p.fragment);
                self.ctx.tree.style(item.node).column_style().breaks[0] == ColumnBreak::Force
                    && item.scroll.as_deref().is_some_and(|s| {
                        top + p.offset.y + s.overflow.y + s.overflow.height > self.end
                    })
            })
        {
            return Err(refuse(
                "forced scrolling flex or grid item across a column boundary",
            ));
        }
        Ok(())
    }

    // A scroll container can fit beside the preceding whole box
    // while the enclosing end padding moves to another column. The
    // break can belong before the scroll container instead.
    fn overlaps_scroll_container(&self, parent: &Fragment, mut top: U) -> bool {
        let ctx = self.ctx;
        let pair = |p: &Fragment| {
            let mut flow = (0..p.children.len())
                .rev()
                .filter_map(|i| p.children.get(i))
                .filter(|c| edges::in_flow(ctx, c.fragment))
                .copied();
            (flow.next(), flow.next())
        };
        let mut tail = pair(parent);
        for _ in 0..MAX_DEPTH {
            let (Some(last), before) = tail else { break };
            let child = ctx.arena.borrow(last.fragment);
            let style = ctx.tree.style(child.node);
            if monolithic(ctx.tree, child.node) {
                return style.is_scroll_container()
                    && before.is_some_and(|prev| {
                        let first = ctx.arena.borrow(prev.fragment);
                        monolithic(ctx.tree, first.node)
                            && top + prev.offset.y >= self.start
                            && bottom(&first, prev.offset.y) > last.offset.y
                    });
            }
            if !style.size[1].is_auto() || style.display != Display::Block {
                break;
            }
            tail = pair(&child);
            top = top + last.offset.y;
        }
        false
    }

    pub(super) fn check_column_end(
        &self,
        frag: &Fragment,
        style: &BoxStyle,
        (parent, index): (NodeKey, u32),
        top: U,
        cut: ChildCut,
    ) -> Result<(), LayoutRefusal> {
        if self.row.kind.balances()
            && !cut.whole
            && style.display == Display::Block
            && style.float == FloatSide::None
            && !positioned(style)
            && style.size[1].is_auto()
            && frag.padding.bottom + frag.border.bottom > Z
            && (!cut.continues
                || self.stop_at.is_some_and(|at| {
                    at.owner == frag.node && at.ordinal == u32::MAX && !at.forced
                }))
            && self.overlaps_scroll_container(frag, top)
        {
            return Err(refuse("a box that starts beside the rest of a cut one"));
        }
        // After the parent has spent its maximum, its border edge
        // can fit even when a child still needs another column.
        if !cut.whole
            && !cut.continues
            && style.float == FloatSide::None
            && !positioned(style)
            && self
                .open
                .iter()
                .any(|b| b.node == parent && b.remaining_max == Some(Z))
        {
            return Err(refuse(
                "in-flow overflow across an exhausted maximum height",
            ));
        }
        if cut.whole
            && parent == self.ctx.node
            && index == 0
            && self.first
            && top > self.start
            && (!frag.children.is_empty() || frag.lines.is_some())
        {
            return Err(refuse(
                "leading margin and populated monolithic box across a column end",
            ));
        }
        if !cut.continues
            && self.band.is_none_or(|b| b.node != frag.node)
            && !(top == self.start && edges::indivisible_contents(self.ctx, frag))
            && !cut.whole
            && style.display == Display::Block
            && frag.children.iter().enumerate().any(|(i, c)| {
                let child = self.ctx.arena.borrow(c.fragment);
                let y = top + c.offset.y;
                let moved = self.after.is_some_and(|at| {
                    if at.owner != frag.node || at.ordinal == u32::MAX {
                        return false;
                    }
                    if i != at.ordinal as usize {
                        return i < at.ordinal as usize;
                    }
                    // A whole child lifted into its preceding sibling
                    // can overflow at the start of a fresh column.
                    !at.forced
                        && y == self.start
                        && y > top
                        && i.checked_sub(1)
                            .and_then(|j| frag.children.get(j))
                            .is_some_and(|prev| {
                                bottom(&self.ctx.arena.borrow(prev.fragment), top + prev.offset.y)
                                    > y
                            })
                });
                !moved
                    && !positioned(self.ctx.tree.style(child.node))
                    && y < self.end
                    && y + child.size.height > self.end
                    && monolithic(self.ctx.tree, child.node)
            })
        {
            return Err(refuse(
                "uncut block containing an indivisible box across the column end",
            ));
        }
        self.refuse_crossing(frag, style, cut.continues)
    }

    // After a forced sibling break, the inner child resumes at the
    // break. The next top-level sibling follows the remaining height.
    // An out-of-flow tail has its own break and is placed separately.
    fn overlaps_sibling_after_break(&self, frag: &Fragment, top: U) -> bool {
        if self.row.last == Some(frag.node)
            || !self
                .after
                .is_some_and(|at| at.forced && at.owner == frag.node && at.ordinal != u32::MAX)
            || edges::has_out_of_flow_tail(self.ctx, frag.node, true)
        {
            return false;
        }
        top + self.used > self.start
            || edges::last_in_flow(self.ctx, frag).is_some_and(|c| {
                bottom(&self.ctx.arena.borrow(c.fragment), top + c.offset.y) > self.end
            })
    }

    // A break in an earlier child leaves the outermost block's
    // following sibling independent of that child's remaining height.
    fn sets_sibling_origin(&self, node: NodeKey, at: Break) -> bool {
        self.open.last().is_some_and(|outer| {
            self.row.last != Some(outer.node)
                && (outer.node == node || at.in_last_child(self.ctx, outer.node))
        })
    }

    pub(super) fn check_piece(
        &self,
        frag: &Fragment,
        parent: NodeKey,
        bounds: std::ops::Range<U>,
        cut: ChildCut,
    ) -> Result<(), LayoutRefusal> {
        let style = self.ctx.tree.style(frag.node);
        let direct = parent == self.ctx.node
            && crate::positioned_flow::can_place(style, self.ctx.tree.style(self.ctx.node));
        if parent == self.ctx.node
            && self.band.is_none()
            && definite_container(style)
            && cut.open.is_some_and(|b| b.end == BlockEnd::InFlow)
            && self.overlaps_sibling_after_break(frag, bounds.start)
        {
            return Err(refuse("overlapping siblings after a forced column break"));
        }
        // The sibling can start beside this piece. A forced break
        // taken entirely in overflow moves only the remaining children.
        if cut.continues
            && cut.open.is_some_and(|b| b.remaining_max == Some(Z))
            && self
                .stop_at
                .is_some_and(|at| at.forced_sibling() && self.sets_sibling_origin(frag.node, at))
        {
            return Err(refuse("overflow across a following column sibling"));
        }
        let placed = cut.open.is_some_and(|b| b.end == BlockEnd::Placed);
        let tail = parent == self.ctx.node
            && !placed
            && self
                .stop_at
                .is_some_and(|at| at.owner == frag.node && at.leaves_tail());
        let sequential = direct
            && !self.single_row
            && self.purpose == CutPurpose::Place(ColumnPlacement::DefiniteSequential)
            && style.display == Display::Block
            && style.size[1].is_auto();
        let first = tail
            && sequential
            && cut.open.is_none()
            && bounds.start >= self.start
            && bounds.end <= self.end;
        if tail {
            // The sibling may already have started beside the child
            // while only the float or static position waits for a break.
            if bounds.end <= self.start
                && self.row.last != Some(frag.node)
                && self.open.iter().any(|b| b.remaining_max == Some(Z))
            {
                return Err(refuse("overflow across a following column sibling"));
            }
            self.check_nested_overflow(frag, bounds.start, first)?;
        }
        if !(direct && self.single_row) {
            let static_tail =
                sequential && placed || first && self.static_continuation(frag, bounds.start);
            if frag.children.iter().any(|p| {
                let child = self.ctx.arena.borrow(p.fragment);
                positioned(self.ctx.tree.style(child.node))
                    && (p.offset.y < Z
                        || !static_tail && p.offset.y + child.size.height > frag.size.height)
            }) {
                return Err(refuse(
                    "positioned box outside its fragmented containing block",
                ));
            }
        }
        if cut.continues
            && style.display == Display::Block
            && self.early_inline_overflow(frag, bounds.start)
        {
            return Err(refuse("zero-height inline overflow in a divided block"));
        }
        if style.column_style().clone_decorations && (cut.continues || cut.open.is_some()) {
            return Err(refuse("a cloned box decoration across a column boundary"));
        }
        if cut.continues && !self.stop_forced {
            self.check_unforced_cut(frag, style, parent, bounds)?;
        }
        Ok(())
    }

    /// A resumed piece can have a different end from its unbroken box.
    /// Check both sides of its padding and any whole child that still
    /// needs to move, even when a maximum keeps the border edge inside.
    pub(super) fn check_resumed_end(
        &self,
        frag: &Fragment,
        children: &[PlacedChild],
        piece: std::ops::Range<U>,
        unbroken_end: U,
        maximum: Option<U>,
    ) -> Result<(), LayoutRefusal> {
        let content_end = piece.end - frag.padding.bottom - frag.border.bottom;
        let split = piece.start < content_end
            && content_end < piece.end
            && self.end < piece.end
            && (content_end <= self.end || edges::starts_with_whole(self.ctx, frag));
        if split
            || children.iter().any(|c| {
                let child = self.ctx.arena.borrow(c.fragment);
                let y = piece.start + c.offset.y;
                let end = bottom(&child, y);
                if end <= self.end || !edges::in_flow(self.ctx, c.fragment) {
                    return false;
                }
                if monolithic(self.ctx.tree, child.node) {
                    return y > self.start.max(piece.start)
                        || end < piece.end && content_end < piece.end;
                }
                // A leaf's content can divide even at the column start.
                // An end decoration alone can overflow whole.
                child.children.is_empty()
                    && child.lines.is_none()
                    && end - child.padding.bottom - child.border.bottom > self.end
            })
        {
            return Err(refuse("uncut overflow inside a resumed column block"));
        }
        // A negative margin can leave the unbroken end in the preceding
        // column. A partial decoration then needs its own sibling origin.
        let height = piece.end - piece.start;
        if unbroken_end <= self.start
            && height > Z
            && height < frag.padding.bottom + frag.border.bottom
            && maximum == Some(height)
            && self
                .after
                .is_some_and(|at| !at.forced && self.sets_sibling_origin(frag.node, at))
        {
            return Err(refuse("overflow across a following column sibling"));
        }
        // A sibling in the same enclosing piece needs its own origin
        // when the nested block spends its maximum and ends later
        // than its unbroken offset suggests.
        if unbroken_end < piece.end
            && maximum == Some(piece.end - piece.start)
            && self.stop_at.is_none_or(|cut| cut.owner == self.ctx.node)
            && self.after.is_some_and(|at| {
                at.moved_child(self.ctx, frag).is_some()
                    && self.open.last().is_some_and(|outer| {
                        outer.node != frag.node && !at.in_last_child(self.ctx, outer.node)
                    })
            })
        {
            return Err(refuse("overflow across a following column sibling"));
        }
        // Earlier pieces can spend more of a maximum than their
        // unbroken offsets suggest.
        // At a full column the next top-level sibling already has
        // its own break, independent of the unbroken offset.
        let separate = piece.end == self.end
            && self
                .stop_at
                .is_some_and(|cut| cut.owner == self.ctx.node && !cut.forced);
        if !separate
            && maximum.is_some_and(|left| {
                unbroken_end - self.start > left || left == Z && unbroken_end < self.start
            })
            && self.after.is_some_and(|at| {
                !at.leaves_tail()
                    && edges::final_empty(self.ctx, frag, at).is_none()
                    && self.sets_sibling_origin(frag.node, at)
            })
        {
            return Err(refuse("overflow across a following column sibling"));
        }
        Ok(())
    }

    // A direct float can resume independently of the static position.
    fn static_continuation(&self, frag: &Fragment, start: U) -> bool {
        frag.children.iter().all(|p| {
            let child = self.ctx.arena.borrow(p.fragment);
            let style = self.ctx.tree.style(child.node);
            positioned(style)
                || style.float == FloatSide::None
                    && start + p.offset.y + child.overflow_for_parent(style).y >= self.start
        })
    }

    // Visible overflow such as a nested float can need another piece
    // even in a single row.
    fn check_nested_overflow(
        &self,
        frag: &Fragment,
        start: U,
        first: bool,
    ) -> Result<(), LayoutRefusal> {
        for p in frag.children.iter() {
            let child = self.ctx.arena.borrow(p.fragment);
            let style = self.ctx.tree.style(child.node);
            if positioned(style) || style.float != FloatSide::None {
                continue;
            }
            let visible = child.overflow_for_parent(style);
            let origin = start + p.offset.y;
            let top = origin + visible.y;
            // A child whose border box fits here can bypass recursive
            // placement even when its parent resumed in this column.
            let here = origin >= self.start && bottom(&child, origin) <= self.end;
            if top + visible.height > self.end
                && (first || here)
                && !self.whole_overflow(&child, origin, 0)
            {
                return Err(refuse(
                    "nested overflow before a static position in another column",
                ));
            }
        }
        Ok(())
    }

    pub(super) fn check_whole_float(
        &self,
        parent: &Fragment,
        child: &Fragment,
        style: &BoxStyle,
        y: U,
    ) -> Result<(), LayoutRefusal> {
        let margin = sides(
            style.margin,
            Some(margins::content_width(parent)),
            self.ctx.tree.calc_table(),
        )
        .map_err(|_| refuse("margin across a break"))?;
        // A whole float can overflow if its margin box starts the
        // column. Farther down, Chromium reserves a positive top
        // margin beyond the bottom margin edge when testing fit.
        let end = bottom(child, y) + margin.bottom + margin.top.max(Z);
        if y - margin.top > self.start && end > self.end {
            return Err(refuse("nested float across a column end"));
        }
        Ok(())
    }

    // An uncut block bypasses child placement. A float or a child
    // overflowing a maximum can still need a separate continuation.
    pub(super) fn check_uncut_flow(
        &self,
        frag: &Fragment,
        top: U,
        depth: u32,
        enclosing_edge_overflows: bool,
    ) -> Result<(), LayoutRefusal> {
        // Visible overflow omits the margins that can move a whole float.
        let parent = self.ctx.tree.style(frag.node);
        let end = bottom(frag, top);
        let fits = end <= self.end;
        if frag.children.is_empty() || parent.overflow[1] != Overflow::Visible && fits {
            return Ok(());
        }
        if depth >= MAX_DEPTH {
            return Err(refuse("boxes nested deeper than a cut visits"));
        }
        let edge = frag.padding.bottom + frag.border.bottom;
        let edge_overflows = enclosing_edge_overflows
            || !fits
                && self.row.kind.balances()
                && parent.size[1].is_auto()
                && edge > Z
                && top >= self.start;
        let mut previous_reaches_column = false;
        for p in frag.children.iter() {
            let child = self.ctx.arena.borrow(p.fragment);
            let style = self.ctx.tree.style(child.node);
            if positioned(style) {
                continue;
            }
            let y = top + p.offset.y;
            // A lifted sibling can hide the break needed to fit an
            // enclosing block's end edge. A float has its own flow.
            let in_flow = style.float == FloatSide::None;
            if edge_overflows && in_flow {
                if previous_reaches_column && y < self.start {
                    return Err(refuse("a box that starts beside the rest of a cut one"));
                }
                previous_reaches_column = bottom(&child, y) > self.start;
            }
            let whole = monolithic(self.ctx.tree, child.node);
            // A single oversized edge can overflow from the column
            // start. After the child it can need a column of its own.
            if !fits
                && top == self.start
                && parent.size[1].is_auto()
                && edge > Z
                && end - edge > top
                && edges::starts_with_whole(self.ctx, frag)
                && (edge > self.end - self.start
                    || end - edge <= self.end
                        && margins::lifted_end(self.ctx, frag, &child, bottom(&child, y))? < end)
            {
                return Err(refuse("uncut end decoration around a whole child"));
            }
            let crosses = parent.size[1].is_auto() && in_flow && bottom(&child, y) > self.end;
            let below_start = y > top.max(self.start);
            if crosses && !parent.max_size[1].is_auto() && (if whole { below_start } else { fits })
            {
                return Err(refuse("in-flow overflow across an uncut maximum height"));
            }
            if !in_flow && whole {
                self.check_whole_float(frag, &child, style, y)?;
            } else if !in_flow && bottom(&child, y) > self.end {
                return Err(refuse("nested float across a column end"));
            }
            if !whole {
                self.check_uncut_flow(&child, y, depth + 1, edge_overflows && in_flow)?;
            }
            // A negative margin can hide a child's break. A whole box
            // can overflow from the start through its enclosing blocks.
            if crosses
                && fits
                && y < self.end
                && (below_start || !whole && !edges::starts_with_whole(self.ctx, &child))
            {
                return Err(refuse("in-flow overflow across an uncut column end"));
            }
        }
        Ok(())
    }

    // A whole box at the column start may extend below the column.
    // A divisible float with the same bounds would need another piece.
    fn whole_overflow(&self, frag: &Fragment, top: U, depth: u32) -> bool {
        if monolithic(self.ctx.tree, frag.node) {
            return top == self.start;
        }
        if depth >= MAX_DEPTH || bottom(frag, top) > self.end || frag.lines.is_some() {
            return false;
        }
        frag.children.iter().all(|p| {
            let child = self.ctx.arena.borrow(p.fragment);
            let y = top + p.offset.y;
            let visible = child.overflow_for_parent(self.ctx.tree.style(child.node));
            y + visible.y + visible.height <= self.end || self.whole_overflow(&child, y, depth + 1)
        })
    }

    fn check_unforced_cut(
        &self,
        frag: &Fragment,
        style: &BoxStyle,
        parent: NodeKey,
        bounds: std::ops::Range<U>,
    ) -> Result<(), LayoutRefusal> {
        if style.display == Display::Flex
            && !self.ctx.tree.text(frag.node).is_empty()
            && !self.empty_flex_tail(frag, parent)
            && !self.shares_line_cut(frag, style)
        {
            return Err(refuse("anonymous flex paragraph across a column break"));
        }
        if !positioned(style)
            && style.size[1].is_percentage_in(self.ctx.tree.calc_table())
            && !self.supported_percentage(frag, parent)
        {
            return Err(refuse("percentage block size across a column break"));
        }
        let Some(at) = self
            .stop_at
            .filter(|at| at.owner == frag.node && frag.lines.is_some())
        else {
            return Ok(());
        };
        let normal = self.ctx.tree.text_style(frag.node).white_space == WhiteSpace::Normal;
        if at.ordinal == 0 {
            if self.stop == Some(bounds.start) && bounds.start > self.start && normal
                || self.stop.is_some_and(|stop| stop >= self.end)
                || style.size[1] != LengthValue::Auto
            {
                return Err(refuse("column break before the first paragraph line"));
            }
        } else if at.ordinal != u32::MAX && normal {
            if style.size[1] != LengthValue::Auto {
                return Err(refuse(
                    "line break within a paragraph of independent block size",
                ));
            }
            if bounds.end <= self.end {
                return Err(refuse(
                    "interior line break in a paragraph that fits the column",
                ));
            }
        }
        Ok(())
    }

    fn supported_percentage(&self, frag: &Fragment, parent: NodeKey) -> bool {
        if parent != self.ctx.node {
            return false;
        }
        let container = self.ctx.tree.style(parent);
        if matches!(container.size[1], LengthValue::Px(_)) {
            return true;
        }
        if frag.lines.is_some() || !frag.out_of_flow.is_empty() {
            return false;
        }
        if self.ctx.arena.space(frag.key.0).percent_basis[1].is_some() {
            return frag.children.is_empty();
        }
        container.size[1] == LengthValue::Auto
            && self.ctx.tree.style(frag.node).display == Display::Block
            && !frag.children.is_empty()
            && frag.children.iter().all(|placed| {
                let child = self.ctx.arena.get(placed.fragment);
                let style = self.ctx.tree.style(child.node);
                style.display == Display::Block
                    && !positioned(style)
                    && style.float == FloatSide::None
                    && matches!(style.size[1], LengthValue::Px(_))
                    && child.lines.is_none()
                    && child.children.is_empty()
                    && child.out_of_flow.is_empty()
            })
    }

    pub(super) fn displaced_positioned_overflow(&self, frag: &Fragment) -> bool {
        let tree = self.ctx.tree;
        let style = tree.style(frag.node);
        self.start > Z
            && style.position == Position::Relative
            && style.display == Display::Flex
            && !style.is_scroll_container()
            && tree.style(self.ctx.node).is_scroll_container()
            && frag.children.iter().any(|p| {
                let child = self.ctx.arena.get(p.fragment);
                positioned(tree.style(child.node))
                    && !child.children.is_empty()
                    && p.offset.x + child.size.width > frag.size.width
            })
    }

    /// A block-end opportunity is past the last line or child. The
    /// single-item flex box has no parallel row to divide independently.
    fn empty_flex_tail(&self, frag: &Fragment, parent: NodeKey) -> bool {
        self.purpose == CutPurpose::Place(ColumnPlacement::DefiniteSequential)
            && parent == self.ctx.node
            && frag.children.len() == 1
            && self.stop_at.is_some_and(|at| {
                at.ordinal == u32::MAX
                    && (at.owner == frag.node.anonymous_text() || at.owner == frag.node)
            })
    }

    fn shares_line_cut(&self, frag: &Fragment, style: &BoxStyle) -> bool {
        if style.flex_direction != FlexDirection::Column
            || style.size[1] != LengthValue::Auto
            || !self.stop_perfect
            || self.stop != Some(self.end)
            || frag.children.len() != 1
        {
            return false;
        }
        let placed = frag.children.get(0).unwrap();
        let paragraph = self.ctx.arena.get(placed.fragment);
        placed.offset.y == Z
            && paragraph.node == frag.node.anonymous_text()
            && paragraph.size.height == frag.size.height
            && paragraph.lines.is_some()
            && self.stop_at.is_some_and(|at| {
                at.owner == paragraph.node && at.ordinal > 0 && at.ordinal != u32::MAX
            })
    }

    pub(super) fn overlapping_forced_flex_items(&self, frag: &Fragment, style: &BoxStyle) -> bool {
        style.display == Display::Flex
            && style.flex_direction.is_column()
            && !monolithic(self.ctx.tree, frag.node)
            && !stacked(&self.ctx.arena, frag)
            && frag
                .children
                .iter()
                .zip(frag.children.iter().skip(1))
                .any(|(previous, next)| {
                    edge_break(self.ctx, previous.fragment, 1) == ColumnBreak::Force
                        || edge_break(self.ctx, next.fragment, 0) == ColumnBreak::Force
                })
    }

    fn early_inline_overflow(&self, frag: &Fragment, top: U) -> bool {
        let Some(stop) = self.stop else { return false };
        let inline_end = (frag.overflow.x + frag.overflow.width).max(frag.size.width);
        frag.children.iter().any(|c| {
            let child = self.ctx.arena.get(c.fragment);
            let style = self.ctx.tree.style(child.node);
            let visible = child.overflow_for_parent(style);
            !positioned(style)
                && child.size.height == Z
                && visible.height == Z
                && top + c.offset.y >= self.start
                && top + c.offset.y <= stop
                && c.offset.x + visible.x + visible.width > inline_end
        })
    }

    /// Refuses, by name, a box placed across the column end whose division
    /// the cutter does not implement: a float, a nested multi-column
    /// container, or a flex or grid container whose items stand side by
    /// side (each a flow of its own that would resume independently). A
    /// grid row of empty items, divided at the column end, is implemented.
    pub(super) fn refuse_crossing(
        &self,
        frag: &Fragment,
        style: &BoxStyle,
        continues: bool,
    ) -> Result<(), LayoutRefusal> {
        if style.float != FloatSide::None {
            return Err(refuse("a float across a column boundary"));
        }
        if inner_flow(self.ctx.tree, frag.node) && !style.is_scroll_container() {
            return Err(refuse(
                "a nested multi-column container across a column boundary",
            ));
        }
        let parallel = matches!(style.display, Display::Flex | Display::Grid)
            && !stacked(&self.ctx.arena, frag);
        if continues
            && parallel
            && !self.stop_forced
            && style.display == Display::Flex
            && style.flex_direction.is_column()
        {
            return Err(refuse(
                "automatic cut through overlapping column flex items",
            ));
        }
        let simple_flex_slice = || {
            frag.children.iter().all(|c| {
                let item = self.ctx.arena.get(c.fragment);
                let style = self.ctx.tree.style(item.node);
                (positioned(style)
                    && style.inset[0] != LengthValue::Auto
                    && style.inset[3] != LengthValue::Auto)
                    || (item.children.is_empty()
                        && item.lines.is_none()
                        && !monolithic(self.ctx.tree, item.node))
            })
        };
        let direct_sequence = || parallel_row(self.ctx.tree, self.ctx.node) == Some(frag.node);
        if parallel
            && continues
            && self.first
            && style.display == Display::Flex
            && matches!(
                self.purpose,
                CutPurpose::Place(ColumnPlacement::BalancedTracks { .. })
            )
            // The row itself sets a floor on the balanced height.
            // At equality its leading margin still forces a split.
            && frag.size.height >= self.end - self.start
            && self
                .stop_at
                .is_some_and(|cut| cut.owner == frag.node && cut.ordinal == u32::MAX)
            && resolve_length(
                style.margin[0],
                self.ctx.arena.space(frag.key.0).percent_basis[0],
                self.ctx.tree.calc_table(),
            )
            .ok()
            .flatten()
            .is_some_and(|m| m > Z)
            && simple_flex_slice()
            && direct_sequence()
        {
            return Err(refuse(
                "balanced parallel row divided after its leading margin",
            ));
        }
        if parallel
            && (!continues
                || style.display == Display::Flex && !(simple_flex_slice() && direct_sequence()))
        {
            return Err(refuse(
                "side-by-side flex or grid items across a column boundary",
            ));
        }
        Ok(())
    }
}

struct SiblingOverlap<'a> {
    parent: &'a Fragment,
    preceding: &'a Fragment,
    following: &'a Fragment,
    edge: U,
    start: U,
    whole: bool,
    capped: bool,
    lifted_by_end: bool,
}

impl Cutter<'_, '_> {
    /// A negative margin can lift a sibling across the first cut. The
    /// space used by the decorated piece and the next child's starting
    /// position can then differ (CSS Fragmentation 3 §5.2).
    pub(super) fn check_lifted_sibling(
        &self,
        parent: &Fragment,
        previous: Previous,
        next: &Sibling,
        forced: bool,
    ) -> Result<(), LayoutRefusal> {
        let Some((share, maximum)) = self.balance_limits else {
            return Ok(());
        };
        let ctx = self.ctx;
        let edge = parent.padding.bottom + parent.border.bottom + next.outer.decoration;
        if next.top >= previous.fit || edge == Z || parent.node == ctx.node {
            return Ok(());
        }
        let preceding = ctx.arena.borrow(previous.id);
        let end = bottom(&preceding, previous.top);
        let style = ctx.tree.style(preceding.node);
        if next.top >= end || style.float != FloatSide::None {
            return Ok(());
        }

        let following = ctx.arena.borrow(next.fragment);
        let whole = monolithic(ctx.tree, following.node);
        let child_style = ctx.tree.style(following.node);
        // A descendant can supply its own break. An avoided box or an
        // independent layout can also keep both siblings in one column.
        // Check the actual break in Pieces::check_lifted_start.
        if !forced
            && (style.column_style().avoid_inside
                || !following.children.is_empty()
                || whole && child_style.size_containment().is_none())
        {
            return Ok(());
        }

        // An outer limit can carry a whole child through a nested
        // break. A divided child still needs its own block's limit.
        let capped = automatic_max(ctx, parent)?.is_some() || whole && next.outer.capped;

        // The gap includes margins that collapsed through descendants.
        // Only the following start margin survives a forced break.
        let start = following_margin(ctx, parent, next.fragment)?.full;
        let overlap = SiblingOverlap {
            parent,
            preceding: &preceding,
            following: &following,
            edge,
            start,
            whole,
            capped,
            lifted_by_end: next.top < end + start.min(Z),
        };
        let unresolved = if forced {
            self.unresolved_forced_overlap(previous, next, &overlap, share)?
        } else {
            self.unresolved_soft_overlap(previous, next, &overlap, share, maximum)
        };
        if unresolved {
            return Err(refuse("a box that starts beside the rest of a cut one"));
        }
        Ok(())
    }

    fn unresolved_forced_overlap(
        &self,
        previous: Previous,
        next: &Sibling,
        pair: &SiblingOverlap<'_>,
        share: U,
    ) -> Result<bool, LayoutRefusal> {
        let ctx = self.ctx;
        let height = pair.following.size.height;
        let start = pair.start;
        // A margin that collapses through to an enclosing edge belongs
        // to the last piece. A cut above this run or under a maximum
        // needs the first piece's own extent to place that margin.
        if pair.lifted_by_end
            && next.outer.shared_margin
            && (next.top - start < self.run_start || next.outer.capped)
        {
            return Ok(true);
        }
        // A whole child keeps its trailing margin with its box.
        // A split can leave the margin in a separate piece.
        let clamped = next.outer.clamped
            || margins::collapsed_end_margin(ctx, pair.parent, next.fragment)?
                .is_some_and(|margin| margin == Z || !pair.whole);
        // An earlier block can spend the first column before the
        // positive margin reaches the break.
        let retained = start > Z
            && self.segment.len() == 1
            && (pair.whole || bottom(pair.following, next.top) > self.run_start);
        // A flush start needs no offset correction when each
        // piece already fits its share, including the end edge.
        let fits = start == Z
            && previous.top >= self.run_start
            && previous.fit <= self.run_start + share
            && height + pair.edge <= share;
        let can_resume = next.last_in_flow
            && self.row.last == Some(pair.parent.node)
            && height > Z
            && (pair.capped || retained || fits);
        // Only a nonempty piece reaching into this run spends space
        // before the break. A taller end edge can hide that cost if
        // the next box starts flush or ends inside the edge.
        let hidden = start < Z && start + height <= pair.edge;
        let behind_edge = !pair.capped
            && previous.fit > self.run_start
            && pair.preceding.size.height > Z
            && pair.edge > pair.preceding.size.height
            && (start == Z || hidden);
        // A retained margin can consume the trial column. An
        // earlier negative margin can also lift the leaf above
        // this run. Either split needs a separate resume position.
        let divided = !pair.capped
            && start > Z
            && (next.top < self.run_start || start >= share)
            && start + height > share.max(pair.edge)
            && leading::divisible(ctx, pair.following);
        Ok(pair.lifted_by_end && (clamped && !can_resume || behind_edge || divided))
    }

    fn unresolved_soft_overlap(
        &self,
        previous: Previous,
        next: &Sibling,
        pair: &SiblingOverlap<'_>,
        share: U,
        maximum: U,
    ) -> bool {
        let ctx = self.ctx;
        let edge = pair.edge;
        // Only a final size-contained child has a break that can
        // carry the remaining maximum. Before a later block the
        // preceding leaf must be able to split at the child's start.
        if pair.whole
            && pair.capped
            && ends_block(ctx, pair.parent, next.index)
            && (self.row.last == Some(pair.parent.node)
                || next.top > self.run_start && leading::divisible(ctx, pair.preceding))
        {
            return false;
        }

        let trial = share.max(crate::PIXEL);
        let cut = self.run_start + trial;
        let raised = self.run_start + self.tallest.min(maximum);
        let after = bottom(pair.following, next.top);
        if self.after_forced {
            // An earlier run can already guarantee enough height for
            // this entire block. A whole child lifted clear of the run
            // can leave just the end decoration to place.
            let fits = bottom(pair.parent, next.parent_top) + next.outer.decoration <= raised;
            let just_edge =
                pair.whole && after <= self.run_start && pair.parent.size.height == edge;
            if previous.fit.max(after) <= raised && (fits || just_edge) {
                return false;
            }
        } else if previous.fit <= cut {
            return false;
        }

        let height = pair.following.size.height;
        let avoid = ctx
            .tree
            .style(pair.following.node)
            .column_style()
            .avoid_inside;
        let floor = if pair.whole || avoid {
            edge.max(height)
        } else {
            edge
        };
        if floor < trial || previous.fit <= self.run_start {
            return false;
        }
        let can_share = if avoid {
            // A later sibling separates the overlap from the end
            // decoration, so the two pieces can fit independently.
            let spans_start = next.top <= self.run_start && after > self.run_start;
            after > self.run_start && height >= pair.parent.size.height.max(next.outer.height)
                || spans_start
                    && height >= edge.max(previous.fit - self.run_start)
                    && !next.last_in_flow
        } else if pair.whole {
            false
        } else {
            // When the edge fills a column, the first leaf can
            // finish in the second column beside the next leaf.
            let second = cut + trial;
            let shares_second =
                edge == trial && next.top > cut && previous.fit <= second && after > second;
            // In the first run a positive start margin can leave
            // room to split the leaf. A later run can use height
            // reserved before its forced break. In both cases the
            // leaf must continue beyond the raised cut.
            let shares_first = (pair.start > Z || self.after_forced)
                && (self.run_start..cut).contains(&next.top)
                && previous.fit >= self.run_start + floor
                && after > previous.fit.max(raised);
            shares_first || shares_second
        };
        // Two whole boxes can stay together above the cut. A
        // divisible box can still move and lose its start margin.
        let above =
            pair.whole && after <= self.run_start && monolithic(ctx.tree, pair.preceding.node);
        !can_share && (pair.lifted_by_end || pair.start < Z && !above)
    }

    /// When the end decoration fills the initial share, a leaf can
    /// continue beside the whole child that overlaps it. If both fit
    /// under a maximum no taller than the decoration, neither needs
    /// to divide at that height.
    fn check_overlapping_end(
        &self,
        parent: &Fragment,
        top: U,
        previous: Option<Previous>,
        child: std::ops::Range<U>,
    ) -> Result<(), LayoutRefusal> {
        let (Some((share, available)), Some(Previous { id, fit, .. })) =
            (self.balance_limits, previous)
        else {
            return Ok(());
        };
        let edge = parent.padding.bottom + parent.border.bottom;
        if self.row.last != Some(parent.node)
            || share <= Z
            || edge < share
            || fit <= child.start.max(self.start + share)
            || !leading::divisible(self.ctx, &self.ctx.arena.borrow(id))
        {
            return Ok(());
        }
        if let Some(maximum) = automatic_max(self.ctx, parent)? {
            let limit = maximum - edge;
            if top != self.start
                || edge > available
                || limit > edge
                || fit.max(child.end) > top + limit
            {
                return Err(refuse("overlap across the first share of a padded block"));
            }
        }
        Ok(())
    }

    /// Returns whether the child lays out parallel flows.
    pub(super) fn check_child(
        &mut self,
        parent: &Fragment,
        child: &Fragment,
        previous: Option<Previous>,
        next: &Sibling,
        avoid: bool,
    ) -> Result<bool, LayoutRefusal> {
        let ctx = self.ctx;
        let style = ctx.tree.style(child.node);
        if style.float == FloatSide::None && style.size_containment().is_some() {
            let range = next.top..bottom(child, next.top);
            if next.index == 0 {
                self.first_whole_after_break(parent, next.parent_top, range.clone(), avoid);
            }
            if ends_block(ctx, parent, next.index) {
                self.check_overlapping_end(parent, next.parent_top, previous, range.clone())?;
                self.before_whole_child(
                    parent,
                    next.parent_top,
                    previous,
                    next.index,
                    range,
                    next.limit,
                );
            }
        }
        let parallel = style.display != Display::Block && !stacked(&ctx.arena, child);
        self.check_fragmentation(parent, child, next.top, parallel, avoid)?;
        if !self.done && style.establishes_columns() {
            self.check_nested_column(parent, child, next.top, previous)?;
        }
        Ok(parallel)
    }

    fn check_fragmentation(
        &mut self,
        frag: &Fragment,
        child: &Fragment,
        child_top: U,
        parallel: bool,
        avoid: bool,
    ) -> Result<(), LayoutRefusal> {
        let ctx = self.ctx;
        let style = ctx.tree.style(child.node);
        let child_bottom = bottom(child, child_top);
        if style.leaf_sizing == LeafSizing::Button && !style.is_scroll_container() {
            for p in child.children.iter() {
                let node = ctx.arena.borrow(p.fragment).node;
                let item = ctx.tree.style(node);
                // An independent subtree moves with the control. A percentage
                // still needs the containing fragment that supplied its basis.
                if positioned(item) && item.size.iter().any(|size| size.is_percentage()) {
                    self.check(node, child)?;
                }
            }
        }

        if parallel
            && child.children.iter().any(|p| {
                let item = ctx.arena.borrow(p.fragment);
                let s = ctx.tree.style(item.node);
                if !positioned(s) {
                    return false;
                }
                let contained = frag.node == ctx.node
                    && style.position == Position::Relative
                    && !style.is_scroll_container()
                    && item.children.is_empty()
                    && item.lines.is_none()
                    && s.position == Position::Absolute
                    && matches!(s.inset[0], LengthValue::Px(_))
                    && matches!(s.inset[3], LengthValue::Px(_))
                    && matches!(s.size[0], LengthValue::Px(_))
                    && p.offset.y >= Z
                    && (p.offset.y + item.size.height <= child.size.height
                        || crate::positioned_flow::can_place(style, ctx.tree.style(ctx.node)));
                (ctx.tree.parent(item.node) != Some(child.node)
                    && s.inset[0] == LengthValue::Auto
                    && s.inset[2] == LengthValue::Auto)
                    || s.establishes_columns()
                    || (s.size.iter().any(|v| v.is_percentage()) && !contained)
            })
        {
            return Err(refuse("positioned contents of parallel column flows"));
        }
        let item_container = matches!(style.display, Display::Flex | Display::Grid);
        if parallel
            && item_container
            && !monolithic(ctx.tree, child.node)
            && child_bottom > self.start
        {
            if parallel_items(ctx, child, style) {
                check_parallel_edges(ctx, child, child, Z, self.depth, [true; 2])?;
            }
            self.slice_parallel(child, child_top, avoid);
        }

        Ok(())
    }

    fn check_nested_column(
        &mut self,
        frag: &Fragment,
        child: &Fragment,
        child_top: U,
        previous: Option<Previous>,
    ) -> Result<(), LayoutRefusal> {
        let ctx = self.ctx;
        let style = ctx.tree.style(child.node);
        let direct = frag.node == ctx.node;
        let inner = inner_flow(ctx.tree, child.node);
        // Track widths and inline-relative margins resolve in the
        // unbroken offer. Empty blocks and monolithic scrollers
        // have no inner break to renegotiate with the outer row.
        if !inner {
            self.tallest = self.tallest.max(
                child.padding.top + child.border.top + child.padding.bottom + child.border.bottom,
            );
        }
        let outer = ctx.tree.style(ctx.node);
        let automatic_row = outer.size[1] == LengthValue::Auto;
        let sequential = |s: &BoxStyle| {
            s.column_style().fill == ColumnFill::Auto
                && s.size[1] == LengthValue::Auto
                && s.column_style().count.is_some_and(|n| n.get() == 1)
        };
        if direct
            && sequential(outer)
            && sequential(style)
            && !style.is_scroll_container()
            && child
                .children
                .iter()
                .any(|c| ctx.arena.get(c.fragment).index > 0)
        {
            return Err(refuse(
                "independent forced continuation of a nested sequential column",
            ));
        }
        let intrinsic_item = ctx.tree.parent(ctx.node).is_some_and(|parent| {
            matches!(
                ctx.tree.style(parent).display,
                Display::Flex | Display::Grid
            )
        });
        let depends_on_track = style.size[1] == LengthValue::Auto
            || style.size[0].is_percentage()
            || style.margin.iter().any(|s| s.is_percentage());
        if automatic_row
            && outer.column_style().fill == ColumnFill::Balance
            && direct
            && displaced_empty_scroller(ctx, frag, previous, child, child_top)
        {
            return Err(refuse(
                "empty nested column after a displaced empty scroller",
            ));
        }
        if depends_on_track
            && (outer.is_scroll_container()
                || intrinsic_item
                || (inner
                    && style.is_scroll_container()
                    && child.children.iter().any(|p| {
                        let f = ctx.arena.get(p.fragment);
                        f.lines.is_some()
                            || !f.children.is_empty()
                            || !ctx.tree.text(f.node).is_empty()
                    })))
        {
            self.nested = true;
        }
        let independent = automatic_row
            && (!inner || style.is_scroll_container())
            && style.size[1] == LengthValue::Auto;
        let definite = matches!(style.size[1], LengthValue::Px(_))
            || (!inner && style.size[1] == LengthValue::Auto);
        self.nested |= !direct
            || (!independent
                && (!definite
                    || style.size[0].is_percentage()
                    || style.margin.iter().any(|v| v.is_percentage())))
            || (inner
                && ctx
                    .tree
                    .children(child.node)
                    .iter()
                    .any(|&n| positioned(ctx.tree.style(n))))
            || (inner
                && !style.is_scroll_container()
                && (!style.column_style().avoid_inside
                    || style.column_style().breaks.contains(&ColumnBreak::Force)));
        Ok(())
    }
}

pub(super) fn parallel_items(ctx: &StepContext<'_>, row: &Fragment, style: &BoxStyle) -> bool {
    (style.display == Display::Grid
        || style.flex_wrap != FlexWrap::Nowrap
        || !style.flex_direction.is_column())
        && row
            .children
            .iter()
            .filter(|c| {
                let item = ctx.tree.style(ctx.arena.get(c.fragment).node);
                !positioned(item) && item.float == FloatSide::None
            })
            .nth(1)
            .is_some()
}

/// Each parallel item can carry an edge at the start or end of its row.
/// An edge strictly inside the row needs a continuation for that item.
pub(super) fn check_parallel_edges(
    ctx: &StepContext<'_>,
    row: &Fragment,
    parent: &Fragment,
    offset: U,
    depth: u32,
    outer: [bool; 2],
) -> Result<(), LayoutRefusal> {
    let in_flow = |placed: &&PlacedChild| {
        let child = ctx.arena.get(placed.fragment);
        let style = ctx.tree.style(child.node);
        !positioned(style) && style.float == FloatSide::None
    };
    let mut children = parent.children.iter().filter(in_flow).peekable();
    let mut first = true;
    while let Some(placed) = children.next() {
        let child = ctx.arena.get(placed.fragment);
        let style = ctx.tree.style(child.node);

        let top = offset + placed.offset.y;
        let edges = [top, top + child.size.height];
        let row_style = ctx.tree.style(row.node);
        let shared_edge = parent.node == row.node
            && row_style.display == Display::Flex
            && row_style.flex_wrap == FlexWrap::Nowrap;
        let boundary = if shared_edge {
            [true; 2]
        } else {
            [outer[0] && first, outer[1] && children.peek().is_none()]
        };
        first = false;
        if edges
            .into_iter()
            .zip(style.column_style().breaks)
            .zip(boundary)
            .any(|((at, rule), shared)| {
                !shared && rule == ColumnBreak::Force && at > Z && at < row.size.height
            })
        {
            return Err(refuse("forced break inside side-by-side column items"));
        }
        if !child.children.is_empty()
            && !style.establishes_columns()
            && !(parent.node == row.node && monolithic(ctx.tree, child.node))
        {
            if depth >= MAX_DEPTH {
                return Err(refuse("boxes nested deeper than a cut visits"));
            }
            check_parallel_edges(ctx, row, &child, top, depth + 1, boundary)?;
        }
    }
    Ok(())
}

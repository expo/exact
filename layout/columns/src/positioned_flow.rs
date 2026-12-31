//! Place positioned descendants from their containing block's first
//! column and the physical height of each track.
use super::*;

pub(super) fn can_place(style: &BoxStyle, outer: &BoxStyle) -> bool {
    style.position == Position::Relative
        && style.size_containment().is_none()
        && (style.display == Display::Block
            || matches!(style.display, Display::Flex | Display::Grid)
                && !outer.is_scroll_container()
                && outer.column_style().fill == ColumnFill::Auto
                && matches!(outer.size[1], LengthValue::Px(_)))
        && !style.is_scroll_container()
        && !style.establishes_columns()
        && style.float == FloatSide::None
}

/// A direct block at the same block-start as its positioned parent has
/// the parent's cut ordinals until its own border box ends.
pub(super) fn aligned_leaf(ctx: &StepContext<'_>, parent: &Fragment) -> Option<PlacedChild> {
    let child = *parent.children.get(0)?;
    let f = ctx.arena.get(child.fragment);
    let plain = |f: &Fragment| {
        let s = ctx.tree.style(f.node);
        s.display == Display::Block
            && !s.establishes_columns()
            && !s.is_scroll_container()
            && !s.column_style().avoid_inside
            && !s.column_style().clone_decorations
            && s.column_style().breaks == [ColumnBreak::Auto; 2]
            && f.lines.is_none()
            && f.padding == LayoutSides::default()
            && f.border == LayoutSides::default()
    };
    (parent.children.len() == 1
        && child.offset.y == ZERO
        && f.size.height <= parent.size.height
        && plain(parent)
        && plain(&f)
        && f.children.is_empty()
        && !cut::monolithic(ctx.tree, f.node)
        && ctx.tree.style(f.node).position == Position::Static
        && ctx.tree.style(f.node).float == FloatSide::None)
        .then_some(child)
}

pub(super) type StaticStarts = std::collections::HashMap<NodeKey, StaticStart>;

#[derive(Clone, Copy)]
pub(super) enum StaticStart {
    In(u32),
    After(u32),
}

impl StaticStart {
    pub fn resolve(self, columns: &[RecordedColumn], y: U) -> (u32, U) {
        self.resolve_with(y, |k| columns[k].start)
    }

    fn resolve_with(self, y: U, origin: impl FnOnce(usize) -> U) -> (u32, U) {
        match self {
            Self::In(k) => (k, y - origin(k as usize)),
            Self::After(k) => (k + 1, ZERO),
        }
    }
}

pub(super) type FlowContainers = std::collections::HashMap<NodeKey, FlowContainer>;

pub(super) struct FlowContainer {
    pub source: PlacedChild,
    first_positioned: NodeKey,
    /// An empty continuation for a static position leaves this end in place.
    last_end: (u32, U),
    /// Signed changes to the inset origin at forced column breaks.
    shifts: Vec<(u32, U)>,
    /// A whole child or part of the end decoration can extend past the cut.
    end_piece: Option<FragmentId>,
    pub insets: Insets,
}

impl FlowContainer {
    pub(super) fn new(source: PlacedChild, first_positioned: NodeKey) -> Self {
        Self {
            source,
            first_positioned,
            last_end: (0, ZERO),
            shifts: Vec::new(),
            end_piece: None,
            insets: Insets::default(),
        }
    }

    /// Measure in-flow overflow in full. Only the bottom inset origin
    /// loses the height spent in earlier runs.
    fn measured_inset_end(
        &self,
        ctx: &StepContext<'_>,
        from: &cut::Resume,
        top: U,
        piece: &Fragment,
    ) -> Result<U, LayoutRefusal> {
        let end = top + piece.size.height;
        if !self.insets.track_end || piece.index == 0 {
            return Ok(end);
        }
        if let Some(remaining) = from.remaining_max(piece.node) {
            return Ok(end.min(remaining));
        }
        let source = ctx.arena.borrow(self.source.fragment);
        let Some(limit) = cut::automatic_max(ctx, &source)? else {
            return Ok(end);
        };
        let remaining = self.source.offset.y + limit - from.start();
        if remaining < ZERO {
            return Ok(ZERO);
        }
        // A preserved margin can shift a run that starts at the limit.
        if piece
            .children
            .get(0)
            .is_some_and(|first| first.offset.y == ZERO)
        {
            Ok(end.min(remaining))
        } else {
            Ok(end)
        }
    }

    // Specified insets share the first positioned child's static origin.
    // The top needs the gaps before that origin. The bottom already
    // includes all the gaps, so subtract the ones after the origin.
    fn inset_shifts(
        &self,
        ctx: &StepContext<'_>,
        starts: &StaticStarts,
        height: U,
    ) -> Result<(U, U), LayoutRefusal> {
        let start = starts.get(&self.first_positioned);
        let follows = |column| match start {
            Some(StaticStart::After(k)) => *k >= column,
            Some(StaticStart::In(k)) => *k > column,
            None => false,
        };
        let (mut top, mut bottom) = (ZERO, ZERO);
        for &(column, shift) in &self.shifts {
            if follows(column) {
                top = top + shift;
            } else {
                bottom = bottom - shift;
            }
        }
        if let Some(id) = self.end_piece.filter(|_| follows(self.last_end.0)) {
            let parent = ctx.arena.borrow(id);
            let source = ctx.arena.borrow(self.source.fragment);
            let start = self.last_end.1 - parent.size.height;
            let edge = cut::inset_overhang(ctx, &parent, &source, height - start)?;
            top = top - edge;
            bottom = bottom - edge;
        }
        Ok((top, bottom))
    }
}

#[derive(Default)]
pub(super) struct Insets {
    /// An automatic block with a bottom inset needs the final piece
    /// even when the positioned child fits inside the block.
    pub track_end: bool,
    /// A shorter child can supply the smallest shortage.
    pub children: Vec<InsetChild>,
}

pub(super) struct InsetChild {
    pub anchor: InsetAnchor,
    pub height: U,
}

pub(super) enum InsetAnchor {
    Start(U),
    End(U),
    /// Use the original offset until the forced break starts this run.
    AfterBreak {
        offset: U,
        run: u32,
    },
}

fn offset_from_end(parent: &Fragment, child: &PlacedChild) -> U {
    child.offset.y - parent.size.height
}

/// A forced break can reverse the order of offsets. Record the first
/// piece of each parent and the last piece of its in-flow children in
/// tree order, both for unbounded runs and for the final columns.
#[derive(Default)]
struct Anchors {
    first: std::collections::HashMap<NodeKey, Option<u32>>,
    last: StaticStarts,
    stack: Vec<(PlacedChild, bool)>,
}

fn automatic(style: &BoxStyle) -> bool {
    style.inset[0].is_auto() && style.inset[2].is_auto()
}

pub(super) fn from_bottom(style: &BoxStyle) -> bool {
    style.inset[0].is_auto() && !style.inset[2].is_auto()
}

impl Anchors {
    fn path(&mut self, ctx: &StepContext<'_>, node: NodeKey) {
        let mut child = node;
        while let Some(parent) = crate::cut::box_parent(ctx.tree, child) {
            if parent == ctx.node || self.first.contains_key(&parent) {
                break;
            }
            self.first.insert(parent, None);
            child = parent;
        }
    }

    fn containers(ctx: &StepContext<'_>, containers: &FlowContainers, measuring: bool) -> Self {
        let mut anchors = Self::default();
        for container in containers.values() {
            let f = ctx.arena.borrow(container.source.fragment);
            for c in f.children.iter() {
                let node = ctx.arena.borrow(c.fragment).node;
                let style = ctx.tree.style(node);
                let needs_first = (container.end_piece.is_some() || !container.shifts.is_empty())
                    && node == container.first_positioned;
                if exact_layout_block::positioned(style)
                    && (measuring || automatic(style) || needs_first)
                {
                    anchors.path(ctx, node);
                }
            }
        }
        anchors
    }

    fn visit(&mut self, ctx: &StepContext<'_>, column: u32, piece: PlacedChild) {
        self.stack.push((piece, false));
        while let Some((c, inside_whole)) = self.stack.pop() {
            let f = ctx.arena.borrow(c.fragment);
            let style = ctx.tree.style(f.node);
            if style.float == FloatSide::None && !exact_layout_block::positioned(style) {
                let start =
                    if !inside_whole && cut::edge_break(ctx, c.fragment, 1) == ColumnBreak::Force {
                        StaticStart::After(column)
                    } else {
                        StaticStart::In(column)
                    };
                // A zero-height continuation for the static position
                // still starts at the break, even after enclosing padding.
                let empty_tail = f.index > 0
                    && f.size.height == ZERO
                    && matches!(self.last.get(&f.node), Some(StaticStart::After(k)) if k + 1 == column);
                if !empty_tail {
                    self.last.insert(f.node, start);
                }
            }
            if let Some(first) = self.first.get_mut(&f.node) {
                first.get_or_insert(column);
                // The box can force a break on its own edge. Its contents
                // have no breaks in the outer fragmentation context.
                let whole = inside_whole || cut::monolithic(ctx.tree, f.node);
                self.stack
                    .extend(f.children.iter().map(|&child| (child, whole)));
            }
        }
    }

    fn starts(&self, ctx: &StepContext<'_>) -> StaticStarts {
        let mut starts = StaticStarts::new();
        for (&parent, &first) in &self.first {
            let Some(first) = first else { continue };
            // In flex and grid layout the container aligns the static
            // position independently of sibling breaks (CSS Position 3).
            let aligned = ctx.tree.style(parent).display.is_flex_or_grid();
            let mut previous = None;
            let mut children = BoxChildren::measured(parent);
            for node in std::iter::from_fn(|| children.step(ctx.tree)).flatten() {
                if let Some(&entry) = self.last.get(&node) {
                    previous = Some(entry);
                } else if exact_layout_block::positioned(ctx.tree.style(node)) {
                    starts.insert(
                        node,
                        previous
                            .filter(|_| !aligned)
                            .unwrap_or(StaticStart::In(first)),
                    );
                }
            }
        }
        starts
    }
}

/// Each positioned child contributes to the run of its static position,
/// even if its containing block fits in one piece or an explicit inset
/// later places it in a different column.
pub(super) struct PositionedRuns {
    anchors: Anchors,
    origins: Vec<U>,
    ends: std::collections::HashMap<(NodeKey, u32), U>,
}

impl PositionedRuns {
    pub(super) fn new(ctx: &StepContext<'_>, containers: &FlowContainers) -> Self {
        Self {
            anchors: Anchors::containers(ctx, containers, true),
            origins: Vec::new(),
            ends: Default::default(),
        }
    }

    pub(super) fn record(
        &mut self,
        ctx: &StepContext<'_>,
        containers: &FlowContainers,
        from: &cut::Resume,
        children: &[PlacedChild],
    ) -> Result<(), LayoutRefusal> {
        let index = self.origins.len() as u32;
        self.origins.push(from.start());
        for &c in children {
            let f = ctx.arena.borrow(c.fragment);
            if let Some(container) = containers.get(&f.node) {
                if container.insets.track_end || from.continues_after_tail(f.node) {
                    let end = container.measured_inset_end(ctx, from, c.offset.y, &f)?;
                    self.ends.insert((f.node, index), end);
                }
                self.anchors.visit(ctx, index, c);
            }
        }
        Ok(())
    }

    pub(super) fn include(
        self,
        ctx: &StepContext<'_>,
        containers: &mut FlowContainers,
        runs: &mut Vec<U>,
    ) {
        let starts = self.anchors.starts(ctx);
        for (&node, container) in containers {
            let Some(&Some(first)) = self.anchors.first.get(&node) else {
                continue;
            };
            let c = container.source;
            let parent = ctx.arena.borrow(c.fragment);
            for child in parent.children.iter() {
                let f = ctx.arena.borrow(child.fragment);
                let Some(&start) = starts.get(&f.node) else {
                    continue;
                };
                let (run, local) =
                    start.resolve_with(c.offset.y + child.offset.y, |k| self.origins[k]);
                let style = ctx.tree.style(f.node);
                let insets = &mut container.insets;
                let overflow = child.offset.y + f.size.height - parent.size.height;
                let anchor = if insets.track_end && from_bottom(style) {
                    Some(InsetAnchor::End(offset_from_end(&parent, child)))
                } else if automatic(style) && matches!(start, StaticStart::After(_)) {
                    Some(InsetAnchor::AfterBreak {
                        offset: child.offset.y,
                        run,
                    })
                } else if overflow > ZERO {
                    Some(InsetAnchor::Start(child.offset.y))
                } else {
                    None
                };
                if let Some(anchor) = anchor {
                    insets.children.push(InsetChild {
                        anchor,
                        height: f.size.height,
                    });
                }
                let top = if automatic(style) {
                    local
                } else if from_bottom(style) {
                    // After a nested break the preceding run already
                    // includes the containing block's definite height.
                    let end = if let Some(&end) = self.ends.get(&(node, run)) {
                        end
                    } else if container.insets.track_end {
                        ZERO
                    } else {
                        let bottom = c.offset.y + parent.size.height;
                        self.origins
                            .get(run as usize)
                            .map_or(ZERO, |&start| bottom - start)
                    };
                    end + offset_from_end(&parent, child)
                } else if first == run {
                    c.offset.y - self.origins[run as usize] + child.offset.y
                } else {
                    child.offset.y
                };
                let end = top + f.size.height;
                if let Some(height) = runs.get_mut(run as usize) {
                    *height = (*height).max(end);
                } else {
                    // Only After(last) can extend the measured runs.
                    runs.push(end.max(ZERO));
                }
            }
        }
    }
}

pub(super) type SoftEdges = std::collections::HashMap<NodeKey, (u32, U)>;

impl Columns {
    pub(super) fn record_column(
        &mut self,
        ctx: &StepContext<'_>,
        content: &Fragment,
        column: RecordedColumn,
    ) {
        if !self.forced && self.segments.len() == 1 && !content.out_of_flow.is_empty() {
            if let Some((node, edge)) = self.record.last().and_then(|previous| {
                self.resume
                    .static_edge(ctx, self.column, previous, &column.pieces)
            }) {
                self.soft_edges.insert(node, edge);
            }
        }
        self.record.push(column);
    }

    /// Keep the distance from the preceding border edge, including
    /// collapsed margins. A later sibling cannot move that edge.
    pub(super) fn direct_positions(
        ctx: &StepContext<'_>,
        content: &Fragment,
        mut ends: SoftEdges,
    ) -> SoftEdges {
        let mut positions = SoftEdges::new();
        if ends.is_empty() {
            return positions;
        }
        for c in content.children.iter() {
            let fragment = ctx.arena.borrow(c.fragment);
            if let Some((_, y)) = ends.get_mut(&fragment.node) {
                *y = *y - (c.offset.y + fragment.size.height);
            }
        }
        let mut previous = None;
        let mut children = BoxChildren::measured(ctx.node);
        for node in std::iter::from_fn(|| children.step(ctx.tree)).flatten() {
            let style = ctx.tree.style(node);
            if exact_layout_block::positioned(style) {
                if let Some(edge) = previous {
                    positions.insert(node, edge);
                }
            } else if style.float == FloatSide::None {
                previous = ends.get(&node).copied();
            }
        }
        positions
    }

    pub(super) fn static_starts(&self, ctx: &StepContext<'_>) -> StaticStarts {
        let content = ctx.arena.borrow(self.content.unwrap());
        // A final in-flow sibling can force a nested static position
        // into a new column even when no in-flow piece resumes there.
        let exported = self.segments.len() == 1
            && content.out_of_flow.iter().any(|e| {
                self.forced
                    || crate::cut::box_parent(ctx.tree, e.node) != Some(ctx.node)
                        && automatic(ctx.tree.style(e.node))
            });
        if !exported && self.placed_containers.is_empty() {
            return StaticStarts::new();
        }

        // A positioned child is stored on its containing block. Its
        // static position still follows siblings under its own parent.
        let mut anchors = Anchors::containers(ctx, &self.flow_containers, false);
        if exported {
            for e in content.out_of_flow.iter() {
                anchors.path(ctx, e.node);
            }
            anchors.first.insert(ctx.node, Some(0));
            for (k, r) in self.record.iter().enumerate() {
                for &piece in &r.pieces {
                    anchors.visit(ctx, k as u32, piece);
                }
            }
        } else if !anchors.first.is_empty() {
            for &(index, column) in &self.placed_containers {
                anchors.visit(ctx, column, self.children[index]);
            }
        }
        anchors.starts(ctx)
    }

    fn track_x(&self, column: u32, direction: Direction) -> U {
        let tracks = self.tracks.as_ref().unwrap();
        let advance = tracks.offset(column);
        self.metrics.start.x
            + match direction {
                Direction::Ltr => advance,
                Direction::Rtl => self.metrics.inner(0).unwrap() - tracks.width - advance,
            }
    }

    /// Count whole tracks from the anchor even when a forced break
    /// leaves a track half empty. A negative offset can reach an earlier track.
    fn flow_band(pitch: U, last: u32, original: u32, top: U, empty: bool) -> (u32, U, U) {
        if pitch == ZERO {
            return (original, ZERO, U::MAX);
        }
        let advance = i64::from(top.raw().div_euclid(pitch.raw())).max(-i64::from(original));
        let column = (i64::from(original) + advance).min(i64::from(u32::MAX)) as u32;
        let start = unit(advance * i64::from(pitch.raw()));
        // At a boundary a zero-height box fits at the preceding column's
        // end, but only if in-flow layout created that column.
        if empty && top == start && column > 0 && column - 1 <= last {
            return (column - 1, start - pitch, start);
        }
        (column, start, start + pitch)
    }

    pub(super) fn record_flow_piece(
        &mut self,
        ctx: &StepContext<'_>,
        frag: &Fragment,
        style: &BoxStyle,
        y: U,
    ) -> bool {
        let Some(container) = self.flow_containers.get_mut(&frag.node) else {
            return false;
        };
        self.placed_containers
            .push((self.children.len() - 1, self.column));
        match self.resume.forced_end(frag.node) {
            // A continuation just for the static position has no new bottom edge.
            Some(cut::BlockEnd::Placed) => return true,
            // An overflowing child can continue past the last bottom edge.
            None | Some(cut::BlockEnd::InFlow)
                if frag.size.height == ZERO && self.resume.maximum_exhausted(frag.node) =>
            {
                return true;
            }
            Some(cut::BlockEnd::Following)
                if frag.size.height == ZERO && self.resume.continues_after_tail(frag.node) =>
            {
                // When only the end decoration remained before the
                // break, later insets measure from its inner edge.
                let source = ctx.arena.borrow(container.source.fragment);
                let edge = source.padding.bottom + source.border.bottom;
                let (column, end) = container.last_end;
                if edge > ZERO && (source.size.height == edge || end > ZERO && end <= edge) {
                    container.shifts.push((column, ZERO - edge));
                }
            }
            Some(cut::BlockEnd::Deferred) => {
                let (column, end) = container.last_end;
                // A capped continuation has already spent the earlier
                // gaps. Its placed end can precede the unbroken cut.
                let end = match self.record.last() {
                    Some(previous)
                        if style.size[1].is_auto()
                            && (frag.index == 1 || style.max_size[1].is_auto()) =>
                    {
                        self.resume.start() - previous.start
                    }
                    _ => end,
                };
                container.shifts.push((column, self.available_block - end));
            }
            // A negative margin can shorten an automatic block at a
            // forced break. The gap shifts insets while the block continues.
            Some(cut::BlockEnd::InFlow)
                if container.last_end.1 > self.available_block
                    || container.last_end.1 < self.available_block
                        && style.size[1].is_auto()
                        && frag.size.height > ZERO =>
            {
                let (column, end) = container.last_end;
                container.shifts.push((column, self.available_block - end));
            }
            _ => {}
        }
        if style.size[1].is_auto() && !style.max_size[1].is_auto() {
            let source = ctx.arena.borrow(container.source.fragment);
            let edge = source.padding.bottom + source.border.bottom;
            container.end_piece = self
                .children
                .last()
                .filter(|_| {
                    let first = frag.index == 0 && frag.padding.top + frag.border.top > ZERO;
                    frag.size.height > ZERO && (frag.size.height <= edge || first)
                })
                .map(|p| p.fragment);
        }
        container.last_end = (self.column, y + frag.size.height);
        true
    }

    pub(super) fn place_flow_child(
        &mut self,
        ctx: &StepContext<'_>,
        budget: &mut Budget,
    ) -> FrameStep {
        let Phase::Flow(mut row) = std::mem::take(&mut self.phase) else {
            unreachable!()
        };
        let Some(&(at, original)) = self.placed_containers.get(row.index) else {
            self.placed_containers.clear();
            return self.finish_row(ctx, row.shift, row.used, &row.starts, budget);
        };
        if let Err(reason) = self.place_next(ctx, &mut row, at, original, budget) {
            return FrameStep::Refuse(reason);
        }
        self.phase = Phase::Flow(row);
        FrameStep::Continue
    }

    fn place_next(
        &mut self,
        ctx: &StepContext<'_>,
        row: &mut Placement,
        at: usize,
        original: u32,
        _budget: &mut Budget,
    ) -> Result<(), LayoutRefusal> {
        let parent = self.children[at];
        let frag = ctx.arena.borrow(parent.fragment);
        let container = &self.flow_containers[&frag.node];
        let piece = &mut row.piece;
        if piece.next == 0 && piece.slice.is_none() {
            if frag.index == 0 {
                (piece.top_shift, piece.bottom_shift) =
                    container.inset_shifts(ctx, &row.starts, self.available_block)?;
            }
            piece.bounds.width = frag.size.width;
            piece.bounds.height = frag.size.height;
            if let Some(id) = frag.lines {
                for line in ctx.arena.lines(id).iter() {
                    piece.bounds = cut::union(piece.bounds, line.bounds());
                }
            }
        }

        // Keep this piece's in-flow children. The first piece alone
        // places the positioned children from the unbroken block.
        if let Some(&child) = frag.children.get(piece.next) {
            piece.next += 1;
            drop(frag);
            piece.keep_in_flow(ctx, parent.fragment, child);
            return Ok(());
        }
        let unbroken = container.source;
        let next = piece.next - frag.children.len();
        let source = if frag.index == 0 {
            ctx.arena
                .borrow(unbroken.fragment)
                .children
                .get(next)
                .copied()
        } else {
            None
        };
        let Some(child) = source else {
            let bounds = piece.bounds;
            let changed = piece.changed
                || bounds != frag.overflow
                || piece.children.len() != frag.children.len();
            drop(frag);
            if changed {
                let mut updated = ctx.arena.borrow(parent.fragment).clone();
                updated.children = std::mem::take(&mut piece.children);
                updated.overflow = bounds;
                let id = ctx.arena.insert(updated);
                self.refs.push(id);
                self.children[at].fragment = id;
            }
            self.include_overflow(ctx, bounds, parent.offset);
            row.index += 1;
            row.piece = ParentPiece::default();
            return Ok(());
        };
        drop(frag);
        let node = ctx.arena.borrow(child.fragment).node;
        let style = ctx.tree.style(node);
        if !exact_layout_block::positioned(style) {
            piece.next += 1;
            return Ok(());
        }
        let placed = if self.available_block == ZERO && self.previous_row.is_none() {
            child
        } else {
            let py = parent.offset.y - self.metrics.start.y - self.row;
            let slice = piece.slice.get_or_insert_with(|| {
                let (anchor, offset) =
                    if let Some(start) = row.starts.get(&node).filter(|_| automatic(style)) {
                        #[cfg(debug_assertions)]
                        if matches!(start, StaticStart::In(_)) {
                            _budget.layout_work.column_position_probes += 1;
                        }
                        // When positioned children are placed, each column
                        // through self.column has one entry. Earlier rows
                        // count for baselines, but static positions start at zero.
                        let base = self.record.len() - (self.column as usize + 1);
                        start.resolve(&self.record[base..], unbroken.offset.y + child.offset.y)
                    } else if from_bottom(style) && container.insets.track_end {
                        let (column, end) = container.last_end;
                        let source = ctx.arena.borrow(unbroken.fragment);
                        (
                            column,
                            end + piece.bottom_shift + offset_from_end(&source, &child),
                        )
                    } else {
                        (original, py + child.offset.y + piece.top_shift)
                    };
                let top = offset + row.shift;
                Slice {
                    anchor,
                    top,
                    start: top,
                    ordinal: 0,
                }
            });
            #[cfg(debug_assertions)]
            {
                _budget.layout_work.column_position_pieces += 1;
            }
            let inner_shift = if self.available_block > row.used {
                ZERO
            } else {
                row.shift
            };
            let (placed, done) =
                self.slice_child(ctx, child, slice, original, py, inner_shift - row.shift)?;
            if done {
                // A positioned box can use more than the fractional share
                // of a one-pixel column. Only its last piece sets that edge.
                if self.row_height < self.available_block {
                    let end = py + placed.offset.y + ctx.arena.borrow(placed.fragment).size.height;
                    row.used = row.used.max(end.min(self.available_block));
                }
                piece.slice = None;
            }
            placed
        };
        // Positioned overflow belongs to the row even beyond the
        // in-flow containing block.
        let rect = ctx
            .arena
            .borrow(placed.fragment)
            .overflow_for_parent(ctx.tree.style(node));
        self.include_overflow(
            ctx,
            rect,
            LayoutPoint {
                x: parent.offset.x + placed.offset.x,
                y: parent.offset.y + placed.offset.y,
            },
        );
        if placed.fragment == child.fragment {
            piece.append(&ctx.arena, parent.fragment, placed);
        } else {
            piece.changed = true;
            piece.children.push_retained(&ctx.arena, placed);
        }
        if piece.slice.is_none() {
            piece.next += 1;
        }
        Ok(())
    }

    fn slice_child(
        &mut self,
        ctx: &StepContext<'_>,
        child: PlacedChild,
        slice: &mut Slice,
        original: u32,
        py: U,
        shift: U,
    ) -> Result<(PlacedChild, bool), LayoutRefusal> {
        let style = ctx.tree.style(ctx.node);
        let direction = style.writing.direction;
        let tracks = self.tracks.as_ref().unwrap();
        // Positioned overflow can occupy balanced tracks beyond the
        // last one used by in-flow content.
        let balanced = if self.balances_row(style) {
            tracks.count
        } else {
            0
        };
        let Slice {
            anchor,
            top,
            start,
            ordinal,
        } = *slice;
        let f = ctx.arena.get(child.fragment);
        let bottom = top + f.size.height;
        let whole = ctx.tree.style(f.node).size_containment().is_some();
        let empty = f.size.height == ZERO;
        let (k, band, end) =
            Self::flow_band(self.available_block, self.column, anchor, start, empty);
        let done = whole || end >= bottom;
        if !done && end <= start {
            return Err(LayoutRefusal::UnsupportedFragmentation(
                "a positioned box beyond the representable column extent",
            ));
        }
        let (column, y) = match &self.previous_row {
            Some(row) if k == 0 && (start < band || empty && start == band) => {
                // Spanners separate the rows visually but take no space
                // in the progression of columns used by a block inset.
                let offset = row.height + (start - band);
                let (prior, from, to) =
                    Self::flow_band(row.height, row.last, row.last, offset, empty);
                let earlier = prior == 0 && (offset < from || empty && offset == from);
                if offset + f.size.height > to || earlier && !row.first {
                    return Err(LayoutRefusal::UnsupportedFragmentation(
                        "a positioned box starting before its row of columns",
                    ));
                }
                (prior, row.origin + (offset - from) - self.row)
            }
            _ => (k, start - band + shift),
        };
        let offset = LayoutPoint {
            x: child.offset.x
                + (self.track_x(column, direction) - self.track_x(original, direction)),
            y: y - py,
        };
        let height = (bottom.min(end) - start).max(ZERO);
        let fragment = if whole || height == f.size.height {
            child.fragment
        } else {
            // Decorations and independent inner breaks need a separate continuation.
            let leaf = aligned_leaf(ctx, &f);
            if (!f.children.is_empty() && leaf.is_none())
                || f.lines.is_some()
                || f.padding != LayoutSides::default()
                || f.border != LayoutSides::default()
                || f.scroll.is_some()
                || (ordinal > self.column && end < bottom && i64::from(k) + 1 >= balanced)
            {
                return Err(LayoutRefusal::UnsupportedFragmentation(
                    "positioned contents across a column boundary",
                ));
            }
            let contents = slice_leaf(&ctx.arena, leaf, ordinal, start - top, height);
            ctx.arena.insert(Fragment {
                children: contents,
                index: f.index + ordinal,
                size: LayoutSize { height, ..f.size },
                overflow: LayoutRect {
                    height,
                    ..f.overflow
                },
                ..(*f).clone()
            })
        };
        if k > self.column {
            let place = LayoutPoint {
                x: self.track_x(k, direction),
                y: self.metrics.start.y + self.row + shift,
            };
            self.scroll.include(
                LayoutRect {
                    width: tracks.width,
                    height: self.available_block,
                    ..Default::default()
                },
                place,
            );
        }
        if !done {
            slice.ordinal += 1;
            slice.start = end;
        }
        Ok((PlacedChild { fragment, offset }, done))
    }
}

fn slice_leaf(
    arena: &FragmentArena,
    child: Option<PlacedChild>,
    ordinal: u32,
    consumed: U,
    height: U,
) -> ChildList {
    let mut contents = ChildList::default();
    let Some(mut p) = child else {
        return contents;
    };
    let leaf = arena.get(p.fragment);
    if ordinal > 0 && consumed >= leaf.size.height {
        return contents;
    }
    let kept = height.min(leaf.size.height - consumed);
    if kept == leaf.size.height {
        contents.push(arena, p);
    } else {
        p.fragment = arena.insert(Fragment {
            index: leaf.index + ordinal,
            size: LayoutSize {
                height: kept,
                ..leaf.size
            },
            overflow: LayoutRect {
                height: kept,
                ..leaf.overflow
            },
            ..(*leaf).clone()
        });
        contents.push_retained(arena, p);
    }
    contents
}

/// The column frame charges a step for each child or continuing
/// slice. The unfinished list owns its references across a yield.
pub(super) struct Placement {
    starts: StaticStarts,
    used: U,
    shift: U,
    index: usize,
    piece: ParentPiece,
}

impl Placement {
    pub(super) fn new(starts: StaticStarts, used: U, shift: U) -> Self {
        Self {
            starts,
            used,
            shift,
            index: 0,
            piece: ParentPiece::default(),
        }
    }
}

#[derive(Default)]
struct ParentPiece {
    next: usize,
    top_shift: U,
    bottom_shift: U,
    children: ChildList,
    changed: bool,
    bounds: LayoutRect,
    slice: Option<Slice>,
}

impl ParentPiece {
    fn keep_in_flow(&mut self, ctx: &StepContext<'_>, parent: FragmentId, child: PlacedChild) {
        let f = ctx.arena.borrow(child.fragment);
        let style = ctx.tree.style(f.node);
        if exact_layout_block::positioned(style) {
            return;
        }
        let rect = f.overflow_for_parent(style);
        self.bounds = cut::union(
            self.bounds,
            LayoutRect {
                x: rect.x + child.offset.x,
                y: rect.y + child.offset.y,
                ..rect
            },
        );
        drop(f);
        self.append(&ctx.arena, parent, child);
    }

    fn append(&mut self, arena: &FragmentArena, parent: FragmentId, child: PlacedChild) {
        self.changed |= arena.borrow(parent).children.get(self.children.len()) != Some(&child);
        self.children.push(arena, child);
    }
}

struct Slice {
    anchor: u32,
    top: U,
    start: U,
    ordinal: u32,
}

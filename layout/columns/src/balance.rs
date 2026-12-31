//! The balanced column block size of a row (Multicol 1 §7.1), searched one
//! cut a step so the layout budget charges and checkpoints every cut.
//!
//! The runs between forced breaks are found first, each from one cut at an
//! unbounded height; the count limits implicit breaks only, so each run
//! takes a column of its own whatever the count. The first height tried
//! fits the runs if each can divide evenly, and is at least the tallest
//! piece no break enters. The columns themselves are at least 1 px tall,
//! even when the balanced row takes less space. Overflow beyond the
//! column count and broken avoidance rules make the row grow by the
//! least shortage. A line-rule violation alone leaves the height unchanged.
//! Once the available height is spent, the row can overflow into more
//! columns or keep a break that violates an avoidance rule.
//! A search that has not fitted after `MAX_PASSES` heights is refused.
use super::*;

/// The most heights one row's search tries before it refuses.
pub const MAX_PASSES: u32 = 64;

/// A negative margin can lift the whole row above its origin. The browser
/// still gives each sliced border and padding edge room in the column.
fn lifted_edges(ctx: &StepContext<'_>, mut id: FragmentId) -> Result<U, LayoutRefusal> {
    for _ in 0..cut::MAX_DEPTH {
        let f = ctx.arena.borrow(id);
        let s = ctx.tree.style(f.node);
        if s.display != Display::Block
            || s.float != FloatSide::None
            || exact_layout_block::positioned(s)
        {
            return Ok(ZERO);
        }
        let edge = (f.border.top + f.padding.top).max(f.border.bottom + f.padding.bottom);
        if edge > ZERO
            || f.children.len() != 1
            || f.lines.is_some()
            || cut::monolithic(ctx.tree, f.node)
        {
            return Ok(edge);
        }
        let child = f.children.get(0).unwrap();
        if child.offset.y != ZERO || ctx.arena.borrow(child.fragment).size.height != f.size.height {
            return Ok(ZERO);
        }
        id = child.fragment;
    }
    Err(LayoutRefusal::UnsupportedFragmentation(
        "boxes nested deeper than a cut visits",
    ))
}

enum Stage {
    /// Finding the runs between forced breaks, from `at`.
    Runs {
        at: Option<Resume>,
        runs: Vec<U>,
        positions: Option<Box<positioned_flow::PositionedRuns>>,
    },
    /// Trying `low` for the column `column` of the row, from `at`.
    Probe {
        count: i64,
        low: U,
        passes: u32,
        at: Resume,
        column: i64,
        fit: Fit,
    },
}

#[derive(Default)]
struct Fit {
    /// Forced breaks separate the same runs at every trial height.
    /// Soft breaks can change which column starts a run.
    run: u32,
    least: Option<U>,
    violated: bool,
    empty_at_end: bool,
    capped_gap: bool,
}

impl Fit {
    fn shortage(&mut self, amount: U) {
        self.least = Some(self.least.map_or(amount, |least| least.min(amount)));
    }

    /// A block can move to a later column, leaving less room for
    /// positioned overflow. Its first piece sets the top inset origin.
    /// A bottom inset in an automatic block measures from its end edge.
    /// A static position can begin after a break in any piece.
    fn positioned_overflow(
        &mut self,
        ctx: &StepContext<'_>,
        containers: &positioned_flow::FlowContainers,
        from: &Resume,
        column: &cut::Column,
        height: U,
        remaining: U,
    ) {
        use positioned_flow::InsetAnchor;
        let next = column.next.as_ref();
        if next.is_some_and(Resume::forced) {
            self.run += 1;
        }
        for c in &column.children {
            let piece = ctx.arena.borrow(c.fragment);
            let Some(container) = containers.get(&piece.node) else {
                continue;
            };
            let insets = &container.insets;
            if insets.children.is_empty() {
                continue;
            }
            let whole = c.fragment == container.source.fragment;
            let first = piece.index == 0;
            let auto = ctx.tree.style(piece.node).size[1].is_auto();
            let soft_split = first && !whole && next.is_some_and(|b| !b.forced());
            let at_end = next.is_some_and(|b| b.divides_end(piece.node));
            // The run starts at the forced break even when the next piece
            // also contains end padding or another in-flow sibling.
            let starts_run = match next.and_then(|b| b.forced_end(piece.node)) {
                Some(cut::BlockEnd::InFlow | cut::BlockEnd::Deferred) => true,
                Some(cut::BlockEnd::Placed) => at_end || auto || column.tail_only,
                Some(cut::BlockEnd::Following) => !auto,
                _ => false,
            };
            let bottom = if first && starts_run && column.violates && insets.track_end {
                // Before the first forced break a capped block can need
                // growth. If only its end decoration crosses the cut, the
                // positioned child's shortage starts at the inner edge.
                let source = ctx.arena.borrow(container.source.fragment);
                let end = c.offset.y + source.size.height;
                let inner = end - source.padding.bottom - source.border.bottom;
                Some(if inner <= height && end > height {
                    inner
                } else {
                    end
                })
            } else {
                column
                    .holds_end(from, piece.node)
                    .then_some(c.offset.y + piece.size.height)
            };
            if !first && !starts_run && bottom.is_none() {
                continue;
            }
            for child in &insets.children {
                let top = match child.anchor {
                    InsetAnchor::Start(offset) if first => c.offset.y + offset,
                    InsetAnchor::End(offset) => match bottom {
                        Some(end) => end + offset,
                        None => continue,
                    },
                    InsetAnchor::AfterBreak { run, .. }
                        if starts_run && run == self.run || soft_split && at_end =>
                    {
                        height
                    }
                    // In an automatic block the unbroken offset can still
                    // include a margin discarded by a later forced break.
                    InsetAnchor::AfterBreak { offset, .. } if whole || soft_split && !auto => {
                        c.offset.y + offset
                    }
                    _ => continue,
                };
                let end = top + child.height;
                self.violated |= end > remaining;
                self.empty_at_end |= child.height == ZERO && end == remaining;
                if top >= remaining || end <= height {
                    continue;
                }
                // The last column edge strictly inside the child gives its
                // smallest shortage. A child wholly past the row has none.
                let last = (end.raw() - 1) / height.raw();
                let edge = U::from_raw(last * height.raw()).min(remaining);
                if top < edge {
                    self.shortage(end - edge);
                }
            }
        }
    }
}

/// A row can include visible overflow and the extent of positioned children.
#[derive(Clone, Copy)]
pub(crate) struct RowOverflow {
    pub visible: bool,
}

impl RowOverflow {
    pub fn in_flow_height(self, frag: &Fragment, style: &BoxStyle) -> U {
        let mut height = frag.size.height;
        if self.visible {
            let rect = frag.overflow_for_parent(style);
            height = height.max(rect.y + rect.height);
        }
        height
    }

    pub fn height(
        self,
        ctx: &StepContext<'_>,
        source: PlacedChild,
        frag: &Fragment,
        style: &BoxStyle,
    ) -> (U, Option<positioned_flow::FlowContainer>) {
        let mut height = self.in_flow_height(frag, style);
        let mut container = None;
        if positioned_flow::can_place(style, ctx.tree.style(ctx.node)) {
            for c in frag.children.iter() {
                let child = ctx.arena.borrow(c.fragment);
                let child_style = ctx.tree.style(child.node);
                if !exact_layout_block::positioned(child_style) {
                    continue;
                }
                let end = c.offset.y + child.size.height;
                height = height.max(end);
                let block = container
                    .get_or_insert_with(|| positioned_flow::FlowContainer::new(source, child.node));
                block.insets.track_end |=
                    style.size[1].is_auto() && positioned_flow::from_bottom(child_style);
            }
        }
        (height, container)
    }
}

/// The shortest height that shares the runs across `count` tracks.
/// At height h a run needs ceil(length / h) tracks, at least one
/// even for an empty run. At most 31 trial heights cover every
/// positive layout unit regardless of the number of narrow tracks.
fn balanced_share(runs: &[U], count: i64) -> U {
    if let [only] = runs {
        return unit((i64::from(only.raw()) + count - 1) / count);
    }
    let tallest = runs.iter().copied().max().unwrap_or(ZERO);
    if count == runs.len() as i64 || tallest == ZERO {
        return tallest;
    }
    let mut low = 1;
    let mut high = i64::from(tallest.raw());
    while low < high {
        let height = (low + high) / 2;
        let needed: i64 = runs
            .iter()
            .map(|run| ((i64::from(run.raw()) + height - 1) / height).max(1))
            .sum();
        if needed <= count {
            high = height;
        } else {
            low = height + 1;
        }
    }
    unit(low)
}

#[test]
fn the_initial_share_matches_the_best_distribution_of_tracks() {
    for heights in [[0, 0, 0], [0, 1, 13], [5, 8, 5], [1, i32::MAX, 7]] {
        for count in 3..=9 {
            let mut best = i64::MAX;
            for a in 1..count - 1 {
                for b in 1..count - a {
                    let columns = [a, b, count - a - b];
                    let tallest = heights
                        .into_iter()
                        .zip(columns)
                        .map(|(h, n)| (i64::from(h) + n - 1) / n)
                        .max()
                        .unwrap();
                    best = best.min(tallest);
                }
            }
            assert_eq!(balanced_share(&heights.map(U::from_raw), count), unit(best));
        }
    }
}

pub struct Balancer {
    segment: std::ops::Range<usize>,
    start: Resume,
    end: U,
    maximum: U,
    count: i64,
    overflow: RowOverflow,
    stage: Stage,
}

impl Balancer {
    pub fn new(
        segment: std::ops::Range<usize>,
        start: Resume,
        end: U,
        maximum: U,
        count: i64,
        overflow: RowOverflow,
    ) -> Self {
        let at = Some(start.clone());
        Self {
            segment,
            start,
            end,
            maximum,
            count,
            overflow,
            stage: Stage::Runs {
                at,
                runs: Vec::new(),
                positions: None,
            },
        }
    }

    pub fn start(self) -> Resume {
        self.start
    }

    /// One cut of the search; the block size once it is known.
    pub fn step(
        &mut self,
        ctx: &StepContext<'_>,
        content: &Fragment,
        row_block: Option<&cut::ConstrainedBlock>,
        containers: &mut positioned_flow::FlowContainers,
    ) -> Result<Option<U>, LayoutRefusal> {
        match &mut self.stage {
            Stage::Runs {
                at,
                runs,
                positions,
            } => {
                if let Some(from) = at.take() {
                    let column = cut::column_in(
                        ctx,
                        content,
                        &from,
                        U::MAX,
                        self.segment.clone(),
                        None,
                        cut::CutPurpose::Measure {
                            row_start: self.start.start(),
                        },
                    )?;
                    let next = column.next.clone();
                    // The unbroken block already collapsed adjoining margins.
                    let unbroken = next.is_none() && runs.is_empty();
                    let height = if unbroken && self.segment == (0..content.children.len()) {
                        Ok(content.size.height)
                    } else {
                        column.run_height(ctx, content, &from, self.overflow)
                    };
                    let recorded = if containers.is_empty() {
                        Ok(())
                    } else {
                        let positions = positions.get_or_insert_with(|| {
                            Box::new(positioned_flow::PositionedRuns::new(ctx, containers))
                        });
                        positions.record(ctx, containers, &from, &column.children)
                    };
                    column.release(&ctx.arena);
                    recorded?;
                    runs.push(height?);
                    *at = next;
                    return Ok(None);
                }
                if let Some(positions) = positions.take() {
                    positions.include(ctx, containers, runs);
                }
                // A trailing static position can add a run even if
                // there is no further in-flow content.
                if let [only] = runs.as_mut_slice() {
                    *only = (*only).max(self.end - self.start.start());
                }
                let runs = std::mem::take(runs);
                self.first_height(ctx, content, runs, row_block)
            }
            Stage::Probe {
                count,
                low,
                passes,
                at,
                column,
                fit,
            } => {
                let height = (*low).max(PIXEL);
                let cut = cut::column_in(
                    ctx,
                    content,
                    at,
                    height,
                    self.segment.clone(),
                    row_block,
                    cut::CutPurpose::Balance {
                        last: *column + 1 == *count,
                        pair: self.count == 2,
                    },
                )?;
                let next = cut.next.clone();
                if let Some(shortage) = cut.shortage {
                    fit.shortage(shortage);
                }
                if !containers.is_empty() {
                    let remaining =
                        unit((*count - *column).saturating_mul(i64::from(height.raw())));
                    fit.positioned_overflow(ctx, containers, at, &cut, height, remaining);
                }
                fit.violated |= cut.violates;
                fit.capped_gap |= cut.capped_gap;
                cut.release(&ctx.arena);
                *column += 1;
                let finished = next.is_none();
                if let Some(next) = next {
                    *at = next;
                }
                if !finished && *column < *count {
                    return Ok(None);
                }
                // A zero-height box at the row end can use the last track
                // only if in-flow layout reached it. The box itself offers
                // no shortage, so wait for the other breaks before growing.
                let empty_overflow = fit.empty_at_end && *column < *count && fit.least.is_some();
                if finished && !fit.violated && !empty_overflow {
                    // Stretching can change which piece spends the
                    // maximum and which sibling supplies the shortage.
                    if fit.capped_gap && *passes > 0 {
                        return Err(LayoutRefusal::UnsupportedFragmentation(
                            "a stretched column with a gap before a whole child",
                        ));
                    }
                    return Ok(Some(*low));
                }
                match fit.least {
                    Some(shortage) if height + shortage < self.maximum => {
                        *passes += 1;
                        if *passes >= MAX_PASSES {
                            return Err(LayoutRefusal::UnsupportedFragmentation(
                                "column balancing that does not settle",
                            ));
                        }
                        *low = height + shortage;
                        *at = self.start.clone();
                        *column = 0;
                        *fit = Fit::default();
                        Ok(None)
                    }
                    // No taller column fits under the height left: the row
                    // takes it, or the whole run's height if that is less.
                    _ => {
                        let natural = (self.end - self.start.start()).max(height);
                        Ok(Some(self.maximum.min(natural)))
                    }
                }
            }
        }
    }

    fn first_height(
        &mut self,
        ctx: &StepContext<'_>,
        content: &Fragment,
        runs: Vec<U>,
        row_block: Option<&cut::ConstrainedBlock>,
    ) -> Result<Option<U>, LayoutRefusal> {
        let count = self.count.max(runs.len() as i64);
        let share = balanced_share(&runs, count);
        if self.end <= self.start.start() && (runs.len() == 1 || share == ZERO) {
            // A trailing margin can extend below a lifted block's border box.
            let mut edges = share;
            let mut overflow = false;
            for (i, c) in content.children.iter().enumerate() {
                if self.segment.contains(&i) {
                    let child = ctx.arena.borrow(c.fragment);
                    let rect = child.overflow_for_parent(ctx.tree.style(child.node));
                    overflow |= c.offset.y + rect.y + rect.height > self.start.start();
                    if c.offset.y < self.start.start() {
                        edges = edges.max(lifted_edges(ctx, c.fragment)?);
                    }
                }
            }
            if overflow {
                // A lifted last child can leave its block with no height
                // while an earlier child still extends into this row.
                edges = edges.max(cut::balance_floor(
                    ctx,
                    content,
                    self.segment.clone(),
                    self.start.start(),
                    share,
                    self.maximum,
                )?);
            }
            return Ok(Some(edges.min(self.maximum)));
        }
        let natural = cut::balance_floor(
            ctx,
            content,
            self.segment.clone(),
            self.start.start(),
            share,
            self.maximum,
        )?;
        let floor = row_block.map_or(natural, |block| block.floor(natural));
        let mut low = share.max(floor);
        if self.segment == (0..1) {
            if let Some(child) = cut::leading::leaf(ctx, content) {
                let margin = child.offset.y;
                if margin >= low.max(PIXEL) {
                    let height = ctx.arena.borrow(child.fragment).size.height;
                    low = cut::leading::fit(margin, height, low.max(PIXEL));
                }
            }
        }
        if low >= self.maximum {
            return Ok(Some(self.maximum));
        }
        self.stage = Stage::Probe {
            count,
            low,
            passes: 0,
            at: self.start.clone(),
            column: 0,
            fit: Fit::default(),
        };
        Ok(None)
    }
}

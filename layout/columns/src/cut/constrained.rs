//! Balance one block of size-contained children against its block-size
//! constraint. Only sibling breaks and free space can divide this block.
use super::*;

pub(crate) struct ConstrainedBlock {
    node: NodeKey,
    outer: PlacedChild,
    pub(crate) maximum: U,
    /// Distance from the start of the row to the specified or minimum border end.
    bound: U,
    fixed: Option<FixedStart>,
    decoration: U,
    trailing: U,
    /// The last child's border end in the unbroken flow.
    last_end: U,
    /// When the constraint adds free space, reaching the last child is a
    /// separate opportunity from reaching the end of the block.
    last_break: Option<u32>,
    pub(crate) unbroken: U,
}

struct FixedStart {
    margin: U,
    edge: U,
    tallest: U,
    first: std::ops::Range<U>,
    second_end: Option<U>,
}

impl FixedStart {
    /// A short block can finish in this column while the first child
    /// overflows. Otherwise the balancer tries the smallest growth that
    /// fits the child or lets the block finish at the next sibling break.
    fn shortage(&self, limit: U, bound: U) -> Option<U> {
        if self.first.end == self.margin
            && self.second_end.is_none()
            && self.margin >= limit
            && limit > Z
            && bound > self.margin
        {
            // The empty child offers no growth. Increase the column by
            // the last slice of the block.
            let size = bound - self.margin;
            if size > limit {
                return Some(last_slice(size, limit));
            }
            // The whole block fits once the margin is discarded. Each trial
            // adds the same size until the column is taller than the margin.
            let steps = (self.margin - limit).raw() / size.raw() + 1;
            return Some(crate::unit(i64::from(steps) * i64::from(size.raw())));
        }
        if self.first.end <= limit || (bound <= limit && self.first.start <= limit) {
            return None;
        }
        let mut next = self.first.end;
        if bound > limit {
            // Moving the block to a fresh column discards its start margin.
            let moved = self.first.end - self.margin;
            if self.margin <= limit && self.margin + self.edge > limit && moved >= bound {
                next = moved;
            } else if let Some(second) = self.second_end {
                let end = if self.margin > limit {
                    second - self.margin
                } else {
                    limit + (second - self.first.end)
                };
                if end >= bound {
                    next = next.min(end);
                }
            }
        }
        Some(next - limit)
    }
}

impl ConstrainedBlock {
    pub(crate) fn new(
        ctx: &StepContext<'_>,
        content: &Fragment,
        segment: &std::ops::Range<usize>,
        origin: U,
        maximum: U,
    ) -> Result<Option<Self>, LayoutRefusal> {
        if segment.len() != 1 {
            return Ok(None);
        }
        let Some(outer) = content.children.get(segment.start) else {
            return Ok(None);
        };
        let block = ctx.arena.borrow(outer.fragment);
        let style = ctx.tree.style(block.node);
        if style.display != Display::Block
            || (style.size[1].is_auto()
                && style.min_size[1].is_auto()
                && outer.offset.y - origin + block.size.height <= maximum)
            || !style.max_size[1].is_auto()
            || style.aspect_ratio.is_some()
            || !edges::in_flow(ctx, outer.fragment)
            || outer.offset.y < origin
            || block.lines.is_some()
            || style.column_style().avoid_inside
            || style.align_content != AlignContent::Normal
            || monolithic(ctx.tree, block.node)
        {
            return Ok(None);
        }
        let margin = outer.offset.y - origin;
        let edge = block.padding.top + block.border.top;
        let decoration = block.padding.bottom + block.border.bottom;
        let specified = !style.size[1].is_auto();
        let size = if specified {
            style.size[1]
        } else {
            style.min_size[1]
        };
        let length = if size.is_auto() {
            Some(Z)
        } else {
            resolve_length(size, None, ctx.tree.calc_table())?
        };
        let Some(length) = length else {
            return Ok(None);
        };
        let bound = if specified {
            block.size.height
        } else {
            style.box_sizing.border_size(length, edge + decoration)
        };
        let mut end = edge;
        let mut tallest = Z;
        let mut first = None;
        let mut second_end = None;
        let mut last = None;
        for (i, c) in block.children.iter().enumerate() {
            let child = ctx.arena.borrow(c.fragment);
            let item = ctx.tree.style(child.node);
            if item.size_containment().is_none()
                || !edges::in_flow(ctx, c.fragment)
                || item.column_style().breaks != [ColumnBreak::Auto; 2]
                || c.offset.y < end
            {
                return Ok(None);
            }
            end = c.offset.y + child.size.height;
            if i == 0 {
                first = Some(margin + c.offset.y..margin + end);
            } else if i == 1 {
                second_end = Some(margin + end);
            }
            tallest = tallest.max(child.size.height);
            last = Some((i as u32, child.node));
        }
        let (Some(first), Some((ordinal, node))) = (first, last) else {
            return Ok(None);
        };
        let after = margins::end_margin(ctx, &block, node)?;
        if after < Z {
            return Ok(None);
        }
        let last_end = outer.offset.y + end;
        let collapsed = !specified && decoration == Z && bound <= end;
        // With no content extent the minimum alone fixes the border box.
        let empty = first.end == margin && second_end.is_none() && after == Z;
        let fixed = specified || empty && bound > decoration;
        Ok(Some(Self {
            node: block.node,
            outer: *outer,
            maximum,
            bound: margin + bound,
            fixed: fixed.then_some(FixedStart {
                margin,
                edge,
                tallest,
                first,
                second_end,
            }),
            decoration,
            trailing: if decoration > Z { after } else { Z },
            last_end,
            last_break: (fixed || bound > end + decoration).then_some(ordinal),
            unbroken: if collapsed {
                last_end + after
            } else {
                last_end
            },
        }))
    }

    pub(crate) fn floor(&self, tallest: U) -> U {
        let height = self
            .fixed
            .as_ref()
            .map_or(tallest, |f| f.edge.max(f.tallest));
        height.max(self.decoration)
    }

    /// If the first border edge cannot start here, discard the whole
    /// margin. The next column gets the block's full border box.
    pub(super) fn before_block(
        &self,
        ctx: &StepContext<'_>,
        from: &Resume,
        limit: U,
        ordinal: usize,
    ) -> Option<Column> {
        if from.column != 0 || limit != self.maximum {
            return None;
        }
        let start = self.outer.offset.y;
        let margin = start - from.start;
        let block = ctx.arena.borrow(self.outer.fragment);
        let edge = if block.size.height == self.decoration && self.last_end - from.start <= limit {
            self.decoration
        } else {
            block.padding.top + block.border.top
        };
        let fits = margin + edge <= limit && (margin < limit || block.size.height == Z);
        if margin <= Z || fits {
            return None;
        }
        Some(Column {
            children: Vec::new(),
            capped_gap: false,
            tail_only: false,
            next: Some(Resume {
                column: 1,
                used: margin,
                start,
                after: Some(Break {
                    owner: ctx.node,
                    ordinal: ordinal as u32,
                    forced: false,
                }),
                open: Vec::new(),
            }),
            shortage: None,
            violates: false,
            reach: start,
            inserted: Vec::new(),
        })
    }

    /// Each column consumes at least its height. An indivisible first
    /// child can extend that distance past the column end. The block
    /// itself can finish before the child's overflow does.
    pub(super) fn band(&self, ctx: &StepContext<'_>, from: &Resume, limit: U) -> Band {
        let ordinal = from
            .after
            .filter(|b| b.owner == self.node)
            .map_or(0, |b| b.ordinal);
        let block = ctx.arena.borrow(self.outer.fragment);
        let remaining = self.bound - from.used;
        let mut extent = limit;
        let mut leading = None;
        if let Some(c) = block.children.get(ordinal as usize) {
            let top = self.outer.offset.y + c.offset.y;
            let end = top + ctx.arena.borrow(c.fragment).size.height - from.start;
            // A capped row can leave the leading space behind and
            // start the child at the top of a fresh column.
            if from.after.is_none_or(|at| at.owner != self.node)
                && limit == self.maximum
                && top > from.start
                && end > limit
                && (self.fixed.is_none() || remaining > limit || top - from.start > limit)
            {
                leading = Some(top);
                extent = extent
                    .max(self.outer.offset.y + block.border.top + block.padding.top - from.start);
            } else {
                extent = extent.max(end);
            }
        }
        let inner = remaining - self.decoration;
        let past = ordinal == u32::MAX;
        let children = if past { Z } else { self.last_end - from.start };
        let natural = if past { Z } else { children + self.trailing };
        let border = if self.fixed.is_some() {
            remaining.max(Z)
        } else {
            remaining.max(natural + self.decoration)
        };
        // Prefer a sibling break to leaving the end decoration alone.
        // After the last child starts a capped column, the decoration
        // can still need its own piece.
        let last = ordinal as usize == block.children.len() - 1;
        let split = children <= extent
            && border > extent
            && (inner > extent || inner > natural || limit == self.maximum && last);
        let slice = if split {
            (border - self.decoration).min(extent)
        } else {
            extent
        };
        Band {
            node: self.node,
            extent,
            leading,
            border_end: from.start
                + if past {
                    border.max(self.decoration)
                } else {
                    border
                },
            content_end: from.start + border.max(children),
            split: split.then(|| from.start + slice.max(children)),
            piece_end: from.start + slice.min(border),
            exhausted: self.fixed.is_some() && remaining <= Z && !past,
        }
    }

    pub(super) fn shortage(
        &self,
        from: &Resume,
        limit: U,
        chosen: Option<Break>,
        band: Band,
    ) -> Option<(U, bool)> {
        if from.column == 0 {
            if let Some(needed) = self
                .fixed
                .as_ref()
                .and_then(|f| f.shortage(limit, self.bound))
            {
                return Some((needed, true));
            }
        }
        let end = from.start + limit;
        if let Some(at) = chosen {
            (at.owner == self.node && Some(at.ordinal) == self.last_break && self.last_end > end)
                .then(|| (self.last_end - end, false))
        } else {
            (band.border_end > end).then(|| (band.border_end - end, true))
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Band {
    pub node: NodeKey,
    pub extent: U,
    pub piece_end: U,
    leading: Option<U>,
    pub border_end: U,
    pub content_end: U,
    pub split: Option<U>,
    pub exhausted: bool,
}

impl Cutter<'_, '_> {
    pub(super) fn before_first_child(&mut self, node: NodeKey) {
        let Some(pos) = self.band.filter(|b| b.node == node).and_then(|b| b.leading) else {
            return;
        };
        self.push(
            Candidate {
                whole_end: None,
                pos,
                fit: self.start,
                appeal: PERFECT,
                forced: false,
                at: Break {
                    owner: node,
                    ordinal: 0,
                    forced: false,
                },
            },
            false,
        );
    }
}

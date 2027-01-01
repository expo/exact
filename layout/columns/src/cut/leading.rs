//! The first margin and its border edge when they exhaust a column.
use super::*;

/// A plain block can split at any height after its start margin.
pub(super) fn divisible(ctx: &StepContext<'_>, f: &Fragment) -> bool {
    let s = ctx.tree.style(f.node);
    s.display == Display::Block
        && !positioned(s)
        && s.float == FloatSide::None
        && !monolithic(ctx.tree, f.node)
        && !s.establishes_columns()
        && f.children.is_empty()
        && f.lines.is_none()
        && f.border.top == Z
        && f.border.bottom == Z
        && f.padding.top == Z
        && f.padding.bottom == Z
        && !s.column_style().avoid_inside
}

/// Each trial that cannot start the box lacks its full height.
/// Skip equal increments until its border starts inside the column.
pub(crate) fn fit(margin: U, height: U, limit: U) -> U {
    if height == Z {
        return limit.max(margin);
    }
    let first = limit.max(height);
    if first > margin {
        return first;
    }
    let step = i64::from(height.raw());
    let trials = i64::from((margin - first).raw()) / step + 1;
    crate::unit(i64::from(first.raw()) + trials * step)
}

/// A margin before the first border edge can consume a complete track.
pub(crate) fn leaf(ctx: &StepContext<'_>, content: &Fragment) -> Option<PlacedChild> {
    if content.children.len() != 1 {
        return None;
    }
    let child = content.children.get(0)?;
    if child.offset.y <= Z {
        return None;
    }
    let f = ctx.arena.get(child.fragment);
    let s = ctx.tree.style(f.node);
    (divisible(ctx, &f) && s.column_style().breaks == [ColumnBreak::Auto; 2]).then_some(*child)
}

/// The browser discards the excess leading margin at the first break. A
/// nonempty block has a zero-height first border box at the next track's
/// start, followed by its ordinary continuation.
pub(super) fn split(
    ctx: &StepContext<'_>,
    content: &Fragment,
    resume: &Resume,
    limit: U,
) -> Option<Column> {
    if resume.column > 1 || limit == U::MAX || limit == Z {
        return None;
    }
    let child = leaf(ctx, content)?;
    let top = child.offset.y;
    let f = ctx.arena.get(child.fragment);
    if top < limit || top == limit && f.size.height == Z {
        return None;
    }
    let boundary = Break {
        owner: content.node,
        ordinal: 0,
        forced: false,
    };
    let mut column = Column {
        children: Vec::new(),
        capped_gap: false,
        tail_only: false,
        next: None,
        shortage: Some((top - limit).max(U::from_raw(1))),
        violates: false,
        reach: top,
        inserted: Vec::new(),
    };
    if resume.column == 0 && resume.after.is_none() {
        column.next = Some(Resume {
            column: 1,
            used: Z,
            start: top,
            after: Some(boundary),
            open: Vec::new(),
        });
    } else if resume.column == 1 && resume.after == Some(boundary) && f.size.height > Z {
        let id = ctx.arena.insert(Fragment {
            provisional: Some(EstimateRevision::PART),
            size: LayoutSize {
                height: Z,
                ..f.size
            },
            overflow: LayoutRect {
                height: Z,
                ..f.overflow
            },
            ..(*f).clone()
        });
        column.children.push(PlacedChild {
            offset: point(child.offset.x, Z),
            fragment: id,
        });
        column.inserted.push(id);
        column.next = Some(Resume {
            column: 2,
            used: Z,
            start: top,
            after: Some(Break {
                owner: f.node,
                ordinal: u32::MAX,
                forced: false,
            }),
            open: vec![OpenBox {
                node: f.node,
                index: 1,
                end: BlockEnd::InFlow,
                remaining_edges: Z,
                remaining_max: None,
            }],
        });
    } else {
        return None;
    }
    Some(column)
}

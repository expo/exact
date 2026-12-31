//! Columns an edit left alone, taken back from the container's record of
//! its last cut (LLP 1186 §2). Each recorded column names the band of the
//! unbroken content its cut read, from its start to the farthest break
//! point it weighed. A forced break also reads the following child's
//! margin, which can put the whole child outside the band.
//!
//! - A column in the unchanged prefix must resume at the recorded break
//!   and end within the prefix. No changed child may reach its band.
//! - Reuse the tail once the break falls in it and matches a recorded
//!   continuation shifted by the tail's offset. No earlier child may
//!   reach a later band in either layout.
//!
//! A child's reach for band overlap is its border box joined with its
//! overflow. A shift must also preserve the coordinates inside that box.
use super::*;
use std::rc::Rc;

pub(super) struct Retained {
    record: Rc<ColumnRecord>,
    prefix: usize,
    /// The topmost reach of any changed child, new and old: a child from
    /// the first that is not the same fragment at the same place.
    changed_top: [U; 2],
    /// The unchanged tail: its first index in the new and the old content,
    /// the block offset it moved by, and the reach of every child before it
    /// in the new and the old content.
    suffix: Option<(usize, usize, U)>,
    before_tail: [Vec<(U, U)>; 2],
    /// The old column from which the remaining columns are taken back.
    pub tail: Option<usize>,
    pub prefix_done: bool,
}

fn resume(bytes: &Option<Vec<u8>>) -> Option<Option<Resume>> {
    match bytes {
        None => Some(None),
        Some(bytes) => Resume::from_bytes(bytes).map(Some),
    }
}

fn reach(ctx: &StepContext<'_>, c: &PlacedChild) -> (U, U) {
    extent(&ctx.arena.borrow(c.fragment), c.offset.y)
}

fn extent(f: &Fragment, top: U) -> (U, U) {
    let low = top + f.overflow.y.min(ZERO);
    let high = top + f.size.height.max(f.overflow.y + f.overflow.height);
    (low, high)
}

/// At either coordinate limit, saturation can turn a crossing into an
/// exact fit. The lost distance cannot be recovered by moving the cut.
fn can_translate((low, high): (U, U), delta: U) -> bool {
    delta == ZERO
        || (low > U::MIN && high < U::MAX && low + delta > U::MIN && high + delta < U::MAX)
}

/// A column can cut a zero-width or clipped descendant even when that
/// descendant contributes nothing to the ancestor's scrollable overflow.
fn can_shift(ctx: &StepContext<'_>, child: &PlacedChild, origin: U, delta: U, depth: u32) -> bool {
    let f = ctx.arena.borrow(child.fragment);
    let top = origin + child.offset.y;
    if !can_translate(extent(&f, top), delta) {
        return false;
    }
    if f.children.is_empty() || cut::monolithic(ctx.tree, f.node) {
        return true;
    }
    depth < cut::MAX_DEPTH
        && f.children
            .iter()
            .all(|c| can_shift(ctx, c, top, delta, depth + 1))
}

/// Whether a box reaching `extent` can have a piece in, or a break point of,
/// a column whose cut read `start..=end`. A box ending at the start is
/// before it unless it also starts there.
fn touches((low, high): (U, U), start: U, end: U) -> bool {
    low <= end && (high > start || (high == start && low == start))
}

impl Retained {
    pub fn new(
        ctx: &StepContext<'_>,
        new: &Fragment,
        column_width: U,
        block_size: U,
        context: ColumnCutContext,
    ) -> Option<Self> {
        let record = ctx.arena.column_record(ctx.node)?;
        if record.node != ctx.node
            || record.column_width != column_width
            || record.block_size != block_size
            || record.context != context
            || !ctx.arena.contains(record.content)
        {
            return None;
        }
        let old = ctx.arena.get(record.content);
        if old.node != ctx.node || record.columns.iter().any(|c| resume(&c.next).is_none()) {
            return None;
        }
        let (new_len, old_len) = (new.children.len(), old.children.len());
        // Only a solitary block can leave an empty first piece after
        // a leading margin fills the column (cut::leading::split).
        if (new_len == 1) != (old_len == 1) {
            return None;
        }
        // Appending or removing a sibling changes which box ends the row.
        // A cut inside that box can depend on a sibling beyond its reach.
        let prefix = (0..new_len.min(old_len))
            .take_while(|&i| {
                (i + 1 == new_len) == (i + 1 == old_len)
                    && new.children.get(i) == old.children.get(i)
            })
            .count();
        let mut moved = None;
        let mut tail = 0;
        while tail < new_len - prefix && tail < old_len - prefix {
            let a = new.children.get(new_len - 1 - tail).unwrap();
            let b = old.children.get(old_len - 1 - tail).unwrap();
            let Some(raw) = a.offset.y.raw().checked_sub(b.offset.y.raw()) else {
                break;
            };
            let delta = U::from_raw(raw);
            if a.fragment != b.fragment
                || a.offset.x != b.offset.x
                || moved.is_some_and(|m| m != delta)
                || delta != ZERO && !can_shift(ctx, &b, ZERO, delta, 0)
            {
                break;
            }
            moved = Some(delta);
            tail += 1;
        }
        // A tail that did not move is unchanged in place too.
        let still = if moved == Some(ZERO) { tail } else { 0 };
        let topmost = |content: &Fragment, len: usize| {
            (prefix..len - still)
                .map(|i| reach(ctx, &content.children.get(i).unwrap()).0)
                .min()
                .unwrap_or(U::MAX)
        };
        let changed_top = [topmost(new, new_len), topmost(&old, old_len)];
        let suffix = moved.map(|delta| (new_len - tail, old_len - tail, delta));
        let before = |content: &Fragment, end: usize| {
            (0..end)
                .map(|i| reach(ctx, &content.children.get(i).unwrap()))
                .collect()
        };
        let before_tail = match suffix {
            Some((first_new, first_old, _)) => [before(new, first_new), before(&old, first_old)],
            None => [Vec::new(), Vec::new()],
        };
        Some(Self {
            record,
            prefix,
            changed_top,
            suffix,
            before_tail,
            tail: None,
            prefix_done: false,
        })
    }

    /// Column `j` of the record, when it resumes at `at`, as the record's
    /// did, and no changed child reaches the band its cut read.
    pub fn prefix_column(
        &self,
        ctx: &StepContext<'_>,
        content: &Fragment,
        j: usize,
        at: &Resume,
    ) -> Option<(RecordedColumn, Option<Resume>)> {
        let column = self.record.columns.get(j)?;
        let previous = match j.checked_sub(1) {
            Some(previous) => resume(&self.record.columns[previous].next)??,
            None => Resume::default(),
        };
        let next = resume(&column.next)??;
        (previous == *at
            && column.start == at.start()
            && column.reach < self.changed_top[0]
            && column.reach < self.changed_top[1]
            && next.last_read_child(ctx, content)? < self.prefix)
            .then(|| (column.clone(), Some(next)))
    }

    /// The old column after which every column is the same as recorded,
    /// when `next`, the continuation of a column just cut, is a recorded
    /// continuation moved by the tail's offset and no child before the tail
    /// reaches a column from there on, in the new content or the old.
    pub fn converge(
        &self,
        ctx: &StepContext<'_>,
        content: &Fragment,
        next: &Resume,
    ) -> Option<usize> {
        let (first_new, first_old, delta) = self.suffix?;
        if next.first_child(ctx, content)? < first_new {
            return None;
        }
        let shift = first_new as i64 - first_old as i64;
        let m = (1..self.record.columns.len()).find(|&m| {
            resume(&self.record.columns[m - 1].next)
                .flatten()
                .is_some_and(|old| next.moved_from(old, delta, ctx.node, shift))
        })?;
        let scrolling = ctx.tree.style(ctx.node).is_scroll_container();
        let clear = self.record.columns[m..].iter().all(|column| {
            let [new, old] = &self.before_tail;
            let (start, reach) = (column.start, column.reach);
            let end = reach.max(start + self.record.block_size);
            if !can_translate((start, end), delta) {
                return false;
            }
            let shifted = start + delta;
            // Positioned overflow in a scrolling column depends on
            // whether its band starts past the content origin.
            (!scrolling || (start > ZERO) == (shifted > ZERO))
                && !old.iter().any(|&e| touches(e, start, reach))
                && !new.iter().any(|&e| touches(e, shifted, reach + delta))
        });
        clear.then_some(m)
    }

    /// Return the pieces, band and next continuation of recorded column
    /// `m` at its new position. An edit can change the column number
    /// even when every child ordinal stays the same.
    pub fn column(
        &self,
        m: usize,
        current: u32,
        root: NodeKey,
    ) -> Option<(RecordedColumn, Option<Resume>)> {
        let (first_new, first_old, delta) = self.suffix?;
        let column = self.record.columns.get(m)?;
        let shift = first_new as i64 - first_old as i64;
        let next = match resume(&column.next)? {
            Some(next) => Some(next.moved(current.checked_add(1)?, delta, root, shift)?),
            None => None,
        };
        let moved = RecordedColumn {
            pieces: column.pieces.clone(),
            next: next.as_ref().map(Resume::to_bytes),
            start: column.start + delta,
            reach: column.reach + delta,
        };
        Some((moved, next))
    }
}

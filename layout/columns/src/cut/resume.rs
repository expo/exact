use super::*;

// Block layout appends positioned fragments after normal flow.
// A trailing absolute can also belong to an ancestor’s fragment.
pub(super) fn last_in_flow_box(ctx: &StepContext<'_>, frag: &Fragment, i: usize) -> bool {
    i + 1 == frag.children.len()
        || frag.children.get(i + 1).is_some_and(|c| {
            positioned(ctx.tree.style(ctx.arena.borrow(c.fragment).node))
                && edges::last_in_flow_index(ctx, frag) == Some(i)
        })
}

impl Break {
    pub(super) fn forced_sibling(self) -> bool {
        self.forced && self.ordinal != u32::MAX
    }

    pub(super) fn leaves_tail(self) -> bool {
        self.forced && self.ordinal == u32::MAX
    }

    /// A forced break before out-of-flow children can leave an empty
    /// continuation after the block's last in-flow child.
    pub(super) fn ends_flow(self, ctx: &StepContext<'_>, node: NodeKey) -> bool {
        self.leaves_tail() && (self.owner == node || self.in_last_child(ctx, node))
    }

    /// A static position can share a break with the next sibling of
    /// any ancestor. Only a child that finishes here contributes its margin.
    pub(super) fn ends_child(
        self,
        ctx: &StepContext<'_>,
        parent: NodeKey,
        children: &[PlacedChild],
    ) -> bool {
        self.owner == parent
            || self.leaves_tail()
                && children
                    .iter()
                    .rfind(|c| edges::in_flow(ctx, c.fragment))
                    .is_some_and(|c| self.ends_flow(ctx, ctx.arena.borrow(c.fragment).node))
    }

    /// A break in a final descendant leaves no sibling to position from
    /// the enclosing block's unbroken end.
    pub(super) fn in_last_child(self, ctx: &StepContext<'_>, ancestor: NodeKey) -> bool {
        let mut node = self.owner;
        while node != ctx.node {
            let Some(parent) = box_parent(ctx.tree, node) else {
                return false;
            };
            // A forced break inside a child moves a trailing float
            // with it. A soft sibling break can separate them.
            let soft_sibling = !self.forced && self.ordinal != u32::MAX;
            let last = last_matching_child(ctx.tree, parent, |s| {
                !positioned(s) && (soft_sibling || s.float == FloatSide::None)
            });
            if last != Some(node) {
                return false;
            }
            if parent == ancestor {
                return true;
            }
            node = parent;
        }
        false
    }

    pub(super) fn boundary(self, ctx: &StepContext<'_>, frag: &Fragment) -> Option<Boundary> {
        if self.owner == frag.node {
            if self.ordinal != u32::MAX {
                return Some(Boundary::Before(self.ordinal as usize));
            }
            if self.forced {
                let end = edges::last_in_flow_index(ctx, frag).map_or(0, |i| i + 1);
                return Some(Boundary::Before(end));
            }
            // A cut in a block's trailing space follows all its children,
            // including an empty one whose offset equals the cut.
            return (frag.lines.is_none() && ctx.tree.style(frag.node).display == Display::Block)
                .then_some(Boundary::Before(frag.children.len()));
        }
        let mut node = self.owner;
        while node != ctx.node {
            let parent = box_parent(ctx.tree, node)?;
            if parent == frag.node {
                return frag
                    .children
                    .iter()
                    .position(|c| ctx.arena.borrow(c.fragment).node == node)
                    .map(Boundary::Inside);
            }
            node = parent;
        }
        None
    }

    /// A forced break preserves the next child's start margin. Even
    /// after the block spends its maximum, the run reaches the leaf's end.
    pub(super) fn run_overflow(self, ctx: &StepContext<'_>, block: &Fragment) -> Option<U> {
        let style = ctx.tree.style(block.node);
        if self.owner != block.node
            || block.index == 0
            || !style.size[1].is_auto()
            || style.max_size[1].is_auto()
        {
            return edges::nested_overflow(ctx, block, self);
        }
        let last = edges::last_in_flow(ctx, block)?;
        let leaf = ctx.arena.borrow(last.fragment);
        leading::divisible(ctx, &leaf).then_some(bottom(&leaf, last.offset.y))
    }

    pub(super) fn before_last_whole(self, ctx: &StepContext<'_>, frag: &Fragment) -> Option<usize> {
        let i = self.ordinal as usize;
        if self.forced
            || self.owner != frag.node
            || self.ordinal == u32::MAX
            || !last_in_flow_box(ctx, frag, i)
            || !ctx.tree.style(frag.node).size[1].is_auto()
            || ctx.tree.style(frag.node).max_size[1].is_auto()
        {
            return None;
        }
        let last = frag.children.get(i)?;
        let child = ctx.arena.borrow(last.fragment);
        (ctx.tree.style(child.node).size_containment().is_some()
            && edges::in_flow(ctx, last.fragment))
        .then_some(i)
    }

    // A soft break can spend part of the enclosing maximum in the
    // gap before the last whole child. That child starts at the new
    // column top even when the next block needs a later resume offset.
    pub(super) fn moved_child(self, ctx: &StepContext<'_>, frag: &Fragment) -> Option<usize> {
        self.before_last_whole(ctx, frag)
            .filter(|_| !edges::absolute_tail(ctx, frag.node))
    }
}

pub(super) fn adjoining_leaf(
    ctx: &StepContext<'_>,
    frag: &Fragment,
    moved: usize,
) -> Option<NodeKey> {
    if moved != 1 {
        return None;
    }
    let first = frag.children.get(0)?;
    let leaf = ctx.arena.borrow(first.fragment);
    (bottom(&leaf, first.offset.y) == frag.children.get(moved)?.offset.y
        && leading::divisible(ctx, &leaf))
    .then_some(leaf.node)
}

impl Pieces<'_, '_> {
    // After the outer edge is placed, neither the inner padding nor
    // an overflowing child separates the next sibling.
    fn resume_after_static_tail(&mut self, open: OpenBox, end: U, at_cut: bool) {
        match (open.end, open.remaining_max) {
            (BlockEnd::Placed, Some(Z)) => self.next_start = end,
            (BlockEnd::Placed, limit) if at_cut && (limit.is_some() || self.next_start > end) => {
                self.next_start = end;
            }
            (BlockEnd::Deferred, Some(remaining)) => {
                self.next_start = self.next_start.max(end - remaining);
            }
            _ => {}
        }
    }

    pub(super) fn resume_after_break(&mut self, parent: &Fragment, i: usize, end: U) {
        let (Some(at), Some(&open)) = (self.stop_at, self.next.last()) else {
            return;
        };
        let ctx = self.ctx;
        // A different resume offset already accounts for margins.
        let at_cut = self.stop == Some(self.next_start);
        if at.leaves_tail() {
            if parent.node == ctx.node
                && self.row.last != Some(open.node)
                && open.node != at.owner
                && edges::absolute_tail(ctx, at.owner)
            {
                self.resume_after_static_tail(open, end, at_cut);
            }
            return;
        }
        let (Some(remaining), Some(sibling)) = (open.remaining_max, parent.children.get(i + 1))
        else {
            return;
        };
        let block = parent.children.get(i).unwrap();
        let child = ctx.arena.borrow(block.fragment);
        let Some(moved) = at.moved_child(ctx, &child) else {
            return;
        };
        // The gap before a moved child can spend part of the maximum.
        // From the third piece on, earlier cuts have already consumed
        // some of the block's unbroken height.
        let origin = end - remaining;
        let at_edge = origin == self.end && at_cut;
        let balancing = self.row.kind.balances();
        let continues = remaining > Z && (self.after.is_none() || open.index > 1);
        let share = if parent.node == ctx.node {
            if !balancing || !at_cut || origin <= self.next_start || origin > self.end {
                return;
            }
            if child.padding.bottom + child.border.bottom > Z {
                self.resume_padded(&child, i, moved, open.index, origin..end);
                return;
            }
            continues
        } else {
            let next = ctx.arena.borrow(sibling.fragment);
            let divisible = leading::divisible(ctx, &next);
            let beside_leaf = ctx.tree.style(next.node).float != FloatSide::None
                && parent.children.get(i + 2).is_some_and(|leaf| {
                    sibling.offset.y == leaf.offset.y
                        && leading::divisible(ctx, &ctx.arena.borrow(leaf.fragment))
                });
            let rest = parent.size.height - bottom(&child, block.offset.y);
            let fits = continues
                && edges::in_flow(ctx, sibling.fragment)
                && remaining + rest <= self.end - self.start;
            // A maximum above the natural height can start limiting the
            // second piece. A whole sibling lifted into the first piece
            // by a negative margin still needs its own break.
            let shortened = balancing
                && !positioned(ctx.tree.style(next.node))
                && open.index == 1
                && remaining > Z
                && (origin < self.end || at_edge)
                && (divisible || sibling.offset.y >= bottom(&child, block.offset.y));
            divisible && ends_block(ctx, parent, i + 1)
                || shortened
                || at_edge
                    && parent.padding.bottom + parent.border.bottom == Z
                    && (divisible || beside_leaf || fits)
        };
        if share {
            self.next_start = self.next_start.max(origin);
        }
    }

    // In a two-track row the gap before a whole child can spend part
    // of the maximum if the earlier boxes and padding fit within the
    // child's height. The trial already accounts for the row limit.
    fn finishes_with_padding(&self, bottom: U, edge: U) -> bool {
        let Some(whole) = self.whole_end else {
            return false;
        };
        let pair = matches!(
            self.purpose,
            CutPurpose::Balance { pair: true, .. }
                | CutPurpose::Place(ColumnPlacement::BalancedTracks { pair: true })
        );
        let height = whole.bottom - self.next_start;
        pair && self.single_row
            && whole.bottom > self.end
            && whole.bottom + edge == bottom
            && self.next_start - self.start + edge <= height
    }

    /// The final whole child moves to the column top. Its sibling
    /// follows the part of the enclosing border box still unspent.
    fn resume_padded(
        &mut self,
        block: &Fragment,
        ordinal: usize,
        moved: usize,
        piece: u32,
        rest: std::ops::Range<U>,
    ) {
        let edge = block.padding.bottom + block.border.bottom;
        let fits = rest.end - rest.start >= edge;
        let at_edge = rest.start == self.end;
        let Some(previous) = self.after else {
            if fits && at_edge && self.finishes_with_padding(rest.end, edge) {
                self.next_start = rest.start;
            }
            return;
        };
        if previous.forced {
            return;
        }
        let before = previous.owner == self.ctx.node && previous.ordinal as usize == ordinal;
        if before && fits {
            self.next_start = rest.start;
            return;
        }
        let Some(leaf) = adjoining_leaf(self.ctx, block, moved) else {
            return;
        };
        let divided = piece > 1 && previous.owner == leaf && previous.ordinal == u32::MAX;
        if !before && !divided {
            return;
        }
        let height = self.end - self.start;
        let top = rest.end - block.size.height;
        let after_full_column = margins::after_full_column(top, self.start..self.end);
        let gap = at_edge && rest.start < rest.end && self.next_start < rest.end - edge;
        // The trailing margin can absorb the break before the end edge.
        let style = self.ctx.tree.style(block.node);
        let margin_absorbs_break = style.min_size[1].is_auto()
            && style.aspect_ratio.is_none()
            && block.children.get(moved).is_some_and(|c| {
                bottom(&self.ctx.arena.borrow(c.fragment), c.offset.y) < block.size.height - edge
            });
        self.capped_gap = gap && !margin_absorbs_break;
        let spend_gap = if at_edge {
            (gap || divided && after_full_column) && edge <= height
        } else {
            divided
                && after_full_column
                && !margins::fills_next_column(
                    self.start..self.end,
                    self.next_start..rest.end,
                    edge,
                )
        };
        if spend_gap {
            self.next_start = rest.start;
        }
    }
}

impl Resume {
    /// The first top-level child whose in-flow content can still contribute.
    pub fn first_child(&self, ctx: &StepContext<'_>, content: &Fragment) -> Option<usize> {
        let at = self.after?;
        // An edit can remove the owner of a recorded break.
        if !ctx.tree.contains(at.owner) {
            return None;
        }
        at.boundary(ctx, content).map(Boundary::start)
    }

    /// The empty continuation stays in the block that broke, but its
    /// origin can depend on the first in-flow sibling after that block.
    pub fn last_read_child(&self, ctx: &StepContext<'_>, content: &Fragment) -> Option<usize> {
        let index = self.first_child(ctx, content)?;
        if !self.after?.leaves_tail() {
            return Some(index);
        }
        content
            .children
            .iter()
            .enumerate()
            .skip(index + 1)
            .find_map(|(i, c)| edges::in_flow(ctx, c.fragment).then_some(i))
    }

    /// A static position follows the preceding block across a soft
    /// break. Its unbroken offset can lie on the wrong side of a
    /// negative margin or an empty continuation.
    pub(crate) fn static_edge(
        &self,
        ctx: &StepContext<'_>,
        column: u32,
        previous: &RecordedColumn,
        pieces: &[PlacedChild],
    ) -> Option<(NodeKey, (u32, U))> {
        let at = self.after?;
        let earlier = column.checked_sub(1)?;
        let last = previous
            .pieces
            .iter()
            .rfind(|c| edges::in_flow(ctx, c.fragment))?;
        let before = ctx.arena.borrow(last.fragment);
        let end = bottom(&before, last.offset.y);
        if at.ordinal == u32::MAX {
            let next = pieces.iter().find(|c| edges::in_flow(ctx, c.fragment))?;
            let piece = ctx.arena.borrow(next.fragment);
            if piece.node != before.node
                || piece.index == 0
                || piece.size.height != Z
                || !ctx.tree.style(piece.node).size[1].is_auto()
            {
                return None;
            }
            // With no height left, only the child continues in overflow.
            if !self.open.iter().any(|b| b.remaining_max == Some(Z)) {
                return Some((piece.node, (column, next.offset.y)));
            }
        } else if at.owner != ctx.node || previous.start + end < self.start {
            return None;
        }
        Some((before.node, (earlier, end)))
    }

    pub(crate) fn remaining_max(&self, node: NodeKey) -> Option<U> {
        self.open.iter().find(|b| b.node == node)?.remaining_max
    }

    pub fn forced(&self) -> bool {
        self.after.is_some_and(|at| at.forced)
    }

    pub(crate) fn divides_end(&self, node: NodeKey) -> bool {
        self.after
            .is_some_and(|at| at.owner == node && at.ordinal == u32::MAX)
    }

    pub(crate) fn continues_after_tail(&self, node: NodeKey) -> bool {
        self.after.is_some_and(Break::leaves_tail)
            && self.forced_end(node) == Some(BlockEnd::Following)
    }

    pub(crate) fn maximum_exhausted(&self, node: NodeKey) -> bool {
        self.open
            .iter()
            .any(|b| b.node == node && b.remaining_max == Some(Z))
    }

    pub(crate) fn forced_end(&self, node: NodeKey) -> Option<BlockEnd> {
        if !self.forced() {
            return None;
        }
        self.open
            .iter()
            .rev()
            .find(|b| b.node == node)
            .map(|b| b.end)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        let after = self.after;
        let words = [
            self.column,
            self.used.raw() as u32,
            self.start.raw() as u32,
            u32::from(after.is_some()),
            after.map_or(0, |at| at.owner.index),
            after.map_or(0, |at| at.owner.generation),
            after.map_or(0, |at| at.ordinal),
            after.map_or(0, |at| u32::from(at.forced)),
        ];
        let open = self.open.iter().flat_map(|b| {
            [
                b.node.index,
                b.node.generation,
                b.index,
                b.end as u32,
                b.remaining_edges.raw() as u32,
                b.remaining_max.map_or(u32::MAX, |v| v.raw() as u32),
            ]
        });
        for word in words.into_iter().chain(open) {
            bytes.extend(word.to_le_bytes());
        }
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() % 4 != 0 {
            return None;
        }
        let words: Vec<u32> = bytes
            .chunks(4)
            .map(|w| u32::from_le_bytes(w.try_into().unwrap()))
            .collect();
        let [column, used, start, has_after, index, generation, ordinal, forced, open @ ..] =
            words.as_slice()
        else {
            return None;
        };
        if open.len() % 6 != 0 {
            return None;
        }
        Some(Self {
            column: *column,
            used: U::from_raw(*used as i32),
            start: U::from_raw(*start as i32),
            after: (*has_after != 0).then_some(Break {
                owner: NodeKey {
                    index: *index,
                    generation: *generation,
                },
                ordinal: *ordinal,
                forced: *forced != 0,
            }),
            open: open
                .chunks_exact(6)
                .map(|e| {
                    Some(OpenBox {
                        remaining_edges: U::from_raw(i32::try_from(e[4]).ok()?),
                        remaining_max: match e[5] {
                            u32::MAX => None,
                            height => Some(U::from_raw(i32::try_from(height).ok()?)),
                        },
                        node: NodeKey {
                            index: e[0],
                            generation: e[1],
                        },
                        index: e[2],
                        end: match e[3] {
                            0 => BlockEnd::InFlow,
                            1 => BlockEnd::Deferred,
                            2 => BlockEnd::Placed,
                            3 => BlockEnd::Following,
                            _ => return None,
                        },
                    })
                })
                .collect::<Option<_>>()?,
        })
    }

    /// Only top-level child ordinals shift when siblings before the
    /// reused tail are inserted or removed.
    pub fn moved(mut self, column: u32, delta: U, root: NodeKey, shift: i64) -> Option<Self> {
        self.column = column;
        self.start = self.start + delta;
        if let Some(at) = self
            .after
            .as_mut()
            .filter(|at| at.owner == root && at.ordinal != u32::MAX)
        {
            let ordinal = i64::from(at.ordinal).checked_add(shift)?;
            // A division of the box itself has no child ordinal.
            if !(0..i64::from(u32::MAX)).contains(&ordinal) {
                return None;
            }
            at.ordinal = ordinal as u32;
        }
        Some(self)
    }

    pub fn moved_from(&self, old: Resume, delta: U, root: NodeKey, shift: i64) -> bool {
        old.moved(self.column, delta, root, shift).as_ref() == Some(self)
    }

    /// The block offset in the unbroken content where the column starts.
    pub fn start(&self) -> U {
        self.start
    }

    /// The first column of the run of top-level children that starts at
    /// `index`, after a column spanner: like a forced break, it keeps the
    /// child's block-start margin.
    pub fn segment(
        ctx: &StepContext<'_>,
        content: &Fragment,
        index: usize,
    ) -> Result<Self, LayoutRefusal> {
        let Some(c) = content.children.get(index) else {
            return Ok(Self::default());
        };
        Ok(Self {
            column: 0,
            used: Z,
            start: c.offset.y - following_margin(ctx, content, c.fragment)?.after_spanner(),
            after: Some(Break {
                owner: content.node,
                ordinal: index as u32,
                forced: true,
            }),
            open: Vec::new(),
        })
    }
}

#[test]
fn a_saved_break_preserves_each_open_blocks_end() {
    for end in [
        BlockEnd::InFlow,
        BlockEnd::Deferred,
        BlockEnd::Placed,
        BlockEnd::Following,
    ] {
        for remaining_max in [None, Some(Z), Some(U::from_raw(160)), Some(U::MAX)] {
            let saved = Resume {
                open: vec![OpenBox {
                    node: NodeKey::default(),
                    index: 1,
                    end,
                    remaining_edges: U::from_raw(96),
                    remaining_max,
                }],
                ..Resume::default()
            };
            let bytes = saved.to_bytes();
            assert_eq!(Resume::from_bytes(&bytes), Some(saved));
            for i in [bytes.len() - 8, bytes.len() - 4] {
                let mut invalid = bytes.clone();
                invalid[i..i + 4].copy_from_slice(&(-2_i32).to_le_bytes());
                assert_eq!(Resume::from_bytes(&invalid), None);
            }
        }
    }
}

#[test]
fn moving_a_recorded_tail_shifts_only_child_ordinals() {
    let root = NodeKey::default();
    let saved = |ordinal| Resume {
        after: Some(Break {
            owner: root,
            ordinal,
            forced: false,
        }),
        ..Resume::default()
    };
    assert!(saved(3).moved_from(saved(2), Z, root, 1));
    assert!(saved(2).moved_from(saved(3), Z, root, -1));
    let division = saved(u32::MAX);
    assert!(division.moved_from(saved(u32::MAX), Z, root, -1));
    assert!(!division.moved_from(saved(u32::MAX - 1), Z, root, 1));
    assert!(!division.moved_from(saved(0), Z, root, -1));
}

//! Items that use their grid row even where another height leaves their width as it is.
use super::*;
use crate::{in_flow, wraps_as_column};

/// Whether a box of this style asks the boxes in it for their widths, and gives `child` a height
/// that follows its own.
fn hands_on_height(parent: &BoxStyle, child: &BoxStyle, calc: &CalcTable) -> bool {
    let row = matches!(parent.display, Display::Flex | Display::InlineFlex)
        && !parent.flex_direction.is_column()
        && parent.flex_wrap == FlexWrap::Nowrap;
    let block = [child.size[1], child.min_size[1], child.max_size[1]];
    !is_given(child.size[0], calc)
        && ((row || parent.display.is_grid_like()) && child.cross_alignment(parent, 1).1
            || block.into_iter().any(|v| v.reads_basis(calc)))
}

fn is_given(length: LengthValue, calc: &CalcTable) -> bool {
    matches!(resolve_length(length, None, calc), Ok(Some(_)))
}

/// Whether a column of this size asks the items in it for their widths.
fn asks_items(track: &GridTrackSize, calc: &CalcTable) -> bool {
    match track {
        GridTrackSize::MinMax(pair) => asks_items(&pair.0, calc) || asks_items(&pair.1, calc),
        GridTrackSize::Length(v) => !is_given(*v, calc),
        GridTrackSize::MinLength(pair) => pair.iter().any(|&v| !is_given(v, calc)),
        _ => true,
    }
}

fn is_vertical_in(parent: &BoxStyle, child: &BoxStyle) -> bool {
    parent.writing.mode.is_vertical() != child.writing.mode.is_vertical()
}

/// Whether the width of `node` always counts as one that its height gives. Chromium counts each
/// column that wraps, and vertical text on a horizontal page, that can read that height and is asked
/// for its width. In a grid with a column of a given width the text may not be asked.
pub fn always_uses_row(tree: &dyn LayoutTree, node: NodeKey) -> bool {
    let style = tree.style(node);
    let calc = tree.calc_table();
    // The hint includes every such box.
    if tree.hints(node).intrinsic_depends_on_block == 0 {
        return false;
    }
    let is_grid = style.display.is_grid_like();
    let container = &style.grid_container;
    let mut columns = style.grid.columns.iter().chain(&container.auto_tracks[0]);
    if is_grid && (container.auto_repeat[0].is_some() || !columns.all(|c| asks_items(c, calc))) {
        return false;
    }
    let uses = |&child: &NodeKey| {
        let inner = tree.style(child);
        if !in_flow(inner) || inner.display == Display::None {
            false
        } else if is_vertical_in(style, inner) {
            is_grid || !inner.size.iter().any(|&v| is_given(v, calc))
        } else {
            hands_on_height(style, inner, calc) && always_uses_row(tree, child)
        }
    };
    wraps_as_column(style) || tree.children(node).iter().any(uses)
}

impl SimpleTree {
    /// Reports the grids above `k` that go by [`always_uses_row`] of an item around `k`, which an
    /// edit of `k` can change while every size stays. Called before the edit and after it.
    pub(super) fn tell_row_users(&self, k: NodeKey, on_crossed: &mut impl FnMut(NodeKey)) {
        if self.hints(k).intrinsic_depends_on_block == 0 {
            return;
        }
        let is_vertical = self
            .parent(k)
            .is_some_and(|p| is_vertical_in(self.style(p), self.style(k)));
        let mut uses = None;
        let mut at = k;
        while let Some(above) = self.parent(at) {
            let style = self.style(above);
            if style.display.is_grid_like() {
                if !*uses.get_or_insert_with(|| is_vertical || always_uses_row(self, k)) {
                    return;
                }
                on_crossed(above);
            }
            let is_text = at == k && is_vertical;
            if !is_text && !hands_on_height(style, self.style(at), &self.calc) {
                return;
            }
            at = above;
        }
    }
}

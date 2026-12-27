//! Where a host draws a `position="fixed"` box, which the scene keeps under the box it is
//! written in.
use crate::{PaintOrder, Snapshot};

/// `PaintOrder.policy`: bit 0 says that only the host makes the node a stacking context.
/// Bit 1 says that the node stays in place while the box that draws it scrolls. The bits
/// above count the ancestors up to that box. They are zero for a node that its parent draws
/// in the usual way, and for a pinned root.
impl PaintOrder {
    pub fn place(pinned: bool, levels: u32) -> u32 {
        u32::from(pinned) << 1 | levels << 2
    }

    pub fn pinned(&self) -> bool {
        self.policy & 2 != 0
    }

    fn levels(&self) -> usize {
        (self.policy >> 2) as usize
    }
}

/// A fixed box that is not drawn as its parent's other children are.
#[derive(Clone, Debug, PartialEq)]
pub struct Fixed {
    pub node: u32,
    /// Whether it stays in place while its holder scrolls. A box that only escapes a
    /// scroller inside its holder moves with the holder's own content.
    pub pinned: bool,
    /// The boxes from its parent to the box that draws it among its own children.
    pub path: Vec<u32>,
}

impl Fixed {
    /// The box that draws it, or none for a root.
    pub fn holder(&self) -> Option<u32> {
        self.path.last().copied()
    }

    /// The child of the holder that it is written in, unless that is the box itself.
    pub fn under(&self) -> Option<u32> {
        self.path.iter().rev().nth(1).copied()
    }
}

impl Snapshot {
    /// The fixed boxes, in the order of their numbers.
    pub fn fixed(&self) -> Vec<Fixed> {
        let placed = self.rows::<PaintOrder>().values().map(|(row, _)| row);
        placed
            .filter(|row| row.policy > 1)
            .map(|row| Fixed {
                node: row.node,
                pinned: row.pinned(),
                path: core::iter::successors(self.parent(row.node), |&id| self.parent(id))
                    .take(row.levels())
                    .collect(),
            })
            .collect()
    }
}

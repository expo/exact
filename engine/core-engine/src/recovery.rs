//! Keyboard focus in a toolbar or a grid: where a key moves it (LLP 1172.011 E6), and where it goes
//! after its control disappears (LLP 1252).
use alloc::vec::Vec;

/// A cell in presentation order. A toolbar has one row and one control per cell.
#[repr(C)]
pub struct FocusCell {
    pub row: u32,
    pub count: u32,
    pub left: f64,
    pub right: f64,
}

/// Which keys move the focus in a group.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GroupKeys {
    /// A toolbar: Left and Right.
    Row,
    /// A toolbar with `aria-orientation="vertical"`: Up and Down.
    Column,
    Grid,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
}

/// The controls around one, as indices in presentation order.
struct Around {
    line: core::ops::Range<usize>,
    /// The control of each row above and below, in the column of the cell.
    above: Vec<usize>,
    below: Vec<usize>,
    total: usize,
}

fn around(cells: &[FocusCell], focused: usize) -> Option<Around> {
    let mut start = 0;
    let cell = cells.iter().find(|c| {
        if focused < start + c.count as usize {
            return true;
        }
        start += c.count as usize;
        false
    })?;
    let slot = focused - start;
    let middle = (cell.left + cell.right) / 2.;
    let mut index = 0;
    let mut above = Vec::new();
    let mut below = Vec::new();
    let mut line = 0..0;
    for row in cells.chunk_by(|a, b| a.row == b.row) {
        let first = index;
        let mut column = None;
        for c in row {
            let count = c.count as usize;
            if column.is_none() && count > 0 && (c.left..=c.right).contains(&middle) {
                column = Some(index + if slot < count { slot } else { 0 });
            }
            index += count;
        }
        if (first..index).contains(&focused) {
            line = first..index;
        } else if let Some(at) = column {
            if index <= focused {
                above.push(at)
            } else {
                below.push(at)
            }
        }
    }
    above.reverse();
    Some(Around {
        line,
        above,
        below,
        total: index,
    })
}

/// Indices in the previous group, in the order the host should try them.
pub fn recovery_order(cells: &[FocusCell], focused: usize) -> Vec<usize> {
    let Some(at) = around(cells, focused) else {
        return Vec::new();
    };
    let mut order = Vec::with_capacity(at.total);
    order.extend(focused + 1..at.line.end);
    order.extend((at.line.start..focused).rev());
    order.extend(at.below);
    order.extend(at.above);
    // A ragged grid may still have controls outside both the row and the column.
    let mut used = alloc::vec![false; at.total];
    used[focused] = true;
    for &i in &order {
        used[i] = true;
    }
    order.extend((0..at.total).filter(|&i| !used[i]));
    order
}

/// The controls that a key moves to, in the order the host should try them (LLP 1172.011 E6).
/// None leaves the key to the focused control. An empty list takes the key and moves nothing.
/// `control` is the Control key, and `rtl` the writing direction of the group.
pub fn key_order(
    cells: &[FocusCell],
    focused: usize,
    keys: GroupKeys,
    step: Step,
    control: bool,
    rtl: bool,
) -> Option<Vec<usize>> {
    let grid = keys == GroupKeys::Grid;
    let ends = matches!(step, Step::Home | Step::End);
    let across = matches!(step, Step::Left | Step::Right);
    if control && !(grid && ends) || !grid && !ends && across == (keys == GroupKeys::Column) {
        return None;
    }
    let at = around(cells, focused)?;
    let line = if control { 0..at.total } else { at.line };
    let (before, after) = (line.start..focused, focused + 1..line.end);
    Some(match step {
        Step::Home => before.collect(),
        Step::End => after.rev().collect(),
        Step::Up if grid => at.above,
        Step::Down if grid => at.below,
        _ => {
            let forward = if across {
                (step == Step::Right) != rtl
            } else {
                step == Step::Down
            };
            // A toolbar goes around at its ends.
            match (forward, grid) {
                (true, true) => after.collect(),
                (true, false) => after.chain(before).collect(),
                (false, true) => before.rev().collect(),
                (false, false) => before.rev().chain(after.rev()).collect(),
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_uses_the_previous_row_then_the_same_control_in_the_column() {
        let cell = |row, count, left, right| FocusCell {
            row,
            count,
            left,
            right,
        };
        let cells = [
            cell(0, 1, 0., 40.),
            cell(0, 2, 40., 200.),
            cell(1, 1, 0., 40.),
            cell(1, 2, 40., 200.),
            cell(1, 1, 200., 240.),
            cell(2, 1, 0., 40.),
            cell(3, 1, 30., 210.),
        ];
        let order = recovery_order(&cells, 5);
        // Removing the row skips its other controls. A short cell offers its first control.
        assert_eq!(&order[..5], &[6, 4, 3, 8, 2]);
        assert!(order.contains(&7));
        assert!(!order.contains(&5));
        assert_eq!(recovery_order(&cells[..2], 1)[0], 2);
        assert_eq!(recovery_order(&cells[..2], 2)[0], 1);
    }

    #[test]
    fn keys_move_by_row_and_column() {
        use GroupKeys::{Column, Grid, Row};
        use Step::{Down, End, Home, Left, Right, Up};
        let cell = |row, count, left, right| FocusCell {
            row,
            count,
            left,
            right,
        };
        let grid = [
            cell(0, 1, 0., 40.),
            cell(0, 2, 40., 200.),
            // This row has no control in the second column.
            cell(1, 1, 0., 40.),
            cell(2, 1, 0., 40.),
            cell(2, 2, 40., 200.),
            cell(2, 1, 200., 240.),
        ];
        let go = |step, control, rtl| key_order(&grid, 6, Grid, step, control, rtl).unwrap();
        assert_eq!(go(Right, false, false), [7]);
        assert_eq!(go(Left, false, false), [5, 4]);
        assert_eq!(go(Right, false, true), [5, 4]);
        assert_eq!(go(Up, false, false), [2]);
        assert!(go(Down, false, false).is_empty());
        assert_eq!(go(Home, false, false), [4, 5]);
        assert_eq!(go(End, false, false), [7]);
        assert_eq!(go(Home, true, false)[0], 0);
        assert_eq!(go(End, true, false)[0], 7);
        assert_eq!(key_order(&grid, 6, Grid, Up, true, false), None);
        assert_eq!(key_order(&grid, 2, Grid, Down, false, false).unwrap(), [6]);

        let bar: Vec<_> = (0..4).map(|_| cell(0, 1, 0., 0.)).collect();
        let go = |keys, step, rtl| key_order(&bar, 1, keys, step, false, rtl);
        assert_eq!(go(Row, Right, false).unwrap(), [2, 3, 0]);
        assert_eq!(go(Row, Left, false).unwrap(), [0, 3, 2]);
        assert_eq!(go(Row, Left, true).unwrap(), [2, 3, 0]);
        assert_eq!(go(Row, Down, false), None);
        assert_eq!(go(Column, Right, false), None);
        assert_eq!(go(Column, Down, true).unwrap(), [2, 3, 0]);
        assert_eq!(go(Column, End, false).unwrap(), [3, 2]);
        assert_eq!(key_order(&bar, 1, Row, Home, true, false), None);
    }
}

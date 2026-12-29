//! Keyboard focus after a control in a toolbar or grid disappears (LLP 1252).
use alloc::vec::Vec;

/// A cell in presentation order. A toolbar has one row and one control per cell.
#[repr(C)]
pub struct FocusCell {
    pub row: u32,
    pub count: u32,
    pub left: f64,
    pub right: f64,
}

/// Indices in the previous group, in the order the host should try them.
pub fn recovery_order(cells: &[FocusCell], focused: usize) -> Vec<usize> {
    let mut start = 0;
    let Some(cell) = cells.iter().find(|c| {
        if focused < start + c.count as usize {
            return true;
        }
        start += c.count as usize;
        false
    }) else {
        return Vec::new();
    };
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
    let mut order = Vec::with_capacity(index);
    order.extend(focused + 1..line.end);
    order.extend((line.start..focused).rev());
    order.extend(below);
    order.extend(above.into_iter().rev());
    // A ragged grid may still have controls outside both the row and the column.
    let mut used = alloc::vec![false; index];
    used[focused] = true;
    for &i in &order {
        used[i] = true;
    }
    order.extend((0..index).filter(|&i| !used[i]));
    order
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
}

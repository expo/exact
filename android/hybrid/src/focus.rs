//! Decode the keyboard group from the Android canvas.
pub(super) fn focus_order(bytes: &[u8], focused: i32, key: i32, options: i32) -> Vec<i32> {
    use exact_core_engine::recovery::{key_order, recovery_order, FocusCell, GroupKeys, Step};
    let Ok(focused) = usize::try_from(focused) else {
        return Vec::new();
    };
    let mut cells = Vec::new();
    let mut previous = None;
    for record in bytes.chunks_exact(16) {
        let word = |at: usize| u32::from_be_bytes(record[at..at + 4].try_into().unwrap());
        let id = word(4);
        if previous != Some(id) {
            cells.push(FocusCell {
                row: word(0),
                count: 0,
                left: f32::from_bits(word(8)) as f64,
                right: f32::from_bits(word(12)) as f64,
            });
            previous = Some(id);
        }
        cells.last_mut().unwrap().count += 1;
    }
    // Android KeyEvent codes. Zero asks for recovery after a revision.
    let order = if key == 0 {
        recovery_order(&cells, focused)
    } else {
        let step = match key {
            19 => Step::Up,
            20 => Step::Down,
            21 => Step::Left,
            22 => Step::Right,
            122 => Step::Home,
            123 => Step::End,
            _ => return Vec::new(),
        };
        let keys = match options & 3 {
            1 => GroupKeys::Column,
            2 => GroupKeys::Grid,
            _ => GroupKeys::Row,
        };
        key_order(
            &cells,
            focused,
            keys,
            step,
            options & 4 != 0,
            options & 8 != 0,
        )
        .unwrap_or_default()
    };
    order.into_iter().map(|i| i as i32).collect()
}

#[test]
fn the_android_focus_records_preserve_rows_columns_and_slots() {
    let record = |row: u32, cell: u32, x: f32| {
        [row, cell, x.to_bits(), (x + 200.).to_bits()]
            .into_iter()
            .flat_map(u32::to_be_bytes)
    };
    let grid: Vec<_> = record(12, 3, 0.)
        .chain(record(12, 4, 200.))
        .chain(record(13, 5, 0.))
        .chain(record(13, 6, 200.))
        .collect();
    assert_eq!(focus_order(&grid, 1, 20, 2), [3]);
    assert_eq!(focus_order(&grid, 1, 123, 6), [3, 2]);
    assert_eq!(focus_order(&grid, 1, 22, 10), [0]);
    assert!(focus_order(&grid, 1, 22, 2).is_empty());
    let focus_order = |cells: &[u8], index| focus_order(cells, index, 0, 0);
    assert!(focus_order(&grid, -1).is_empty());
    assert_eq!(focus_order(&grid, 1), [0, 3, 2]);
    let bar: Vec<_> = (3..7).flat_map(|id| record(0, id, 0.)).collect();
    assert_eq!(focus_order(&bar, 2), [3, 1, 0]);
    assert_eq!(focus_order(&bar[..48], 2), [1, 0]);
    assert_eq!(focus_order(&bar, 1), [2, 3, 0]);
    let pairs: Vec<_> = [1, 1, 2, 2]
        .into_iter()
        .flat_map(|id| record(id, id, 0.))
        .collect();
    assert_eq!(focus_order(&pairs, 1), [0, 3, 2]);
}

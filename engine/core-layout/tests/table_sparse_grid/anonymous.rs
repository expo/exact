//! Parts of a table that are blocks in its anonymous cells.
use super::{boxes, mounted, px, rects, rule, site};
use exact_core::{
    layout_seam::LayoutKind::{Container, Table, TableBody, TableCell, TableRow},
    style_ir::{Display, StylePropId as P, StyleValue},
};

/// A block row or row group of a table lies in an anonymous cell, so the percentages of the columns
/// in it widen no table around it. The numbers are those of both browsers compared.
#[test]
fn column_percentages_in_a_block_row_do_not_widen_its_table() {
    let block = [rule(P::DISPLAY, StyleValue::Display(Display::Block))];
    let share = [rule(P::WIDTH, StyleValue::Percent(2000))];
    let content = [px(P::WIDTH, 30), px(P::HEIGHT, 10)];
    let parts = |group, row| {
        [
            (None, Container, &[][..], 1),
            (Some(0), Table, &[], 1),
            (Some(1), TableBody, group, 1),
            (Some(2), TableRow, row, 1),
            (Some(3), TableCell, &share[..], 1),
            (Some(4), Container, &content[..], 1),
            (Some(3), TableCell, &[], 1),
            (Some(6), Container, &content, 1),
        ]
    };
    let (mut session, slots) = mounted(&parts(&[], &[]));
    // In the table's own row, 20% of its width are the 32 px of the first cell.
    for (group, row, width) in [
        (&[][..], &block[..], 74),
        (&block, &[], 74),
        (&[], &[], 166),
        (&block, &[], 74),
        (&[], &block, 74),
    ] {
        session
            .turn(|t| {
                t.set_layout_style(slots[2], site(group))?;
                t.set_layout_style(slots[3], site(row))
            })
            .unwrap();
        let fresh = boxes(&parts(group, row));
        assert_eq!(fresh[1].width, width * 64, "{group:?} {row:?}");
        assert_eq!(rects(&session, &slots), fresh, "{group:?} {row:?}");
    }
}

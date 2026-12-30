//! Cells over several rows in a table whose height a container gives.
use super::{boxes, mounted, px, rects, rule, site};
use exact_core::{
    layout_seam::LayoutKind::{self, Container, Table, TableBody, TableCell, TableRow},
    style_ir::{Display, FlexDirection, StylePropId as P, StyleRule, StyleValue},
};

type Part<'a> = (Option<usize>, LayoutKind, &'a [StyleRule], u32);

/// A row of 40 px, and two empty rows beside a cell of 40 px. In a column the table has the height
/// that the column gives it, as in Chromium and Firefox, and the first row is as high as in Chromium.
#[test]
fn a_cell_over_two_rows_does_not_make_a_table_in_a_column_higher() {
    fn page<'a>(
        around: &'a [StyleRule],
        table: &'a [StyleRule],
        cell: &'a [StyleRule],
    ) -> [Part<'a>; 9] {
        [
            (None, Container, around, 1),
            (Some(0), Table, table, 1),
            (Some(1), TableBody, &[], 1),
            (Some(2), TableRow, &[], 1),
            (Some(3), TableCell, cell, 1),
            (Some(1), TableBody, &[], 1),
            (Some(5), TableRow, &[], 1),
            (Some(6), TableCell, cell, 2),
            (Some(5), TableRow, &[], 1),
        ]
    }
    let flex = |direction| {
        [
            rule(P::DISPLAY, StyleValue::Display(Display::Flex)),
            rule(P::FLEX_DIRECTION, StyleValue::FlexDirection(direction)),
            px(P::HEIGHT, 200),
        ]
    };
    let [column, row] = [FlexDirection::Column, FlexDirection::Row].map(flex);
    let grow = rule(P::FLEX_GROW, StyleValue::Factor(1f32.to_bits()));
    let cell = [px(P::HEIGHT, 40)];
    for (table, expected) in [
        (vec![], [86, 76]),
        (vec![px(P::HEIGHT, 120)], [120, 108]),
        (vec![grow], [200, 184]),
    ] {
        let in_column = boxes(&page(&column, &table, &cell));
        let found = [in_column[1].height, in_column[3].height].map(|height| height / 64);
        assert_eq!(found, expected);
        assert_eq!(in_column[1].height % 64, 0);
        // The container turns into a row and back.
        let (mut session, slots) = mounted(&page(&column, &table, &cell));
        for around in [&row, &column] {
            session
                .turn(|t| t.set_layout_style(slots[0], site(around)))
                .unwrap();
            let fresh = boxes(&page(around, &table, &cell));
            assert_eq!(rects(&session, &slots), fresh);
        }
    }
}

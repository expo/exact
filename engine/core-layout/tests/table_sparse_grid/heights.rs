//! The heights of table cells (LLP 1186.000 S12.3).
use super::{boxes, mounted, px, rects, rule, site, Constraints, StyleSite};
use exact_core::{
    layout_seam::LayoutKind::{self, Container, Table, TableBody, TableCell, TableRow},
    style_ir::{StylePropId as P, StyleRule, StyleValue},
};

type Part<'a> = (Option<usize>, LayoutKind, &'a [StyleRule], u32);

/// A cell with a percentage height in a table without a height is as high as its row, as in
/// Chromium and Firefox. Its padding of 1 px does not come on top.
#[test]
fn a_cell_with_a_percentage_height_is_as_high_as_its_row() {
    let content = [px(P::WIDTH, 9), px(P::HEIGHT, 10)];
    fn page<'a>(cell: &'a [StyleRule], content: &'a [StyleRule]) -> [Part<'a>; 6] {
        [
            (None, Container, &[], 1),
            (Some(0), Table, &[], 1),
            (Some(1), TableBody, &[], 1),
            (Some(2), TableRow, &[], 1),
            (Some(3), TableCell, cell, 1),
            (Some(4), Container, content, 1),
        ]
    }
    let (mut session, slots) = mounted(&page(&[], &content));
    for percent in [10_000, 9_000] {
        let cell = [rule(P::HEIGHT, StyleValue::Percent(percent))];
        let fresh = boxes(&page(&cell, &content));
        assert_eq!([fresh[3].height, fresh[4].height], [12 * 64; 2]);
        assert_eq!(fresh[5].y, 64);
        session
            .turn(|t| t.set_layout_style(slots[4], site(&cell)))
            .unwrap();
        assert_eq!(rects(&session, &slots), fresh);
    }
}

/// Rows in a table without a cell have no spacing between them, so that the table is 0 px
/// high, as in Chromium and Firefox. The spacing comes and goes with the first cell.
#[test]
fn rows_without_a_cell_have_no_spacing() {
    let page: [Part; 6] = [
        (None, Container, &[], 1),
        (Some(0), Table, &[], 1),
        (Some(1), TableBody, &[], 1),
        (Some(2), TableRow, &[], 1),
        (Some(2), TableRow, &[], 1),
        (Some(4), TableCell, &[], 1),
    ];
    let (mut session, mut slots) = mounted(&page[..5]);
    let empty = rects(&session, &slots);
    assert_eq!([empty[0].height, empty[1].height, empty[4].y], [0; 3]);
    let cell = session
        .turn(|t| {
            let none = Constraints::default();
            t.layout_node("", Some(slots[4]), TableCell, none, StyleSite::default())
        })
        .unwrap();
    slots.push(cell);
    let filled = rects(&session, &slots);
    assert_eq!(filled, boxes(&page));
    assert_eq!([filled[1].height, filled[4].y], [8 * 64, 2 * 64]);
    session.turn(|t| t.remove(cell)).unwrap();
    slots.pop();
    assert_eq!(rects(&session, &slots), empty);
}

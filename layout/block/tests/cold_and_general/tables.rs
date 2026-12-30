//! Tables that a block aligns, with Chromium's boxes. Firefox does not align the children of a
//! block.
use super::*;

/// A flex column with a block, a table in it, and a cell of 30% with 12 pixels of content.
fn page(items: AlignSelf, make: impl Fn(&mut BoxStyle)) -> Node {
    let mut cell = style(Display::Block);
    cell.size[0] = LengthValue::from_basis_points(3000);
    exact_layout_grid::set_part_sizes(BoxPart::TableCell, &CalcTable::default(), &mut cell);
    let mut table = style(Display::Table);
    exact_layout_grid::set_table_tracks(1, [2.; 2], &mut table);
    // As the driver marks a table in a flex container, a grid or a cell.
    table.part = Some(BoxPart::NestedTable);
    make(&mut table);
    let mut inner = style(Display::Block);
    inner.size = [px(12.), px(5.)];
    let table = node(table, vec![node(cell, vec![node(inner, vec![])])]);
    let mut around = style(Display::Block);
    around.grid_container.justify_items = GridAlignment::Standard(items);
    let mut column = style(Display::Flex);
    column.flex_direction = FlexDirection::Column;
    node(column, vec![node(around, vec![table])])
}

type Case = (AlignSelf, fn(&mut BoxStyle), [f32; 2]);

/// The table's left edge and width. A percentage column makes the table wider than its content,
/// also where the table fits it, and a table that stretches fills the block between its margins.
const CASES: [Case; 12] = [
    (AlignSelf::End, |_| (), [276., 44.]),
    (AlignSelf::Center, |_| (), [138., 44.]),
    (
        AlignSelf::Stretch,
        |s| s.grid_item.justify_self = GridAlignment::Standard(AlignSelf::Start),
        [0., 44.],
    ),
    (AlignSelf::Stretch, |_| (), [0., 320.]),
    (
        AlignSelf::Stretch,
        |s| s.max_size[0] = LengthValue::Percent(0.5),
        [0., 160.],
    ),
    (AlignSelf::Stretch, |s| s.max_size[0] = px(5.), [0., 16.]),
    (
        AlignSelf::Stretch,
        |s| s.min_size[0] = LengthValue::Keyword(SizeKeyword::MaxContent),
        [0., 320.],
    ),
    (
        AlignSelf::Stretch,
        |s| {
            s.min_size[0] = LengthValue::Keyword(SizeKeyword::MinContent);
            s.max_size[0] = px(90.);
        },
        [0., 90.],
    ),
    (
        AlignSelf::Stretch,
        |s| s.size[0] = LengthValue::Keyword(SizeKeyword::MaxContent),
        [0., 16.],
    ),
    (
        AlignSelf::Stretch,
        |s| s.size[0] = LengthValue::Keyword(SizeKeyword::FitContent),
        [0., 44.],
    ),
    // An automatic margin takes the room instead (CSS Box Alignment 3 §6.1). Chromium stretches it.
    (
        AlignSelf::Stretch,
        |s| s.margin[3] = LengthValue::Auto,
        [276., 44.],
    ),
    (
        AlignSelf::Stretch,
        |s| (s.margin[1], s.margin[3]) = (px(10.), px(10.)),
        [10., 300.],
    ),
];

#[test]
fn a_block_aligns_a_table_with_percentage_columns() {
    for (items, make, [x, width]) in CASES {
        assert_boxes(
            page(items, make),
            &[
                [0., 0., 320., 9.],
                [0., 0., 320., 9.],
                [x, 0., width, 9.],
                [2., 2., width - 4., 5.],
                [0., 0., 12., 5.],
            ],
        );
    }
}

#[test]
fn a_table_follows_the_alignment_of_its_block() {
    for (from, make, _) in CASES {
        for (to, _, _) in CASES {
            let edited = page(to, |_| ()).2[0].0.clone();
            assert_edit(page(from, make), &[0], edited);
        }
    }
}

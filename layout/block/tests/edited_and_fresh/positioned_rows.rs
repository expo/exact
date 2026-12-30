//! A positioned row of a static table contains the absolute boxes in its cells, so the table lays
//! them out. The tree has the row and its cells next to each other in the table: only the mark on a
//! cell tells that the table asks, and not a box further out.
use super::*;

fn block() -> BoxStyle {
    style(Display::Block)
}

fn popup(inside: Vec<Node>) -> Node {
    let mut s = block();
    s.position = Position::Absolute;
    node(s, inside)
}

/// A table with a positioned row and a cell with this inside.
fn table(inside: Vec<Node>) -> Node {
    let part = |part| {
        let mut s = block();
        s.part = Some(part);
        s.grid_item.placement = [[GridLine::Line(1), GridLine::Span(1)]; 2];
        s
    };
    let (mut row, mut cell) = (part(BoxPart::TableRow), part(BoxPart::TableCell));
    row.position = Position::Relative;
    cell.positioned_flags = BoxStyle::ROW_CONTAINS[0];
    let parts = vec![node(row, vec![]), node(cell, inside)];
    node(grid(Display::Table, 1), parts)
}

/// A move elsewhere in the page has the turn look for the box that asks for the popup. The box
/// that moves is empty, so that nothing else has the table laid out again.
#[test]
fn a_text_in_a_popup_changes_as_another_box_moves() {
    // 0 page > { 1 list > 2, 3 list, 4 > 5 table > { 6 row, 7 cell > 8 popup > 9 text } }
    let mut half = popup(vec![text(block(), 3)]);
    half.0.size[0] = LengthValue::Percent(0.5);
    let empty = || node(block(), vec![]);
    let lists = [node(block(), vec![empty()]), empty()];
    let around = node(block(), vec![table(vec![half])]);
    let page = node(block(), [&lists[..], &[around]].concat());
    let turn = Edit::AtOnce(vec![Edit::Move(2, 3, 0), Edit::Text(9, 1)]);
    assert_fresh(page, &[turn]);
}

/// As `a_box_put_into_an_absolute_box_that_moved_reaches_the_host`: the page asked for the popup,
/// and the table asks for it once it is in the cell.
#[test]
fn a_box_put_into_a_popup_that_moved_to_a_cell_reaches_the_host() {
    // 0 page > { 1 > 2 > 3 popup > 4 line, 5 table > { 6 row, 7 cell > 8 line } }
    for moved in [3, 2] {
        let line = || node(block(), vec![]);
        let old = node(block(), vec![node(block(), vec![popup(vec![line()])])]);
        let page = node(block(), vec![old, table(vec![line()])]);
        let edits = vec![Edit::Move(moved, 7, 0), Edit::Move(8, 3, 0)];
        assert_fresh(page, &[Edit::AtOnce(edits)]);
    }
}

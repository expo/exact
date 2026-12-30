//! One automatic column beside a fixed one. A column that stretches takes the room, and only what
//! an item cannot shrink below makes it wider (CSS Grid 2 §6.6, §12.8).
use super::implicit_column::{assert_cold, box_of};
use super::*;

/// 70 beside the automatic column, which has a room of 250.
fn beside(automatic: GridTrackSize) -> BoxStyle {
    let mut grid = style(Display::Grid);
    grid.grid.columns = vec![GridTrackSize::Length(px(70.)), automatic];
    grid
}

/// Its content widths are up to the general solver: it holds a text with a ratio.
fn declining(s: BoxStyle) -> Node {
    let mut ratio = style(Display::Block);
    ratio.size[1] = px(10.);
    ratio.aspect_ratio = Some(AspectRatio::new(4., 1.));
    node(s, vec![text(ratio), box_of(300., 6.)])
}

fn shrinkable() -> BoxStyle {
    let mut item = style(Display::Block);
    item.min_size[0] = px(0.);
    item
}

/// `item`, and below it an empty box as wide as the column, whose width is `column`.
#[track_caller]
fn assert_page(grid: BoxStyle, item: impl Fn() -> Node, [x, width]: [f32; 2], column: f32) {
    let page = || {
        let empty = || node(shrinkable(), vec![]);
        node(grid.clone(), vec![empty(), item(), empty(), empty()])
    };
    let boxes = boxes(&solve(&page(), 1));
    assert_eq!(boxes[2], [x, 0., width, 16.]);
    assert_eq!(boxes.last(), Some(&[70., 16., column, 0.]));
    assert_boxes(page(), &boxes);
}

/// Neither asks an item for its content widths, which here would leave the grid to the general
/// solver.
#[test]
fn the_column_beside_a_bar_asks_nothing_of_an_item_that_can_shrink() {
    let clipping = BoxStyle {
        overflow: [Overflow::Hidden; 2],
        ..style(Display::Block)
    };
    let mut spaced = shrinkable();
    spaced.margin[1] = px(20.);
    let mut narrow = shrinkable();
    narrow.min_size[0] = px(250.);
    for (item, width) in [
        (shrinkable(), 250.),
        (clipping, 250.),
        (spaced, 230.),
        (narrow, 250.),
    ] {
        let grid = beside(GridTrackSize::Auto);
        assert_page(grid.clone(), || declining(item.clone()), [70., width], 250.);
        let bar = node(shrinkable(), vec![]);
        assert_cold(&node(grid, vec![bar, declining(item)]));
    }
}

/// A heading over both columns.
#[test]
fn a_box_over_both_columns_asks_nothing_either() {
    let mut heading = shrinkable();
    heading.grid_item.placement[0] = [GridLine::Line(1), GridLine::Line(-1)];
    let page = || {
        let items = vec![
            declining(heading.clone()),
            box_of(10., 10.),
            declining(shrinkable()),
        ];
        node(beside(GridTrackSize::Auto), items)
    };
    assert_cold(&page());
    let boxes = boxes(&solve(&page(), 1));
    assert_eq!(boxes[1], [0., 0., 320., 16.]);
    assert_boxes(page(), &boxes);
}

/// What the item cannot shrink below, and a column that does not take the room.
#[test]
fn the_column_beside_a_bar_follows_what_an_item_needs() {
    let wide = |s: BoxStyle| move || node(s.clone(), vec![box_of(300., 16.)]);
    let narrow = || node(shrinkable(), vec![box_of(30., 16.)]);
    let auto = || beside(GridTrackSize::Auto);
    assert_page(auto(), wide(style(Display::Block)), [70., 300.], 300.);
    let mut least = shrinkable();
    least.min_size[0] = px(260.);
    assert_page(auto(), wide(least), [70., 260.], 260.);
    let mut spaced = shrinkable();
    spaced.min_size[0] = px(240.);
    spaced.margin[3] = px(20.);
    assert_page(auto(), wide(spaced), [90., 240.], 260.);
    let content = (GridTrackSize::MinContent, GridTrackSize::Auto);
    let content = beside(GridTrackSize::MinMax(Box::new(content)));
    assert_page(content, wide(shrinkable()), [70., 300.], 300.);
    let mut start = auto();
    start.justify_content = JustifyContent::Start;
    assert_page(start, narrow, [70., 30.], 30.);
}

/// In Chromium and Firefox the boxes are the same.
#[test]
fn only_an_automatic_maximum_takes_the_room() {
    use GridTrackSize::{Auto, FitContent, Fr, Length, MinContent, MinMax};
    let minmax = |min, max| MinMax(Box::new((min, max)));
    let fixed = |width| Length(px(width));
    let percent = || Length(LengthValue::Percent(0.25));
    let page = |width, columns, item: BoxStyle| {
        let mut grid = style(Display::Grid);
        grid.size[0] = px(width);
        grid.grid.columns = columns;
        let words = node(item, vec![text(style(Display::Block))]);
        node(grid, vec![box_of(0., 10.), words])
    };
    for (width, columns, item, [x, column, height]) in [
        (200., vec![percent(), Auto], shrinkable(), [50., 150., 32.]),
        (220., vec![Fr(1.), Auto], shrinkable(), [20., 200., 16.]),
        (
            300.,
            vec![fixed(60.), FitContent(px(100.))],
            shrinkable(),
            [60., 100., 48.],
        ),
        (
            300.,
            vec![fixed(60.), minmax(Auto, fixed(100.))],
            shrinkable(),
            [60., 100., 48.],
        ),
        (
            140.,
            vec![fixed(60.), minmax(fixed(100.), Auto)],
            style(Display::Block),
            [60., 100., 48.],
        ),
        (
            300.,
            vec![fixed(60.), minmax(Auto, MinContent)],
            shrinkable(),
            [60., 40., 80.],
        ),
    ] {
        let expected = [
            [0., 0., width, height],
            [0., 0., 0., 10.],
            [x, 0., column, height],
            [0., 0., column, height],
        ];
        assert_boxes(page(width, columns, item), &expected);
    }
}

#[test]
fn a_box_over_both_columns_widens_the_one_that_takes_the_room() {
    let mut heading = shrinkable();
    heading.min_size[0] = px(400.);
    heading.grid_item.placement[0] = [GridLine::Line(1), GridLine::Line(-1)];
    let items = vec![
        node(heading, vec![]),
        box_of(0., 10.),
        node(shrinkable(), vec![]),
    ];
    let expected = [
        [0., 0., 320., 10.],
        [0., 0., 400., 0.],
        [0., 0., 0., 10.],
        [70., 0., 330., 10.],
    ];
    assert_boxes(node(beside(GridTrackSize::Auto), items), &expected);
}

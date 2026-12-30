//! A grid with one automatic column beside a bar. While each item can shrink to the room beside
//! the bar, the column follows none of their content; an edit can change that.
use super::*;

const GRID: usize = 1;
const ITEM: usize = 3;
const TEXT: usize = 4;
const BOX: usize = 5;

/// 220 px beside the bar, and below a text that takes the column's width.
fn page(grid: &BoxStyle, item: &BoxStyle) -> Node {
    let content = vec![
        text(style(Display::Block), 2),
        node(sized(px(30.), px(10.)), vec![]),
    ];
    let line = |words| text(style(Display::Block), words);
    let below = [style(Display::Block), items()[0].clone()].map(|s| text(s, 7));
    let mut items = vec![line(1), node(item.clone(), content)];
    items.extend(below);
    let grid = node(grid.clone(), items);
    node(sized(px(300.), LengthValue::Auto), vec![grid])
}

fn grids() -> [BoxStyle; 3] {
    let beside = |automatic| {
        let mut grid = style(Display::Grid);
        grid.grid.columns = vec![GridTrackSize::Length(px(80.)), automatic];
        grid
    };
    let content = (GridTrackSize::MinContent, GridTrackSize::Auto);
    let start = BoxStyle {
        justify_content: JustifyContent::Start,
        ..beside(GridTrackSize::Auto)
    };
    let content = beside(GridTrackSize::MinMax(Box::new(content)));
    [beside(GridTrackSize::Auto), start, content]
}

fn items() -> [BoxStyle; 6] {
    let least = |width| {
        let mut item = style(Display::Block);
        item.min_size[0] = px(width);
        item
    };
    let (mut spaced, mut fitted, mut over_both) = (least(180.), least(0.), least(0.));
    spaced.margin[1] = px(60.);
    fitted.grid_item.justify_self = GridAlignment::Standard(AlignSelf::Start);
    over_both.grid_item.placement[0] = [GridLine::Line(1), GridLine::Line(-1)];
    let plain = style(Display::Block);
    [least(0.), plain, least(250.), spaced, fitted, over_both]
}

#[test]
fn the_column_beside_a_bar_follows_what_its_item_needs() {
    let width = |width| Edit::Style(0, sized(px(width), LengthValue::Auto));
    let holds = |width| Edit::Style(BOX, sized(px(width), px(10.)));
    for grid in &grids() {
        for before in &items() {
            for after in &items() {
                let edits = [
                    Edit::Text(TEXT, 8),
                    holds(400.),
                    Edit::Style(ITEM, after.clone()),
                    holds(30.),
                    width(200.),
                    Edit::Text(TEXT, 1),
                    holds(230.),
                    Edit::Style(ITEM, before.clone()),
                    width(300.),
                    holds(400.),
                    Edit::Text(TEXT, 5),
                ];
                assert_fresh(page(grid, before), &edits);
            }
        }
    }
}

#[test]
fn a_column_beside_a_bar_stops_or_begins_to_take_the_room() {
    let [takes, ..] = grids();
    let [item, ..] = items();
    for other in &grids()[1..] {
        let edits = [
            Edit::Text(TEXT, 8),
            Edit::Style(GRID, other.clone()),
            Edit::Text(TEXT, 1),
            Edit::Style(GRID, takes.clone()),
            Edit::Text(TEXT, 9),
        ];
        assert_fresh(page(&takes, &item), &edits);
    }
}

/// Its place is the column's, and its width is still its content's.
#[test]
fn a_text_that_stands_at_the_start_of_the_column_is_as_wide_as_its_words() {
    let [grid, ..] = grids();
    let [.., fitted, _] = items();
    let grid = node(grid, vec![text(style(Display::Block), 1), text(fitted, 2)]);
    let page = node(sized(px(300.), LengthValue::Auto), vec![grid]);
    let width = |width| Edit::Style(0, sized(px(width), LengthValue::Auto));
    let edits = [1, 4, 9, 2].map(|words| Edit::Text(ITEM, words));
    assert_fresh(page.clone(), &edits);
    let [first, second, third, fourth] = edits;
    let resized = [width(200.), first, second, width(280.), third, fourth];
    assert_fresh(page, &resized);
}

#[test]
fn an_edit_in_an_item_beside_a_bar_does_not_reach_the_grid() {
    let [grid, ..] = grids();
    let [item, ..] = items();
    let edits = [3, 1, 4, 2].map(|words| Edit::Text(TEXT, words));
    let [work, _] = assert_fresh(page(&grid, &item), &edits);
    assert_eq!(work[1..], [4; 4]);
}

/// One item can shrink, and the other needs the width of its longest word. The column follows
/// that word, and so does the first item in it.
#[test]
fn an_edit_shows_beside_an_item_that_needs_its_longest_word() {
    let [grid, ..] = grids();
    let [shrinks, needs_word, ..] = items();
    let [unbroken, broken] = wrapping_columns::UNBROKEN;
    for [first, second] in [[&shrinks, &needs_word], [&needs_word, &shrinks]] {
        let bar = || text(style(Display::Block), 1);
        let item = |s: &BoxStyle| node(s.clone(), vec![text(style(Display::Block), 2)]);
        let items = vec![bar(), item(first), bar(), item(second)];
        let page = vec![node(grid.clone(), items)];
        let page = node(sized(px(120.), LengthValue::Auto), page);
        let edits: Vec<_> = [unbroken, 3, broken, 1, unbroken, 2]
            .into_iter()
            .flat_map(|words| [Edit::Text(4, words), Edit::Text(7, words)])
            .collect();
        assert_fresh(page, &edits);
    }
}

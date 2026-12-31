//! Row items that grow and have boxes in them: the flex base size is the width of their content,
//! and so is the automatic minimum, by its longest word (CSS Flexbox 1 §4.5, §9.2). The boxes are
//! those of Chromium and Firefox.
use super::implicit_column::{assert_cold_with_flex, box_of};
use super::*;

fn row(width: f32) -> BoxStyle {
    let mut s = style(Display::Flex);
    s.size[0] = px(width);
    s
}

fn growing(display: Display) -> BoxStyle {
    BoxStyle {
        flex_grow: 1.,
        ..style(display)
    }
}

fn block() -> BoxStyle {
    growing(Display::Block)
}

fn words() -> Node {
    text(style(Display::Block))
}

/// A box of this width that does not shrink.
fn rigid(width: f32) -> Node {
    let mut item = box_of(width, 10.);
    item.0.flex_shrink = 0.;
    item
}

#[track_caller]
fn assert_in_place(page: impl Fn() -> Node, expected: &[[f32; 4]]) {
    assert_cold_with_flex(&page());
    assert_boxes(page(), expected);
}

/// Two items in a row, one with the words and one with a box of 40 by 10.
#[track_caller]
fn assert_pair(
    row: BoxStyle,
    items: [BoxStyle; 2],
    outer: [f32; 2],
    [first, second]: [[f32; 2]; 2],
) {
    let page = || {
        let [a, b] = items.clone();
        node(
            row.clone(),
            vec![node(a, vec![words()]), node(b, vec![rigid(40.)])],
        )
    };
    let [width, height] = outer;
    assert_in_place(
        page,
        &[
            [0., 0., width, height],
            [0., 0., first[1], height],
            [0., 0., first[1], height],
            [second[0], 0., second[1], height],
            [0., 0., 40., 10.],
        ],
    );
}

#[test]
fn items_share_the_room_that_their_content_leaves() {
    let share = |grow| BoxStyle {
        flex_grow: grow,
        ..block()
    };
    let spaced = BoxStyle {
        gap: [px(20.), px(0.)],
        ..row(320.)
    };
    let whole = [320., 16.];
    assert_pair(
        row(320.),
        [share(1.), share(1.)],
        whole,
        [[0., 240.], [240., 80.]],
    );
    assert_pair(
        row(320.),
        [share(0.5), share(0.25)],
        whole,
        [[0., 240.], [240., 60.]],
    );
    assert_pair(
        spaced,
        [share(1.), share(1.)],
        whole,
        [[0., 230.], [250., 70.]],
    );
    let thirds = [[0., 253.328125], [253.328125, 66.671875]];
    assert_pair(row(320.), [share(2.), share(1.)], whole, thirds);
    let beside = || node(row(320.), vec![node(block(), vec![words()]), rigid(40.)]);
    let expected = [
        [0., 0., 320., 16.],
        [0., 0., 280., 16.],
        [0., 0., 280., 16.],
        [280., 0., 40., 10.],
    ];
    assert_in_place(beside, &expected);
}

#[test]
fn items_shrink_to_the_longest_word_in_them() {
    let both = || [block(), block()];
    assert_pair(row(180.), both(), [180., 32.], [[0., 140.], [140., 40.]]);
    assert_pair(row(60.), both(), [60., 80.], [[0., 40.], [40., 40.]]);
    let page = |mut first: BoxStyle, width, inside: f32| {
        first.flex_grow = 1.;
        let items = vec![
            node(first, vec![rigid(inside)]),
            node(block(), vec![words()]),
        ];
        node(row(width), items)
    };
    let mut held = block();
    held.flex_shrink = 0.;
    let expected = [
        [0., 0., 180., 48.],
        [0., 0., 100., 48.],
        [0., 0., 100., 10.],
        [100., 0., 80., 48.],
        [0., 0., 80., 48.],
    ];
    assert_in_place(|| page(held.clone(), 180., 100.), &expected);
    let mut least = block();
    least.min_size[0] = px(100.);
    let expected = [
        [0., 0., 150., 80.],
        [0., 0., 100., 80.],
        [0., 0., 40., 10.],
        [100., 0., 50., 80.],
        [0., 0., 50., 80.],
    ];
    assert_in_place(|| page(least.clone(), 150., 40.), &expected);
}

#[test]
fn a_maximum_and_clipped_content_limit_an_item_that_grows() {
    let mut most = block();
    most.max_size[0] = px(90.);
    let shares = [[0., 90.], [90., 230.]];
    assert_pair(row(320.), [most, block()], [320., 48.], shares);
    let mut clipped = block();
    clipped.overflow = [Overflow::Hidden; 2];
    let shares = [[0., 20.], [20., 40.]];
    assert_pair(row(60.), [clipped, block()], [60., 80.], shares);
}

#[test]
fn a_padded_item_shrinks_by_its_content() {
    let page = || {
        let mut padded = block();
        padded.padding = [0., 10., 0., 10.].map(px);
        padded.margin[3] = px(5.);
        let items = vec![node(padded, vec![words()]), node(block(), vec![rigid(40.)])];
        node(row(180.), items)
    };
    let expected = [
        [0., 0., 180., 48.],
        [5., 0., 135., 48.],
        [10., 0., 115., 48.],
        [140., 0., 40., 48.],
        [0., 0., 40., 10.],
    ];
    assert_in_place(page, &expected);
}

#[test]
fn rows_and_grids_grow_and_shrink_in_a_row() {
    let mut grid = growing(Display::Grid);
    grid.grid.columns = vec![GridTrackSize::Auto, GridTrackSize::Auto];
    for (inside, second) in [(growing(Display::Flex), 40.), (grid, 60.)] {
        let page = |width| {
            let inside = node(inside.clone(), vec![rigid(40.), words()]);
            node(row(width), vec![inside, rigid(40.)])
        };
        let last = if second == 40. { 200. } else { 220. };
        let wide = [
            [0., 0., 320., 16.],
            [0., 0., 280., 16.],
            [0., 0., 40., 10.],
            [second, 0., last, 16.],
            [280., 0., 40., 10.],
        ];
        assert_in_place(|| page(320.), &wide);
        let narrow = [
            [0., 0., 140., 80.],
            [0., 0., 100., 80.],
            [0., 0., 40., 10.],
            [40., 0., 60., 80.],
            [100., 0., 40., 10.],
        ];
        assert_in_place(|| page(140.), &narrow);
    }
}

/// An item with the words beside one with a box of 40px, both growing in a row that grows beside
/// a third item. The words take one line, two or five.
#[test]
fn a_row_that_grows_shares_its_width_among_items_that_grow() {
    for display in [Display::Block, Display::Flex, Display::Grid] {
        for (width, height, inner, item, last) in [
            (400., 16., 310., 235., 90.),
            (200., 32., 180., 140., 20.),
            (90., 80., 80., 40., 20.),
        ] {
            let page = || {
                let items = vec![
                    node(growing(display), vec![words()]),
                    node(block(), vec![rigid(40.)]),
                ];
                node(
                    row(width),
                    vec![
                        node(growing(Display::Flex), items),
                        node(block(), vec![rigid(20.)]),
                    ],
                )
            };
            // A row leaves the words as wide as they are.
            let text = if display == Display::Flex {
                f32::min(item, 200.)
            } else {
                item
            };
            assert_in_place(
                page,
                &[
                    [0., 0., width, height],
                    [0., 0., inner, height],
                    [0., 0., item, height],
                    [0., 0., text, height],
                    [item, 0., inner - item, height],
                    [0., 0., 40., 10.],
                    [inner, 0., last, height],
                    [0., 0., 20., 10.],
                ],
            );
        }
    }
}

/// A button is such a column in many style sheets.
#[test]
fn a_column_that_wraps_to_one_line_stands_beside_an_item_that_grows() {
    let page = || {
        let mut button = style(Display::Flex);
        button.flex_direction = FlexDirection::Column;
        button.flex_wrap = FlexWrap::Wrap;
        let items = vec![node(block(), vec![words()]), node(button, vec![rigid(60.)])];
        node(row(320.), items)
    };
    let expected = [
        [0., 0., 320., 16.],
        [0., 0., 260., 16.],
        [0., 0., 260., 16.],
        [260., 0., 60., 16.],
        [0., 0., 60., 10.],
    ];
    assert_in_place(page, &expected);
}

#[test]
fn items_grow_on_the_lines_that_their_content_breaks() {
    let page = || {
        let mut lines = row(250.);
        lines.flex_wrap = FlexWrap::Wrap;
        let item = |inside| node(block(), vec![inside]);
        node(
            lines,
            vec![item(words()), item(rigid(100.)), item(rigid(40.))],
        )
    };
    let expected = [
        [0., 0., 250., 26.],
        [0., 0., 250., 16.],
        [0., 0., 250., 16.],
        [0., 16., 155., 10.],
        [0., 0., 100., 10.],
        [155., 16., 95., 10.],
        [0., 0., 40., 10.],
    ];
    assert_in_place(page, &expected);
}

#[test]
fn a_percentage_in_an_item_reads_the_width_it_grew_to() {
    let page = || {
        let mut half = style(Display::Block);
        half.size[0] = LengthValue::Percent(0.5);
        let items = vec![
            node(block(), vec![text(half)]),
            node(block(), vec![rigid(40.)]),
        ];
        node(row(320.), items)
    };
    let expected = [
        [0., 0., 320., 32.],
        [0., 0., 240., 32.],
        [0., 0., 120., 32.],
        [240., 0., 80., 32.],
        [0., 0., 40., 10.],
    ];
    assert_boxes(page(), &expected);
}

#[test]
fn a_fit_content_item_grows_from_the_width_of_its_row() {
    let page = || {
        let mut fitted = growing(Display::Flex);
        fitted.size[0] = LengthValue::Keyword(SizeKeyword::FitContent);
        node(row(150.), vec![node(fitted, vec![words()]), rigid(40.)])
    };
    let expected = [
        [0., 0., 150., 48.],
        [0., 0., 110., 48.],
        [0., 0., 110., 48.],
        [110., 0., 40., 10.],
    ];
    assert_boxes(page(), &expected);
}

//! Vertical text around which a height becomes definite, or stops being so.
use super::*;

const HALF: LengthValue = LengthValue::Percent(0.5);

fn vertical(mut s: BoxStyle) -> BoxStyle {
    s.writing.mode = WritingMode::VerticalRl;
    s
}

fn aligned(mut s: BoxStyle, align: AlignItems) -> BoxStyle {
    s.align_items = align;
    s
}

fn block() -> BoxStyle {
    style(Display::Block)
}

/// A block in a block, around `container` with one `item` of vertical text at half the height.
fn page(container: BoxStyle, item: BoxStyle, words: i32) -> Node {
    let half = text(vertical(sized(HALF, LengthValue::Auto)), words);
    let container = node(container, vec![node(item, vec![half])]);
    node(block(), vec![node(block(), vec![container])])
}

/// A row stretches its item to a definite height. A column gives it the height of its content.
#[test]
fn a_row_with_vertical_text_becomes_a_column() {
    let full = sized(LengthValue::Auto, LengthValue::Percent(1.));
    let grows = BoxStyle {
        flex_grow: 1.,
        ..full.clone()
    };
    let centered = BoxStyle {
        align_self: AlignSelf::Center,
        ..sized(px(100.), LengthValue::Auto)
    };
    let mut capped = full;
    capped.max_size = [LengthValue::Percent(0.25), px(50.)];
    let items = [
        (grows, 1),
        (centered, 1),
        (sized(px(100.), HALF), 1),
        (capped, 5),
        (block(), 1),
    ];
    for (item, words) in items {
        let [row, column] = [FlexDirection::Row, FlexDirection::Column].map(flex);
        for start in [&row, &column] {
            let turns = [&column, &row, &column].map(|s| Edit::Style(2, s.clone()));
            assert_fresh(page(start.clone(), item.clone(), words), &turns);
        }
    }
}

#[test]
fn a_row_with_vertical_text_starts_and_stops_stretching_its_item() {
    let row = || flex(FlexDirection::Row);
    let start = || Edit::Style(2, aligned(row(), AlignItems::FlexStart));
    let stretch = || Edit::Style(2, row());
    let item = sized(px(100.), LengthValue::Auto);
    assert_fresh(
        page(block(), item.clone(), 1),
        &[start(), stretch(), start()],
    );
    assert_fresh(page(row(), item, 1), &[start(), stretch()]);
}

/// A row in a column has the height of its content. The text beside the vertical one changes it.
#[test]
fn the_height_of_a_row_in_a_column_is_no_basis_for_vertical_text() {
    let words = |n| text(block(), n);
    let row = |item, first, second| {
        let row = node(
            flex(FlexDirection::Row),
            vec![node(item, vec![first, second])],
        );
        node(block(), vec![node(flex(FlexDirection::Column), vec![row])])
    };
    let half = || vertical(sized(HALF, LengthValue::Auto));
    let quarter = sized(px(100.), LengthValue::Percent(0.25));
    let edits = [
        Edit::Style(4, half()),
        Edit::Style(3, quarter),
        Edit::Text(5, 1),
    ];
    assert_fresh(row(block(), words(1), words(5)), &edits);

    let mut item = sized(HALF, LengthValue::Auto);
    item.align_self = AlignSelf::Baseline;
    let item = node(item, vec![text(vertical(block()), 3), text(half(), 1)]);
    let column = node(flex(FlexDirection::Column), vec![node(block(), vec![item])]);
    let edits = [
        Edit::Style(2, flex(FlexDirection::Row)),
        Edit::Style(4, block()),
    ];
    assert_fresh(node(block(), vec![column]), &edits);
}

/// Vertical text without a percentage breaks its lines at a definite height too.
#[test]
fn a_row_starts_and_stops_stretching_a_row_around_vertical_text() {
    let row = || flex(FlexDirection::Row);
    let narrow = BoxStyle {
        size: [px(40.), LengthValue::Auto],
        max_size: [LengthValue::Auto, px(90.)],
        ..row()
    };
    for align in [AlignItems::Center, AlignItems::Baseline] {
        let start = || aligned(row(), align);
        let item = node(block(), vec![text(vertical(block()), 3)]);
        let page = node(
            block(),
            vec![node(start(), vec![node(narrow.clone(), vec![item])])],
        );
        let edits = [row(), start(), row()].map(|s| Edit::Style(1, s));
        assert_fresh(page, &edits);
    }
}

/// A grid at its maximum height shrinks its rows only while an item asks vertical text in it for a
/// width. The widths are the same either way, so no answer of the item tells the grid.
#[test]
fn rows_at_a_maximum_follow_whether_vertical_text_is_asked_for_its_width() {
    let mut outer = style(Display::Grid);
    outer.max_size[1] = px(60.);
    let mut item = style(Display::Grid);
    item.min_size[1] = px(30.);
    let mut given = item.clone();
    given.grid.columns = vec![GridTrackSize::Length(px(20.))];
    let mut words = style(Display::Block);
    words.writing.mode = WritingMode::VerticalRl;
    words.size[1] = px(20.);
    let mut limited = words.clone();
    limited.size[1] = LengthValue::Auto;
    limited.max_size[1] = px(20.);
    limited.min_size[1] = px(20.);
    let mut hidden = words.clone();
    hidden.position = Position::Absolute;
    let block = BoxStyle {
        display: Display::Block,
        ..item.clone()
    };
    let around = [item, given, block];
    let inside = [words, limited, hidden];
    let page = |a: &BoxStyle, b: &BoxStyle| {
        let item = node(a.clone(), vec![text(b.clone(), 5)]);
        node(style(Display::Block), vec![node(outer.clone(), vec![item])])
    };
    for a in &around {
        for b in &inside {
            assert_fresh(page(a, b), &[Edit::Move(3, 0, 0), Edit::Move(3, 2, 0)]);
            for next in &around {
                assert_fresh(
                    page(a, b),
                    &[Edit::Style(2, next.clone()), Edit::Style(2, a.clone())],
                );
            }
            for next in &inside {
                assert_fresh(
                    page(a, b),
                    &[Edit::Style(3, next.clone()), Edit::Style(3, b.clone())],
                );
            }
        }
    }
}

/// The row stretches the grid to its maximum height, at which the two vertical words need a line
/// each. Before that height is definite the grid is only one line wide. An edit that finds that
/// layout again must not keep it, though the row is as high in both.
#[test]
fn a_grid_of_vertical_text_is_as_wide_as_the_maximum_height_around_it_makes_it() {
    let grid = node(
        style(Display::Grid),
        vec![Node(vertical(block()), 2, vec![])],
    );
    let limited = BoxStyle {
        max_size: [LengthValue::Auto, px(25.)],
        ..flex(FlexDirection::Row)
    };
    let high = BoxStyle {
        size: [LengthValue::Auto, px(90.)],
        ..column()
    };
    let words = || Node(block(), 1, vec![]);
    let beside = node(limited.clone(), vec![grid.clone()]);
    let within = node(limited, vec![grid, words()]);
    for items in [vec![beside, words()], vec![within]] {
        let page = node(block(), vec![node(high.clone(), items)]);
        let edits = [5, 1, 9].map(|words| Edit::Text(5, words));
        assert_fresh(page.clone(), &edits);
        let after = turns(&in_width(320), &page, &edits, Lay::Edited).0;
        assert_eq!(after[3][3].2.width, units(32));
    }
}

/// Its ratio gives the box its height, and no content raises it over a minimum of zero.
#[test]
fn a_horizontal_box_with_a_ratio_in_a_vertical_box_is_shown() {
    let shown = BoxStyle {
        aspect_ratio: Some(AspectRatio::new(3., 2.)),
        min_size: [LengthValue::Auto, px(0.)],
        ..block()
    };
    let hidden = BoxStyle {
        display: Display::None,
        ..shown.clone()
    };
    let high = node(sized(LengthValue::Auto, px(60.)), vec![]);
    let page = node(
        block(),
        vec![node(vertical(block()), vec![node(hidden, vec![high])])],
    );
    assert_fresh(page, &[Edit::Style(2, shown)]);
}

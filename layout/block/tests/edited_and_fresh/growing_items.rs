//! Edits in row items that grow from the width of their content, which is their least width too.
use super::*;

fn growing(display: Display) -> BoxStyle {
    BoxStyle {
        flex_grow: 1.,
        ..style(display)
    }
}

fn row(width: f32) -> BoxStyle {
    let mut s = sized(px(width), LengthValue::Auto);
    s.display = Display::Flex;
    s
}

/// Two items with a text each, at the indices 2 and 4.
fn page(width: f32, items: [BoxStyle; 2]) -> Node {
    let words = || text(style(Display::Block), 2);
    node(
        row(width),
        items.map(|item| node(item, vec![words()])).into(),
    )
}

fn widths_and_texts() -> Vec<Edit> {
    let [unbroken, broken] = wrapping_columns::UNBROKEN;
    let width = |w| Edit::Style(0, row(w));
    vec![
        Edit::Text(2, 7),
        Edit::Text(4, 9),
        width(150.),
        Edit::Text(2, 1),
        Edit::Text(4, unbroken),
        width(90.),
        Edit::Text(2, unbroken),
        Edit::Text(4, 3),
        width(400.),
        Edit::Text(2, broken),
        Edit::Text(4, 1),
    ]
}

#[test]
fn an_edit_shows_in_items_that_grow_from_their_content() {
    for display in [Display::Block, Display::Flex, Display::Grid] {
        let page = page(320., [growing(display), growing(Display::Block)]);
        assert_fresh(page, &widths_and_texts());
    }
}

#[test]
fn an_edit_shows_after_an_item_stops_growing() {
    let still = style(Display::Block);
    let mut least = growing(Display::Block);
    least.min_size[0] = px(0.);
    let mut clipped = growing(Display::Block);
    clipped.overflow = [Overflow::Hidden; 2];
    let mut most = growing(Display::Block);
    most.max_size[0] = px(60.);
    let growing = || growing(Display::Block);
    for other in [still, least, clipped, most] {
        let edits = [
            Edit::Text(2, 6),
            Edit::Style(1, other.clone()),
            Edit::Text(2, 3),
            Edit::Text(4, 8),
            Edit::Style(1, growing()),
            Edit::Text(4, 1),
            Edit::Style(3, other.clone()),
            Edit::Text(4, 9),
            Edit::Text(2, 9),
        ];
        for width in [90., 320.] {
            assert_fresh(page(width, [growing(), growing()]), &edits);
        }
        let start = page(320., [growing(), other]);
        assert_fresh(start, &widths_and_texts());
    }
}

#[test]
fn an_edit_shows_in_an_item_that_grows_on_a_line_of_its_own() {
    let mut lines = page(150., [growing(Display::Block), growing(Display::Block)]);
    lines.0.flex_wrap = FlexWrap::Wrap;
    let edits = [(2, 9), (4, 9), (2, 1), (4, 1), (2, 5)];
    assert_fresh(lines, &edits.map(|(at, n)| Edit::Text(at, n)));
}

#[test]
fn an_edit_shows_in_a_growing_item_whose_width_is_a_keyword() {
    use SizeKeyword::{FitContent, MaxContent, MinContent};
    for keyword in [MinContent, MaxContent, FitContent] {
        for display in [Display::Block, Display::Flex, Display::Grid] {
            let mut item = growing(display);
            item.size[0] = LengthValue::Keyword(keyword);
            let page = page(320., [item, growing(Display::Block)]);
            assert_fresh(page, &widths_and_texts());
        }
    }
}

/// Growing rows in each other, each with a box beside the next one.
#[cfg(debug_assertions)]
fn nested(depth: usize, width: f32, display: Display) -> Node {
    let mut inside = text(style(Display::Block), 9);
    for _ in 0..depth {
        let mut mark = sized(px(4.), px(10.));
        mark.flex_shrink = 0.;
        let line = node(growing(Display::Flex), vec![node(mark, vec![]), inside]);
        inside = if display == Display::Flex {
            line
        } else {
            node(growing(display), vec![line])
        };
    }
    node(row(width), vec![inside])
}

/// Each row asks for its content's width, and for the least one where that is wider. Rows in it
/// answer from what they found: the work grows with the depth, and no text is measured again.
#[cfg(debug_assertions)]
#[test]
fn rows_that_grow_in_each_other_ask_for_their_content_once() {
    for display in [Display::Block, Display::Flex, Display::Grid] {
        for width in [120., 900.] {
            for depth in [4, 16] {
                WIDTH_ITEMS.take();
                QUESTIONS.take();
                let narrower = Edit::Style(0, row(width - 10.));
                assert_fresh(nested(depth, width, display), &[narrower]);
                let (items, questions) = (WIDTH_ITEMS.take(), QUESTIONS.take());
                let most = 4 * depth as u32;
                assert!(
                    questions.iter().all(|&asked| asked <= most),
                    "{questions:?}"
                );
                assert!(
                    items
                        .iter()
                        .all(|&[read, texts]| read <= most && texts <= 2),
                    "{items:?}"
                );
            }
        }
    }
}

/// The percentage lets the general solver lay out the column again at the height of its row, and once
/// more when the grid stretches the page. That last run takes the place of what the one before it
/// recorded, so the resize must not vouch for that one.
#[test]
fn a_resize_does_not_vouch_for_a_run_that_a_later_one_replaced() {
    let root = |width| {
        let mut s = grid(Display::Grid, 0);
        s.size[0] = px(width);
        s.grid.columns = vec![GridTrackSize::Fr(2.), GridTrackSize::Fr(2.)];
        s
    };
    let half = sized(px(60.), LengthValue::Percent(0.5));
    let words = text(style(Display::Block), 8);
    let column = node(flex(FlexDirection::Column), vec![text(half, 7), words]);
    let mut page = node(growing(Display::Flex), vec![column]);
    for _ in 0..2 {
        page = node(flex(FlexDirection::Row), vec![page]);
    }
    let edits = [
        Edit::Text(6, 8),
        Edit::Text(5, 1),
        Edit::Style(0, root(230.)),
        Edit::Text(5, 1),
        Edit::Text(5, 3),
    ];
    assert_fresh(node(root(300.), vec![page]), &edits);
}

/// After a resize the width of the growing item's content is known, but not which boxes in it gave
/// that. A row that answers for its own content width still ends an edit of two texts in it.
#[test]
fn an_edit_costs_as_much_after_a_resize_as_before() {
    let words = |n| text(style(Display::Block), n);
    let page = |width| BoxStyle {
        size: [px(width), LengthValue::Auto],
        ..column()
    };
    let last = BoxStyle {
        align_items: AlignItems::LastBaseline,
        ..flex(FlexDirection::Row)
    };
    let pair = || block(vec![words(1), words(3)]);
    let both = |n| Edit::AtOnce(vec![Edit::Text(7, n), Edit::Text(10, n)]);
    let edits = [
        both(2),
        both(1),
        Edit::Style(0, page(390.)),
        both(2),
        both(1),
        both(2),
    ];
    for item in [growing(Display::Block), style(Display::Block)] {
        let row = node(flex(FlexDirection::Row), vec![pair(), pair()]);
        let inner = node(last.clone(), vec![words(1), row]);
        let item = node(item, vec![inner]);
        let root = node(page(400.), vec![node(flex(FlexDirection::Row), vec![item])]);
        assert_fresh(root.clone(), &edits);
        let (_, work) = turns(&in_width(420), &root, &edits, Lay::Edited);
        assert_eq!(work[4..], [work[1]; 3], "{work:?}");
    }
}

/// The box around the text no longer gives its old width. That says nothing of the boxes further
/// out, so each is asked in turn, up to the one that took the width.
#[test]
fn an_edit_that_narrows_a_box_shows_in_all_around_it() {
    let item = BoxStyle {
        flex_basis: px(0.),
        // It has no effect on an item, but the general solver lays out the column.
        float: FloatSide::Left,
        ..style(Display::Block)
    };
    let middle = BoxStyle {
        align_items: AlignItems::Center,
        ..column()
    };
    let words = |n| text(style(Display::Block), n);
    let inner = node(middle, vec![node(item, vec![words(3)])]);
    let line = node(flex(FlexDirection::Row), vec![block(vec![inner])]);
    let root = node(sized(px(400.), LengthValue::Auto), vec![line]);
    assert_fresh(root, &[Edit::Text(5, 1), Edit::Text(5, 4)]);
}

/// The row counts the item's content without the limit, whose percentage refers to nothing yet. The
/// record of the item can hold the width with the limit, which does not follow the text.
#[test]
fn a_limit_in_per_cent_does_not_hide_how_wide_the_content_is_from_the_outside() {
    let item = BoxStyle {
        flex_basis: px(0.),
        max_size: [LengthValue::Percent(0.7), LengthValue::Auto],
        ..style(Display::Block)
    };
    let float = BoxStyle {
        float: FloatSide::Left,
        ..style(Display::Block)
    };
    let words = text(style(Display::Block), wrapping_columns::ONE_WORD[2]);
    let line = node(flex(FlexDirection::Row), vec![node(item, vec![words])]);
    let root = node(
        sized(px(400.), LengthValue::Auto),
        vec![node(float, vec![line])],
    );
    let edits = [
        Edit::Text(4, wrapping_columns::ONE_WORD[0]),
        Edit::Text(4, 1),
    ];
    assert_fresh(root, &edits);
}

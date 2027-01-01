//! A button is as wide as its content where a block's child is as wide as the block (HTML
//! §15.5.3), so its width follows edits inside it, beside it and to the box around it.
use super::*;

fn button(display: Display) -> BoxStyle {
    let mut button = BoxStyle {
        display,
        ..padded(4.)
    };
    exact_layout_block::configure_button_content(&mut button).unwrap();
    button
}

/// A page with a text, a box around a button and a text, and a text. The button holds two boxes
/// with a text each. The indexes: 0 page, 2 around, 3 button, 5 and 7 its texts, 8 beside it.
fn page(display: Display) -> Node {
    let words = |n| text(style(Display::Block), n);
    let part = |n| node(padded(1.), vec![words(n)]);
    let button = node(button(display), vec![part(2), part(1)]);
    let around = node(style(Display::Block), vec![button, words(3)]);
    node(style(Display::Block), vec![words(1), around, words(1)])
}

const DISPLAYS: [Display; 3] = [Display::Block, Display::Flex, Display::Grid];

#[test]
fn an_edit_inside_or_beside_a_button_is_laid_out_afresh() {
    for display in DISPLAYS {
        let mut edits = vec![];
        for n in [4, 1, 40, 2] {
            edits.extend([5, 7, 8].map(|at| Edit::Text(at, n)));
        }
        edits.push(Edit::Undone(vec![Edit::Text(5, 7), Edit::Text(8, 30)]));
        assert_kept(&page(display), &edits);
        edits.push(Edit::Add(3, sized(px(150.), px(10.))));
        edits.push(Edit::Remove(9));
        assert_fresh(page(display), &edits);
    }
}

#[test]
fn a_button_becomes_a_link_and_a_button_again() {
    for display in DISPLAYS {
        let link = BoxStyle {
            display,
            ..padded(4.)
        };
        let high = |mut style: BoxStyle| {
            style.size[1] = px(90.);
            style
        };
        let button = button(display);
        let edits = [
            Edit::Style(3, link.clone()),
            Edit::Text(5, 3),
            Edit::Style(3, button.clone()),
            Edit::Undone(vec![Edit::Style(3, link.clone()), Edit::Text(5, 1)]),
            Edit::Style(3, high(button)),
            Edit::Style(3, high(link)),
        ];
        assert_fresh(page(display), &edits);
        assert_kept(&page(display), &edits);
    }
}

#[test]
fn a_button_follows_the_box_around_it() {
    let stretch = GridAlignment::Standard(AlignSelf::Stretch);
    let mut stretching = style(Display::Block);
    stretching.grid_container.justify_items = stretch;
    let around = [
        flex(FlexDirection::Column),
        style(Display::Block),
        flex(FlexDirection::Row),
        stretching,
        grid(Display::Grid, 2),
        style(Display::Block),
        sized(px(30.), LengthValue::Auto),
        sized(px(200.), px(100.)),
        style(Display::Block),
    ];
    for display in DISPLAYS {
        let mut out = button(display);
        out.position = Position::Absolute;
        let mut float = button(display);
        float.float = FloatSide::Left;
        let mut full = button(display);
        full.grid_item.justify_self = stretch;
        let edits = (around.iter())
            .flat_map(|style| {
                let undone = vec![Edit::Text(5, 5), Edit::Style(2, padded(3.))];
                [Edit::Style(2, style.clone()), Edit::Undone(undone)]
            })
            .chain(
                [out, full.clone(), float, full, button(display)]
                    .map(|style| Edit::Style(3, style)),
            )
            .collect::<Vec<_>>();
        assert_fresh(page(display), &edits);
        assert_kept(&page(display), &edits);
    }
}

/// Styles of the button that only its own layout reads also set its width.
#[test]
fn a_button_restyled_inside_is_as_wide_as_its_content() {
    for keyword in [false, true] {
        for display in DISPLAYS {
            let mut plain = button(display);
            plain.box_sizing = BoxSizing::BorderBox;
            if keyword {
                plain.size[0] = LengthValue::Keyword(SizeKeyword::FitContent);
            }
            let change = |make: &dyn Fn(&mut BoxStyle)| {
                let mut style = plain.clone();
                make(&mut style);
                Edit::Style(3, style)
            };
            let edits = [
                change(&|_| {}),
                change(&|s| s.gap = [px(20.); 2]),
                change(&|s| s.gap = [px(3.); 2]),
                change(&|s| s.padding = [px(9.); 4]),
                change(&|s| s.flex_direction = FlexDirection::Column),
                change(&|s| {
                    s.grid.columns = [GridTrackSize::Length(px(70.))].into_iter().collect()
                }),
                change(&|s| s.align_items = AlignItems::Start),
            ];
            assert_fresh(page(display), &edits);
            assert_kept(&page(display), &edits);
        }
    }
}

/// A block with many boxes changes its earlier layout, and goes over the button between the first
/// and the last box that an edit moved.
#[test]
fn a_button_among_many_boxes_stays_as_wide_as_its_content() {
    for display in DISPLAYS {
        let words = || text(style(Display::Block), 1);
        let mut boxes = (0..24).map(|_| words()).collect::<Vec<_>>();
        boxes[8] = node(button(display), vec![node(padded(1.), vec![words()])]);
        // The button is box 9, its text 11, and the texts after it follow from 12.
        let page = node(style(Display::Block), boxes);
        let texts =
            |edits: &[(usize, i32)]| edits.iter().map(|&(at, n)| Edit::Text(at, n)).collect();
        let edits = [
            Edit::AtOnce(texts(&[(8, 30), (12, 30)])),
            Edit::Text(11, 3),
            Edit::AtOnce(texts(&[(8, 1), (11, 2), (14, 9)])),
            Edit::Text(11, 40),
            Edit::Undone(texts(&[(7, 30), (13, 30)])),
        ];
        assert_fresh(page.clone(), &edits);
        assert_kept(&page, &edits);
    }
}

/// A page as wide as its content asks each box for its greatest width. A button wider than the
/// page's limit is as wide as its least width, which changes alone here.
#[test]
fn a_button_over_the_limit_of_its_page_follows_its_least_width() {
    let mut space = in_width(320);
    space.available[0] = Available::MaxContent;
    let mut limited = style(Display::Block);
    limited.max_size[0] = px(300.);
    let wide = |width| sized(px(width), px(10.));
    for display in [Display::Block, Display::Grid] {
        let inside = vec![text(style(Display::Block), 20), node(wide(500.), vec![])];
        let page = node(limited.clone(), vec![node(button(display), inside)]);
        let edits = [400., 200., 600.].map(|width| Edit::Style(3, wide(width)));
        assert_fresh_in(space.clone(), page, &edits);
    }
}

/// A grid that fits its content sizes its columns again once it knows its rows, for an item of
/// vertical text whose margins follow the width of its column. It does so after an edit too.
#[test]
fn a_grid_button_fits_a_vertical_image_after_an_edit() {
    let mut button = button(Display::Grid);
    button.size[1] = px(80.);
    let mut image = style(Display::Block);
    image.writing.mode = WritingMode::VerticalRl;
    image.leaf_sizing = LeafSizing::Replaced {
        ratio_from_host: true,
    };
    image.align_self = AlignSelf::Stretch;
    image.margin = [LengthValue::Percent(0.1); 4];
    let row = || {
        let image = Node(image.clone(), images::loaded(6, 4), vec![]);
        node(button.clone(), vec![image])
    };
    let list = node(style(Display::Block), (0..3).map(|_| row()).collect());
    let edits = [(6, 3), (3, 6), (6, 4)].map(|(w, h)| Edit::Text(4, images::loaded(w, h)));
    assert_fresh(list, &edits);
}

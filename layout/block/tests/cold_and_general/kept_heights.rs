//! Items around an answer of the general solver, laid out at their content height and then given
//! that height.
use super::*;

fn flex(direction: FlexDirection) -> BoxStyle {
    let mut s = style(Display::Flex);
    s.flex_direction = direction;
    s.flex_shrink = 0.;
    s
}

/// A row that the fast path leaves to the general solver.
fn declined() -> Node {
    let mut row = flex(FlexDirection::Row);
    row.flex_wrap = FlexWrap::WrapReverse;
    let item = |width| {
        let mut s = style(Display::Block);
        s.size = [px(width), px(60.)];
        node(s, vec![])
    };
    node(row, [40., 120.].map(item).into())
}

/// A page lower than what it holds.
fn low_page() -> BoxStyle {
    let mut page = flex(FlexDirection::Column);
    page.size = [px(300.), px(30.)];
    page
}

/// The work with `depth` columns around the box in such a page. Every solver gives the same boxes.
fn cost(inside: &Node, depth: usize) -> u32 {
    let around = |inside, _| node(flex(FlexDirection::Column), vec![inside]);
    let page = node(low_page(), vec![(0..depth).fold(copy(inside), around)]);
    let (tree, charges) = solve_and_charge(&page, u32::MAX);
    for layout in LAYOUTS {
        assert_eq!(boxes(&layout(&page)), boxes(&tree));
    }
    charges
}

/// The item keeps its layout, also around a box with a minimum height, as in a page at least as
/// high as the window, a box as high as the one around it, or a grid whose row takes what is left.
#[test]
fn an_item_given_its_content_height_is_laid_out_once() {
    let column = |edit: fn(&mut BoxStyle)| {
        let mut s = flex(FlexDirection::Column);
        edit(&mut s);
        node(s, vec![declined()])
    };
    let grid = {
        let mut s = columns(Display::Grid, &[200.]);
        s.grid.rows = vec![GridTrackSize::Fr(1.)].into();
        node(style(Display::Block), vec![node(s, vec![declined()])])
    };
    let plain = cost(&column(|_| {}), 3);
    let least = column(|s| s.min_size[1] = px(40.));
    assert_eq!(cost(&least, 3), plain);
    let full = column(|s| s.size[1] = LengthValue::Percent(1.));
    assert_eq!(cost(&full, 3), plain);
    let added = |inside| cost(inside, 4) - cost(inside, 3);
    assert_eq!(added(&grid), added(&declined()));
}

/// Each column is measured at its content height and laid out again at the height it takes, which
/// asks for the columns inside at their content height once more. An item around a general answer
/// keeps that layout for them, or each column would add more work than the one around it.
#[test]
fn an_item_measured_once_answers_when_the_columns_around_it_are_laid_out_again() {
    let held = || node(flex(FlexDirection::Column), vec![declined()]);
    let cost = |depth| {
        let mut page = flex(FlexDirection::Column);
        page.size = [px(300.), px(400.)];
        let around = |inside, _| {
            let mut column = flex(FlexDirection::Column);
            (column.flex_grow, column.flex_basis) = (1., LengthValue::Percent(0.));
            node(column, vec![inside, held()])
        };
        let page = node(page, vec![(0..depth).fold(held(), around)]);
        let (tree, charges) = solve_and_charge(&page, u32::MAX);
        assert_eq!(boxes(&tree), boxes(&solve(&page, 1)));
        charges
    };
    let costs = [2, 3, 4, 5].map(cost);
    let added = [1, 2, 3].map(|i| costs[i] - costs[i - 1]);
    assert_eq!(added, [added[0]; 3]);
}

fn copy(Node(s, measured, children): &Node) -> Node {
    Node(s.clone(), *measured, children.iter().map(copy).collect())
}

/// A line of vertical text has a padding of a part of its height, which is definite only once the
/// row has stretched the text.
#[test]
fn an_item_that_reads_the_height_it_is_given_is_laid_out_again() {
    let mut vertical = flex(FlexDirection::Column);
    vertical.writing.mode = WritingMode::VerticalRl;
    let mut padded = style(Display::Block);
    padded.padding[3] = LengthValue::Percent(0.05);
    let words = node(style(Display::Block), vec![text(style(Display::Block))]);
    let row = node(
        flex(FlexDirection::Row),
        vec![node(vertical, vec![node(padded, vec![]), words])],
    );
    let page = node(flex(FlexDirection::Column), vec![row]);
    let root = node(style(Display::Block), vec![page]);
    let general = boxes(&solve(&root, 1));
    for layout in LAYOUTS {
        assert_eq!(boxes(&layout(&root)), general);
    }
}

/// A box with a ratio that its content makes higher gives a percentage inside it the height from
/// the ratio, until the item around it is stretched and so has a height (CSS Flexbox 1 §9.4, step
/// 11). A grid stretches such an item only if told to (CSS Grid 2 §6.2). The percentage is
/// - in a grid: 25px in Chromium and Firefox;
/// - in a grid that stretches it, and in a row: 25px in Chromium, 42.5px in Firefox;
/// - in a row that wraps: 25px in Chromium, 42.5px in Firefox, and 25px here.
#[test]
fn a_box_higher_than_its_ratio_is_laid_out_again_in_an_item_that_has_its_height() {
    let box_of = |width: f32, height| {
        let mut s = style(Display::Block);
        s.size = [px(width), height];
        node(s, vec![])
    };
    let page = |inner: BoxStyle, align| {
        let mut item = style(Display::Block);
        item.align_self = align;
        (item.size[0], item.min_size[0]) = (px(100.), px(0.));
        item.aspect_ratio = Some(AspectRatio::new(2., 1.));
        let half = box_of(100., LengthValue::Percent(0.5));
        let item = node(item, vec![half, box_of(100., px(60.))]);
        node(flex(FlexDirection::Column), vec![node(inner, vec![item])])
    };
    let expect_aligned = |inner, align, half: f32| {
        assert_boxes(
            page(inner, align),
            &[
                [0., 0., 320., 85.],
                [0., 0., 320., 85.],
                [0., 0., 100., 85.],
                [0., 0., 100., half],
                [0., half, 100., 60.],
            ],
        );
    };
    let expect = |inner, half| expect_aligned(inner, AlignSelf::Auto, half);
    expect(flex(FlexDirection::Row), 42.5);
    expect(style(Display::Grid), 25.);
    expect_aligned(style(Display::Grid), AlignSelf::Stretch, 42.5);
    let mut stretching = style(Display::Grid);
    stretching.align_items = AlignItems::Stretch;
    expect(stretching, 42.5);
    // A row that wraps does not stretch the item to its own height, and neither does a block.
    let mut wrapping = flex(FlexDirection::Row);
    wrapping.flex_wrap = FlexWrap::Wrap;
    expect(wrapping, 25.);
    expect(style(Display::Block), 25.);
}

fn sized(width: f32, height: f32) -> Node {
    let mut s = style(Display::Block);
    s.size = [px(width), px(height)];
    s.flex_shrink = 0.;
    node(s, vec![])
}

/// The height that a row gets widens an image that the row stretches or that reads this height, but
/// none that the row aligns in another way.
#[test]
fn a_row_around_an_image_that_it_does_not_stretch_is_laid_out_once() {
    let row = |edit: fn(&mut BoxStyle, &mut BoxStyle)| {
        let mut row = flex(FlexDirection::Row);
        let mut picture = style(Display::Block);
        picture.flex_shrink = 0.;
        edit(&mut row, &mut picture);
        node(row, vec![image(picture), sized(30., 60.)])
    };
    let added = |inside: &Node| cost(inside, 4) - cost(inside, 3);
    let once = added(&row(|_, picture| picture.size[0] = px(40.)));
    let kept: [fn(&mut BoxStyle, &mut BoxStyle); 3] = [
        |row, _| row.align_items = AlignItems::FlexStart,
        |_, picture| picture.align_self = AlignSelf::Center,
        |_, picture| picture.margin[0] = LengthValue::Auto,
    ];
    assert_eq!(kept.map(|edit| added(&row(edit))), [once; 3]);
    let widened: [fn(&mut BoxStyle, &mut BoxStyle); 2] = [
        |_, _| {},
        |row, picture| {
            row.align_items = AlignItems::FlexStart;
            picture.size[1] = LengthValue::Percent(1.);
        },
    ];
    for edit in widened {
        for layout in LAYOUTS {
            let page = node(low_page(), vec![row(edit)]);
            assert_eq!(boxes(&layout(&page))[2], [0., 0., 120., 60.]);
        }
    }
}

/// Once the height of a grid is definite, so is its row's before the columns are sized, which widens
/// an image that the row stretches. The grid is as wide unless the column around stretches it.
#[test]
fn a_grid_that_a_column_does_not_stretch_follows_an_image_in_it() {
    for (align, width) in [(AlignSelf::FlexStart, 120.), (AlignSelf::Stretch, 300.)] {
        let mut grid = style(Display::Grid);
        grid.grid.columns = vec![GridTrackSize::MaxContent].into();
        grid.grid.rows = vec![GridTrackSize::Fr(1.)].into();
        grid.min_size[1] = px(60.);
        grid.align_items = AlignItems::Stretch;
        grid.align_self = align;
        for layout in LAYOUTS {
            let grid = node(grid.clone(), vec![image(style(Display::Block))]);
            let laid_out = boxes(&layout(&node(low_page(), vec![grid])));
            assert_eq!(laid_out[1..], [[0., 0., width, 60.], [0., 0., 120., 60.]]);
        }
    }
}

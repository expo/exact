//! Images in a row that has no room for them. The sizes are Chromium's. Firefox lets an image whose
//! width is a percentage shrink as if it had no natural size.
use super::implicit_column::assert_cold_with_flex;
use super::unread_ratios::host_image;
use super::*;

/// The image, 40 by 20 by nature, in a row of 320 with room for 30 beside a box that keeps its size.
fn squeezed(row_width: LengthValue, image: Node) -> Node {
    let mut row = style(Display::Flex);
    row.align_items = AlignItems::FlexStart;
    row.size[0] = row_width;
    let mut rigid = style(Display::Block);
    rigid.size = [px(290.), px(5.)];
    rigid.flex_shrink = 0.;
    node(
        style(Display::Block),
        vec![node(row, vec![image, node(rigid, vec![])])],
    )
}

/// An image shrinks to its natural width, or to the width that its height gives, but no further
/// than to its own width or its maximum (CSS Flexbox 1 §4.5).
#[test]
fn an_image_shrinks_to_its_automatic_minimum() {
    type Edit = fn(&mut BoxStyle);
    let auto = LengthValue::Auto;
    let [all, tenth] = [1., 0.1].map(LengthValue::Percent);
    let plain: Edit = |_| {};
    let most: Edit = |s| s.max_size[0] = LengthValue::Percent(0.1);
    let padded: Edit = |s| s.padding = [px(3.); 4];
    let border_box: Edit = |s| {
        s.padding = [px(3.); 4];
        s.box_sizing = BoxSizing::BorderBox;
    };
    let square: Edit = |s| s.aspect_ratio = Some(AspectRatio::new(1., 1.));
    let forms = [
        ([px(35.), auto], plain, [35., 17.5]),
        ([px(50.), auto], plain, [40., 20.]),
        ([px(50.), auto], most, [32., 16.]),
        ([px(50.), auto], padded, [46., 26.]),
        ([px(50.), auto], border_box, [46., 26.]),
        ([px(50.), auto], square, [40., 40.]),
        ([px(50.), px(10.)], plain, [30., 10.]),
        ([px(50.), px(10.)], border_box, [30., 10.]),
        ([px(50.), px(30.)], plain, [50., 30.]),
        ([px(50.), px(30.)], most, [32., 30.]),
        ([px(50.), px(30.)], padded, [56., 36.]),
        ([px(50.), px(30.)], square, [30., 30.]),
        ([all, auto], plain, [40., 20.]),
        ([all, auto], most, [32., 16.]),
        ([all, px(30.)], plain, [60., 30.]),
        ([all, px(30.)], border_box, [54., 30.]),
        ([tenth, px(10.)], plain, [30., 10.]),
    ];
    // A row as wide as its content is as wide as the window here.
    let fit = LengthValue::Keyword(SizeKeyword::FitContent);
    for (size, edit, [w, h]) in forms {
        let rows = if size[0] == all { 2 } else { 1 };
        for row in [px(320.), fit].into_iter().take(rows) {
            let mut s = style(Display::Block);
            s.size = size;
            edit(&mut s);
            let ratio = s.aspect_ratio;
            let mut image = host_image(s);
            if ratio.is_some() {
                image.0.aspect_ratio = ratio;
                image.0.leaf_sizing = LeafSizing::Replaced {
                    ratio_from_host: false,
                };
            }
            let page = squeezed(row, image);
            assert_cold_with_flex(&page);
            let row = [0., 0., 320., h];
            assert_boxes(page, &[row, row, [0., 0., w, h], [w, 0., 290., 5.]]);
        }
    }
}

/// The height of a row in a column of a given height is definite (CSS Flexbox 1 §9.8). Stretched to
/// it, or as a percentage of it, the height of an image gives the image a width too.
#[test]
fn an_image_shrinks_to_the_width_of_a_height_from_its_row() {
    let [auto, half] = [LengthValue::Auto, LengthValue::Percent(0.5)];
    for (direction, align, height, [w, h]) in [
        (FlexDirection::Column, AlignItems::Stretch, auto, [48., 24.]),
        (FlexDirection::Column, AlignItems::Stretch, half, [30., 12.]),
        (
            FlexDirection::Column,
            AlignItems::FlexStart,
            auto,
            [40., 20.],
        ),
        (
            FlexDirection::Column,
            AlignItems::FlexStart,
            half,
            [30., 12.],
        ),
        (FlexDirection::Row, AlignItems::Stretch, auto, [40., 24.]),
        (FlexDirection::Row, AlignItems::Stretch, half, [40., 20.]),
    ] {
        let mut s = style(Display::Block);
        s.size = [px(50.), height];
        let mut page = squeezed(px(320.), host_image(s));
        let row = &mut page.2[0];
        row.0.align_items = align;
        row.2[1].0.size[1] = px(24.);
        let mut tall = 24.;
        if direction == FlexDirection::Column {
            page.0.display = Display::Flex;
            page.0.flex_direction = direction;
            page.0.size[1] = px(100.);
            tall = 100.;
        }
        let window = [0., 0., 320., tall];
        let row = [0., 0., 320., 24.];
        assert_boxes(page, &[window, row, [0., 0., w, h], [w, 0., 290., 24.]]);
    }
}

/// Padding in percent takes its part of a `border-box` height, before the ratio gives the width.
#[test]
fn padding_in_percent_narrows_an_image_of_a_given_height() {
    for (height, sizing, [w, h]) in [
        (px(20.), BoxSizing::ContentBox, [40., 28.]),
        (px(30.), BoxSizing::BorderBox, [44., 30.]),
    ] {
        let mut s = style(Display::Block);
        s.size = [px(50.), height];
        s.padding[2] = LengthValue::Percent(0.025);
        s.box_sizing = sizing;
        let page = squeezed(px(320.), host_image(s));
        assert_cold_with_flex(&page);
        let row = [0., 0., 320., h];
        assert_boxes(page, &[row, row, [0., 0., w, h], [w, 0., 290., 5.]]);
    }
}

/// An image without a natural size does not shrink below its `width`, or below the width that its
/// height and ratio give. A video shrinks to 300 px. One that has not loaded shrinks to nothing.
#[test]
fn an_image_without_a_natural_size_shrinks_to_what_gives_it_a_width() {
    let auto = LengthValue::Auto;
    let [all, half] = [1., 0.5].map(LengthValue::Percent);
    let wide = px(250.);
    let high = px(30.);
    let forms = [
        // Its width, height, maximum width and own ratio, then its size as a `viewBox` of 2:1, as a
        // video, and before it has loaded.
        (
            (wide, auto, auto, false),
            [[250., 125.], [250., 150.], [120., 0.]],
        ),
        (
            (wide, high, auto, false),
            [[120., 30.], [250., 30.], [120., 30.]],
        ),
        (
            (all, auto, auto, false),
            [[320., 160.], [300., 150.], [120., 0.]],
        ),
        (
            (all, high, auto, false),
            [[120., 30.], [300., 30.], [120., 30.]],
        ),
        (
            (wide, auto, half, false),
            [[160., 80.], [160., 150.], [120., 0.]],
        ),
        (
            (wide, auto, auto, true),
            [[250., 250.], [250., 250.], [120., 120.]],
        ),
        ((wide, high, auto, true), [[120., 30.]; 3]),
    ];
    for ((width, height, most, ratio), sizes) in forms {
        for (source, [w, h]) in [Source::ViewBox(2), Source::Drawing, Source::Unloaded]
            .into_iter()
            .zip(sizes)
        {
            let mut s = style(Display::Block);
            s.size = [width, height];
            s.max_size[0] = most;
            let mut image = host_image(s);
            image.1 = source;
            if ratio {
                image.0.aspect_ratio = Some(AspectRatio::new(1., 1.));
                image.0.leaf_sizing = LeafSizing::Replaced {
                    ratio_from_host: false,
                };
            }
            let mut page = squeezed(px(320.), image);
            page.2[0].2[1].0.size = [px(200.), px(10.)];
            let row = [0., 0., 320., f32::max(h, 10.)];
            assert_boxes(page, &[row, row, [0., 0., w, h], [w, 0., 200., 10.]]);
        }
    }
}

/// An image of ratio 1 that has not loaded, beside a box of 200 that does not shrink, in a container
/// 320 wide, or 300 high where `definite`.
fn unloaded_beside(container: BoxStyle, definite: bool, edit: impl Fn(&mut BoxStyle)) -> Node {
    let column = container.flex_direction == FlexDirection::Column;
    let mut image = host_image(style(Display::Block));
    image.1 = Source::Unloaded;
    image.0.aspect_ratio = Some(AspectRatio::new(1., 1.));
    image.0.leaf_sizing = LeafSizing::Replaced {
        ratio_from_host: false,
    };
    edit(&mut image.0);
    let mut rigid = style(Display::Block);
    rigid.flex_shrink = 0.;
    rigid.size = [px(200.), px(10.)];
    if column {
        rigid.size.reverse();
    }
    let mut container = BoxStyle {
        align_items: AlignItems::FlexStart,
        ..container
    };
    container.size[0] = px(320.);
    if definite {
        container.size[1] = px(300.);
    }
    let container = node(container, vec![image, node(rigid, vec![])]);
    node(style(Display::Block), vec![container])
}

fn assert_image(page: Node, expected: [f32; 2], what: &str) {
    let layouts = [
        solve(&page, u32::MAX),
        solve(&page, 1),
        solve_in_turn(&page),
    ];
    for tree in layouts {
        assert_eq!(boxes(&tree)[2][2..], expected, "{what}");
    }
}

/// An image that has not loaded gives way, whatever width or height its style gives it, as it does
/// once it has loaded. The sizes are Chromium's. In Firefox one with a single definite size, in px along
/// its container, keeps that size until it has loaded.
#[test]
fn an_image_that_has_not_loaded_shrinks_below_its_given_size() {
    type Edit = fn(&mut BoxStyle);
    let forms: [(bool, Edit, [f32; 2]); 12] = [
        (false, |s| s.size[0] = px(250.), [120., 120.]),
        (
            false,
            |s| s.size[0] = LengthValue::Percent(1.),
            [120., 120.],
        ),
        (false, |s| s.size[1] = px(250.), [250., 250.]),
        (
            false,
            |s| s.size = [px(250.), LengthValue::Percent(0.5)],
            [120., 120.],
        ),
        (
            false,
            |s| (s.size[0], s.min_size[0]) = (px(250.), px(200.)),
            [200., 200.],
        ),
        (
            false,
            |s| (s.size[0], s.max_size[0]) = (px(250.), px(200.)),
            [120., 120.],
        ),
        (
            false,
            |s| (s.size[0], s.min_size[1]) = (px(250.), px(150.)),
            [150., 150.],
        ),
        (
            false,
            |s| (s.size[0], s.padding) = (px(250.), [px(10.); 4]),
            [120., 120.],
        ),
        (true, |s| s.size[0] = px(250.), [250., 250.]),
        (true, |s| s.size[1] = px(250.), [100., 100.]),
        (
            true,
            |s| s.size[1] = LengthValue::Percent(0.5),
            [100., 100.],
        ),
        (true, |s| s.size = [px(60.), px(250.)], [60., 100.]),
    ];
    for (column, edit, expected) in forms {
        let mut container = style(Display::Flex);
        if column {
            container.flex_direction = FlexDirection::Column;
        }
        let page = unloaded_beside(container, column, edit);
        assert_image(
            page,
            expected,
            &format!("{expected:?} in a column: {column}"),
        );
    }
}

/// With a ratio and no size that holds, it keeps the room free that it is offered, as in Firefox.
/// In Chromium it has no size until it has loaded, and what is below it then moves.
#[test]
fn an_image_that_has_not_loaded_keeps_room_free_for_its_ratio() {
    let keyword = LengthValue::Keyword(SizeKeyword::MaxContent);
    let half = LengthValue::Percent(0.5);
    let column = || BoxStyle {
        flex_direction: FlexDirection::Column,
        ..style(Display::Flex)
    };
    for container in [style(Display::Block), style(Display::Flex), column()] {
        // Half of a height that is not given is no height.
        for size in [
            [LengthValue::Auto; 2],
            [LengthValue::Auto, half],
            [keyword, LengthValue::Auto],
        ] {
            let page = unloaded_beside(container.clone(), false, |s| s.size = size);
            assert_image(page, [320.; 2], &format!("{size:?}"));
        }
    }
}

/// The same holds where only `flex-basis` sizes the image.
#[test]
fn an_image_that_has_not_loaded_keeps_room_free_beside_a_basis() {
    let page = unloaded_beside(style(Display::Flex), false, |s| s.flex_basis = px(250.));
    assert_image(page, [320.; 2], "a basis");
}

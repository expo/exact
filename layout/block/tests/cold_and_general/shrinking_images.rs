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
/// height and ratio give. A video shrinks to 300 px. One that has not loaded shrinks to nothing. With
/// a ratio in its style it keeps its `width`, as in Firefox; Chromium lets it shrink.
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
            [[250., 250.], [250., 250.], [250., 250.]],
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

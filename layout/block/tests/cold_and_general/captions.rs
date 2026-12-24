//! Table captions (CSS Tables 3 §3.3) at the sizes Chromium and Firefox give.
use super::*;

/// A caption is a block over the table's width, with an automatic height: its automatic margins
/// take only what a width or maximum leaves, and percentage heights in it have no basis.
#[test]
fn a_caption_is_a_block_as_wide_as_its_table() {
    let wide = |width, height| {
        let mut s = style(Display::Block);
        s.size = [width, height];
        s
    };
    let (auto, half) = (LengthValue::Auto, LengthValue::Percent(0.5));
    for (width, maximum, caption_box) in [
        (auto, auto, [0., 0., 100., 20.]),
        (px(30.), auto, [70., 0., 30., 20.]),
        (auto, px(40.), [60., 0., 40., 20.]),
    ] {
        let mut caption = wide(width, half);
        caption.part = Some(BoxPart::TableCaption);
        caption.max_size[0] = maximum;
        caption.margin[3] = auto;
        let mut table = style(Display::Table);
        table.grid.columns = vec![GridTrackSize::Auto];
        let inner = node(wide(auto, half), vec![node(wide(auto, px(20.)), vec![])]);
        let cell = node(wide(px(100.), px(5.)), vec![]);
        let table = node(table, vec![node(caption, vec![inner]), cell]);
        let inside = [0., 0., caption_box[2], 20.];
        assert_boxes(
            node(style(Display::Block), vec![table]),
            &[
                [0., 0., 320., 25.],
                [0., 0., 100., 25.],
                caption_box,
                inside,
                inside,
                [0., 20., 100., 5.],
            ],
        );
    }
}

/// A table without columns has no spacing around its content. In a column its flex base is its
/// own height, and its caption's height on top.
#[test]
fn a_table_without_columns_keeps_its_height_in_a_column() {
    for caption_height in [0., 20.] {
        let mut table = style(Display::Table);
        table.size[1] = px(40.);
        table.gap[1] = px(2.);
        let mut parts = vec![node(style(Display::Block), vec![])];
        let mut caption = style(Display::Block);
        caption.part = Some(BoxPart::TableCaption);
        caption.size[1] = px(caption_height);
        if caption_height > 0. {
            parts.insert(0, node(caption, vec![]));
        }
        let mut column = style(Display::Flex);
        column.flex_direction = FlexDirection::Column;
        column.size[1] = px(100.);
        let mut next = style(Display::Block);
        next.size = [px(30.), px(10.)];
        let bottom = 40. + caption_height;
        let mut boxes = vec![[0., 0., 320., 100.], [0., 0., 320., bottom]];
        if caption_height > 0. {
            boxes.push([0., 0., 320., caption_height]);
        }
        boxes.push([0., caption_height, 320., 40.]);
        boxes.push([0., bottom, 30., 10.]);
        assert_boxes(
            node(column, vec![node(table, parts), node(next, vec![])]),
            &boxes,
        );
    }
}

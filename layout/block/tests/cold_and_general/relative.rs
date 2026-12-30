//! A relative box is laid out where it stands in the flow. Its insets move it and nothing else
//! (CSS Positioned Layout 3 §3.3). The numbers are Chromium's.
use super::*;

/// In a row or a column, a relative block as wide as its content takes the work of a static one.
#[test]
fn a_relative_block_as_wide_as_its_content_takes_the_fast_path() {
    let sized = |width, height| {
        let mut s = style(Display::Block);
        s.size = [px(width), px(height)];
        node(s, vec![])
    };
    let auto = LengthValue::Auto;
    let percent = LengthValue::Percent;
    for direction in [FlexDirection::Row, FlexDirection::Column] {
        let page = |position, inset| {
            let mut block = style(Display::Block);
            block.position = position;
            block.inset = inset;
            block.padding[3] = px(5.);
            let mut root = style(Display::Flex);
            root.flex_direction = direction;
            root.align_items = AlignItems::FlexStart;
            root.size[1] = px(100.);
            let block = node(block, vec![sized(120., 20.), sized(80., 30.)]);
            node(root, vec![block, sized(50., 10.)])
        };
        let work = |page: &Node| solve_and_charge(page, u32::MAX).1;
        let least = work(&page(Position::Static, [auto; 4]));
        for (inset, [x, y], fast) in [
            ([auto; 4], [0., 0.], true),
            ([px(4.), auto, auto, px(10.)], [10., 4.], true),
            ([auto, px(6.), px(8.), auto], [-6., -8.], true),
            ([px(4.), px(6.), px(8.), px(10.)], [10., 4.], true),
            ([percent(0.1), auto, auto, auto], [0., 10.], true),
            ([auto, auto, auto, percent(0.1)], [32., 0.], false),
            (
                [auto, percent(0.25), percent(0.5), auto],
                [-80., -50.],
                false,
            ),
        ] {
            let page = page(Position::Relative, inset);
            if fast {
                assert_eq!(work(&page), least, "{inset:?}");
            }
            let beside = match direction {
                FlexDirection::Row => [125., 0., 50., 10.],
                _ => [0., 50., 50., 10.],
            };
            assert_boxes(
                page,
                &[
                    [0., 0., 320., 100.],
                    [x, y, 125., 50.],
                    [5., 0., 120., 20.],
                    [5., 20., 80., 30.],
                    beside,
                ],
            );
        }
    }
}

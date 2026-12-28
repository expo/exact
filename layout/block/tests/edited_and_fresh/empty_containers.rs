//! Flex and grid containers in a block that gain their first box and lose it again.
use super::*;

/// 0 page > { 1 line, 2 the container, 3 line }
#[test]
fn an_empty_container_in_a_block_gains_and_loses_a_box() {
    let line = || node(sized(LengthValue::Auto, px(10.)), vec![]);
    let page = |width| BoxStyle {
        size: [px(width), LengthValue::Auto],
        ..style(Display::Block)
    };
    for display in [Display::Flex, Display::Grid, Display::GridLanes] {
        let empty = node(style(display), vec![]);
        let edits = [
            Edit::Add(2, sized(px(40.), px(25.))),
            Edit::Style(0, page(280.)),
            Edit::Remove(4),
            Edit::Style(0, page(300.)),
            Edit::Add(2, sized(LengthValue::Percent(0.5), px(5.))),
        ];
        assert_fresh(node(page(300.), vec![line(), empty, line()]), &edits);
    }
}

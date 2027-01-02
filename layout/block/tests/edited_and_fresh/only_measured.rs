//! A box that is only measured answers with the layout that it has in that space. After an edit inside
//! it, the general solver measures it anew. That answer is no layout, and the box gets one where it
//! is laid out in this space again.
use super::*;

/// A line stretches its card, then does not. In between, one edit ends at the card, which is then
/// measured anew, and one ends at a text in it.
#[test]
fn a_measure_asked_again_after_an_edit_is_no_layout() {
    let wrap = BoxStyle {
        flex_wrap: FlexWrap::Wrap,
        ..flex(FlexDirection::Row)
    };
    for count in [3, 5, 8] {
        let align = |align_items| BoxStyle {
            align_items,
            ..wrap.clone()
        };
        let mut card = grid(Display::Grid, 1);
        card.size[0] = px(200.);
        card.min_size[1] = px(300.);
        let words = || text(style(Display::Block), 1);
        // 0 page > 1 parent > { 2 card > { 3 text, 4 text }, 5 }
        let card = node(card, vec![words(), words()]);
        let beside = node(sized(px(40.), px(350.)), vec![]);
        let start = align(AlignItems::FlexStart);
        let root = node(column(), vec![node(start.clone(), vec![card, beside])]);
        let edits = [
            Edit::Style(1, align(AlignItems::Stretch)),
            Edit::Text(3, count),
            Edit::Text(4, 2),
            Edit::Style(1, start),
        ];
        assert_fresh(root, &edits);
    }
}

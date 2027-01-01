//! A sticky box is laid out in the flow. Its insets hold it in its scroll container afterwards
//! and move nothing in the layout (CSS Positioned Layout 3 §3.4). The numbers are Chromium's.
use super::*;

/// The boxes of the pages that `page` makes with a sticky box, whatever its insets are. The fast
/// path lays them out with the work that a relative box with these insets takes.
#[track_caller]
fn assert_with_any_inset(page: impl Fn(BoxStyle) -> Node, expected: &[[f32; 4]]) {
    let auto = LengthValue::Auto;
    let percent = LengthValue::Percent;
    for inset in [
        [auto; 4],
        [px(10.), auto, auto, auto],
        [px(4.), px(6.), px(8.), px(2.)],
        // The container's height is not known when most of these are read.
        [percent(0.1), auto, percent(0.25), auto],
        [auto, auto, auto, percent(0.1)],
    ] {
        let page = |position| {
            let mut placed = style(Display::Block);
            placed.position = position;
            placed.inset = inset;
            page(placed)
        };
        let work = |page: &Node| solve_and_charge(page, u32::MAX).1;
        let sticky = page(Position::Sticky);
        assert_eq!(work(&sticky), work(&page(Position::Relative)), "{inset:?}");
        assert_boxes(sticky, expected);
    }
}

fn high(height: f32) -> Node {
    let mut s = style(Display::Block);
    s.size[1] = px(height);
    node(s, vec![])
}

fn column() -> BoxStyle {
    let mut s = style(Display::Flex);
    s.flex_direction = FlexDirection::Column;
    s
}

#[test]
fn a_sticky_block_keeps_its_place_and_its_margins() {
    let page = |mut sticky: BoxStyle| {
        sticky.size[0] = LengthValue::Percent(0.5);
        sticky.margin = [
            LengthValue::Percent(0.05),
            LengthValue::Percent(0.1),
            LengthValue::Percent(0.05),
            LengthValue::Auto,
        ];
        let mut root = style(Display::Block);
        root.size[0] = px(200.);
        let heading = node(sticky, vec![high(30.)]);
        node(root, vec![high(20.), heading, high(40.)])
    };
    assert_with_any_inset(
        page,
        &[
            [0., 0., 200., 110.],
            [0., 0., 200., 20.],
            [80., 30., 100., 30.],
            [0., 0., 100., 30.],
            [0., 70., 200., 40.],
        ],
    );
}

#[test]
fn a_sticky_flex_item_keeps_its_place_and_its_automatic_margins() {
    let in_column = |mut sticky: BoxStyle| {
        sticky.size[0] = px(60.);
        sticky.margin[0] = LengthValue::Auto;
        sticky.margin[3] = LengthValue::Auto;
        let mut root = column();
        root.size[1] = px(200.);
        let heading = node(sticky, vec![high(30.)]);
        node(root, vec![high(20.), heading, high(40.)])
    };
    assert_with_any_inset(
        in_column,
        &[
            [0., 0., 320., 200.],
            [0., 0., 320., 20.],
            [260., 130., 60., 30.],
            [0., 0., 60., 30.],
            [0., 160., 320., 40.],
        ],
    );
    let beside = || {
        let mut s = style(Display::Block);
        s.size = [px(80.), px(60.)];
        node(s, vec![])
    };
    let in_row = |mut sticky: BoxStyle| {
        sticky.flex_grow = 1.;
        sticky.flex_basis = px(0.);
        let heading = node(sticky, vec![high(30.)]);
        node(style(Display::Flex), vec![heading, beside()])
    };
    assert_with_any_inset(
        in_row,
        &[
            [0., 0., 320., 60.],
            [0., 0., 240., 60.],
            [0., 0., 240., 30.],
            [240., 0., 80., 60.],
        ],
    );
}

#[test]
fn a_sticky_grid_item_keeps_its_place_in_its_area() {
    let page = |mut sticky: BoxStyle| {
        sticky.size[0] = px(40.);
        sticky.grid_item.align_self = GridAlignment::Standard(AlignSelf::Start);
        let mut root = columns(Display::Grid, &[100., 215.]);
        root.gap = [px(5.); 2];
        let heading = node(justify(sticky, AlignSelf::End), vec![high(30.)]);
        node(root, vec![heading, high(60.), high(20.)])
    };
    assert_with_any_inset(
        page,
        &[
            [0., 0., 320., 85.],
            [60., 0., 40., 30.],
            [0., 0., 40., 30.],
            [105., 0., 215., 60.],
            [0., 65., 100., 20.],
        ],
    );
}

/// An absolutely positioned box takes the sticky one as its containing block (§2.1).
#[test]
fn a_sticky_box_contains_its_absolutely_positioned_children() {
    for display in [Display::Block, Display::Flex] {
        let page = |mut sticky: BoxStyle| {
            sticky.display = display;
            sticky.padding = [px(3.); 4];
            let mut badge = style(Display::Block);
            badge.position = Position::Absolute;
            badge.inset[1] = px(0.);
            badge.inset[2] = LengthValue::Percent(0.1);
            badge.size = [LengthValue::Percent(0.25), LengthValue::Percent(0.5)];
            let mut inside = style(Display::Block);
            inside.size = [px(20.), px(30.)];
            let heading = node(sticky, vec![node(inside, vec![]), node(badge, vec![])]);
            node(column(), vec![high(20.), heading, high(40.)])
        };
        assert_with_any_inset(
            page,
            &[
                [0., 0., 320., 96.],
                [0., 0., 320., 20.],
                [0., 20., 320., 36.],
                [3., 3., 20., 30.],
                [240., 14.40625, 80., 18.],
                [0., 56., 320., 40.],
            ],
        );
    }
}

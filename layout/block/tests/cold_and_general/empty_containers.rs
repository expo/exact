//! Flex and grid containers without children in a block, against the boxes of Chromium, which
//! Firefox shares.
use super::*;

fn low() -> Node {
    let mut s = style(Display::Block);
    s.size[1] = px(10.);
    node(s, vec![])
}

fn with(display: Display, change: impl Fn(&mut BoxStyle)) -> BoxStyle {
    let mut s = style(display);
    change(&mut s);
    s
}

#[test]
fn an_empty_container_in_a_block_has_its_own_size() {
    let ratio = Some(AspectRatio::new(2., 1.));
    type Change = fn(&mut BoxStyle);
    let cases: [(Change, [f32; 4], f32); 9] = [
        (|_| {}, [0., 10., 320., 0.], 10.),
        (
            |s| {
                s.padding = [px(3.), px(5.), px(3.), px(5.)];
                s.border = LayoutSides {
                    top: units(1),
                    right: units(1),
                    bottom: units(1),
                    left: units(1),
                };
            },
            [0., 10., 320., 8.],
            18.,
        ),
        (
            |s| {
                (s.padding[0], s.padding[2]) = (px(3.), px(3.));
                s.min_size[1] = px(20.);
            },
            [0., 10., 320., 26.],
            36.,
        ),
        (
            |s| {
                (s.padding[0], s.padding[2]) = (px(9.), px(9.));
                (s.size[1], s.max_size[1]) = (px(40.), px(5.));
            },
            [0., 10., 320., 23.],
            33.,
        ),
        (
            |s| s.size[1] = LengthValue::Percent(0.5),
            [0., 10., 320., 0.],
            10.,
        ),
        (
            |s| (s.margin[0], s.margin[2]) = (px(10.), px(20.)),
            [0., 20., 320., 0.],
            40.,
        ),
        (
            |s| (s.margin[0], s.margin[2]) = (px(-4.), px(-3.)),
            [0., 6., 320., 0.],
            3.,
        ),
        (
            |s| {
                (s.margin[1], s.margin[3]) = (LengthValue::Auto, LengthValue::Auto);
                (s.size[0], s.min_size[1]) = (px(50.), px(5.));
            },
            [135., 10., 50., 5.],
            15.,
        ),
        (|s| s.gap = [px(9.), px(9.)], [0., 10., 320., 0.], 10.),
    ];
    let page = |s: BoxStyle| node(style(Display::Block), vec![low(), node(s, vec![]), low()]);
    let check = |s: BoxStyle, container: [f32; 4], next: f32| {
        let last = [0., next, 320., 10.];
        let first = [0., 0., 320., 10.];
        assert_boxes(
            page(s),
            &[[0., 0., 320., next + 10.], first, container, last],
        );
    };
    for display in [Display::Flex, Display::Grid, Display::GridLanes] {
        for (change, container, next) in cases {
            check(with(display, change), container, next);
        }
        check(
            with(display, |s| s.aspect_ratio = ratio),
            [0., 10., 320., 160.],
            170.,
        );
        check(
            with(display, |s| {
                (s.aspect_ratio, s.max_size[1]) = (ratio, px(40.))
            }),
            [0., 10., 80., 40.],
            50.,
        );
        check(
            with(display, |s| (s.aspect_ratio, s.size[0]) = (ratio, px(60.))),
            [0., 10., 60., 30.],
            40.,
        );
    }
    let mut rows = style(Display::Grid);
    rows.grid.rows = [20., 30.].map(|h| GridTrackSize::Length(px(h))).to_vec();
    rows.gap[1] = px(4.);
    check(rows, [0., 10., 320., 54.], 64.);
    check(
        columns(Display::Grid, &[40., 50.]),
        [0., 10., 320., 0.],
        10.,
    );
}

/// An empty container has no baseline, so a row takes that of the text after it. (Firefox makes
/// one from the container's lower edge.)
#[test]
fn an_empty_container_gives_a_block_no_baseline() {
    let mut row = style(Display::Flex);
    row.align_items = AlignItems::Baseline;
    let line = || with(Display::Block, |s| s.size = [px(200.), px(16.)]);
    let lowered = with(Display::Block, |s| s.padding[0] = px(30.));
    for display in [Display::Flex, Display::Grid] {
        let empty = with(display, |s| s.size[1] = px(6.));
        let beside = node(
            style(Display::Block),
            vec![node(empty, vec![]), text(line())],
        );
        let first = node(lowered.clone(), vec![text(line())]);
        let root = node(row.clone(), vec![first, beside]);
        for layout in LAYOUTS {
            assert_eq!(boxes(&layout(&root))[3][1], 24.);
        }
    }
}

/// The boxes beside it stay with the solver that they have without it.
#[test]
fn an_empty_container_does_not_send_its_block_another_way() {
    let page = |s: BoxStyle| {
        let inside = |_| {
            let row = with(Display::Flex, |s| s.gap[0] = px(3.));
            node(row, vec![low(), low()])
        };
        let mut all: Vec<Node> = (0..6).map(inside).collect();
        all.insert(2, node(s, vec![]));
        node(style(Display::Block), all)
    };
    let charge = |s| solve_and_charge(&page(s), u32::MAX).1;
    for display in [Display::Flex, Display::Grid, Display::GridLanes] {
        assert_eq!(charge(style(display)), charge(style(Display::Block)));
    }
}

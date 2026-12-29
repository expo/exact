//! Blocks that align their content (CSS Box Alignment 3 §5.1). The boxes are those of Chromium and
//! Firefox.
use super::*;

fn high(height: f32) -> BoxStyle {
    let mut s = style(Display::Block);
    s.size[1] = px(height);
    s
}

fn aligned(align: AlignContent) -> BoxStyle {
    BoxStyle {
        position: Position::Relative,
        align_content: align,
        ..style(Display::Block)
    }
}

/// A box with margins, one that is moved, and one out of flow at the end of them.
fn three() -> Vec<Node> {
    let mut first = high(20.);
    (first.margin[0], first.margin[2]) = (px(5.), px(3.));
    let mut moved = high(10.);
    (moved.position, moved.inset[0]) = (Position::Relative, px(2.));
    let mut out = high(6.);
    (out.position, out.size[0]) = (Position::Absolute, px(6.));
    [first, moved, out].map(|s| node(s, vec![])).into()
}

/// The page takes no more work than one whose content stays at the start.
fn assert_page(build: impl Fn(AlignContent) -> Node, align: AlignContent, expected: &[[f32; 4]]) {
    let (_, plain) = solve_and_charge(&build(AlignContent::Normal), u32::MAX);
    let (_, charge) = solve_and_charge(&build(align), u32::MAX);
    assert_eq!(charge, plain, "{align:?}");
    assert_boxes(build(align), expected);
}

#[test]
fn content_moves_in_a_block_higher_than_it() {
    use AlignContent::*;
    for (align, tops) in [
        (Center, [36., 61., 69.]),
        (SpaceAround, [36., 61., 69.]),
        (End, [63., 88., 96.]),
        (Start, [9., 34., 42.]),
        (SpaceBetween, [9., 34., 42.]),
    ] {
        let build = |align| {
            let mut s = aligned(align);
            s.size[1] = px(100.);
            s.box_sizing = BoxSizing::BorderBox;
            s.padding = [px(4.), px(8.), px(4.), px(8.)];
            node(s, three())
        };
        let expected = [
            [0., 0., 320., 100.],
            [8., tops[0], 304., 20.],
            [8., tops[1], 304., 10.],
            [8., tops[2], 6., 6.],
        ];
        assert_page(build, align, &expected);
    }
}

#[test]
fn only_room_beside_the_content_moves_it() {
    // The block's height, whether that is a minimum, and the content's first edge.
    for (height, least, top) in [
        (None, false, 5.),
        (Some(30.), false, 5.),
        (Some(59.), false, 15.5),
        (Some(100.), true, 36.),
    ] {
        let build = |align| {
            let mut s = aligned(align);
            if let Some(height) = height {
                *(if least {
                    &mut s.min_size[1]
                } else {
                    &mut s.size[1]
                }) = px(height);
            }
            node(s, three())
        };
        let expected = [
            [0., 0., 320., height.unwrap_or(38.)],
            [0., top, 320., 20.],
            [0., top + 25., 320., 10.],
            [0., top + 33., 6., 6.],
        ];
        assert_page(build, AlignContent::Center, &expected);
    }
}

#[test]
fn a_block_aligns_its_content_in_the_height_that_its_container_gives() {
    let item = |align, width: Option<f32>| {
        let mut s = style(Display::Block);
        s.align_content = align;
        if let Some(width) = width {
            s.size[0] = px(width);
        }
        node(s, vec![node(high(20.), vec![])])
    };
    let mut row = style(Display::Flex);
    row.size[1] = px(80.);
    assert_page(
        |align| node(row.clone(), vec![item(align, Some(50.))]),
        AlignContent::Center,
        &[[0., 0., 320., 80.], [0., 0., 50., 80.], [0., 30., 50., 20.]],
    );
    let grid = columns(Display::Grid, &[50., 50.]);
    assert_page(
        |align| {
            node(
                grid.clone(),
                vec![item(align, None), node(high(70.), vec![])],
            )
        },
        AlignContent::End,
        &[
            [0., 0., 320., 70.],
            [0., 0., 50., 70.],
            [0., 50., 50., 20.],
            [50., 0., 50., 70.],
        ],
    );
}

#[test]
fn a_baseline_moves_with_the_content() {
    let build = |align| {
        let mut line = high(20.);
        line.size[0] = px(9.);
        let line = node(style(Display::Flex), vec![node(line, vec![])]);
        let mut s = high(60.);
        (s.align_content, s.size[0]) = (align, px(50.));
        let mut other = high(40.);
        other.size[0] = px(20.);
        let mut row = style(Display::Flex);
        row.align_items = AlignItems::Baseline;
        node(row, vec![node(s, vec![line]), node(other, vec![])])
    };
    let expected = [
        [0., 0., 320., 60.],
        [0., 0., 50., 60.],
        [0., 20., 50., 20.],
        [0., 0., 9., 20.],
        [50., 0., 20., 40.],
    ];
    assert_page(build, AlignContent::Center, &expected);
}

/// Boxes of a build whose solvers read `unsafe`, which a product's may leave out.
#[test]
fn unsafe_content_moves_over_the_start() {
    if !SAFE_ALIGNMENT {
        return;
    }
    for (align, top) in [
        (AlignContent::UnsafeCenter, 1.),
        (AlignContent::UnsafeEnd, -3.),
    ] {
        let build = |align| {
            let mut s = aligned(align);
            s.size[1] = px(30.);
            node(s, three())
        };
        let expected = [
            [0., 0., 320., 30.],
            [0., top, 320., 20.],
            [0., top + 25., 320., 10.],
            [0., top + 33., 6., 6.],
        ];
        assert_page(build, align, &expected);
    }
}

/// The box is above the edge, out of reach, until the content moves.
#[test]
fn content_that_moves_into_reach_scrolls() {
    let mut s = aligned(AlignContent::Center);
    s.size[1] = px(100.);
    s.overflow = [Overflow::Hidden; 2];
    let mut wide = high(20.);
    (wide.position, wide.inset[0], wide.size[0]) = (Position::Relative, px(-30.), px(500.));
    let page = node(s, vec![node(wide, vec![])]);
    for layout in LAYOUTS {
        let tree = layout(&page);
        assert_eq!(boxes(&tree)[1], [0., 10., 500., 20.]);
        let scroll = tree.fragments[tree.root.0 as usize].scroll.as_deref();
        let reach = scroll.unwrap().overflow;
        assert_eq!([reach.width, reach.height], [500, 100].map(units));
    }
}

/// The room above content that moves up is no part of what can be scrolled to.
#[test]
fn unsafe_content_scrolls_only_as_far_as_its_boxes() {
    if !SAFE_ALIGNMENT {
        return;
    }
    let mut child = high(200.);
    child.margin[0] = px(8.);
    let mut low = aligned(AlignContent::UnsafeEnd);
    (low.size[1], low.flex_shrink) = (px(20.), 0.);
    let mut s = style(Display::Flex);
    s.flex_direction = FlexDirection::ColumnReverse;
    s.size = [px(200.), px(100.)];
    s.overflow = [Overflow::Auto; 2];
    // A box without an area shows nothing.
    let mut narrow = high(5.);
    narrow.size[0] = px(0.);
    for before in [None, Some(high(0.)), Some(narrow)] {
        let mut children = Vec::from_iter(before.map(|s| node(s, vec![])));
        children.push(node(child.clone(), vec![]));
        let page = node(s.clone(), vec![node(low.clone(), children)]);
        for layout in LAYOUTS {
            let tree = layout(&page);
            assert_eq!(boxes(&tree).last(), Some(&[0., -180., 200., 200.]));
            let scroll = tree.fragments[tree.root.0 as usize].scroll.as_deref();
            assert_eq!(scroll.unwrap().overflow.height, units(200));
        }
    }
}

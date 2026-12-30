//! Absolute boxes with an alignment of their own. The boxes are Chromium's and Firefox's.
use super::implicit_column::{assert_cold_with_blocks, assert_cold_with_flex};
use super::*;

/// Each alignment, and how much of the free space it leaves before the box, in halves.
const ALIGNMENTS: [(GridAlignment, i32); 14] = {
    use AlignSelf::*;
    use GridAlignment::{Safe, Standard, Unsafe};
    [
        (Standard(Auto), 0),
        (Standard(Normal), 0),
        (Standard(Stretch), 0),
        (Standard(Start), 0),
        (Standard(FlexStart), 0),
        (Standard(Baseline), 0),
        (Standard(Center), 1),
        (Safe(Center), 1),
        (Unsafe(Center), 1),
        (Standard(End), 2),
        (Standard(FlexEnd), 2),
        (Standard(LastBaseline), 2),
        (Safe(End), 2),
        (Unsafe(End), 2),
    ]
};

/// Gives a box its `align-self` as an app's style does: to flex and to the other solvers.
fn align(s: &mut BoxStyle, own: GridAlignment) {
    s.align_self = match own {
        GridAlignment::Standard(own) | GridAlignment::Unsafe(own) => own,
        GridAlignment::Safe(own) => own.safe(),
        _ => unreachable!(),
    };
    s.grid_item.align_self = own;
}

/// A container of 200 by 100 around an item and an absolute box, which holds `content`.
fn around(container: &BoxStyle, own: &BoxStyle, content: [f32; 2]) -> Node {
    let sized = |[width, height]: [f32; 2]| BoxStyle {
        size: [px(width), px(height)],
        flex_shrink: 0.,
        ..style(Display::Block)
    };
    let container = BoxStyle {
        position: Position::Relative,
        box_sizing: BoxSizing::BorderBox,
        size: [px(200.), px(100.)],
        padding: [px(4.), px(6.), px(8.), px(10.)],
        ..container.clone()
    };
    let item = node(sized([20., 15.]), vec![]);
    let own = node(own.clone(), vec![node(sized(content), vec![])]);
    node(container, vec![item, own])
}

const INSETS: [[Option<f32>; 4]; 7] = [
    [None; 4],
    [Some(5.), None, None, None],
    [None, None, None, Some(7.)],
    [Some(5.), Some(7.), None, None],
    [None, None, Some(3.), Some(7.)],
    [Some(5.), None, Some(3.), None],
    [Some(5.), Some(7.), Some(3.), Some(7.)],
];

/// The box in the padding box of [`around`], 30 by 10 by its content or its own size.
fn absolute(inset: [Option<f32>; 4], sized: bool, own: GridAlignment) -> BoxStyle {
    let mut s = style(Display::Block);
    s.position = Position::Absolute;
    s.inset = inset.map(|v| v.map_or(LengthValue::Auto, px));
    if sized {
        s.size = [px(30.), px(10.)];
    }
    align(&mut s, own);
    s
}

fn is_unaligned(own: GridAlignment) -> bool {
    use AlignSelf::{Auto, Normal};
    matches!(own, GridAlignment::Standard(Auto | Normal))
}

/// Position and size in an axis between two insets.
fn between(room: f32, [low, high]: [f32; 2], size: Option<f32>, halves: i32) -> [f32; 2] {
    let size = size.unwrap_or(room - low - high);
    [low + (room - low - high - size) * halves as f32 / 2., size]
}

/// An alignment places the box in the cross axis where it has no inset there (CSS Flexbox 1
/// §4.1), and in the block axis where it has two (CSS Position 3 §4). Beside one inset it is
/// not read.
#[test]
fn an_alignment_places_an_absolute_box_in_a_flex_container() {
    use FlexDirection::*;
    for direction in [Row, RowReverse, Column, ColumnReverse] {
        for rtl in [false, true] {
            let mut container = style(Display::Flex);
            container.flex_direction = direction;
            if rtl {
                container.writing.direction = Direction::Rtl;
            }
            for (inset, sized, (own, halves)) in cases() {
                let fills = matches!(own, GridAlignment::Standard(AlignSelf::Stretch));
                let axis = |axis: usize| {
                    let [low, high] = [[inset[3], inset[1]], [inset[0], inset[2]]][axis];
                    let (room, size) = [(200., 30.), (100., 10.)][axis];
                    let [from, to] = [[10., 194.], [4., 92.]][axis];
                    let main = direction.is_column() == (axis == 1);
                    let backward = axis == 0 && rtl;
                    match (low, high) {
                        (Some(low), Some(high)) => {
                            let fills = !sized && (axis == 0 || fills || is_unaligned(own));
                            let halves = if axis == 1 {
                                halves
                            } else {
                                2 * i32::from(rtl)
                            };
                            between(room, [low, high], (!fills).then_some(size), halves)
                        }
                        (Some(low), None) => [low, size],
                        (None, Some(high)) => [room - high - size, size],
                        (None, None) => {
                            let halves = if main {
                                2 * i32::from(direction.is_reverse())
                            } else {
                                halves
                            };
                            let halves = if backward { 2 - halves } else { halves };
                            between(200., [from, 200. - to], Some(size), halves)
                        }
                    }
                };
                let [[x, width], [y, height]] = [axis(0), axis(1)];
                let root = around(&container, &absolute(inset, sized, own), [30., 10.]);
                let what = format!("{direction:?} rtl {rtl} {inset:?} sized {sized} {own:?}");
                assert_same_boxes(&root, [x, y, width, height], &what);
                let vertical = [inset[0], inset[2]].iter().flatten().count();
                if !rtl && (vertical != 2 || is_unaligned(own)) {
                    assert_cold_with_flex(&root);
                }
            }
        }
    }
}

fn cases() -> impl Iterator<Item = ([Option<f32>; 4], bool, (GridAlignment, i32))> {
    INSETS.into_iter().flat_map(|inset| {
        [false, true]
            .into_iter()
            .flat_map(move |sized| ALIGNMENTS.map(|own| (inset, sized, own)))
    })
}

/// Checks the absolute box on every path, in the layout of [`around`].
#[track_caller]
fn assert_same_boxes(root: &Node, expected: [f32; 4], what: &str) {
    for (path, tree) in [
        ("cold", solve(root, u32::MAX)),
        ("general", solve(root, 1)),
        ("turn", solve_in_turn(root)),
    ] {
        assert_eq!(boxes(&tree)[2], expected, "{path} {what}");
    }
}

/// Between two insets an alignment places the box at its content height, and beside one it
/// changes nothing. A box without insets is left out: Firefox does not align it.
#[test]
fn an_alignment_beside_one_inset_changes_nothing_in_a_block() {
    let container = style(Display::Block);
    for (inset, sized, (own, halves)) in cases().filter(|(inset, ..)| *inset != [None; 4]) {
        let fills = matches!(own, GridAlignment::Standard(AlignSelf::Stretch));
        let [top, right, bottom, left] = inset;
        if top.or(bottom).is_none() && halves != 0 {
            continue;
        }
        let [x, width] = match (left, right) {
            (Some(low), Some(high)) => between(200., [low, high], sized.then_some(30.), 0),
            (_, Some(high)) => [170. - high, 30.],
            (low, _) => [low.unwrap_or(10.), 30.],
        };
        let [y, height] = match (top, bottom) {
            (Some(low), Some(high)) => {
                let fills = !sized && (fills || is_unaligned(own));
                between(100., [low, high], (!fills).then_some(10.), halves)
            }
            (_, Some(high)) => [90. - high, 10.],
            (low, _) => [low.unwrap_or(19.), 10.],
        };
        let root = around(&container, &absolute(inset, sized, own), [30., 10.]);
        assert_same_boxes(&root, [x, y, width, height], &format!("{inset:?} {own:?}"));
        if top.is_some() != bottom.is_some() || is_unaligned(own) {
            assert_cold_with_blocks(&root);
        }
    }
}

/// A box higher than its container overflows it at both ends, or at the end alone if its
/// alignment is safe. There Chromium keeps the box in the padding box, where it fits it, and
/// Firefox in the content box.
#[test]
fn an_alignment_places_an_absolute_box_that_overflows() {
    for (own, halves) in ALIGNMENTS {
        let safe = matches!(own, GridAlignment::Safe(_));
        let y = if safe {
            0.
        } else {
            [4., -22., -48.][halves as usize]
        };
        let own = absolute([None; 4], false, own);
        let root = around(&style(Display::Flex), &own, [30., 140.]);
        assert_same_boxes(&root, [10., y, 30., 140.], &format!("{own:?}"));
        assert_cold_with_flex(&root);
    }
}

/// `justify-self` is not for flex containers: only between two insets does it place the box.
/// An alignment that only one of the two solvers' fields holds reads the same on each path.
#[test]
fn an_alignment_in_one_field_alone_reads_the_same_on_each_path() {
    let mut column = style(Display::Flex);
    column.flex_direction = FlexDirection::ColumnReverse;
    for container in [style(Display::Flex), column, style(Display::Block)] {
        for (inset, sized, (own, _)) in cases() {
            let plain = absolute(inset, sized, GridAlignment::default());
            let [mut flex, mut grid, mut justified] = [(); 3].map(|_| plain.clone());
            align(&mut flex, own);
            flex.grid_item.align_self = GridAlignment::default();
            grid.grid_item.align_self = own;
            justified.grid_item.justify_self = own;
            for own in [flex, grid, justified] {
                let root = around(&container, &own, [30., 10.]);
                let general = boxes(&solve(&root, 1));
                assert_eq!(boxes(&solve(&root, u32::MAX)), general, "{own:?}");
                assert_eq!(boxes(&solve_in_turn(&root)), general, "{own:?}");
            }
        }
    }
}

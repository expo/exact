//! Absolute boxes that static boxes leave to a containing block further up. The boxes are
//! Chromium's and Firefox's.
use super::implicit_column::assert_cold_with_blocks;
use super::*;

fn flex(direction: FlexDirection) -> BoxStyle {
    BoxStyle {
        flex_direction: direction,
        ..style(Display::Flex)
    }
}

fn sized(width: f32, height: f32) -> BoxStyle {
    BoxStyle {
        size: [px(width), px(height)],
        flex_shrink: 0.,
        ..style(Display::Block)
    }
}

/// A box of 200 by 100 with a padding of 10, which contains the absolute box in `inside`.
fn page(s: BoxStyle, inside: Vec<Node>) -> Node {
    let s = BoxStyle {
        position: Position::Relative,
        box_sizing: BoxSizing::BorderBox,
        size: [px(200.), px(100.)],
        padding: [px(10.); 4],
        ..s
    };
    node(s, inside)
}

/// The last box of `root`, the absolute one, on every path. The fast path lays out all.
#[track_caller]
fn assert_last(root: &Node, expected: [f32; 4], what: &str) {
    for (path, tree) in [
        ("cold", solve(root, u32::MAX)),
        ("general", solve(root, 1)),
        ("turn", solve_in_turn(root)),
    ] {
        assert_eq!(boxes(&tree).last(), Some(&expected), "{path} {what}");
    }
    assert_cold_with_blocks(root);
}

/// Each containing block, the static boxes in it, and the place of the box where it has no inset:
/// under a box 20 high in the innermost static box, or where a flex container aligns it.
#[test]
fn a_box_in_static_boxes_is_placed_in_its_containing_block() {
    let padded = |s: BoxStyle| BoxStyle {
        padding: [px(3.), px(0.), px(0.), px(5.)],
        flex_shrink: 0.,
        ..s
    };
    let (block, column) = (style(Display::Block), flex(FlexDirection::Column));
    let end = BoxStyle {
        justify_content: JustifyContent::FlexEnd,
        ..column.clone()
    };
    let wrapper = BoxStyle {
        size: [LengthValue::Auto, LengthValue::Percent(1.)],
        ..block.clone()
    };
    let low = BoxStyle {
        size: [LengthValue::Auto, px(50.)],
        align_content: AlignContent::End,
        ..block.clone()
    };
    let cases = [
        (vec![padded(block.clone())], [15., 33.]),
        (vec![padded(column.clone())], [15., 13.]),
        (vec![block.clone(), padded(block.clone())], [15., 33.]),
        (
            vec![padded(column.clone()), padded(block.clone())],
            [20., 36.],
        ),
        (
            vec![padded(block.clone()), padded(column.clone())],
            [20., 16.],
        ),
        (vec![wrapper.clone(), wrapper, block.clone()], [10., 30.]),
        (vec![padded(block.clone()), end], [15., 23.]),
        (vec![low], [10., 60.]),
    ];
    for container in [block, column] {
        for (around, at) in &cases {
            for (inset, expected) in [
                ([None; 4], *at),
                ([None, None, None, Some(7.)], [7., at[1]]),
                ([Some(4.), None, None, None], [at[0], 4.]),
                ([None, Some(1.), Some(2.), None], [169., 88.]),
            ] {
                let absolute = BoxStyle {
                    position: Position::Absolute,
                    inset: inset.map(|v| v.map_or(LengthValue::Auto, px)),
                    ..sized(30., 10.)
                };
                let mut inside = vec![node(sized(40., 20.), vec![]), node(absolute, vec![])];
                for s in around.iter().rev() {
                    inside = vec![node(s.clone(), inside)];
                }
                let [x, y] = expected;
                let what = format!("{:?} {around:?} {inset:?}", container.display);
                assert_last(&page(container.clone(), inside), [x, y, 30., 10.], &what);
            }
        }
    }
}

/// A box between two insets has the size of its containing block, not of the static box.
#[test]
fn a_box_that_fills_its_containing_block_reads_nothing_of_a_static_box() {
    let absolute = BoxStyle {
        position: Position::Absolute,
        inset: [px(0.); 4],
        ..style(Display::Block)
    };
    for around in [style(Display::Block), flex(FlexDirection::Row)] {
        let inside = vec![
            node(sized(40., 20.), vec![]),
            node(absolute.clone(), vec![]),
        ];
        let around = node(around, inside);
        let root = page(style(Display::Block), vec![around]);
        assert_last(&root, [0., 0., 200., 100.], "between insets");
    }
}

/// A row makes a column as high as the box beside it. The column has laid out its item at the height
/// of the content before, and at `0.` and `30.` that layout stands.
#[test]
fn an_item_measured_before_its_column_is_stretched_leaves_a_box_to_the_row() {
    for tall in [0_f32, 30., 60., 200.] {
        for flex_grow in [0., 1.] {
            for (inset, at) in [
                ([None; 4], [0., 20.]),
                (
                    [None, Some(1.), Some(2.), None],
                    [269., tall.max(20.) - 12.],
                ),
            ] {
                let absolute = BoxStyle {
                    position: Position::Absolute,
                    inset: inset.map(|v| v.map_or(LengthValue::Auto, px)),
                    ..sized(30., 10.)
                };
                let item = BoxStyle {
                    flex_basis: LengthValue::Percent(0.5),
                    flex_grow,
                    ..style(Display::Block)
                };
                let column = BoxStyle {
                    min_size: [px(0.), LengthValue::Auto],
                    flex_basis: px(0.),
                    flex_grow: 1.,
                    ..flex(FlexDirection::Column)
                };
                let row = BoxStyle {
                    position: Position::Relative,
                    size: [px(300.), LengthValue::Auto],
                    ..flex(FlexDirection::Row)
                };
                let inside = vec![node(sized(40., 20.), vec![]), node(absolute, vec![])];
                let column = node(column, vec![node(item, inside)]);
                let root = node(row, vec![node(sized(40., tall), vec![]), column]);
                let [x, y] = at;
                let expected = [if inset[1].is_none() { x + 40. } else { x }, y, 30., 10.];
                assert_last(&root, expected, &format!("{tall} {flex_grow} {inset:?}"));
            }
        }
    }
}

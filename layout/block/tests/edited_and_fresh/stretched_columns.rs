//! Edits in columns that a row stretches, around items with a percentage basis. Each such item is
//! no lower than its content, which the row's first layout of the column has measured.
use super::*;

fn column(height: LengthValue) -> BoxStyle {
    BoxStyle {
        min_size: [px(0.), height],
        ..flex(FlexDirection::Column)
    }
}

fn words(n: i32) -> Node {
    text(style(Display::Block), n)
}

/// Cards in each other: a row around a column around an item of the whole height, with a text
/// under each. The innermost text comes after the boxes around it.
fn cards(levels: usize, display: Display, grow: f32, tall: f32) -> Node {
    cards_around(words(3), levels, display, grow, tall)
}

fn cards_around(content: Node, levels: usize, display: Display, grow: f32, tall: f32) -> Node {
    (0..levels).fold(content, |inner, _| {
        let item = BoxStyle {
            flex_basis: LengthValue::Percent(1.),
            flex_grow: grow,
            ..style(display)
        };
        let beside = BoxStyle {
            flex_shrink: 0.,
            ..sized(px(20.), px(tall))
        };
        let column = node(
            column(LengthValue::Auto),
            vec![node(item, vec![inner]), words(1)],
        );
        node(flex(FlexDirection::Row), vec![column, node(beside, vec![])])
    })
}

#[test]
fn an_edit_shows_in_an_item_as_high_as_its_content() {
    for display in [Display::Block, Display::Flex, Display::Grid] {
        for grow in [0., 1.] {
            for tall in [0., 60., 200.] {
                for levels in [1, 2, 3] {
                    let page = node(
                        sized(px(200.), LengthValue::Auto),
                        vec![cards(levels, display, grow, tall)],
                    );
                    let inner = 1 + 3 * levels;
                    let edits = [
                        Edit::Text(inner, 9),
                        Edit::Text(inner, 40),
                        Edit::Style(2, column(px(90.))),
                        Edit::Text(inner, 8),
                        Edit::Style(0, sized(px(120.), LengthValue::Auto)),
                        Edit::Text(inner, 1),
                        Edit::Style(2, column(LengthValue::Auto)),
                        Edit::Text(inner, 12),
                    ];
                    assert_fresh(page, &edits);
                }
            }
        }
    }
}

/// Each level adds the same work, to a first layout and to an edit that makes every box higher.
#[test]
fn cards_in_each_other_are_not_laid_out_twice_at_each_level() {
    for display in [Display::Block, Display::Flex] {
        let work = [2, 4, 6].map(|levels| {
            let page = node(style(Display::Block), vec![cards(levels, display, 0., 0.)]);
            assert_fresh(page, &[Edit::Text(1 + 3 * levels, 40)])[0].clone()
        });
        for turn in [0, 1] {
            let [two, four, six] = [0, 1, 2].map(|n: usize| work[n][turn]);
            assert!(six - four <= four - two + 8, "{display:?} {turn}: {work:?}");
        }
    }
}

/// A column in another is measured while the outer one is, and laid out again at the height of
/// its line, which the box beside it gives. An edit that leaves that height stops in the innermost
/// row, at any number of levels.
#[test]
fn an_edit_stops_in_the_innermost_row_that_keeps_its_height() {
    for display in [Display::Block, Display::Flex] {
        let work = [2, 4, 6].map(|levels| {
            let content = node(sized(px(100.), LengthValue::Auto), vec![words(3)]);
            let cards = cards_around(content, levels, display, 0., 90.);
            let inner = 2 + 3 * levels;
            let edits = [2, 3, 2].map(|n| Edit::Text(inner, n));
            assert_fresh(node(style(Display::Block), vec![cards]), &edits)[0].clone()
        });
        for turn in [1, 2, 3] {
            let [two, four, six] = [0, 1, 2].map(|n: usize| work[n][turn]);
            assert!(two == four && four == six, "{display:?} {turn}: {work:?}");
        }
    }
}

/// A column of automatic height around an item with a basis in pixels. The item is as high as its
/// content, which the row laid out before it became a column. Percentages inside then refer to
/// that height (CSS Flexbox 1 §9.8).
#[test]
fn a_row_that_becomes_a_column_gives_its_item_a_definite_height() {
    for display in [Display::Block, Display::Flex] {
        for basis in [0., 26.] {
            let item = BoxStyle {
                flex_basis: px(basis),
                ..style(display)
            };
            let half = sized(LengthValue::Auto, LengthValue::Percent(0.5));
            let item = node(item, vec![words(3), node(half, vec![])]);
            let turned = |direction| BoxStyle {
                align_items: AlignItems::FlexEnd,
                ..flex(direction)
            };
            let row = node(turned(FlexDirection::Row), vec![item]);
            let page = node(sized(px(40.), LengthValue::Auto), vec![row]);
            let edits = [
                Edit::Text(3, 2),
                Edit::Style(1, turned(FlexDirection::Column)),
                Edit::Text(3, 4),
                Edit::Style(1, turned(FlexDirection::Row)),
                Edit::Style(1, turned(FlexDirection::Column)),
            ];
            assert_fresh(page, &edits);
        }
    }
}

/// The item's content was measured while the column had no height, so that a percentage in it
/// counted as `auto`. Its record asks that again, and an edit that leaves the height stops there.
#[test]
fn an_edit_stops_in_an_item_that_reads_a_percentage_of_the_height() {
    let work = [LengthValue::Auto, LengthValue::Percent(0.5)].map(|basis| {
        let share = BoxStyle {
            flex_basis: basis,
            ..style(Display::Block)
        };
        let item = BoxStyle {
            flex_basis: LengthValue::Percent(1.),
            ..flex(FlexDirection::Column)
        };
        let shares = vec![node(share, vec![words(3)]), words(1)];
        let around = node(
            column(LengthValue::Auto),
            vec![node(item, shares), words(1)],
        );
        let page = node(
            sized(px(200.), LengthValue::Auto),
            vec![node(flex(FlexDirection::Row), vec![around])],
        );
        assert_fresh(page, &[2, 3, 2, 3].map(|n| Edit::Text(5, n)))[0].clone()
    });
    let more = |turn: usize| work[1][turn] - work[0][turn];
    for turn in 2..5 {
        assert!(more(turn) <= more(0), "{turn}: {work:?}");
    }
}

/// The content of an item gives its automatic minimum, not the height of its own that another kind
/// of container laid it out at (CSS Flexbox 1 §4.5).
#[test]
fn a_box_that_becomes_a_column_shows_the_minimum_of_its_item() {
    let row = BoxStyle {
        align_items: AlignItems::FlexStart,
        ..flex(FlexDirection::Row)
    };
    for before in [style(Display::Grid), style(Display::Block), row] {
        for (display, basis) in [
            (Display::Block, 0.),
            (Display::Flex, 0.),
            (Display::Flex, 26.),
        ] {
            for inside in [vec![], vec![words(1)]] {
                let item = BoxStyle {
                    display,
                    flex_basis: px(basis),
                    flex_grow: 1.,
                    ..sized(LengthValue::Auto, px(150.))
                };
                let hidden = node(style(Display::None), vec![]);
                let item = node(item, [vec![hidden], inside].concat());
                let page = node(
                    style(Display::Block),
                    vec![node(before.clone(), vec![item])],
                );
                let column = flex(FlexDirection::Column);
                let edits = [column.clone(), before.clone(), column].map(|s| Edit::Style(1, s));
                assert_fresh(page, &edits);
            }
        }
    }
}

/// An image takes its width from the height of its row, which leaves that height unproved. A column
/// that holds an item with such a row to its content's height is unproved too, and so is the row
/// around the column.
#[test]
fn a_column_proves_its_height_only_where_its_item_does() {
    for (width, proof) in [
        (LengthValue::Auto, HeightProof::Unproved),
        (LengthValue::Percent(1.), HeightProof::Measured),
    ] {
        let mut image = sized(width, LengthValue::Auto);
        image.leaf_sizing = LeafSizing::Replaced {
            ratio_from_host: true,
        };
        let item = BoxStyle {
            flex_basis: LengthValue::Percent(1.),
            ..flex(FlexDirection::Column)
        };
        let pictures = vec![Node(image, images::loaded(6, 3), vec![])];
        let item = node(item, vec![node(flex(FlexDirection::Row), pictures)]);
        let around = node(column(LengthValue::Auto), vec![item]);
        let beside = node(sized(px(20.), px(9.)), vec![]);
        let row = node(flex(FlexDirection::Row), vec![around, beside]);
        let page = node(sized(px(200.), LengthValue::Auto), vec![row]);
        let edits = [
            Edit::Style(0, sized(px(150.), LengthValue::Auto)),
            Edit::Style(2, column(px(30.))),
        ];
        for how in [Lay::Edited, Lay::EditedInSteps] {
            PROOFS.take();
            turns(&in_width(320), &page, &edits, how);
            assert_eq!(PROOFS.take()[2][1], proof, "{width:?}");
        }
    }
}

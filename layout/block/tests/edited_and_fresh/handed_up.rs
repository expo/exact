//! Edits around absolute boxes in static boxes. The box that contains them places more boxes than
//! it has children.
use super::*;

fn absolute(inset: [Option<f32>; 4]) -> BoxStyle {
    BoxStyle {
        position: Position::Absolute,
        inset: inset.map(|v| v.map_or(LengthValue::Auto, px)),
        ..style(Display::Block)
    }
}

/// 0 page, and in it `count` static boxes of a text and an absolute box around a text: 1 > 2, 3 > 4
/// the first.
fn page(container: &BoxStyle, around: &BoxStyle, count: usize) -> Node {
    let words = |n| text(style(Display::Block), n);
    let line = |i: usize| {
        let inset = [[None; 4], [Some(5.), Some(7.), None, None], [Some(0.); 4]][i % 3];
        let badge = node(absolute(inset), vec![words(1)]);
        node(around.clone(), vec![words(2), badge])
    };
    node(window(container, 200.), (0..count).map(line).collect())
}

fn window(container: &BoxStyle, width: f32) -> BoxStyle {
    BoxStyle {
        position: Position::Relative,
        size: [px(width), px(120.)],
        ..container.clone()
    }
}

/// One child fits the list of a layout. More than four are listed in chunks, which a later layout
/// keeps.
const COUNTS: [usize; 2] = [1, 6];

fn containers() -> [BoxStyle; 3] {
    [
        style(Display::Block),
        flex(FlexDirection::Column),
        flex(FlexDirection::Row),
    ]
}

/// Boxes leave the containing block and come back: they are hidden, in the flow, or contained by the
/// box around them. A resize in between lays all out again.
#[test]
fn a_containing_block_places_the_boxes_that_are_left_to_it() {
    for container in containers() {
        for around in containers() {
            for count in COUNTS {
                let last = 4 * count - 3;
                let of = |s: &BoxStyle, position| BoxStyle {
                    position,
                    ..s.clone()
                };
                let hidden = style(Display::None);
                let resize = |width| Edit::Style(0, window(&container, width));
                let mut edits = vec![];
                for at in [last, 1] {
                    let badge = absolute([None, Some(3.), None, None]);
                    edits.extend([
                        Edit::Style(at + 2, hidden.clone()),
                        resize(150.),
                        Edit::Style(at + 2, badge.clone()),
                        Edit::Text(at + 3, 9),
                        Edit::Style(at, of(&around, Position::Relative)),
                        resize(90.),
                        Edit::Style(at, around.clone()),
                        Edit::Text(at + 1, 5),
                        Edit::Style(at + 2, of(&badge, Position::Static)),
                        resize(200.),
                        Edit::Style(at + 2, badge),
                        Edit::AtOnce(vec![Edit::Style(at, hidden.clone()), resize(150.)]),
                        Edit::Style(at, around.clone()),
                    ]);
                }
                let root = page(&container, &around, count);
                assert_kept(&root, &edits);
                assert_fresh(root, &edits);
            }
        }
    }
}

/// A box placed for a static child can stand in the place that a hidden child leaves in the count.
#[test]
fn a_hidden_child_and_a_box_left_by_another_are_not_taken_for_all_children() {
    let badge = node(absolute([None; 4]), vec![text(style(Display::Block), 1)]);
    let item = |n| node(style(Display::Block), vec![text(style(Display::Block), n)]);
    for container in containers() {
        for hidden in 0..4 {
            let mut kids: Vec<_> = (1..4).map(item).collect();
            kids[1].2.push(badge.clone());
            kids.insert(hidden, node(style(Display::None), vec![]));
            let root = node(
                BoxStyle {
                    position: Position::Relative,
                    size: [px(200.), LengthValue::Auto],
                    ..container.clone()
                },
                kids,
            );
            // The boxes in tree order, with the text of each item behind it.
            let mut at = 0;
            let mut texts = vec![];
            for kid in &root.2 {
                at += 1;
                if !kid.2.is_empty() {
                    texts.push(at + 1);
                }
                at += kid.2.len() + kid.2.iter().map(|kid| kid.2.len()).sum::<usize>();
            }
            let edits: Vec<_> = [9, 4, 14, 1]
                .into_iter()
                .flat_map(|words| texts.iter().map(move |&at| Edit::Text(at, words)))
                .collect();
            assert_kept(&root, &edits);
            assert_fresh(root, &edits);
        }
    }
}

/// 0 page > 1 static block > 2 grid > 3 absolute box, 4 block, 5 column > 6 hidden box.
#[test]
fn a_block_that_leaves_a_box_to_another_is_not_resumed_without_it() {
    let hidden = |position| BoxStyle {
        position,
        ..style(Display::None)
    };
    let beside = |display, height| BoxStyle {
        size: [LengthValue::Auto, height],
        ..style(display)
    };
    let kids = vec![
        node(
            grid(Display::Grid, 1),
            vec![node(absolute([None; 4]), vec![])],
        ),
        node(beside(Display::None, LengthValue::Auto), vec![]),
        node(
            flex(FlexDirection::Column),
            vec![node(hidden(Position::Static), vec![])],
        ),
    ];
    let around = node(style(Display::Block), kids);
    let root = node(window(&flex(FlexDirection::Column), 300.), vec![around]);
    let edits = [
        Edit::Style(4, beside(Display::Flex, px(70.))),
        Edit::AtOnce(vec![Edit::Style(6, hidden(Position::Relative))]),
        Edit::Style(4, beside(Display::Flex, px(30.))),
        Edit::Style(5, beside(Display::Block, px(20.))),
    ];
    assert_kept(&root, &edits);
    assert_fresh(root, &edits);
}

/// A box that begins to contain what it left to another keeps its list of children, and adds the
/// absolute boxes after the last. 1 is around rows of a text and a badge, and 2 > 3, 4 is the first.
#[test]
fn a_box_is_added_after_a_list_that_stands() {
    let badge = node(absolute([None; 4]), vec![]);
    let line = text(style(Display::Block), 1);
    let row = node(style(Display::Block), vec![line, badge]);
    for count in [6, CHUNK_SIZE, CHUNK_SIZE + 1] {
        let around = node(style(Display::Block), vec![row.clone(); count]);
        let root = node(window(&style(Display::Block), 200.), vec![around]);
        let edits = [Position::Relative, Position::Static, Position::Absolute].map(|position| {
            let around = BoxStyle {
                position,
                ..style(Display::Block)
            };
            Edit::Style(1, around)
        });
        assert_kept(&root, &edits);
        assert_fresh(root, &edits);
    }
}

/// The absolute child of a static box is not in the list of that box, so without one of the others
/// the list that stands is longer than the new one. 1 is around the rows 2 to 7 and the badge.
#[test]
fn a_list_that_stands_ends_after_the_last_child() {
    let row = |display| text(style(display), 1);
    let mut kids = vec![row(Display::Block); 6];
    kids.push(node(absolute([None; 4]), vec![]));
    let around = node(style(Display::Block), kids);
    let root = node(window(&style(Display::Block), 200.), vec![around]);
    let edits = [(4, Display::None), (7, Display::None), (4, Display::Block)]
        .map(|(at, display)| Edit::Style(at, row(display).0));
    assert_kept(&root, &edits);
    assert_fresh(root, &edits);
}

/// The layout of a long block is patched where a row changes. One that begins to leave a box to the
/// page needs a new layout of the block, or nobody places the box.
#[test]
fn a_row_of_a_long_block_begins_to_leave_a_box_to_the_page() {
    const ROWS: usize = 20;
    // 0 page > 1 block > { 2 row > 3, 4 }, { 5 row > 6, 7 }, ...
    for shown in [absolute([None; 4]), absolute([Some(0.); 4])] {
        let hidden = BoxStyle {
            display: Display::None,
            ..shown.clone()
        };
        let line = || text(style(Display::Block), 1);
        let row = node(
            style(Display::Block),
            vec![line(), node(hidden.clone(), vec![])],
        );
        let around = node(style(Display::Block), vec![row; ROWS]);
        let root = node(window(&flex(FlexDirection::Column), 200.), vec![around]);
        for row in [0, ROWS / 2, ROWS - 1] {
            let at = 3 * row + 4;
            let edits = [&shown, &hidden, &shown].map(|s| Edit::Style(at, s.clone()));
            assert_kept(&root, &edits);
            assert_fresh(root.clone(), &edits);
        }
    }
}

/// 1 is around 2, a row, and 3, an absolute box. Without the row it has as many children as it
/// listed before, and still the row must not keep its record.
#[test]
fn a_child_that_leaves_a_static_box_keeps_no_record() {
    let kids = vec![
        node(style(Display::Block), vec![]),
        node(absolute([None; 4]), vec![]),
    ];
    let around = node(style(Display::Block), kids);
    let root = node(window(&style(Display::Block), 200.), vec![around]);
    let edits = [Display::None, Display::Block].map(|display| Edit::Style(2, style(display)));
    assert_kept(&root, &edits);
    assert_fresh(root, &edits);
}

/// An alignment that the insets of the box leave unread is told on every path, or a layout would
/// differ from its record. 1 is around the text 2 and the box.
#[test]
fn an_unread_alignment_is_told_to_the_containing_block() {
    let mut badge = absolute([Some(3.), None, None, None]);
    badge.grid_item.align_self = GridAlignment::Standard(AlignSelf::Center);
    let kids = vec![text(style(Display::Block), 1), node(badge, vec![])];
    let around = node(style(Display::Block), kids);
    let root = node(window(&style(Display::Block), 200.), vec![around]);
    let edits = [Edit::Text(2, 9), Edit::Text(2, 4)];
    assert_kept(&root, &edits);
    assert_fresh(root, &edits);
}

/// A resize costs what it does where the static boxes are positioned, and at most the layout of each
/// absolute box more, which the page places anew. A row is left out: it lays out no positioned item
/// again that keeps its width.
#[test]
fn a_resize_costs_what_it_does_beside_positioned_boxes() {
    const COUNT: usize = 6;
    for container in [style(Display::Block), flex(FlexDirection::Column)] {
        let resizes = [150., 90., 200., 150.].map(|w| Edit::Style(0, window(&container, w)));
        let work = |position| {
            let around = BoxStyle {
                position,
                ..style(Display::Block)
            };
            assert_fresh(page(&container, &around, COUNT), &resizes)[0].clone()
        };
        let (handed_up, contained) = (work(Position::Static), work(Position::Relative));
        for (cost, least) in handed_up.iter().zip(&contained) {
            let most = least + 3 * COUNT as u32;
            assert!(*cost <= most, "{handed_up:?} {contained:?}");
        }
    }
}

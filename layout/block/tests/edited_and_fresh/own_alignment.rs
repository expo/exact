//! Edits around absolute boxes with an alignment of their own, as badges have.
use super::*;

/// Gives a box its `align-self` as an app's style does: flex and the other solvers each read a
/// field.
fn align(s: &mut BoxStyle, own: AlignSelf) {
    s.align_self = own;
    s.grid_item.align_self = GridAlignment::Standard(own);
}

fn aligned(own: AlignSelf, inset: [Option<f32>; 4]) -> BoxStyle {
    let mut s = style(Display::Block);
    s.position = Position::Absolute;
    s.inset = inset.map(|v| v.map_or(LengthValue::Auto, px));
    align(&mut s, own);
    s
}

const CORNER: [Option<f32>; 4] = [Some(5.), Some(7.), None, None];
const ROWS: usize = 24;

/// 0 page, and in it rows of a text and a badge around a text: 1 > 2, 3 > 4 the first.
fn page(row: &BoxStyle, badge: &BoxStyle) -> Node {
    let words = |n| text(style(Display::Block), n);
    let row = BoxStyle {
        position: Position::Relative,
        ..row.clone()
    };
    let line = node(row, vec![words(2), node(badge.clone(), vec![words(1)])]);
    node(style(Display::Block), vec![line; ROWS])
}

/// An alignment of the badges costs no first layout, text edit or resize more.
#[test]
fn edits_beside_an_aligned_box_cost_what_they_do_beside_another() {
    let edits = [
        Edit::Text(2, 3),
        Edit::Text(4, 2),
        Edit::Style(0, sized(px(200.), LengthValue::Auto)),
        Edit::Style(0, sized(px(100.), LengthValue::Auto)),
        Edit::Text(4 * ROWS, 9),
    ];
    for row in [
        flex(FlexDirection::Row),
        flex(FlexDirection::Column),
        style(Display::Block),
    ] {
        let work = |own| assert_fresh(page(&row, &aligned(own, CORNER)), &edits)[0].clone();
        let plain = work(AlignSelf::Auto);
        for own in [
            AlignSelf::Start,
            AlignSelf::Center,
            AlignSelf::FlexEnd,
            AlignSelf::Stretch,
        ] {
            assert_eq!(work(own), plain, "{own:?} {:?}", row.display);
        }
    }
}

/// Each edit gives the badge another alignment or other insets, or its text another length.
#[test]
fn an_edit_gives_an_absolute_box_another_alignment() {
    use AlignSelf::*;
    let insets = [
        CORNER,
        [None; 4],
        [None, None, Some(3.), None],
        [Some(5.); 4],
    ];
    let mut edits = vec![];
    for (i, own) in [
        Center, Auto, End, FlexStart, Stretch, Baseline, Normal, SafeCenter, Start, FlexEnd,
    ]
    .into_iter()
    .enumerate()
    {
        for k in 0..insets.len() {
            edits.push(Edit::Style(3, aligned(own, insets[(i + k) % 4])));
        }
        edits.push(Edit::Text(4, [1, 9, 2][i % 3]));
        edits.push(Edit::Style(0, sized(px([90., 250.][i % 2]), px(60.))));
    }
    for direction in [FlexDirection::Row, FlexDirection::ColumnReverse] {
        assert_fresh(page(&flex(direction), &aligned(Auto, CORNER)), &edits);
    }
    assert_fresh(page(&style(Display::Block), &aligned(Auto, CORNER)), &edits);
}

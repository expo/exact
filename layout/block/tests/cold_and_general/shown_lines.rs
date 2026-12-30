//! Lines that show past the box of their text count as its overflow on the fast path too.
use super::implicit_column::assert_cold_with_blocks;
use super::*;

/// In a box that scrolls, around `inside`: the overflow of the text in it, and how far it scrolls.
#[track_caller]
fn assert_overflow(inside: Node, expected: [[f32; 4]; 2]) {
    let root = scrolling(inside);
    assert_cold_with_blocks(&root);
    assert_scrolled(root, expected);
}

fn scrolling(inside: Node) -> Node {
    let mut root = style(Display::Block);
    root.overflow = [Overflow::Auto; 2];
    node(root, vec![inside])
}

#[track_caller]
fn assert_scrolled(root: Node, expected: [[f32; 4]; 2]) {
    let rect = |r: LayoutRect| [r.x, r.y, r.width, r.height].map(|v| v.raw() as f32 / 64.);
    for layout in LAYOUTS {
        let tree = layout(&root);
        let text = tree.fragments.first().unwrap();
        let root = &tree.fragments[tree.root.0 as usize];
        let scroll = root.scroll.as_ref().unwrap();
        assert_eq!([text.overflow, scroll.overflow].map(rect), expected);
    }
}

/// A text 24 wide, whose five words of 40 by 16 stand below one another.
fn narrow(mut s: BoxStyle) -> Node {
    s.size[0] = px(24.);
    text(s)
}

fn right_aligned(mut s: BoxStyle) -> BoxStyle {
    s.margin[3] = px(300.);
    s
}

#[test]
fn a_word_wider_than_its_box_reaches_the_boxes_around_it() {
    let past = [0., 0., 40., 80.];
    let block = || style(Display::Block);
    let item = || narrow(right_aligned(block()));
    let inside = |outer: BoxStyle| node(outer, vec![item()]);
    for outer in [
        style(Display::Block),
        style(Display::Flex),
        columns(Display::Grid, &[320.]),
    ] {
        assert_overflow(inside(outer), [past, [0., 0., 340., 80.]]);
    }
    let mut column = style(Display::Flex);
    column.flex_direction = FlexDirection::Column;
    assert_overflow(inside(column), [past, [0., 0., 340., 80.]]);

    let mut positioned = block();
    positioned.position = Position::Absolute;
    positioned.inset[3] = px(300.);
    let mut around = block();
    around.position = Position::Relative;
    let around = node(around, vec![narrow(positioned)]);
    assert_overflow(around, [past, [0., 0., 340., 80.]]);
}

#[test]
fn a_text_shorter_than_its_lines_reaches_below() {
    let mut short = style(Display::Block);
    short.size = [px(80.), px(20.)];
    let past = [0., 0., 80., 48.];
    let block = || style(Display::Block);
    let inside = |outer, text| node(outer, vec![text]);
    for outer in [
        block(),
        style(Display::Flex),
        columns(Display::Grid, &[320.]),
    ] {
        let root = inside(outer, text(short.clone()));
        assert_overflow(root, [past, [0., 0., 320., 48.]]);
    }
    let mut column = style(Display::Flex);
    column.flex_direction = FlexDirection::Column;
    column.size[1] = px(20.);
    let mut cut = style(Display::Block);
    cut.size[0] = px(80.);
    cut.min_size[1] = px(0.);
    assert_overflow(inside(column, text(cut)), [past, [0., 0., 320., 48.]]);
}

#[test]
fn a_box_that_clips_keeps_its_lines_in() {
    let mut clips = style(Display::Block);
    clips.overflow = [Overflow::Hidden; 2];
    assert_overflow(
        narrow(clips.clone()),
        [[0., 0., 24., 80.], [0., 0., 320., 80.]],
    );
    let around = node(clips, vec![narrow(right_aligned(style(Display::Block)))]);
    assert_overflow(around, [[0., 0., 40., 80.], [0., 0., 320., 80.]]);
}

#[test]
fn a_text_that_clips_one_axis_shows_its_lines_in_the_other() {
    let past = [0., 0., 40., 80.];
    let mut column = style(Display::Flex);
    column.flex_direction = FlexDirection::Column;
    let grid = columns(Display::Grid, &[320.]);
    for outer in [style(Display::Block), style(Display::Flex), column, grid] {
        for (clips, scrolled) in [
            ([Overflow::Clip, Overflow::Visible], [324., 80.]),
            ([Overflow::Visible, Overflow::Clip], [340., 20.]),
        ] {
            let mut short = right_aligned(style(Display::Block));
            short.size[1] = px(20.);
            short.overflow = clips;
            let root = node(outer.clone(), vec![narrow(short)]);
            assert_overflow(root, [past, [0., 0., scrolled[0], scrolled[1]]]);
        }
    }
}

/// The general solver lays this out.
#[test]
fn a_line_from_right_to_left_reaches_left() {
    let mut s = right_aligned(style(Display::Block));
    s.writing.direction = Direction::Rtl;
    let root = scrolling(narrow(s));
    assert_scrolled(root, [[-16., 0., 40., 80.], [0., 0., 324., 80.]]);
}

/// The general solver lays this out. The lines of 40 stand 80 wide, from the right or the left edge
/// of a box of 10 by 24, and start at its top or, from right to left, at its bottom.
#[test]
fn a_vertical_line_reaches_below() {
    use Direction::{Ltr, Rtl};
    use WritingMode::{VerticalLr, VerticalRl};
    for (mode, direction, text_overflow, scrolled) in [
        (VerticalRl, Ltr, [-70., 0., 80., 40.], [320., 60.]),
        (VerticalLr, Ltr, [0., 0., 80., 40.], [380., 60.]),
        (VerticalRl, Rtl, [-70., -16., 80., 40.], [320., 44.]),
        (VerticalLr, Rtl, [0., -16., 80., 40.], [380., 44.]),
    ] {
        let mut s = right_aligned(style(Display::Block));
        s.margin[0] = px(20.);
        s.size = [px(24.), px(10.)];
        s.writing.mode = mode;
        s.writing.direction = direction;
        let root = scrolling(text(s));
        assert_scrolled(root, [text_overflow, [0., 0., scrolled[0], scrolled[1]]]);
    }
}

//! A row stretches a column to the height of its content. The only item, with a percentage of that
//! height, fills the column whether the height is given or not, so the row keeps the layout from
//! before it had one. An edit can bring another item to it and leave the column as high as it was:
//! its row must then ask it again.
use super::heights_in_grids::with;
use super::*;

/// The heights of the boxes in the column after the first layout and each edit, which are those of
/// browsers. The column stands in a row, or in another column in one.
#[track_caller]
fn assert_heights(column: &Node, edits: impl Fn(usize) -> Vec<Edit>, expected: &[&[i32]]) {
    for depth in [0, 1] {
        let inside = (0..depth).fold(column.clone(), |inside, _| {
            node(super::column(), vec![inside])
        });
        let page = row(vec![inside]);
        let edits = edits(1 + depth);
        assert_fresh(page.clone(), &edits);
        for how in [Lay::Edited, Lay::EditedInSteps] {
            let heights: Vec<Vec<_>> = (turns(&in_width(320), &page, &edits, how).0.iter())
                .map(|boxes| {
                    boxes[2 + depth..]
                        .iter()
                        .map(|b| b.2.height.raw())
                        .collect()
                })
                .collect();
            assert_eq!(heights, expected);
        }
    }
}

fn lines(count: i32) -> i32 {
    count * 16 * 64
}

#[test]
fn a_column_shows_that_its_text_left_the_item_that_filled_it() {
    for display in [Display::Block, Display::Flex, Display::Grid] {
        // Exactly 9.6px at 0.4.
        for (shrink, height) in [(0., lines(1)), (0.4, 615), (1., 0)] {
            let item = with(sized(LengthValue::Auto, LengthValue::Percent(1.)), |s| {
                (s.display, s.flex_shrink) = (display, shrink);
            });
            let words = text(style(Display::Block), 7);
            let column = node(column(), vec![node(item, vec![words])]);
            for place in [0, 1] {
                let moves = |column| {
                    let (item, words) = (column + 1, column + 2);
                    vec![
                        Edit::Move(words, column, place),
                        Edit::Move(words, item, 0),
                        Edit::Move(words, column, place),
                    ]
                };
                let inside = [lines(1); 2];
                // The boxes are in the order they stand in.
                let mut beside = [lines(1); 2];
                beside[1 - place] = height;
                assert_heights(&column, moves, &[&inside, &beside, &inside, &beside]);
            }
        }
    }
}

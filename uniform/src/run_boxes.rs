//! What lies under the letters of the runs of a text that have a background or a border of their own.
use crate::{Change, Manner, Page, lower::fills};
use exact_painted::RunBox;

/// Draws them in a text with this corner. The border stands around the words and their padding. A run on
/// several lines has its left and its right border and its round corners only where it starts and ends (CSS
/// Backgrounds 3 §5.4, `slice`).
pub(crate) fn run_boxes(
    runs: &[RunBox],
    corner: [f32; 2],
    group: u32,
    manner: Manner,
    (out, changes): (&mut Page, &mut Vec<Change>),
) {
    for run in runs {
        for ([x, y, width, height], [left, right]) in &run.pieces {
            let mut paint = run.paint;
            if !left {
                paint.left = 0.;
                (paint.top_left_x, paint.top_left_y) = (0., 0.);
                (paint.bottom_left_x, paint.bottom_left_y) = (0., 0.);
            }
            if !right {
                paint.right = 0.;
                (paint.top_right_x, paint.top_right_y) = (0., 0.);
                (paint.bottom_right_x, paint.bottom_right_y) = (0., 0.);
            }
            let place = (
                corner[0] + x - paint.left,
                corner[1] + y - paint.top,
                width + paint.left + paint.right,
                height + paint.top + paint.bottom,
            );
            let of = (run.patterns, None, group);
            fills(place, &paint, of, manner, [].iter(), out, changes);
        }
    }
}

#[cfg(test)]
#[path = "run_boxes_tests.rs"]
mod tests;

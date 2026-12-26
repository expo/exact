//! Resizes around a box that the fast path declines for its styles.
use super::*;

/// Boxes that the fast path declines, each with a style that lets it take the box, and the box to
/// give that style to, counted from the declined one.
fn declined_boxes() -> Vec<(Node, usize, BoxStyle)> {
    let words = |n| text(style(Display::Block), n);
    let plain = || style(Display::Block);
    let columns = |columns| {
        let mut s = style(Display::Grid);
        s.grid.columns = columns;
        s
    };
    let row = |align_items| BoxStyle {
        align_items,
        ..flex(FlexDirection::Row)
    };
    let ratio = BoxStyle {
        aspect_ratio: Some(AspectRatio::new(1., 1.)),
        ..sized(px(20.), LengthValue::Auto)
    };
    let holds_ratio = || block(vec![words(1), node(ratio.clone(), vec![])]);
    let last_baseline = BoxStyle {
        align_self: AlignSelf::LastBaseline,
        ..plain()
    };
    let fitted = sized(
        LengthValue::Keyword(SizeKeyword::FitContent),
        LengthValue::Auto,
    );
    let fixed = columns(vec![GridTrackSize::Length(px(60.))]);
    vec![
        (
            node(row(AlignItems::LastBaseline), vec![words(2), words(1)]),
            0,
            row(AlignItems::FlexStart),
        ),
        // No width is found for what holds the ratio.
        (
            node(
                BoxStyle {
                    align_items: AlignItems::FlexStart,
                    ..column()
                },
                vec![words(2), holds_ratio()],
            ),
            0,
            column(),
        ),
        (
            node(columns(vec![GridTrackSize::Auto]), vec![holds_ratio()]),
            0,
            fixed.clone(),
        ),
        (node(columns(vec![]), vec![words(2)]), 0, fixed.clone()),
        (
            node(
                columns(vec![GridTrackSize::FitContent(px(60.))]),
                vec![words(2)],
            ),
            0,
            fixed.clone(),
        ),
        (node(fixed, vec![text(last_baseline, 2)]), 1, plain()),
        (block(vec![node(fitted, vec![words(2)])]), 1, plain()),
    ]
}

/// A resize tries the columns around the box once. The next resizes do not, until its style changes.
#[test]
fn resizes_try_the_boxes_around_a_declined_one_again_only_after_an_edit() {
    let page = |width| {
        let size = [px(width), LengthValue::Auto];
        BoxStyle { size, ..column() }
    };
    let resize = |width| Edit::Style(0, page(width));
    for (n, (declined, at, taken)) in declined_boxes().into_iter().enumerate() {
        let mut inner = declined;
        for _ in 0..6 {
            let list = (0..10).map(|_| text(style(Display::Block), 3)).collect();
            inner = node(column(), vec![node(column(), list), inner]);
        }
        let root = node(page(300.), vec![inner]);
        // Each column stands before its list of ten, and that before what else it holds.
        let edit = || Edit::Style(1 + 6 * 12 + at, taken.clone());
        let resizes = || [290., 280., 270., 260., 250.].map(resize);
        let mut edits: Vec<_> = resizes().into();
        edits.push(edit());
        edits.extend([240., 230.].map(resize));
        let [work, steps] = assert_fresh(root.clone(), &edits);
        assert!(
            work[2] * 5 < work[1] * 4 && work[1] < steps[1],
            "{n} {work:?}"
        );
        edits.rotate_left(5);
        let [plain, _] = assert_fresh(root, &edits);
        assert!(work[8] <= plain[3], "{n} {work:?} {plain:?}");
    }
}

/// A resize lays out the columns twice, the second time at the height that the grid gave them. The
/// fast path tries them then, but stops at a box that it would have to size again.
#[test]
fn a_declined_column_is_not_tried_at_another_height_for_what_it_would_size() {
    let words = |n| text(style(Display::Block), n);
    let holds = |s, inner| {
        let mut inside = vec![words(3); 5];
        inside.push(node(inner, vec![]));
        node(s, inside)
    };
    let mut centred = style(Display::Block);
    (centred.margin[1], centred.margin[3]) = (LengthValue::Auto, LengthValue::Auto);
    let wider_than_the_page = holds(centred, sized(px(500.), px(5.)));
    let part_of_the_height = holds(
        sized(LengthValue::Auto, LengthValue::Percent(0.1)),
        sized(px(5.), LengthValue::Percent(0.5)),
    );
    let page = |width| BoxStyle {
        size: [px(width), LengthValue::Auto],
        ..grid(Display::Grid, 1)
    };
    let edits = [399., 398., 397., 396., 395.].map(|width| Edit::Style(0, page(width)));
    for held in [wider_than_the_page, part_of_the_height] {
        for (n, (declined, ..)) in declined_boxes().into_iter().enumerate() {
            let mut inside = vec![held.clone(); 12];
            inside.push(declined);
            let nested = (0..4).fold(inside, |inside, _| vec![node(column(), inside)]);
            let [work, _] = assert_fresh(node(page(400.), nested), &edits);
            assert!(work[2] * 10 < work[1] * 9, "{n} {work:?}");
            assert!(
                work[3..].iter().all(|&later| later == work[2]),
                "{n} {work:?}"
            );
        }
    }
}

/// An edit finds no width for a grid whose items name their rows: it lays such a grid out so that
/// later edits stop at more boxes in it. The resizes after it find that width.
#[test]
fn resizes_find_a_width_that_the_edit_before_them_did_not() {
    let page = |width| BoxStyle {
        size: [px(width), px(400.)],
        position: Position::Relative,
        ..style(Display::Block)
    };
    let layer = BoxStyle {
        position: Position::Absolute,
        inset: [px(0.); 4],
        ..column()
    };
    let work = |row| {
        let button = || {
            let mut label = style(Display::Block);
            label.grid_item.placement = [GridLine::Line(1), row].map(|at| [at, GridLine::Auto]);
            let mut button = style(Display::Grid);
            button.grid.columns = vec![GridTrackSize::Auto];
            node(button, vec![text(label, 1)])
        };
        let mut buttons = flex(FlexDirection::Row);
        buttons.size[0] = LengthValue::Keyword(SizeKeyword::FitContent);
        let list = (0..10).map(|_| text(style(Display::Block), 3)).collect();
        let inside = vec![
            node(buttons, vec![button(), button()]),
            node(column(), list),
        ];
        // The first button's label stands in the page, the layer, the row and the button.
        let pair = |n| {
            [
                Edit::Text(4, 2 + n % 2),
                Edit::Style(0, page(299. - n as f32)),
            ]
        };
        let mut edits: Vec<_> = (0..14).flat_map(pair).collect();
        edits.extend([200., 190.].map(|width| Edit::Style(0, page(width))));
        let root = node(page(300.), vec![node(layer.clone(), inside)]);
        assert_fresh(root, &edits)[0].clone()
    };
    let [named, unnamed] = [GridLine::Line(1), GridLine::Auto].map(work);
    let dearest = |work: &[u32]| work[2..29].iter().step_by(2).max().copied();
    assert!(
        dearest(&named) <= dearest(&unnamed),
        "{named:?} {unnamed:?}"
    );
    assert_eq!(named[29..], unnamed[29..], "{named:?} {unnamed:?}");
}

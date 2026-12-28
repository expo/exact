//! Rows of keys: items that share the row's width and have a ratio. The numbers are Chromium's.
use super::*;

fn flex(direction: FlexDirection) -> BoxStyle {
    let mut s = style(Display::Flex);
    s.flex_direction = direction;
    s
}

fn key() -> BoxStyle {
    let mut s = style(Display::Block);
    s.aspect_ratio = Some(AspectRatio::new(1., 1.));
    (s.flex_grow, s.flex_basis) = (1., LengthValue::Percent(0.));
    let edge = units(3);
    s.border = LayoutSides {
        top: edge,
        right: edge,
        bottom: edge,
        left: edge,
    };
    s
}

/// Seven keys in 358px, whose shares are not whole units, in a row in `around`.
fn board(around: BoxStyle, change: impl Fn(&mut BoxStyle)) -> Node {
    let mut row = flex(FlexDirection::Row);
    row.gap = [px(8.); 2];
    change(&mut row);
    let row = node(row, (0..7).map(|_| node(key(), vec![])).collect());
    let mut page = style(Display::Block);
    page.size[0] = px(358.);
    node(page, vec![node(around, vec![row])])
}

/// The widths of the keys in 1/64 px.
fn widths(around: BoxStyle, change: impl Fn(&mut BoxStyle)) -> [f32; 7] {
    let root = board(around, change);
    let [cold, general, turn] = [
        solve(&root, u32::MAX),
        solve(&root, 1),
        solve_in_turn(&root),
    ]
    .map(|tree| boxes(&tree));
    assert_eq!(cold, general);
    assert_eq!(cold, turn);
    std::array::from_fn(|i| cold[cold.len() - 7 + i][2] * 64.)
}

/// A key is at least as wide as its row is high once that height is definite. A column of automatic
/// height leaves the row's height indefinite, one of a given height and a grid do not.
#[test]
fn a_definite_height_of_the_row_widens_the_narrower_keys() {
    let shares = [2834., 2835., 2834., 2835., 2834., 2834., 2834.];
    let column = flex(FlexDirection::Column);
    let with = |change: fn(&mut BoxStyle)| {
        let mut s = column.clone();
        change(&mut s);
        s
    };
    let wraps = with(|s| s.flex_wrap = FlexWrap::Wrap);
    for around in [style(Display::Block), column.clone(), wraps] {
        assert_eq!(widths(around, |_| ()), shares);
    }
    let high = with(|s| s.size[1] = px(500.));
    for around in [style(Display::Grid), high] {
        assert_eq!(widths(around, |_| ()), [2835.; 7]);
    }
    let fits = with(|s| s.align_items = AlignItems::FlexStart);
    assert_eq!(widths(fits, |_| ()), [384.; 7]);
    assert_eq!(widths(column, |row| row.size[1] = px(60.)), [3840.; 7]);
}

/// A row as wide as its content holds keys as wide as its height makes them. A minimum height
/// makes them no wider.
#[test]
fn a_height_of_the_row_counts_in_its_content_width() {
    let mut fits = flex(FlexDirection::Column);
    fits.align_items = AlignItems::FlexStart;
    let mut high = flex(FlexDirection::Row);
    high.size[1] = px(60.);
    assert_eq!(widths(high, |_| ()), [3840.; 7]);
    assert_eq!(
        widths(fits.clone(), |row| row.size[1] = px(60.)),
        [3840.; 7]
    );
    assert_eq!(
        widths(fits.clone(), |row| row.min_size[1] = px(60.)),
        [384.; 7]
    );
    fits.size[1] = px(60.);
    assert_eq!(widths(fits.clone(), |row| row.flex_grow = 1.), [3840.; 7]);
    assert_eq!(widths(fits, |row| row.flex_basis = px(60.)), [3840.; 7]);
}

/// The key is higher than wide by its content. The general solver gives the second box half of that
/// height, as in Firefox. In Chromium it has half of the height by the ratio.
#[test]
fn content_of_a_key_that_reads_its_height_is_the_general_solvers() {
    let of_height = |height| {
        let mut s = style(Display::Block);
        s.size[1] = height;
        node(s, vec![])
    };
    let mut root = board(flex(FlexDirection::Column), |_| ());
    root.2[0].2[0].2[0].2 = vec![of_height(px(70.)), of_height(LengthValue::Percent(0.5))];
    let general = boxes(&solve(&root, 1));
    assert_eq!(boxes(&solve(&root, u32::MAX)), general);
    assert_eq!(boxes(&solve_in_turn(&root)), general);
    assert_eq!(general[5][3], 44.5625);
}

/// Beside keys of a given height, the ratios cost less than one more layout of the row, also where
/// it stands in a box that is as wide as its content.
#[test]
fn keys_in_a_column_are_laid_out_once() {
    let column = flex(FlexDirection::Column);
    let mut centred = column.clone();
    (centred.margin[1], centred.margin[3]) = (LengthValue::Auto, LengthValue::Auto);
    centred.max_size[0] = px(480.);
    for inner in [column.clone(), centred] {
        let work = |of_height: bool| {
            let mut root = board(inner.clone(), |_| ());
            let mut inside = root.2.pop().unwrap();
            for key in &mut inside.2[0].2 {
                if of_height {
                    (key.0.aspect_ratio, key.0.size[1]) = (None, px(38.));
                }
            }
            root.2.push(node(column.clone(), vec![inside]));
            solve_and_charge(&root, u32::MAX).1
        };
        assert!(work(false) < work(true) + (3 * 7 + 3));
    }
}

/// Each edit gives the row a height that the keys take a width from, or takes it away.
#[test]
fn edits_around_a_row_of_keys_give_a_fresh_layout() {
    let column = flex(FlexDirection::Column);
    let changes: [fn(&mut BoxStyle); 10] = [
        |_| (),
        |s| s.size[1] = px(500.),
        |s| s.min_size[1] = px(90.),
        |s| s.flex_wrap = FlexWrap::Wrap,
        |s| s.align_items = AlignItems::FlexStart,
        |s| s.flex_direction = FlexDirection::Row,
        |s| (s.flex_direction, s.size[1]) = (FlexDirection::Row, px(60.)),
        |s| {
            (s.flex_direction, s.size[1]) = (FlexDirection::Row, px(60.));
            s.align_items = AlignItems::FlexStart;
        },
        |s| s.display = Display::Grid,
        |s| (s.margin[1], s.margin[3]) = (LengthValue::Auto, LengthValue::Auto),
    ];
    let of = |change: fn(&mut BoxStyle), s: &BoxStyle| {
        let mut s = s.clone();
        change(&mut s);
        s
    };
    let row = board(column.clone(), |_| ()).2[0].2[0].0.clone();
    for from in changes {
        for to in changes {
            // The box around the row, and the row itself.
            assert_edit(board(of(from, &column), |_| ()), &[0], of(to, &column));
            assert_edit(board(column.clone(), from), &[0, 0], of(to, &row));
            // The box around the row as the root, whose solver `assert_edit` keeps.
            let root = board(of(from, &column), |_| ()).2.remove(0);
            let to = of(to, &column);
            if to.display == root.0.display {
                assert_edit(root, &[], to);
            }
        }
        for change in [
            |s: &mut BoxStyle| s.display = Display::None,
            |s: &mut BoxStyle| s.aspect_ratio = None,
            |s: &mut BoxStyle| s.size[1] = px(70.),
        ] {
            let around = || board(of(from, &column), |_| ());
            assert_edit(around(), &[0, 0, 3], of(change, &key()));
        }
        let mut page = style(Display::Block);
        page.size[0] = px(351.5);
        assert_edit(board(of(from, &column), |_| ()), &[], page);
    }
}

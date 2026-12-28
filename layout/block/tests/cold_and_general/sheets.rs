//! Items that share cells in a grid with a height: a scrolling body and a panel over all its rows.
use super::*;
use GridTrackSize::{Auto, Fr, Length, MinMax};

const HEAD: usize = 0;
const PANEL: usize = 2;
const MIDDLE: usize = 3;

/// A head over all columns, a body that scrolls and a panel over all rows and columns, and an
/// item in the middle, in the first and in the last column. `edit` changes the grid and them.
fn sheet(rows: [GridTrackSize; 3], edit: impl Fn(&mut BoxStyle, &mut [(BoxStyle, f32)])) -> Node {
    let mut grid = style(Display::Grid);
    grid.size = [px(240.), px(200.)];
    grid.grid.columns = vec![Auto, Fr(1.), Auto];
    grid.grid.rows = rows.into();
    let item = |lines: [[i32; 2]; 2], width, height| {
        let mut s = style(Display::Block);
        s.grid_item.placement = lines.map(|axis| axis.map(GridLine::Line));
        s.size[0] = width;
        (s, height)
    };
    let mut items = [
        item([[1, -1], [1, 2]], LengthValue::Auto, 24.),
        item([[1, -1], [1, -1]], LengthValue::Auto, 300.),
        item([[1, -1], [1, -1]], LengthValue::Auto, 90.),
        item([[2, 3], [2, 3]], LengthValue::Auto, 30.),
        item([[1, 2], [3, 4]], px(20.), 16.),
        item([[3, 4], [3, 4]], px(50.), 40.),
    ];
    items[1].0.overflow = [Overflow::Auto; 2];
    edit(&mut grid, &mut items);
    let children = items.map(|(s, height)| {
        let mut content = style(Display::Block);
        content.size[1] = px(height);
        node(s, vec![node(content, vec![])])
    });
    node(grid, children.into())
}

/// The items' boxes are Chromium's, and Firefox's but where a comment says otherwise.
#[test]
fn items_over_a_flexible_row_add_only_their_own_minimum_to_it() {
    let auto = [Auto, Fr(1.), Auto];
    type Edit = fn(&mut BoxStyle, &mut [(BoxStyle, f32)]);
    let check = |rows: &[GridTrackSize; 3], edit: Edit, expected: [[f32; 4]; 6]| {
        let root = sheet(rows.clone(), edit);
        for tree in [
            solve(&root, u32::MAX),
            solve(&root, 1),
            solve_in_turn(&root),
        ] {
            let all = boxes(&tree);
            assert_eq!([1, 3, 5, 7, 9, 11].map(|i| all[i]), expected);
        }
        // Tracks of given sizes, which no item changes.
        let fixed = |sizes: [f32; 3]| sizes.map(|size| Length(px(size)));
        let given = sheet(fixed([24., 136., 40.]), |grid, items| {
            grid.grid.columns = fixed([20., 170., 50.]).into();
            items[1].0.overflow = [Overflow::Hidden; 2];
        });
        let [charged, least] = [&root, &given].map(|root| solve_and_charge(root, u32::MAX).1);
        // The general solver would charge four times as much.
        assert!(charged < 2 * least, "{charged} {least}");
    };
    // The head, the body, the panel, the middle, and the items in the last row.
    let plain = [
        [0., 0., 240., 24.],
        [0., 0., 240., 200.],
        [0., 0., 240., 200.],
        [20., 24., 170., 136.],
        [0., 160., 20., 40.],
        [190., 160., 50., 40.],
    ];
    let with = |changes: &[(usize, [f32; 4])]| {
        let mut expected = plain;
        changes.iter().for_each(|&(i, new)| expected[i] = new);
        expected
    };
    check(&auto, |_, _| {}, plain);
    check(&auto, |_, items| items[PANEL].1 = 260., plain);
    let panel: Edit = |_, items| items[PANEL].0.size[1] = px(180.);
    check(&auto, panel, with(&[(PANEL, [0., 0., 240., 180.])]));
    let head: Edit = |_, items| items[HEAD].0.size[0] = px(230.);
    check(&auto, head, with(&[(HEAD, [0., 0., 230., 24.])]));

    // What scrolls or has a minimum may be taller than its row.
    let scrolls: Edit = |_, items| {
        items[MIDDLE].1 = 180.;
        items[MIDDLE].0.overflow = [Overflow::Auto; 2];
    };
    check(&auto, scrolls, plain);
    let least: Edit = |_, items| {
        items[MIDDLE].1 = 180.;
        items[MIDDLE].0.min_size[1] = px(0.);
        items[MIDDLE].0.margin = [px(4.), px(0.), px(6.), px(0.)];
    };
    let inset = [20., 28., 170., 126.];
    check(&auto, least, with(&[(MIDDLE, inset)]));
    let gaps: Edit = |grid, items| {
        grid.gap = [px(7.), px(9.)];
        items[PANEL].0.min_size[1] = px(180.);
        items[PANEL].0.margin = [px(5.); 4];
    };
    let apart = [
        (PANEL, [5., 5., 230., 190.]),
        (MIDDLE, [27., 33., 156., 118.]),
    ];
    check(&auto, gaps, with(&apart));

    // Its content is the least height of the row for an item in that row alone.
    let tall: Edit = |_, items| items[MIDDLE].1 = 180.;
    let grown = [
        [0., 0., 240., 24.],
        [0., 0., 240., 244.],
        [0., 0., 240., 244.],
        [20., 24., 170., 180.],
        [0., 204., 20., 40.],
        [190., 204., 50., 40.],
    ];
    check(&auto, tall, grown);
    // Firefox shares what a panel of 260px lacks among all the rows.
    let high: Edit = |_, items| items[PANEL].0.min_size[1] = px(260.);
    let shared = [
        [0., 0., 240., 24.],
        [0., 0., 240., 260.],
        [0., 0., 240., 260.],
        [20., 24., 170., 196.],
        [0., 220., 20., 40.],
        [190., 220., 50., 40.],
    ];
    check(&auto, high, shared);
    let least: Edit = |_, items| {
        items[PANEL].0.size[1] = px(100.);
        items[PANEL].0.min_size[1] = px(260.);
    };
    check(&auto, least, shared);
    let zero = [Auto, MinMax(Box::new((Length(px(0.)), Fr(1.)))), Auto];
    let both: Edit = |_, items| {
        items[PANEL].0.min_size[1] = px(260.);
        items[MIDDLE].1 = 180.;
    };
    check(&zero, both, with(&[(PANEL, [0., 0., 240., 260.])]));

    // A factor below 1 leaves space, which the other rows share.
    let half = [
        [0., 0., 240., 58.],
        [0., 0., 240., 200.],
        [0., 0., 240., 200.],
        [20., 58., 170., 68.],
        [0., 126., 20., 74.],
        [190., 126., 50., 74.],
    ];
    check(&[Auto, Fr(0.5), Auto], |_, _| {}, half);
    let wide: Edit = |_, items| items[HEAD].0.min_size[0] = px(400.);
    let widened = [
        [0., 0., 400., 24.],
        [0., 0., 400., 200.],
        [0., 0., 400., 200.],
        [20., 24., 330., 136.],
        [0., 160., 20., 40.],
        [350., 160., 50., 40.],
    ];
    check(&auto, wide, widened);
}

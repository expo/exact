//! Items that a column gives their content height, before it knows its own or once it does.
use super::*;

fn fixed(width: f32, height: f32) -> Node {
    node(sized(px(width), px(height)), vec![])
}

/// A page of a height or of none around `depth` columns around `inside`.
fn page(inside: Node, depth: usize, height: LengthValue) -> Node {
    let around = |inside, _| node(column(), vec![inside]);
    let mut page = wide_column(300.);
    page.size[1] = height;
    node(page, vec![(0..depth).fold(inside, around)])
}

/// A grid of boxes of 60px and 20px and an image, whose width the grid's could follow, and so a
/// height. With `spans`, the first box spans two rows, and only the general solver lays out the
/// grid.
fn grid_around_an_image(spans: bool, edit: fn(&mut BoxStyle)) -> Node {
    let mut grid = style(Display::Grid);
    let length = |width| GridTrackSize::Length(px(width));
    grid.grid.columns = [length(100.), length(100.)].into_iter().collect();
    grid.align_self = AlignSelf::FlexStart;
    edit(&mut grid);
    let mut tall = fixed(40., 60.);
    if spans {
        tall.0.grid_item.placement = [[1, 2], [1, 3]].map(|lines| lines.map(GridLine::Line));
    }
    let mut image = style(Display::Block);
    image.leaf_sizing = LeafSizing::Replaced {
        ratio_from_host: true,
    };
    let image = Node(image, images::loaded(40, 20), vec![]);
    let more = [fixed(30., 20.), image, fixed(10., 10.), fixed(20., 20.)];
    node(grid, [vec![tall], more.into()].concat())
}

/// What each further column around the grid adds to the work of a first layout.
fn added(height: LengthValue, edit: fn(&mut BoxStyle)) -> [u32; 3] {
    let first = |depth| {
        let page = page(grid_around_an_image(true, edit), depth, height);
        assert_fresh(page, &[])[0][0]
    };
    [3, 4, 5].map(|depth| first(depth + 1) - first(depth))
}

/// A column of no height of its own gives a grid the height that its rows add up to. They are the
/// same once that height is definite, so no column around the grid is laid out for it once more.
#[test]
fn a_grid_as_high_as_its_rows_keeps_the_layouts_of_the_columns_around_it() {
    let of_a_width = added(LengthValue::Auto, |s| s.size[0] = px(200.));
    assert_eq!(added(LengthValue::Auto, |_| {}), of_a_width);
}

/// A height widens a stretched image, but not a grid that a column has given its width: the grid
/// keeps its layout, as one of a width of its own does.
#[test]
fn a_grid_stretched_by_a_column_is_laid_out_once() {
    let work = |spans, depth, edit| {
        let page = page(grid_around_an_image(spans, edit), depth, px(30.));
        assert_fresh(page, &[])[0][0]
    };
    for (spans, depth) in [(true, 0), (true, 2), (false, 0), (false, 2)] {
        let of_a_width = work(spans, depth, |s| {
            s.align_items = AlignItems::Stretch;
            s.size[0] = px(200.);
        });
        let stretched = work(spans, depth, |s| {
            s.align_items = AlignItems::Stretch;
            s.align_self = AlignSelf::Stretch;
        });
        assert_eq!(stretched, of_a_width);
    }
}

/// Here the rows share more height than they need, or have less, or read it. An edit of one row
/// changes the height, and a limit can then begin or cease to hold.
#[test]
fn a_grid_held_at_another_height_than_its_rows_follows_them() {
    let near: [fn(&mut BoxStyle); 12] = [
        |_| {},
        |s| s.align_self = AlignSelf::Stretch,
        |s| s.max_size[1] = px(40.),
        |s| s.max_size[1] = px(60.),
        |s| s.min_size[1] = px(60.),
        |s| s.min_size[1] = px(100.),
        |s| {
            s.min_size[1] = px(100.);
            s.align_content = AlignContent::Stretch;
        },
        |s| {
            s.min_size[1] = px(100.);
            s.align_content = AlignContent::SpaceBetween;
        },
        |s| s.grid.rows = [1., 2.].map(GridTrackSize::Fr).into_iter().collect(),
        |s| s.grid.rows = [0.25].map(GridTrackSize::Fr).into_iter().collect(),
        |s| {
            let half = GridTrackSize::Length(LengthValue::Percent(0.5));
            s.grid.rows = [half].into_iter().collect();
        },
        |s| s.align_items = AlignItems::Baseline,
    ];
    for (edit, spans) in near.iter().flat_map(|&edit| [(edit, true), (edit, false)]) {
        for height in [LengthValue::Auto, px(30.), px(200.)] {
            // The page, two columns and the grid come before its items.
            let edits = [
                Edit::Style(5, sized(px(30.), px(50.))),
                Edit::Style(5, sized(px(30.), px(5.))),
                Edit::Style(0, wide_column(200.)),
                Edit::Style(5, sized(px(30.), px(20.))),
            ];
            assert_fresh(page(grid_around_an_image(spans, edit), 2, height), &edits);
        }
    }
}

/// The flex basis of an item of a row is a width, whatever direction its own items run in.
#[test]
fn a_flex_basis_of_a_percentage_in_a_row_reads_no_height() {
    let work = |basis: LengthValue| {
        let mut card = column();
        card.flex_basis = basis;
        let cards = node(
            style(Display::Flex),
            vec![node(card, vec![fixed(40., 20.)])],
        );
        let stretched = node(style(Display::Block), vec![cards]);
        let row = node(style(Display::Flex), vec![stretched, fixed(20., 60.)]);
        assert_fresh(page(row, 1, LengthValue::Auto), &[])[0][0]
    };
    assert_eq!(work(LengthValue::Percent(0.25)), work(px(75.)));
}

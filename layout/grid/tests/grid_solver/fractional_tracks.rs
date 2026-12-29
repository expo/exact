use super::*;

fn widths(available_units: i32, minima: &[i32], factors: &[f32]) -> Vec<i32> {
    let columns = minima
        .iter()
        .zip(factors)
        .map(|(&minimum, &factor)| {
            GridTrackSize::MinMax(Box::new((
                length(minimum as f32 / 64.),
                GridTrackSize::Fr(factor),
            )))
        })
        .collect();
    let (tree, root, _) = fixture(
        BoxStyle {
            size: [
                LengthValue::Px(available_units as f32 / 64.),
                LengthValue::Auto,
            ],
            ..source(columns, vec![length(10.)])
        },
        factors.len(),
    );
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let (id, _, _) = run(&mut job, root, 1);
    geometry(&job, id)
        .iter()
        .map(|(_, size)| size.width.raw())
        .collect()
}

#[test]
fn fractional_tracks_keep_the_carry_in_track_order() {
    for (space, expected) in [
        (5, [1, 2, 2]),
        (14, [4, 5, 4]),
        (65, [21, 22, 21]),
        (41600, [13866, 13867, 13867]),
    ] {
        assert_eq!(widths(space, &[0; 3], &[1.; 3]), expected, "{space} units");
    }
    assert_eq!(widths(65, &[0; 3], &[0.1, 2., 13.3]), [0, 8, 57]);
}

#[test]
fn a_frozen_minimum_spends_at_equality_and_keeps_the_carry_below_it() {
    assert_eq!(widths(20, &[0, 7, 0], &[1.; 3]), [6, 7, 6]);
    let factors = [4., 2., 4., 0.7, 3.];
    assert_eq!(
        widths(127, &[0, 19, 0, 0, 0], &factors),
        [36, 19, 37, 6, 28]
    );
    assert_eq!(
        widths(127, &[0, 20, 0, 0, 0], &factors),
        [36, 20, 37, 6, 27]
    );
}

/// Columns whose minimum is a percentage of a width that is not known yet: one for each pixel of
/// the maximum width. The items between two lines share a size out to them, and the grid is as wide
/// as that size, whatever part of 1/64 px a column gets.
#[test]
fn a_repeat_is_as_wide_as_the_items_across_it() {
    let width = |maximum: i32, max: GridTrackSize, items: &[(i32, u32, i32)]| {
        let mut grid = source(vec![], vec![length(10.)]);
        grid.display = Display::InlineGrid;
        grid.max_size[0] = LengthValue::Px(maximum as f32);
        let minimum = [LengthValue::Percent(1.), LengthValue::Px(60.)];
        grid.grid_container.auto_repeat[0] = Some(GridAutoRepeat {
            at: 0,
            tracks: vec![GridTrackSize::MinMax(Box::new((
                GridTrackSize::MinLength(minimum),
                max,
            )))],
            fit: true,
        });
        let (mut tree, root, nodes) = fixture(grid, items.len());
        for (node, &(line, span, width)) in nodes.into_iter().zip(items) {
            let mut style = tree.style(node).clone();
            let size = LengthValue::Px(width.abs() as f32 / 64.);
            if width < 0 {
                // Its least width is 0, as that of a text would be below its length.
                style.display = Display::Grid;
                let column = (length(0.), GridTrackSize::Length(size));
                style.grid.columns = vec![GridTrackSize::MinMax(Box::new(column))];
            } else {
                style.size[0] = size;
            }
            style.grid_item.placement[0] = place(Some(line), span);
            tree.set_style(node, style);
        }
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let (id, _, _) = run(&mut job, root, 1);
        job.arena().get(id).size.width.raw()
    };
    for max in [
        GridTrackSize::Fr(1.),
        GridTrackSize::Fr(0.5),
        GridTrackSize::Auto,
    ] {
        for maximum in [75, 600, 1200] {
            let count = maximum as u32;
            let width = |items: &[_]| width(maximum, max.clone(), items);
            assert_eq!(width(&[(0, count, 1280)]), 1280, "{max:?} {maximum}");
            // Two sizes that split into different columns.
            let two = [(0, count, 1792), (0, count, 1798)];
            assert_eq!(width(&two), 1798, "{max:?} {maximum}");
            let three: [(i32, u32, i32); 3] =
                [(0, count, 1792), (0, count, -1798), (0, count, -1801)];
            for count in 2..=3 {
                let widest = three[count - 1].2.abs();
                assert_eq!(width(&three[..count]), widest, "{max:?} {maximum}");
            }
            assert_eq!(width(&[(0, 3, 1280)]), 1280, "{max:?} {maximum}");
        }
    }
    // Three items across one, one and 73 columns, of which the first two get less than they could.
    let split = [(0, 1, 0), (1, 1, 0), (0, 75, 3200)];
    let three = width(75, GridTrackSize::Fr(1.), &split);
    assert!((3200..3204).contains(&three), "{three}");
    // The first five columns are 100 units each, so all 75 are.
    let parts = [(0, 5, 500), (0, 75, 1280)];
    assert_eq!(width(75, GridTrackSize::Fr(1.), &parts), 75 * 64);
    assert_eq!(width(75, GridTrackSize::Auto, &parts), 1280);
}

/// Seven days of a week under one title. The title needs all of its width to stay on one line.
#[test]
fn equal_columns_leave_the_item_across_them_its_width() {
    for (count, unit) in [(3, 1.), (7, 1.), (7, 0.3), (9, 1.5), (12, 1.), (31, 1.3)] {
        for width in [11520, 11521, 11527, 900, 640, 1] {
            let mut grid = source(vec![GridTrackSize::Fr(unit); count], vec![length(10.)]);
            grid.display = Display::InlineGrid;
            let (mut tree, root, nodes) = fixture(grid, 1);
            let mut style = tree.style(nodes[0]).clone();
            style.size[0] = LengthValue::Px(width as f32 / 64.);
            style.grid_item.placement[0] = [GridLine::Line(1), GridLine::Line(-1)];
            tree.set_style(nodes[0], style);
            let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
            let (id, _, _) = run(&mut job, root, 1);
            let sized = job.arena().get(id).size.width.raw();
            assert_eq!(sized, width, "{count} columns of {unit}fr");
        }
    }
}

/// Columns whose content is as wide as it can be do not grow, whichever of them got the unit that
/// an item over them left.
#[test]
fn an_item_widens_only_the_column_that_can_grow() {
    for count in [2, 3, 7, 75] {
        for units in [1, 35, 36, 1500] {
            let mut grid = source(vec![GridTrackSize::Auto; count + 1], vec![length(10.)]);
            grid.display = Display::InlineGrid;
            let (mut tree, root, nodes) = fixture(grid, 3);
            let (all, last) = (count as u32 + 1, count as i32);
            // The least width of the first two is 0, that of the third its width.
            let items = [(0, all - 1, units), (last, 1, 40000), (0, all, 500)];
            for (node, (line, span, width)) in nodes.into_iter().zip(items) {
                let mut style = tree.style(node).clone();
                let size = LengthValue::Px(width as f32 / 64.);
                if width == 500 {
                    style.size[0] = size;
                } else {
                    style.display = Display::Grid;
                    let column = (length(0.), GridTrackSize::Length(size));
                    style.grid.columns = vec![GridTrackSize::MinMax(Box::new(column))];
                }
                style.grid_item.placement[0] = place(Some(line), span);
                tree.set_style(node, style);
            }
            let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
            let (id, _, _) = run(&mut job, root, 1);
            let width = job.arena().get(id).size.width.raw();
            assert_eq!(width, units + 40000, "{count} columns, {units}");
        }
    }
}

/// The end of the first item parts the columns of the second, which cannot give both parts their
/// exact share in whole units. The part with a little more still sets the size of an `fr` with the
/// others. CSS Grid 2 §12.7.1 makes the grid 5,716.4 units wide.
#[test]
fn a_rounded_share_does_not_hold_small_flexible_columns() {
    let least = GridTrackSize::Length(LengthValue::Px(1. / 64.));
    let first = GridTrackSize::MinMax(Box::new((least, GridTrackSize::Fr(0.7))));
    let mut columns = vec![first; 2];
    columns.extend(vec![GridTrackSize::Fr(0.0625); 200]);
    columns.extend(vec![GridTrackSize::Fr(0.3); 4]);
    let mut grid = source(columns, vec![length(10.)]);
    grid.display = Display::InlineGrid;
    let (mut tree, root, nodes) = fixture(grid, 2);
    for (node, (line, span, width)) in nodes.into_iter().zip([(16, 61, 22), (62, 109, 2579)]) {
        let mut style = tree.style(node).clone();
        style.size[0] = LengthValue::Px(width as f32 / 64.);
        style.grid_item.placement[0] = place(Some(line), span);
        tree.set_style(node, style);
    }
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let (id, _, _) = run(&mut job, root, 1);
    let width = job.arena().get(id).size.width.raw();
    assert!((5715..=5718).contains(&width), "{width}");
}

/// A positioned box stands at a line that no item starts or ends at. The rows have to split an item
/// over them alike whether or not the grid has a height, since a layout without one is kept when the
/// grid is given the height that it has.
#[test]
fn rows_split_alike_with_and_without_a_height() {
    let boxes = |height| {
        let mut grid = source(vec![length(10.)], vec![GridTrackSize::Auto; 3]);
        grid.position = Position::Relative;
        grid.size[1] = height;
        let (mut tree, root, nodes) = fixture(grid, 2);
        for (node, height) in nodes.into_iter().zip([Some(181.), None]) {
            let mut style = tree.style(node).clone();
            let mut lines = [GridLine::Line(1), GridLine::Line(-1)];
            match height {
                Some(height) => style.size[1] = LengthValue::Px(height),
                None => {
                    style.position = Position::Absolute;
                    style.inset = [LengthValue::Px(0.); 4];
                    lines[0] = GridLine::Line(2);
                }
            }
            style.grid_item.placement[1] = lines;
            tree.set_style(node, style);
        }
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let (id, _, _) = run(&mut job, root, 1);
        geometry(&job, id)
    };
    assert_eq!(boxes(LengthValue::Auto), boxes(LengthValue::Px(181.)));
}

/// Equal columns stop being one set when an edit makes one of them unequal, starts an item between
/// them or takes the items out of one, and are one again after the way back.
#[test]
fn equal_columns_follow_an_edit() {
    let repeat = GridAutoRepeat {
        at: 0,
        tracks: vec![GridTrackSize::MinMax(Box::new((
            GridTrackSize::MinLength([LengthValue::Percent(1.), LengthValue::Px(60.)]),
            GridTrackSize::Fr(1.),
        )))],
        fit: true,
    };
    let grid = |columns: Vec<GridTrackSize>, repeat: Option<GridAutoRepeat>| {
        let mut grid = source(columns, vec![length(10.)]);
        grid.display = Display::InlineGrid;
        grid.max_size[0] = LengthValue::Px(75.);
        grid.grid_container.auto_repeat[0] = repeat;
        grid
    };
    let item = |line: i32, span: u32, width: i32| BoxStyle {
        size: [LengthValue::Px(width as f32 / 64.), LengthValue::Auto],
        grid_item: GridItemStyle {
            placement: [place(Some(line), span), Default::default()],
            ..Default::default()
        },
        ..Default::default()
    };
    let hidden = BoxStyle {
        display: Display::None,
        ..Default::default()
    };
    let equal = vec![GridTrackSize::Fr(1.); 7];
    let mut unequal = equal.clone();
    unequal[3] = GridTrackSize::Fr(2.);
    let mut styles = vec![
        grid(equal.clone(), None),
        item(0, 7, 4001),
        item(1, 1, 100),
        item(4, 1, 100),
    ];
    let (mut tree, root, nodes) = fixture(styles[0].clone(), 3);
    let slots = [&[root][..], &nodes].concat();
    for (&node, style) in slots.iter().zip(&styles) {
        tree.set_style(node, style.clone());
    }
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    run(&mut job, root, 1);
    for (at, style) in [
        (0, grid(unequal, None)),
        (0, grid(equal, None)),
        (2, item(1, 1, 601)),
        (2, item(1, 1, 100)),
        (3, item(4, 2, 1501)),
        (3, item(4, 1, 100)),
        (0, grid(vec![], Some(repeat))),
        (3, hidden.clone()),
        (1, hidden),
        (1, item(0, 7, 4001)),
        (3, item(30, 9, 1501)),
    ] {
        styles[at] = style.clone();
        let node = slots[at];
        let written = job.write(move |tree| tree.set_style(node, style));
        assert_eq!(written, WriteDisposition::Applied);
        let kept = run(&mut job, root, 1).0;
        let (mut tree, root, nodes) = fixture(styles[0].clone(), 3);
        for (&node, style) in nodes.iter().zip(&styles[1..]) {
            tree.set_style(node, style.clone());
        }
        let mut fresh = LayoutReleases::default().into_job(1, 1, tree, registry());
        let new = run(&mut fresh, root, 1).0;
        let boxes = |job: &LayoutJob, id| (job.arena().get(id).size, geometry(job, id));
        assert_eq!(
            boxes(&job, kept),
            boxes(&fresh, new),
            "{at}: {:?}",
            styles[at]
        );
    }
}

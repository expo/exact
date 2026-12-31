use super::*;

fn forced_runs_with_bottom_inset(
    count: u16,
    maximum: f32,
    [outer, inner]: [f32; 2],
    padding: [f32; 2],
    heights: [f32; 3],
    bottom: f32,
) -> (
    LiveJob<SimpleTree, LayoutReleases>,
    FragmentId,
    NodeKey,
    NodeKey,
    NodeKey,
) {
    let mut capped = relative_block(None, padding[1]);
    capped.margin[0] = LengthValue::Px(outer);
    capped.padding[0] = LengthValue::Px(padding[0]);
    capped.max_size[1] = LengthValue::Px(maximum);
    let [first, second, last] = heights;
    let mut child = contained(first);
    child.margin[0] = LengthValue::Px(inner);
    let mut absolute = at_static_position(4., 0.);
    absolute.inset[2] = LengthValue::Px(bottom);
    forced_runs(
        count,
        capped,
        [child, contained(second)],
        block(Some(last)),
        absolute,
    )
}

fn insert_forced_blocks(tree: &mut SimpleTree, parent: NodeKey, blocks: [BoxStyle; 2]) {
    for mut child in blocks {
        child.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), child);
    }
}

fn forced_runs(
    count: u16,
    capped: BoxStyle,
    blocks: [BoxStyle; 2],
    last: BoxStyle,
    absolute: BoxStyle,
) -> (
    LiveJob<SimpleTree, LayoutReleases>,
    FragmentId,
    NodeKey,
    NodeKey,
    NodeKey,
) {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(count, None, ColumnFill::Balance));
    let parent = tree.insert(Some(root), capped);
    insert_forced_blocks(&mut tree, parent, blocks);
    let leaf = tree.insert(Some(parent), last);
    let child = tree.insert(Some(parent), absolute);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    (job, id, root, leaf, child)
}

#[test]
fn a_bottom_inset_uses_only_the_height_left_after_forced_breaks() {
    for (first, maximum, edge, heights, size, row, y) in [
        (contained(15.), 14., 2., [3., 4.], 1, 16, 15),
        (block(Some(13.)), 14., 3., [3., 12.], 6, 17, 10),
    ] {
        let mut capped = relative_block(None, edge);
        capped.max_size[1] = LengthValue::Px(maximum);
        let mut absolute = at_static_position(size as f32, 0.);
        absolute.inset[2] = LengthValue::Px(-16.);
        let (job, id, root, _, child) = forced_runs(
            3,
            capped,
            [first, contained(heights[0])],
            block(Some(heights[1])),
            absolute,
        );
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, row * 64)]);
        assert_eq!(
            geometry(&job, id, child),
            [(0, 200 * 64, y * 64, 20 * 64, size * 64)]
        );
    }
}

#[test]
fn a_divided_first_run_spends_the_maximum_before_the_bottom_inset() {
    for ([first, second, last], inset, size, row, y) in [
        ([16., 4., 5.], -10., 2, 10, 8),
        ([17., 14., 12.], -15., 4, 15, 1),
    ] {
        let mut capped = relative_block(None, 3.);
        capped.max_size[1] = LengthValue::Px(17.);
        let mut absolute = at_static_position(size as f32, 0.);
        absolute.inset[2] = LengthValue::Px(inset);
        let (job, id, root, leaf, child) = forced_runs(
            4,
            capped,
            [block(Some(first)), block(Some(second))],
            block(Some(last)),
            absolute,
        );
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, row * 64)]);
        assert_eq!(
            geometry(&job, id, leaf),
            [(0, 450 * 64, 0, 150 * 64, last as i32 * 64)]
        );
        assert_eq!(
            geometry(&job, id, child),
            [(0, 300 * 64, y * 64, 20 * 64, size * 64)]
        );
    }
}

#[test]
fn a_forced_first_child_can_overflow_both_padding_edges() {
    for y in [0, 1] {
        let mut capped = relative_block(None, 2.);
        capped.max_size[1] = LengthValue::Px(y as f32);
        capped.padding[0] = LengthValue::Px(5.);
        let mut absolute = at_static_position(6., 0.);
        absolute.inset[2] = LengthValue::Px(-15.);
        let (job, id, root, _, child) = forced_runs(
            4,
            capped,
            [contained(11.), contained(10.)],
            block(Some(14.)),
            absolute,
        );
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, 15 * 64)]);
        assert_eq!(
            geometry(&job, id, child),
            [(0, 150 * 64, y * 64, 20 * 64, 6 * 64)]
        );
    }
}

#[test]
fn a_forced_margin_can_start_at_the_limit_or_after_it() {
    let mut capped = relative_block(None, 5.);
    capped.max_size[1] = LengthValue::Px(25.);
    capped.padding[0] = LengthValue::Px(4.);
    let mut first = block(Some(11.));
    first.margin[2] = LengthValue::Px(4.);
    let mut last = block(Some(17.));
    last.margin[0] = LengthValue::Px(2.);
    let mut absolute = at_static_position(4., 0.);
    absolute.inset[2] = LengthValue::Px(-16.);
    let (job, id, root, leaf, child) =
        forced_runs(4, capped, [first, contained(15.)], last, absolute);
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, 19 * 64)]);
    assert_eq!(
        geometry(&job, id, leaf),
        [(0, 300 * 64, 2 * 64, 150 * 64, 17 * 64)]
    );
    assert_eq!(
        geometry(&job, id, child),
        [(0, 300 * 64, 8 * 64, 20 * 64, 4 * 64)]
    );

    let mut capped = relative_block(None, 2.);
    capped.max_size[1] = LengthValue::Px(8.);
    let mut last = block(Some(4.));
    last.margin[0] = LengthValue::Px(2.);
    let mut absolute = at_static_position(4., 0.);
    absolute.inset[2] = LengthValue::Px(-9.);
    let (job, id, root, leaf, child) =
        forced_runs(3, capped, [contained(7.), contained(6.)], last, absolute);
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, 9 * 64)]);
    assert_eq!(
        geometry(&job, id, leaf),
        [(0, 400 * 64, 2 * 64, 200 * 64, 4 * 64)]
    );
    assert_eq!(
        geometry(&job, id, child),
        [(0, 200 * 64, 4 * 64, 20 * 64, 4 * 64)]
    );
}

#[test]
fn a_lifted_block_can_have_one_pixel_left_for_the_bottom_inset() {
    let mut capped = relative_block(None, 2.);
    capped.padding[0] = LengthValue::Px(1.);
    capped.margin[0] = LengthValue::Px(-3.);
    capped.max_size[1] = LengthValue::Px(10.);
    let mut first = block(Some(6.));
    first.margin[2] = LengthValue::Px(2.);
    let mut absolute = at_static_position(1., 0.);
    absolute.inset[2] = LengthValue::Px(-2.);
    let (job, id, root, _, child) =
        forced_runs(4, capped, [first, contained(3.)], block(Some(3.)), absolute);
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, 3 * 64)]);
    assert_eq!(
        geometry(&job, id, child),
        [(0, 450 * 64, 2 * 64, 20 * 64, 64)]
    );
}

#[test]
fn overflow_that_splits_after_a_forced_break_preserves_the_bottom_inset() {
    for (count, last, inset, height, column, y) in [
        (4, 16., 0., 10, 0, 6),
        (4, 16., -4., 10, 1, 0),
        (4, 16., -16., 10, 2, 2),
        (4, 16., -36., 18, 2, 6),
        (3, 10., -16., 16, 1, 6),
    ] {
        let (job, id, root, _, child) =
            forced_runs_with_bottom_inset(count, 10., [0.; 2], [0., 0.], [10., 6., last], inset);
        let w = 600 * 64 / i32::from(count);
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, height * 64)]);
        assert_eq!(
            geometry(&job, id, child),
            [(0, column * w, y * 64, 20 * 64, 4 * 64)]
        );
    }
}

#[test]
fn only_the_first_piece_reserves_start_padding_at_a_forced_break() {
    for (bottom, height) in [(2, 10), (5, 12)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut padded = block(None);
        padded.padding[0] = LengthValue::Px(4.);
        padded.padding[2] = LengthValue::Px(bottom as f32);
        let parent = tree.insert(Some(root), padded);
        let mut first = contained(6.);
        first.margin[2] = LengthValue::Px(-6.);
        insert_forced_blocks(&mut tree, parent, [first.clone(), first]);
        tree.insert(Some(parent), contained(7.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let width = 200 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, 0, width, (4 + bottom) * 64),
                (1, width, 0, width, (height - 6) * 64),
                (2, 2 * width, 0, width, (7 + bottom) * 64)
            ]
        );
    }
}

#[test]
fn a_forced_break_limits_the_trailing_margin_to_the_capped_block() {
    for (index, limit, height) in [(0, 0., 4), (0, 3., 5), (0, 6., 8), (1, 7., 5)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, None, ColumnFill::Balance));
        let mut capped = block(None);
        capped.padding[2] = LengthValue::Px(2.);
        capped.max_size[1] = LengthValue::Px(limit);
        let parent = tree.insert(Some(root), capped);
        let mut blocks = [contained(4.), block(Some(4.))];
        blocks[index].margin[2] = LengthValue::Px(4.);
        insert_forced_blocks(&mut tree, parent, blocks);
        tree.insert(Some(parent), block(Some(8.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, height * 64)]);
    }
}

#[test]
fn a_forced_break_keeps_the_margin_in_the_final_run() {
    for (margin, height) in [(-1, 6), (2, 7)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(5, None, ColumnFill::Balance));
        let mut capped = block(None);
        capped.max_size[1] = LengthValue::Px(8.);
        let parent = tree.insert(Some(root), capped);
        insert_forced_blocks(&mut tree, parent, [contained(4.), block(Some(4.))]);
        let mut last = block(Some(19.));
        last.margin[0] = LengthValue::Px(margin as f32);
        let leaf = tree.insert(Some(parent), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 120 * 64;
        let h = height * 64;
        let y = margin * 64;
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 5 * w, h)]);
        assert_eq!(
            geometry(&job, id, leaf),
            [
                (0, 2 * w, y, w, h - y),
                (1, 3 * w, 0, w, h),
                (2, 4 * w, 0, w, h)
            ]
        );
    }
}

#[test]
fn a_divided_last_run_counts_overflow_past_the_spent_maximum() {
    let (job, id, root, last, child) =
        forced_runs_with_bottom_inset(4, 5., [0.; 2], [0., 0.], [5., 6., 16.], -4.);
    let w = 150 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, 8 * 64)]);
    assert_eq!(
        geometry(&job, id, last),
        [(0, 2 * w, 0, w, 8 * 64), (1, 3 * w, 0, w, 8 * 64)]
    );
    assert_eq!(
        geometry(&job, id, child),
        [(0, 0, 5 * 64, 20 * 64, 3 * 64), (1, w, 0, 20 * 64, 64)]
    );
}

#[test]
fn a_bottom_inset_starts_inside_the_padding_when_only_overflow_continues() {
    let (job, id, _, _, child) =
        forced_runs_with_bottom_inset(4, 0., [0.; 2], [0., 2.], [7., 9., 18.], -4.);
    assert_eq!(geometry(&job, id, child), [(0, 0, 0, 20 * 64, 4 * 64)]);
}

#[test]
fn a_forced_break_can_follow_a_whole_child_that_overflows_start_padding() {
    for (maximum, height, x, y) in [(0., 12, 0, 0), (8., 12, 0, 8), (12., 14, 120, 0)] {
        let (job, id, root, last, child) =
            forced_runs_with_bottom_inset(5, maximum, [0.; 2], [2., 0.], [12., 5., 15.], -4.);
        let w = 120 * 64;
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 5 * w, height * 64)]);
        assert_eq!(
            geometry(&job, id, last),
            [
                (0, 2 * w, 0, w, height * 64),
                (1, 3 * w, 0, w, (15 - height) * 64)
            ]
        );
        assert_eq!(
            geometry(&job, id, child),
            [(0, x * 64, y * 64, 20 * 64, 4 * 64)]
        );
    }
}

#[test]
fn a_fractional_overhang_shifts_the_bottom_inset_by_the_same_amount() {
    let (job, id, root, _, child) =
        forced_runs_with_bottom_inset(6, 0., [0.; 2], [2., 2.], [10., 7., 32.], -4.);
    let share = (32 * 64 + 2) / 3;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, share)]);
    assert_eq!(
        geometry(&job, id, child),
        [(0, 0, share - 8 * 64, 20 * 64, 4 * 64)]
    );
}

#[test]
fn a_bottom_inset_can_supply_the_smallest_shortage_before_a_forced_break() {
    for (maximum, margins, edge, bottom, height, y) in [
        (4., [4., 8.], 0., -4., 14, -2),
        (10., [1., 0.], 0., 0., 13, 7),
        (10., [0., 1.], 2., 0., 15, 10),
        (10., [4., 1.], 2., 0., 18, 13),
    ] {
        let (job, id, root, _, child) =
            forced_runs_with_bottom_inset(5, maximum, margins, [2., edge], [12., 5., 15.], bottom);
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, height * 64)]);
        assert_eq!(geometry(&job, id, child), [(0, 0, y * 64, 20 * 64, 4 * 64)]);
    }
}

#[test]
fn a_bottom_inset_crosses_the_column_when_only_the_end_padding_moves() {
    let (job, id, root, _, child) =
        forced_runs_with_bottom_inset(5, 8., [4., 1.], [2., 2.], [12., 5., 15.], -4.);
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, 18 * 64)]);
    assert_eq!(
        geometry(&job, id, child),
        [
            (0, 0, 15 * 64, 20 * 64, 3 * 64),
            (1, 120 * 64, 0, 20 * 64, 64)
        ]
    );
}

#[test]
fn a_margin_before_the_first_forced_break_can_put_the_block_past_the_column() {
    for (maximum, margin, height, y) in [(11., -1., 12, 11), (10., 1., 15, 13), (11., 2., 15, 14)] {
        let (job, id, root, _, child) =
            forced_runs_with_bottom_inset(5, maximum, [margin, 0.], [2., 0.], [12., 5., 15.], -4.);
        let first = height - y;
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, height * 64)]);
        assert_eq!(
            geometry(&job, id, child),
            [
                (0, 0, y * 64, 20 * 64, first * 64),
                (1, 120 * 64, 0, 20 * 64, (4 - first) * 64)
            ]
        );
    }
}

#[test]
fn a_forced_break_measures_overhang_from_the_placed_block() {
    for (maximum, margin, y) in [(8., 1., 8), (8., 2., 8), (0., -2., 0)] {
        let (job, id, root, _, child) =
            forced_runs_with_bottom_inset(5, maximum, [margin, 0.], [2., 0.], [12., 5., 15.], -4.);
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, 12 * 64)]);
        assert_eq!(geometry(&job, id, child), [(0, 0, y * 64, 20 * 64, 4 * 64)]);
    }
}

fn padded_columns(
    height: Option<f32>,
    start: f32,
    limit: f32,
) -> (
    LiveJob<SimpleTree, LayoutReleases>,
    FragmentId,
    [NodeKey; 5],
) {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, height, ColumnFill::Balance));
    tree.insert(Some(root), contained(16.));
    let (parent, leaf, whole) =
        capped_block_with_a_divisible_leaf(&mut tree, root, limit, [start, 3.], 16., 12.);
    let mut child = contained(12.);
    child.margin[2] = LengthValue::Px(2.);
    tree.set_style(whole, child);
    let mut sibling = block(Some(12.));
    sibling.margin[0] = LengthValue::Px(2.);
    let next = tree.insert(Some(root), sibling);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    (job, id, [root, parent, leaf, whole, next])
}

#[test]
fn a_break_inside_the_end_margin_moves_the_whole_child() {
    let (job, id, [_, parent, leaf, whole, next]) = padded_columns(Some(16.75), 4., 32.);
    let w = 150 * 64;
    let h = 16 * 64 + 48;
    assert_eq!(
        geometry(&job, id, parent),
        [
            (0, w, 0, w, h),
            (1, 2 * w, 0, w, h),
            (2, 3 * w, 0, w, 5 * 64 + 32)
        ]
    );
    assert_eq!(
        geometry(&job, id, leaf),
        [(0, w, 4 * 64, w, h - 4 * 64), (1, 2 * w, 0, w, 3 * 64 + 16)]
    );
    assert_eq!(geometry(&job, id, whole), [(0, 3 * w, 0, w, 12 * 64)]);
    assert_eq!(
        geometry(&job, id, next),
        [
            (0, 3 * w, 7 * 64 + 32, w, 9 * 64 + 16),
            (1, 4 * w, 0, w, 2 * 64 + 48)
        ]
    );
}

#[test]
fn a_column_break_in_the_end_margin_keeps_the_following_shortage() {
    let w = 150 * 64;
    for (start, limit, row, y) in [
        (4., 32., 19 * 64 + 32, 32),
        (5., 32., 20 * 64, 64),
        (5., 36., 20 * 64, 64),
    ] {
        let (job, id, [root, parent, _, whole, next]) = padded_columns(None, start, limit);
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, row)]);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, w, 0, w, row), (1, 2 * w, 0, w, y + 17 * 64)]
        );
        assert_eq!(geometry(&job, id, whole), [(0, 2 * w, y, w, 12 * 64)]);
        assert_eq!(geometry(&job, id, next), [(0, 3 * w, 0, w, 12 * 64)]);
    }
}

#[test]
fn a_column_ending_at_the_padding_can_spend_the_full_margin() {
    let (job, id, [root, _, _, whole, next]) = padded_columns(None, 3., 30.);
    let w = 150 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, 17 * 64)]);
    assert_eq!(geometry(&job, id, whole), [(0, 3 * w, 0, w, 12 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, 3 * w, 4 * 64, w, 12 * 64)]);
}

#[test]
fn a_capped_block_can_spend_two_columns_before_the_margin() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(10.));
    let (parent, leaf, whole) =
        capped_block_with_a_divisible_leaf(&mut tree, root, 25., [3., 8.], 13., 4.);
    let mut child = contained(4.);
    child.margin[2] = LengthValue::Px(2.);
    tree.set_style(whole, child);
    let mut sibling = contained(6.);
    sibling.margin[0] = LengthValue::Px(2.);
    let next = tree.insert(Some(root), sibling);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, 16 * 64)]);
    assert_eq!(
        geometry(&job, id, parent),
        [
            (0, 0, 10 * 64, w, 6 * 64),
            (1, w, 0, w, 16 * 64),
            (2, 2 * w, 0, w, 14 * 64)
        ]
    );
    assert_eq!(
        geometry(&job, id, leaf),
        [(0, 0, 13 * 64, w, 3 * 64), (1, w, 0, w, 10 * 64)]
    );
    assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 0, w, 4 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, 3 * w, 0, w, 6 * 64)]);
}

#[test]
fn a_stretched_row_starts_the_leaf_beside_the_preceding_block() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(20.));
    let (parent, leaf, whole) =
        capped_block_with_a_divisible_leaf(&mut tree, root, 42., [3., 8.], 27., 13.);
    let mut child = contained(13.);
    child.margin[2] = LengthValue::Px(2.);
    tree.set_style(whole, child);
    let next = tree.insert(Some(root), block(Some(16.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    let h = 24 * 64 + 32;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, h)]);
    assert_eq!(
        geometry(&job, id, parent),
        [
            (0, 0, 20 * 64, w, 4 * 64 + 32),
            (1, w, 0, w, h),
            (2, 2 * w, 0, w, 24 * 64)
        ]
    );
    assert_eq!(
        geometry(&job, id, leaf),
        [
            (0, 0, 23 * 64, w, 64 + 32),
            (1, w, 0, w, h),
            (2, 2 * w, 0, w, 64)
        ]
    );
    assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 64, w, 13 * 64)]);
    assert_eq!(
        geometry(&job, id, next),
        [(0, 2 * w, 24 * 64, w, 32), (1, 3 * w, 0, w, 15 * 64 + 32)]
    );
}

#[test]
fn a_cut_inside_the_whole_child_can_leave_its_end_margin_in_the_last_column() {
    let w = 150 * 64;
    for (lead, padding, limit, height, size, margin, row, tail) in [
        (17, [7, 9], 38., 19, 17, 0, 22, 10),
        (11, [4, 1], 25., 11, 12, 2, 14, 2),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(lead as f32));
        let (parent, leaf, whole) = capped_block_with_a_divisible_leaf(
            &mut tree,
            root,
            limit,
            padding.map(|v| v as f32),
            height as f32,
            size as f32,
        );
        let mut child = contained(size as f32);
        child.margin[2] = LengthValue::Px(2.);
        tree.set_style(whole, child);
        let mut sibling = if margin == 0 {
            block(Some(7.))
        } else {
            contained(7.)
        };
        sibling.margin[0] = LengthValue::Px(margin as f32);
        let next = tree.insert(Some(root), sibling);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let first = row - padding[0];
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, row * 64)]);
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, w, 0, w, row * 64),
                (1, 2 * w, 0, w, row * 64),
                (2, 3 * w, 0, w, tail * 64)
            ]
        );
        assert_eq!(
            geometry(&job, id, leaf),
            [
                (0, w, padding[0] * 64, w, first * 64),
                (1, 2 * w, 0, w, (height - first) * 64)
            ]
        );
        assert_eq!(geometry(&job, id, whole), [(0, 3 * w, 0, w, size * 64)]);
        assert_eq!(
            geometry(&job, id, next),
            [(0, 3 * w, (tail + margin) * 64, w, 7 * 64)]
        );
    }
}

#[test]
fn a_leaf_spanning_more_than_one_column_can_defer_the_end_decoration() {
    let w = 150 * 64;
    for limit in [53., 55.] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(18.));
        let (parent, leaf, whole) =
            capped_block_with_a_divisible_leaf(&mut tree, root, limit, [5., 4.], 31., 20.);
        let mut child = contained(20.);
        child.margin[2] = LengthValue::Px(-2.);
        tree.set_style(whole, child);
        let next = tree.insert(Some(root), block(Some(18.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, 27 * 64)]);
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, 18 * 64, w, 9 * 64),
                (1, w, 0, w, 27 * 64),
                (2, 2 * w, 0, w, 22 * 64)
            ]
        );
        assert_eq!(
            geometry(&job, id, leaf),
            [(0, 0, 23 * 64, w, 4 * 64), (1, w, 0, w, 27 * 64)]
        );
        assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 0, w, 20 * 64)]);
        assert_eq!(
            geometry(&job, id, next),
            [(0, 2 * w, 22 * 64, w, 5 * 64), (1, 3 * w, 0, w, 13 * 64)]
        );
    }
}

#[test]
fn a_full_intermediate_column_can_leave_a_final_leaf_slice() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(11.));
    let (parent, leaf, whole) =
        capped_block_with_a_divisible_leaf(&mut tree, root, 38., [5., 6.], 20., 14.);
    let next = tree.insert(Some(root), contained(9.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    let row = 17 * 64 + 32;
    let tail = 7 * 64 + 32;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, row)]);
    assert_eq!(
        geometry(&job, id, parent),
        [
            (0, 0, 11 * 64, w, row - 11 * 64),
            (1, w, 0, w, row),
            (2, 2 * w, 0, w, row),
            (3, 3 * w, 0, w, tail)
        ]
    );
    assert_eq!(
        geometry(&job, id, leaf),
        [
            (0, 0, 16 * 64, w, row - 16 * 64),
            (1, w, 0, w, row),
            (2, 2 * w, 0, w, 64)
        ]
    );
    assert_eq!(geometry(&job, id, whole), [(0, 3 * w, 0, w, 14 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, 3 * w, tail, w, 9 * 64)]);
}

#[test]
fn a_tight_maximum_keeps_the_last_childs_margin_in_the_floor() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(8.));
    let (_, _, whole) = capped_block_with_a_divisible_leaf(&mut tree, root, 21., [8., 7.], 8., 11.);
    let mut child = contained(11.);
    child.margin[2] = LengthValue::Px(2.);
    tree.set_style(whole, child);
    let next = tree.insert(Some(root), block(Some(19.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, 20 * 64)]);
    assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 0, w, 11 * 64)]);
    assert_eq!(
        geometry(&job, id, next),
        [(0, 2 * w, 4 * 64, w, 16 * 64), (1, 3 * w, 0, w, 3 * 64)]
    );
}

#[test]
fn a_divided_leaf_spends_the_gap_before_the_final_whole_child() {
    for (count, lead, limit, height, size, row, rest) in [
        (3, 13, 18., 9, 12, 13 * 64 + 22, 8 * 64 + 20),
        (4, 11, 21., 15, 7, 15 * 64 + 32, 5 * 64),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(lead as f32));
        let (parent, leaf, whole) = capped_block_with_a_divisible_leaf(
            &mut tree,
            root,
            limit,
            [0., 4.],
            height as f32,
            size as f32,
        );
        let next = tree.insert(Some(root), block(Some(if count == 3 { 5. } else { 18. })));
        let last = (count == 4).then(|| tree.insert(Some(root), contained(8.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        let first = row - lead * 64;
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, row)]);
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, lead * 64, w, first),
                (1, w, 0, w, row),
                (2, 2 * w, 0, w, rest),
            ]
        );
        assert_eq!(
            geometry(&job, id, leaf),
            [
                (0, 0, lead * 64, w, first),
                (1, w, 0, w, height * 64 - first),
            ]
        );
        assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 0, w, size * 64)]);
        if let Some(last) = last {
            let tail = 7 * 64 + 32;
            assert_eq!(
                geometry(&job, id, next),
                [(0, 2 * w, rest, w, 10 * 64 + 32), (1, 3 * w, 0, w, tail),]
            );
            assert_eq!(geometry(&job, id, last), [(0, 3 * w, tail, w, 8 * 64)]);
        } else {
            assert_eq!(geometry(&job, id, next), [(0, 2 * w, rest, w, 5 * 64)]);
        }
    }
}

#[test]
fn a_divided_leaf_can_leave_less_than_the_end_padding_under_the_maximum() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(13.));
    let (parent, leaf, whole) =
        capped_block_with_a_divisible_leaf(&mut tree, root, 27., [0., 4.], 15., 12.);
    let mut next = contained(8.);
    next.margin[0] = LengthValue::Px(3.);
    let next = tree.insert(Some(root), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    let row = 13 * 64 + 48;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, row)]);
    assert_eq!(
        geometry(&job, id, parent),
        [
            (0, 0, 13 * 64, w, 48),
            (1, w, 0, w, row),
            (2, 2 * w, 0, w, row),
            (3, 3 * w, 0, w, 2 * 64 + 48),
        ]
    );
    assert_eq!(
        geometry(&job, id, leaf),
        [
            (0, 0, 13 * 64, w, 48),
            (1, w, 0, w, row),
            (2, 2 * w, 0, w, 32),
        ]
    );
    assert_eq!(geometry(&job, id, whole), [(0, 3 * w, 0, w, 12 * 64)]);
    assert_eq!(
        geometry(&job, id, next),
        [(0, 3 * w, 5 * 64 + 48, w, 8 * 64)]
    );
}

#[test]
fn a_divided_leaf_in_a_new_column_keeps_the_next_blocks_shortage() {
    for (count, lead, padding, limit, height, size, following, margin, row, y) in [
        (4, 11., [5., 6.], 29., 20., 14, 5., 0., 17 * 64, 2),
        (4, 18., [5., 6.], 43., 30., 14, 17., 0., 26 * 64 + 32, 0),
        (4, 18., [5., 4.], 43., 30., 14, 12., 1., 23 * 64 + 32, 6),
        (4, 20., [3., 4.], 43., 30., 12, 20., 0., 24 * 64 + 32, 4),
        (4, 13., [5., 4.], 30., 25., 5, 11., 1., 19 * 64, 5),
        (4, 8., [3., 6.], 13., 8., 4, 7., 0., 11 * 64, 0),
        (6, 6., [4., 3.], 13., 4., 6, 8., -1., 9 * 64, 0),
    ] {
        let w = 600 * 64 / i32::from(count);
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(lead));
        let (_, _, whole) = capped_block_with_a_divisible_leaf(
            &mut tree,
            root,
            limit,
            padding,
            height,
            size as f32,
        );
        let mut next = block(Some(following));
        next.margin[0] = LengthValue::Px(margin);
        tree.insert(Some(root), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, row)]);
        assert_eq!(
            geometry(&job, id, whole),
            [(0, 2 * w, y * 64, w, size * 64)]
        );
    }
}

#[test]
fn a_divided_leaf_can_start_beside_the_lead_after_a_shorter_trial_moved_it() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(18.));
    let (_, _, whole) = capped_block_with_a_divisible_leaf(&mut tree, root, 16., [3., 4.], 9., 12.);
    let mut next = block(Some(5.));
    next.margin[0] = LengthValue::Px(1.);
    let next = tree.insert(Some(root), next);
    let last = tree.insert(Some(root), contained(12.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 3 * w, 21 * 64 + 21)]);
    assert_eq!(geometry(&job, id, whole), [(0, w, 8 * 64 + 43, w, 12 * 64)]);
    assert_eq!(
        geometry(&job, id, next),
        [(0, w, 20 * 64 + 43, w, 42), (1, 2 * w, 0, w, 4 * 64 + 22),]
    );
    assert_eq!(
        geometry(&job, id, last),
        [(0, 2 * w, 4 * 64 + 22, w, 12 * 64)]
    );
}

#[test]
fn a_divided_leaf_cannot_set_the_gap_in_a_stretched_column() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(11.));
    capped_block_with_a_divisible_leaf(&mut tree, root, 29., [3., 6.], 15., 14.);
    tree.insert(Some(root), contained(11.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "a stretched column with a gap before a whole child"
        ))
    );
}

#[test]
fn a_gap_before_the_whole_child_can_reach_the_end_padding() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(7.));
    let (parent, _, whole) =
        capped_block_with_a_divisible_leaf(&mut tree, root, 9., [2., 7.], 10., 7.);
    let mut child = contained(7.);
    child.margin[2] = LengthValue::Px(-3.);
    tree.set_style(whole, child);
    let mut sibling = block(Some(7.));
    sibling.margin[0] = LengthValue::Px(1.);
    let next = tree.insert(Some(root), sibling);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    let h = 9 * 64 + 32;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, h)]);
    assert_eq!(geometry(&job, id, parent)[2], (2, 2 * w, 0, w, 6 * 64));
    assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 0, w, 7 * 64)]);
    assert_eq!(
        geometry(&job, id, next),
        [
            (0, 2 * w, 7 * 64, w, 2 * 64 + 32),
            (1, 3 * w, 0, w, 4 * 64 + 32)
        ]
    );
}

#[test]
fn the_final_sibling_uses_the_height_left_by_a_forced_break() {
    let mut padded = relative_block(None, 5.);
    padded.padding[0] = LengthValue::Px(4.);
    padded.margin[0] = LengthValue::Px(4.);
    padded.max_size[1] = LengthValue::Px(34.);
    let mut first = block(Some(10.));
    first.margin[2] = LengthValue::Px(4.);
    let mut second = block(Some(19.));
    second.margin[2] = LengthValue::Px(-4.);
    let mut absolute = at_static_position(4., 0.);
    absolute.inset[2] = LengthValue::Px(-12.);
    let (job, id, root, leaf, child) =
        forced_runs(5, padded, [first, second], block(Some(11.)), absolute);
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, 19 * 64)]);
    assert_eq!(
        geometry(&job, id, leaf),
        [(0, 240 * 64, 0, 120 * 64, 11 * 64)]
    );
    assert_eq!(
        geometry(&job, id, child),
        [(0, 360 * 64, 2 * 64, 20 * 64, 4 * 64)]
    );
}

#[test]
fn forced_run_measurement_excludes_a_discarded_end_margin() {
    let mut padded = relative_block(None, 0.);
    padded.padding[0] = LengthValue::Px(4.);
    padded.margin[0] = LengthValue::Px(-3.);
    padded.max_size[1] = LengthValue::Px(21.);
    let mut second = block(Some(10.));
    second.margin[2] = LengthValue::Px(-4.);
    let mut last = block(Some(4.));
    last.margin[0] = LengthValue::Px(2.);
    let mut absolute = at_static_position(6., 0.);
    absolute.inset[2] = LengthValue::Px(-16.);
    let (job, id, root, leaf, child) =
        forced_runs(5, padded, [contained(8.), second], last, absolute);
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, 9 * 64 + 32)]);
    assert_eq!(
        geometry(&job, id, leaf),
        [(0, 360 * 64, 2 * 64, 120 * 64, 4 * 64)]
    );
    assert_eq!(
        geometry(&job, id, child),
        [(0, 360 * 64, 3 * 64 + 32, 20 * 64, 6 * 64)]
    );
}

#[test]
fn forced_run_measurement_keeps_end_padding_with_the_final_child() {
    for with_inset in [false, true] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(5, None, ColumnFill::Balance));
        let mut padded = relative_block(None, 5.);
        padded.padding[0] = LengthValue::Px(1.);
        padded.margin[0] = LengthValue::Px(-3.);
        padded.max_size[1] = LengthValue::Px(16.);
        let parent = tree.insert(Some(root), padded);
        let mut first = block(Some(13.));
        first.margin[2] = LengthValue::Px(2.);
        let mut second = block(Some(3.));
        second.margin[0] = LengthValue::Px(3.);
        second.margin[2] = LengthValue::Px(-4.);
        insert_forced_blocks(&mut tree, parent, [first, second]);
        tree.insert(Some(parent), block(Some(6.)));
        let absolute = with_inset.then(|| {
            let mut child = at_static_position(6., 0.);
            child.inset[2] = LengthValue::Px(-2.);
            tree.insert(Some(parent), child)
        });
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 120 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), 6 * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, -3 * 64, w, 9 * 64),
                (1, w, 0, w, 6 * 64),
                (2, 2 * w, 0, w, 2 * 64),
                (3, 3 * w, 0, w, 5 * 64)
            ]
        );
        if let Some(child) = absolute {
            assert_eq!(
                geometry(&job, id, child),
                [(0, 3 * w, 64, 20 * 64, 5 * 64), (1, 4 * w, 0, 20 * 64, 64)]
            );
        }
    }
}

fn forced_whole_sibling(
    above: i32,
    [outer, start]: [f32; 2],
    maximum: f32,
    mut first: BoxStyle,
    margin: f32,
    last: f32,
) -> (SimpleTree, NodeKey, NodeKey, NodeKey) {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    if above > 0 {
        let mut span = block(Some(above as f32));
        span.column_style_mut().spans_all = true;
        tree.insert(Some(root), span);
    }
    let mut padded = block(None);
    padded.margin[0] = LengthValue::Px(outer);
    padded.padding[0] = LengthValue::Px(start);
    padded.padding[2] = LengthValue::Px(5.);
    padded.max_size[1] = LengthValue::Px(maximum);
    let parent = tree.insert(Some(root), padded);
    first.margin[2] = LengthValue::Px(margin);
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(parent), first);
    let whole = tree.insert(Some(parent), contained(last));
    (tree, root, parent, whole)
}

#[test]
fn forced_whole_child_keeps_only_the_available_decoration() {
    for first in [block(Some(6.)), contained(6.)] {
        let (tree, root, parent, whole) = forced_whole_sibling(0, [-3., 4.], 10., first, -6., 7.);

        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), 10 * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, -3 * 64, w, 9 * 64), (1, w, 0, w, 10 * 64)]
        );
        assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 7 * 64)]);
    }
}

#[test]
fn forced_whole_child_can_leave_zero_unbroken_content_height() {
    for (maximum, margin, row, piece) in [(7., 0, 6, 6), (4., 0, 5, 5), (4., 1, 6, 5)] {
        let (tree, root, parent, whole) =
            forced_whole_sibling(0, [margin as f32, 1.], maximum, block(Some(3.)), -6., 1.);

        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), row * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, margin * 64, w, piece * 64), (1, w, 0, w, piece * 64)]
        );
        assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 64)]);
    }
}

#[test]
fn forced_whole_child_can_cross_the_start_padding_in_a_later_row() {
    for above in [0, 20] {
        for (maximum, height, last) in [(4., 7, 5), (8., 11, 9)] {
            let (tree, root, parent, whole) = forced_whole_sibling(
                above,
                [3., 4.],
                maximum,
                block(Some(4.)),
                -6.,
                height as f32,
            );

            let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
            let id = run(&mut job, root).0.unwrap();
            let w = 200 * 64;
            let y = above * 64;
            assert_eq!(job.arena().get(id).size.height.raw(), y + 11 * 64);
            assert_eq!(
                geometry(&job, id, parent),
                [(0, 0, y + 3 * 64, w, 8 * 64), (1, w, y, w, last * 64)]
            );
            assert_eq!(geometry(&job, id, whole), [(0, w, y, w, height * 64)]);
        }
    }
}

#[test]
fn forced_whole_child_follows_the_shortened_final_slice() {
    let (tree, root, parent, whole) =
        forced_whole_sibling(0, [3., 4.], 8., block(Some(4.)), -3., 7.);

    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 8 * 64);
    assert_eq!(
        geometry(&job, id, parent),
        [
            (0, 0, 3 * 64, w, 5 * 64),
            (1, w, 0, w, 5 * 64),
            (2, 2 * w, 0, w, 7 * 64)
        ]
    );
    assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 0, w, 7 * 64)]);
}

#[test]
fn forced_whole_child_beside_a_split_leaf_is_refused() {
    for above in [0, 20] {
        let (tree, root, _, _) =
            forced_whole_sibling(above, [0., 4.], 6., block(Some(4.)), -6., 7.);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        assert_eq!(
            run(&mut job, root).0,
            Err(LayoutRefusal::UnsupportedFragmentation(
                "a box that starts beside the rest of a cut one"
            ))
        );
    }
}

#[test]
fn an_exhausted_block_keeps_its_end_edges_before_forced_breaks() {
    for margin in [-6., 0.] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut padded = block(None);
        padded.padding[0] = LengthValue::Px(4.);
        padded.padding[2] = LengthValue::Px(1.);
        padded.border.bottom = LayoutUnit::from_raw(64);
        padded.max_size[1] = LengthValue::Px(0.);
        let parent = tree.insert(Some(root), padded);
        let mut first = block(Some(3.));
        first.margin[2] = LengthValue::Px(margin);
        insert_forced_blocks(&mut tree, parent, [first.clone(), first]);
        let whole = tree.insert(Some(parent), contained(3.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let row = job.arena().get(id);
        assert_eq!(row.size.height.raw(), 7 * 64);
        let ends: Vec<_> = row
            .children
            .iter()
            .map(|c| {
                let f = job.arena().get(c.fragment);
                assert_eq!(f.node, parent);
                (
                    f.size.height.raw(),
                    f.padding.bottom.raw(),
                    f.border.bottom.raw(),
                )
            })
            .collect();
        assert_eq!(ends, [(6 * 64, 64, 64), (0, 0, 0), (0, 0, 0)]);
        assert_eq!(
            geometry(&job, id, whole),
            [(0, 400 * 64, 0, 200 * 64, 3 * 64)]
        );
    }
}

#[test]
fn a_lifted_sibling_sets_the_break_for_a_bottom_inset() {
    for (count, bottom, y) in [(3, -2., 9), (2, 0., 7)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        let mut capped = relative_block(None, 0.);
        capped.max_size[1] = LengthValue::Px(20.);
        let parent = tree.insert(Some(root), capped);
        let mut first = block(Some(12.));
        first.margin[2] = LengthValue::Px(-10.);
        tree.insert(Some(parent), first);
        let mut lifted = block(Some(3.));
        lifted.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), lifted);
        let whole = tree.insert(Some(parent), contained(10.));
        let mut absolute = at_static_position(1., 0.);
        absolute.inset[2] = LengthValue::Px(bottom);
        let inset = tree.insert(Some(parent), absolute);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        assert_eq!(job.arena().get(id).size.height.raw(), 12 * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 0, w, 12 * 64), (1, w, 0, w, 8 * 64)]
        );
        assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 10 * 64)]);
        assert_eq!(geometry(&job, id, inset), [(0, w, y * 64, 20 * 64, 64)]);
    }
}

#[test]
fn a_resumed_block_reserves_only_the_unspent_part_of_its_edges() {
    for (margin, row, first, second) in [
        (0, 7 * 64, 7 * 64, 2 * 64),
        (3, 8 * 64 + 32, 5 * 64 + 32, 3 * 64 + 32),
    ] {
        let (tree, root, parent, whole) =
            forced_whole_sibling(0, [margin as f32, 4.], 6., block(Some(10.)), -6., 5.);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), row);
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, margin * 64, w, first),
                (1, w, 0, w, second),
                (2, 2 * w, 0, w, 6 * 64)
            ]
        );
        assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 0, w, 5 * 64)]);
    }
}

#[test]
fn a_second_forced_break_reserves_the_edges_left_after_the_first() {
    for (end, maximum, margin, second, last) in [
        (8., LengthValue::Px(2.), -3., 5, 4),
        (2., LengthValue::Auto, -6., 1, 3),
        (2., LengthValue::Px(1.), -6., 2, 0),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(5.), ColumnFill::Auto));
        let mut padded = block(None);
        padded.padding[0] = LengthValue::Px(4.);
        padded.padding[2] = LengthValue::Px(end);
        padded.max_size[1] = maximum;
        let parent = tree.insert(Some(root), padded);
        let mut next = block(Some(4.));
        next.margin[2] = LengthValue::Px(margin);
        insert_forced_blocks(&mut tree, parent, [block(Some(1.)), next]);
        let whole = tree.insert(Some(parent), contained(1.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, 0, w, 5 * 64),
                (1, w, 0, w, second * 64),
                (2, 2 * w, 0, w, last * 64)
            ]
        );
        assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 0, w, 64)]);
    }
}

#[test]
fn a_forced_break_keeps_the_whole_child_below_its_start_margin() {
    use LengthValue::{Auto, Px};
    for ([start, end], limit, overlap, margin, height, [before, after]) in [
        ([8., 10.], Px(5.), -10., 1, 13, [13, 10]),
        ([8., 10.], Px(23.), -10., 1, 17, [17, 17]),
        ([0., 3.], Px(10.), -4., 1, 10, [6, 7]),
        ([0., 3.], Auto, -12., 3, 12, [3, 12]),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut parent = block(None);
        parent.padding[0] = Px(start);
        parent.padding[2] = Px(end);
        parent.max_size[1] = limit;
        let padded = tree.insert(Some(root), parent);
        let mut first = block(Some(2.));
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        first.margin[2] = Px(overlap);
        tree.insert(Some(padded), first);
        let mut next = contained(6.);
        next.margin[0] = Px(margin as f32);
        let whole = tree.insert(Some(padded), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(
            geometry(&job, id, padded),
            [(0, 0, 0, w, before * 64), (1, w, 0, w, after * 64)]
        );
        assert_eq!(geometry(&job, id, whole), [(0, w, margin * 64, w, 6 * 64)]);
    }
}

#[test]
fn a_nested_break_keeps_the_remaining_limit_of_the_outer_block() {
    for (limit, gap, height, last) in [(10., 0, 8, 2), (10., 2, 8, 2), (15., 0, 9, 6)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut parent = block(None);
        parent.padding[2] = LengthValue::Px(5.);
        parent.max_size[1] = LengthValue::Px(limit);
        let padded = tree.insert(Some(root), parent);
        let mut first = block(Some(8.));
        first.margin[2] = LengthValue::Px(-6.);
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(padded), first);
        let inner = tree.insert(Some(padded), block(None));
        let mut next = block(Some(4.));
        next.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), next);
        let mut leaf = contained(4.);
        leaf.margin[0] = LengthValue::Px(gap as f32);
        let whole = tree.insert(Some(inner), leaf);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(
            geometry(&job, id, padded),
            [
                (0, 0, 0, w, 5 * 64),
                (1, w, 0, w, height * 64),
                (2, 2 * w, 0, w, last * 64)
            ]
        );
        assert_eq!(
            geometry(&job, id, inner),
            [(0, w, 0, w, height * 64), (1, 2 * w, 0, w, (4 + gap) * 64)]
        );
        assert_eq!(geometry(&job, id, whole), [(0, 2 * w, gap * 64, w, 4 * 64)]);
    }
}

#[test]
fn a_single_whole_descendant_keeps_only_the_padding_that_fits() {
    for (gap, height) in [(2, 10), (0, 9)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut parent = block(None);
        parent.max_size[1] = LengthValue::Px(10.);
        parent.padding[2] = LengthValue::Px(3.);
        let padded = tree.insert(Some(root), parent);
        let mut first = block(Some(8.));
        first.margin[2] = LengthValue::Px(-10.);
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(padded), first);
        let mut inner = block(None);
        inner.padding[2] = LengthValue::Px(2.);
        let inner = tree.insert(Some(padded), inner);
        let mut leaf = contained(4.);
        leaf.margin[0] = LengthValue::Px(gap as f32);
        let whole = tree.insert(Some(inner), leaf);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(
            geometry(&job, id, padded),
            [(0, 0, 0, w, 3 * 64), (1, w, 0, w, height * 64)]
        );
        assert_eq!(geometry(&job, id, inner), [(0, w, gap * 64, w, 6 * 64)]);
        assert_eq!(geometry(&job, id, whole), [(0, w, gap * 64, w, 4 * 64)]);
    }
}

#[test]
fn a_leaf_cannot_move_the_end_padding_of_a_resumed_block() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(5.));
    let outer = tree.insert(Some(root), relative_block(None, 10.));
    let mut inner = block(None);
    inner.padding[2] = LengthValue::Px(10.);
    inner.margin[2] = LengthValue::Px(-3.);
    inner.max_size[1] = LengthValue::Px(7.);
    let inner = tree.insert(Some(outer), inner);
    let mut first = contained(5.);
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(inner), first);
    tree.insert(Some(inner), block(Some(1.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "uncut overflow inside a resumed column block"
        ))
    );
}

#[test]
fn a_negative_margin_can_leave_only_padding_before_a_forced_break() {
    check_forced_padding(3, [0., 2., 3.], 3., block(Some(3.)), -2, [3, 2]);
}

#[test]
fn the_end_padding_can_set_the_height_after_a_forced_break() {
    check_forced_padding(4, [0., 6., 1.], 5., block(Some(5.)), -4, [6, 1]);
    check_forced_padding(4, [4., 6., 4.], 1., contained(5.), 2, [9, 5]);
}

fn check_forced_padding(
    count: u16,
    [start, padding, limit]: [f32; 3],
    inner_edge: f32,
    mut first: BoxStyle,
    margin: i32,
    [height, rest]: [i32; 2],
) {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(count, None, ColumnFill::Balance));
    let mut capped = relative_block(None, padding);
    capped.padding[0] = LengthValue::Px(start);
    capped.max_size[1] = LengthValue::Px(limit);
    let outer = tree.insert(Some(root), capped);
    let mut wrapper = block(None);
    wrapper.padding[2] = LengthValue::Px(inner_edge);
    let inner = tree.insert(Some(outer), wrapper);
    first.margin[2] = LengthValue::Px(-5.);
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(inner), first);
    let mut next = contained(2.);
    next.margin[0] = LengthValue::Px(margin as f32);
    let whole = tree.insert(Some(outer), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 600 * 64 / i32::from(count);
    assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
    assert_eq!(
        geometry(&job, id, outer),
        [(0, 0, 0, w, height * 64), (1, w, 0, w, rest * 64)]
    );
    assert_eq!(geometry(&job, id, whole), [(0, w, margin * 64, w, 2 * 64)]);
}

#[test]
fn a_forced_break_limits_the_padding_attached_to_a_whole_grandchild() {
    for (count, preceding, [max, edge, margin], [padding, leaf], height, pieces) in [
        (2, false, [16., 3., 4.], [2, 4], 10, [10, 9]),
        (3, true, [16., 3., 4.], [2, 4], 11, [11, 8]),
        (3, false, [24., 6., -3.], [4, 5], 19, [16, 14]),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        if preceding {
            let mut prior = contained(11.);
            prior.column_style_mut().breaks[1] = ColumnBreak::Force;
            tree.insert(Some(root), prior);
        }
        let mut capped = block(None);
        capped.max_size[1] = LengthValue::Px(max);
        capped.padding[2] = LengthValue::Px(edge);
        let outer = tree.insert(Some(root), capped);
        let mut first = block(Some(6.));
        first.margin[2] = LengthValue::Px(margin);
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(outer), first);
        let mut wrapper = block(None);
        wrapper.padding[2] = LengthValue::Px(padding as f32);
        let inner = tree.insert(Some(outer), wrapper);
        let mut last = contained(leaf as f32);
        last.margin[0] = LengthValue::Px(4.);
        let whole = tree.insert(Some(inner), last);

        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        let x = if preceding { w } else { 0 };
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(
            geometry(&job, id, outer),
            [
                (0, x, 0, w, pieces[0] * 64),
                (1, x + w, 0, w, pieces[1] * 64)
            ]
        );
        assert_eq!(
            geometry(&job, id, inner),
            [(0, x + w, 4 * 64, w, (leaf + padding) * 64)]
        );
        assert_eq!(
            geometry(&job, id, whole),
            [(0, x + w, 4 * 64, w, leaf * 64)]
        );
    }
}

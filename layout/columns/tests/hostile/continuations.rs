use super::*;

fn trailing_position(tree: &mut SimpleTree, parent: NodeKey, height: f32) -> NodeKey {
    let mut first = block(Some(10.));
    first.size_containment_mut();
    position_after(tree, parent, first, height)
}

fn position_after(
    tree: &mut SimpleTree,
    parent: NodeKey,
    mut first: BoxStyle,
    height: f32,
) -> NodeKey {
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(parent), first);
    let mut absolute = block(Some(height));
    absolute.position = Position::Absolute;
    absolute.inset[3] = LengthValue::Px(0.);
    absolute.size[0] = LengthValue::Px(20.);
    tree.insert(Some(parent), absolute)
}

#[test]
fn a_gap_before_end_padding_can_keep_both_whole_children_together() {
    for (first, last, split, column) in [(5, 11, 18, 1), (0, 15, 18, 1), (0, 20, 24, 2)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        for _ in 0..2 {
            tree.insert(Some(root), contained(12.));
        }
        let parent = tree.insert(Some(root), relative_block(Some(18.), 16.));
        let a = tree.insert(Some(parent), contained(first as f32));
        let b = tree.insert(Some(parent), contained(last as f32));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), 24 * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, w, 0, w, split * 64),
                (1, 2 * w, 0, w, (34 - split) * 64)
            ]
        );
        assert_eq!(geometry(&job, id, a), [(0, w, 0, w, first * 64)]);
        assert_eq!(
            geometry(&job, id, b),
            [(0, column * w, first * 64, w, last * 64)]
        );
    }
}

#[test]
fn a_resumed_break_still_needs_room_for_the_static_position() {
    for (height, first) in [(None, contained(5.)), (Some(20.), block(Some(10.)))] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, None, ColumnFill::Balance));
        for _ in 0..3 {
            tree.insert(Some(root), contained(10.));
        }
        let parent = tree.insert(Some(root), relative_block(height, 0.));
        tree.insert(Some(parent), first);
        let child = position_after(&mut tree, parent, contained(15.), 30.);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), 30 * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, w, 0, w, 20 * 64), (1, 2 * w, 0, w, 0)]
        );
        assert_eq!(geometry(&job, id, child), [(0, 2 * w, 0, 20 * 64, 30 * 64)]);
    }
}

#[test]
fn a_static_position_shares_the_run_with_deferred_padding() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(5, None, ColumnFill::Balance));
    for _ in 0..3 {
        tree.insert(Some(root), contained(30.));
    }
    let parent = tree.insert(Some(root), relative_block(None, 25.));
    let child = position_after(&mut tree, parent, contained(30.), 96.);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 120 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 60 * 64);
    assert_eq!(
        geometry(&job, id, child),
        [
            (0, 2 * w, 0, 20 * 64, 60 * 64),
            (1, 3 * w, 0, 20 * 64, 36 * 64)
        ]
    );
}

#[test]
fn a_nested_break_measures_the_static_position_beside_an_in_flow_sibling() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    for _ in 0..2 {
        tree.insert(Some(root), contained(20.));
    }
    let parent = tree.insert(Some(root), relative_block(Some(25.), 0.));
    let inner = tree.insert(Some(parent), block(None));
    let child = position_after(&mut tree, inner, contained(20.), 55.);
    let sibling = tree.insert(Some(parent), block(Some(5.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 40 * 64);
    assert_eq!(geometry(&job, id, sibling), [(0, 2 * w, 0, w, 5 * 64)]);
    assert_eq!(
        geometry(&job, id, child),
        [
            (0, 2 * w, 0, 20 * 64, 40 * 64),
            (1, 3 * w, 0, 20 * 64, 15 * 64)
        ]
    );
}

#[test]
fn a_soft_break_does_not_retain_the_margin_before_a_later_static_position() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let parent = tree.insert(Some(root), relative_block(None, 0.));
    let mut first = block(Some(30.));
    first.margin[2] = LengthValue::Px(30.);
    let child = position_after(&mut tree, parent, first, 20.);
    tree.insert(Some(parent), block(Some(10.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    assert_eq!(job.arena().get(id).size.height.raw(), 20 * 64);
    assert_eq!(
        geometry(&job, id, child),
        [(0, 400 * 64, 0, 20 * 64, 20 * 64)]
    );
}

#[test]
fn each_forced_break_starts_its_own_positioned_children() {
    for (count, height, first) in [(4, 80, 2), (5, 60, 3)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(40.));
        tree.insert(Some(root), contained(40.));
        let parent = tree.insert(Some(root), relative_block(None, 0.));
        let child = position_after(&mut tree, parent, contained(40.), 110.);
        let later = if count == 5 {
            Some(position_after(&mut tree, parent, contained(10.), 30.))
        } else {
            tree.insert(Some(parent), block(Some(10.)));
            None
        };
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(
            geometry(&job, id, child),
            [
                (0, first * w, 0, 20 * 64, height * 64),
                (1, (first + 1) * w, 0, 20 * 64, (110 - height) * 64)
            ]
        );
        if let Some(later) = later {
            assert_eq!(geometry(&job, id, later), [(0, 4 * w, 0, 20 * 64, 30 * 64)]);
        }
    }
}

#[test]
fn an_automatic_block_keeps_its_inset_origin_when_its_children_split() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    for _ in 0..2 {
        tree.insert(Some(root), contained(18.));
    }
    let parent = tree.insert(Some(root), relative_block(None, 0.));
    tree.insert(Some(parent), contained(10.));
    tree.insert(Some(parent), contained(15.));
    let child = tree.insert(Some(parent), from_top(40., 10., 0.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 36 * 64);
    assert_eq!(geometry(&job, id, parent), [(0, w, 0, w, 25 * 64)]);
    assert_eq!(
        geometry(&job, id, child),
        [
            (0, w, 10 * 64, 20 * 64, 26 * 64),
            (1, 2 * w, 0, 20 * 64, 14 * 64)
        ]
    );
}

#[test]
fn a_gap_before_a_whole_child_counts_toward_the_definite_height() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(6, None, ColumnFill::Balance));
    for _ in 0..3 {
        tree.insert(Some(root), contained(10.));
    }
    let parent = tree.insert(Some(root), relative_block(Some(30.), 0.));
    tree.insert(Some(parent), from_top(30., 20., 0.));
    tree.insert(Some(parent), contained(5.));
    let child = position_after(&mut tree, parent, contained(15.), 1.);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 100 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 16 * 64);
    assert_eq!(
        geometry(&job, id, parent),
        [
            (0, 2 * w, 10 * 64, w, 6 * 64),
            (1, 3 * w, 0, w, 16 * 64),
            (2, 4 * w, 0, w, 8 * 64)
        ]
    );
    assert_eq!(geometry(&job, id, child), [(0, 4 * w, 0, 20 * 64, 64)]);
}

#[test]
fn a_gap_before_a_whole_child_can_push_the_end_padding_into_another_column() {
    let w = 200 * 64;
    for height in [21, 26] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
        tree.insert(Some(root), contained(10.));
        let parent = tree.insert(Some(root), relative_block(Some(height as f32), 10.));
        tree.insert(Some(parent), contained(5.));
        let child = tree.insert(Some(parent), contained(15.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, 10 * 64, w, 10 * 64),
                (1, w, 0, w, (height - 10) * 64),
                (2, 2 * w, 0, w, 10 * 64)
            ]
        );
        assert_eq!(geometry(&job, id, child), [(0, w, 0, w, 15 * 64)]);
    }
}

#[test]
fn a_nested_forced_break_can_divide_the_space_before_the_end_padding() {
    let w = 200 * 64;
    for (explicit, start) in [(false, w), (true, 0)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
        let parent = tree.insert(Some(root), relative_block(Some(31.), 12.));
        let inner = tree.insert(Some(parent), block(None));
        let mut last = contained(10.);
        last.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), last);
        let absolute = if explicit {
            from_top(65., 0., 0.)
        } else {
            at_static_position(65., 0.)
        };
        let absolute = tree.insert(Some(inner), absolute);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, 0, w, 20 * 64),
                (1, w, 0, w, 11 * 64),
                (2, 2 * w, 0, w, 12 * 64)
            ]
        );
        assert_eq!(
            geometry(&job, id, inner),
            [(0, 0, 0, w, 10 * 64), (1, w, 0, w, 0)]
        );
        assert_eq!(
            geometry(&job, id, absolute),
            [
                (0, start, 0, 20 * 64, 20 * 64),
                (1, start + w, 0, 20 * 64, 20 * 64),
                (2, start + 2 * w, 0, 20 * 64, 20 * 64),
                (3, start + 3 * w, 0, 20 * 64, 5 * 64)
            ]
        );
    }
}

#[test]
fn a_nested_break_accounts_for_a_soft_gap_before_the_following_sibling() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
    let parent = tree.insert(Some(root), relative_block(Some(42.), 4.));
    tree.insert(Some(parent), contained(7.));
    let inner = tree.insert(Some(parent), block(None));
    position_after(&mut tree, inner, contained(15.), 65.);
    let sibling = tree.insert(Some(root), contained(5.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(
        geometry(&job, id, parent),
        [
            (0, 0, 0, w, 20 * 64),
            (1, w, 0, w, 20 * 64),
            (2, 2 * w, 0, w, 6 * 64)
        ]
    );
    assert_eq!(geometry(&job, id, sibling), [(0, 2 * w, 6 * 64, w, 5 * 64)]);
}

#[test]
fn a_nested_break_can_leave_a_full_column_of_padding_before_a_sibling() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(5, None, ColumnFill::Balance));
    let parent = tree.insert(Some(root), relative_block(Some(10.), 6.));
    let inner = tree.insert(Some(parent), block(None));
    let child = position_after(&mut tree, inner, contained(5.), 6.);
    let sibling = tree.insert(Some(root), block(Some(4.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 120 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 6 * 64);
    assert_eq!(
        geometry(&job, id, parent),
        [
            (0, 0, 0, w, 6 * 64),
            (1, w, 0, w, 4 * 64),
            (2, 2 * w, 0, w, 6 * 64)
        ]
    );
    assert_eq!(geometry(&job, id, child), [(0, w, 0, 20 * 64, 6 * 64)]);
    assert_eq!(geometry(&job, id, sibling), [(0, 3 * w, 0, w, 4 * 64)]);
}

#[test]
fn a_balanced_column_grows_to_fit_the_padding_after_a_soft_break() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(14.));
    tree.insert(Some(root), contained(14.));
    let parent = tree.insert(Some(root), relative_block(Some(29.), 10.));
    tree.insert(Some(parent), contained(5.));
    let child = tree.insert(Some(parent), contained(15.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 28 * 64);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, w, 0, w, 28 * 64), (1, 2 * w, 0, w, 11 * 64)]
    );
    assert_eq!(geometry(&job, id, child), [(0, w, 5 * 64, w, 15 * 64)]);
}

#[test]
fn an_exhausted_block_leaves_no_piece_for_a_soft_break_gap() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(6, Some(16.), ColumnFill::Auto));
    for _ in 0..2 {
        tree.insert(Some(root), contained(10.));
    }
    let parent = tree.insert(Some(root), relative_block(Some(22.), 0.));
    tree.insert(Some(parent), contained(5.));
    let whole = tree.insert(Some(parent), contained(15.));
    tree.insert(Some(parent), from_top(30., 0., 0.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 100 * 64;
    assert_eq!(
        geometry(&job, id, parent),
        [(0, w, 10 * 64, w, 6 * 64), (1, 2 * w, 0, w, 16 * 64)]
    );
    assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 0, w, 15 * 64)]);
}

#[test]
fn a_fitting_block_can_break_before_its_last_whole_child() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    for _ in 0..3 {
        tree.insert(Some(root), contained(20.));
    }
    let parent = tree.insert(Some(root), relative_block(Some(20.), 0.));
    let earlier = tree.insert(Some(parent), at_static_position(10., 0.));
    tree.insert(Some(parent), block(Some(10.)));
    let mut last = contained(15.);
    last.column_style_mut().breaks[1] = ColumnBreak::Force;
    let whole = tree.insert(Some(parent), last);
    let later = tree.insert(Some(parent), at_static_position(1., 0.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 40 * 64);
    assert_eq!(
        geometry(&job, id, earlier),
        [(0, w, 20 * 64, 20 * 64, 10 * 64)]
    );
    assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 0, w, 15 * 64)]);
    assert_eq!(geometry(&job, id, later), [(0, 3 * w, 0, 20 * 64, 64)]);
    assert_eq!(
        geometry(&job, id, parent),
        [
            (0, w, 20 * 64, w, 20 * 64),
            (1, 2 * w, 0, w, 0),
            (2, 3 * w, 0, w, 0)
        ]
    );
}

#[test]
fn a_taller_column_can_keep_the_whole_child_above_the_break() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    for _ in 0..3 {
        tree.insert(Some(root), contained(15.));
    }
    let parent = tree.insert(Some(root), relative_block(Some(20.), 0.));
    tree.insert(Some(parent), block(Some(10.)));
    let child = position_after(&mut tree, parent, contained(15.), 50.);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 40 * 64);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, w, 15 * 64, w, 20 * 64), (1, 2 * w, 0, w, 0)]
    );
    assert_eq!(
        geometry(&job, id, child),
        [
            (0, 2 * w, 0, 20 * 64, 40 * 64),
            (1, 3 * w, 0, 20 * 64, 10 * 64)
        ]
    );
}

#[test]
fn deferred_inner_padding_keeps_the_sibling_at_the_outer_edge() {
    for (height, last, padding, kept, wrapped) in [
        (20, 15, 5, 5, false),
        (20, 15, 6, 0, false),
        (20, 15, 10, 0, false),
        (20, 15, 10, 0, true),
        (25, 12, 10, 0, false),
        (25, 12, 10, 0, true),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(20.), ColumnFill::Auto));
        for _ in 0..3 {
            tree.insert(Some(root), contained(10.));
        }
        let parent = tree.insert(Some(root), relative_block(Some(height as f32), 0.));
        let middle = wrapped.then(|| tree.insert(Some(parent), block(None)));
        let mut padded = block(None);
        padded.padding[2] = LengthValue::Px(padding as f32);
        let inner = tree.insert(Some(middle.unwrap_or(parent)), padded);
        tree.insert(Some(inner), block(Some(10.)));
        let child = position_after(&mut tree, inner, contained(last as f32), 10.);
        let sibling = tree.insert(Some(root), contained(8.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        assert_eq!(geometry(&job, id, sibling), [(0, 3 * w, 0, w, 8 * 64)]);
        assert_eq!(geometry(&job, id, child), [(0, 3 * w, 0, 20 * 64, 10 * 64)]);
        if let Some(middle) = middle {
            assert_eq!(geometry(&job, id, middle), geometry(&job, id, inner));
        }
        assert_eq!(
            geometry(&job, id, inner),
            [
                (0, w, 10 * 64, w, 10 * 64),
                (1, 2 * w, 0, w, (last + kept) * 64),
                (2, 3 * w, 0, w, (padding - kept) * 64)
            ]
        );
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, w, 10 * 64, w, 10 * 64),
                (1, 2 * w, 0, w, (height - 10) * 64),
                (2, 3 * w, 0, w, 0)
            ]
        );
    }
}

#[test]
fn a_finished_child_keeps_its_break_when_the_parent_has_space_left() {
    for (height, fill, column, wrapped) in [
        (Some(20.), ColumnFill::Auto, 20 * 64, false),
        (Some(20.), ColumnFill::Auto, 20 * 64, true),
        (None, ColumnFill::Balance, (61 * 64 + 2) / 3, false),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, height, fill));
        for _ in 0..3 {
            tree.insert(Some(root), contained(10.));
        }
        let mut relative = relative_block(Some(31.), 0.);
        relative.margin[2] = LengthValue::Px(-3.);
        let parent = tree.insert(Some(root), relative);
        let middle = wrapped.then(|| tree.insert(Some(parent), block(None)));
        let mut padded = block(None);
        padded.padding[2] = LengthValue::Px(6.);
        let inner = tree.insert(Some(middle.unwrap_or(parent)), padded);
        tree.insert(Some(inner), block(Some(10.)));
        let absolute = position_after(&mut tree, inner, contained(11.), 10.);
        let sibling = tree.insert(Some(root), contained(8.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        let first = 10 * 64;
        let remaining = 31 * 64 - (column - first) - column;
        assert_eq!(job.arena().get(id).size.height.raw(), column);
        if let Some(middle) = middle {
            assert_eq!(geometry(&job, id, middle), geometry(&job, id, inner));
        }
        assert_eq!(
            geometry(&job, id, inner),
            [
                (0, w, first, w, column - first),
                (1, 2 * w, 0, w, 17 * 64),
                (2, 3 * w, 0, w, 0)
            ]
        );
        assert_eq!(
            geometry(&job, id, absolute),
            [(0, 3 * w, 0, 20 * 64, 10 * 64)]
        );
        assert_eq!(
            geometry(&job, id, sibling),
            [(0, 3 * w, remaining - 3 * 64, w, 8 * 64)]
        );
    }
}

#[test]
fn a_nested_whole_child_can_move_before_the_break_in_a_fitting_parent() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    for _ in 0..3 {
        tree.insert(Some(root), contained(15.));
    }
    let parent = tree.insert(Some(root), relative_block(Some(20.), 0.));
    let earlier = tree.insert(Some(parent), from_top(50., 20., 0.));
    let inner = tree.insert(Some(parent), block(None));
    tree.insert(Some(inner), block(Some(10.)));
    let mut last = contained(15.);
    last.column_style_mut().breaks[1] = ColumnBreak::Force;
    let whole = tree.insert(Some(inner), last);
    let later = tree.insert(Some(inner), at_static_position(1., 0.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    let h = (3 * 15 + 20 + 50) * 64;
    let column = (h + 2) / 3;
    assert_eq!(job.arena().get(id).size.height.raw(), column);
    assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 0, w, 15 * 64)]);
    assert_eq!(geometry(&job, id, later), [(0, 3 * w, 0, 20 * 64, 64)]);
    assert_eq!(
        geometry(&job, id, inner),
        [
            (0, w, 15 * 64, w, column - 15 * 64),
            (1, 2 * w, 0, w, 15 * 64),
            (2, 3 * w, 0, w, 0)
        ]
    );
    assert_eq!(
        geometry(&job, id, earlier),
        [
            (0, w, 35 * 64, 20 * 64, column - 35 * 64),
            (1, 2 * w, 0, 20 * 64, column),
            (2, 3 * w, 0, 20 * 64, 85 * 64 - 2 * column)
        ]
    );
}

#[test]
fn a_nested_break_after_two_children_can_leave_only_free_space() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    for _ in 0..3 {
        tree.insert(Some(root), contained(15.));
    }
    let parent = tree.insert(Some(root), relative_block(Some(30.), 0.));
    let inner = tree.insert(Some(parent), block(None));
    tree.insert(Some(inner), block(Some(10.)));
    let child = position_after(&mut tree, inner, contained(15.), 50.);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 40 * 64);
    for (node, rest) in [(parent, 5), (inner, 0)] {
        assert_eq!(
            geometry(&job, id, node),
            [(0, w, 15 * 64, w, 25 * 64), (1, 2 * w, 0, w, rest * 64)]
        );
    }
    assert_eq!(
        geometry(&job, id, child),
        [
            (0, 2 * w, 0, 20 * 64, 40 * 64),
            (1, 3 * w, 0, 20 * 64, 10 * 64)
        ]
    );
}

#[test]
fn a_sibling_lifted_beside_deferred_padding_is_refused() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(5, Some(6.), ColumnFill::Auto));
    let mut relative = relative_block(Some(15.), 8.);
    relative.margin[2] = LengthValue::Px(-10.);
    let parent = tree.insert(Some(root), relative);
    let mut first = block(Some(8.));
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(parent), first);
    position_after(&mut tree, parent, contained(5.), 6.);
    tree.insert(Some(root), block(Some(4.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert!(matches!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "a box that starts beside the rest of a cut one"
        ))
    ));
}

#[test]
fn a_definite_block_can_keep_empty_space_before_deferred_padding() {
    for (height, margin, limit) in [(15., -15., 20), (25., -19., 30)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut relative = block(Some(height));
        relative.position = Position::Relative;
        relative.margin[2] = LengthValue::Px(margin);
        relative.padding[2] = LengthValue::Px(10.);
        let parent = tree.insert(Some(root), relative);
        let absolute = trailing_position(&mut tree, parent, 5.);
        let sibling = tree.insert(Some(root), block(Some(limit as f32)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), limit * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 0, w, height as i32 * 64), (1, w, 0, w, 10 * 64)]
        );
        assert_eq!(geometry(&job, id, absolute), [(0, w, 0, 20 * 64, 5 * 64)]);
        assert_eq!(
            geometry(&job, id, sibling),
            [(0, w, (10 + margin as i32) * 64, w, limit * 64)]
        );
    }
}

#[test]
fn dividing_a_lifted_sibling_does_not_reopen_a_finished_block() {
    for (height, fill, margin) in [
        (None, ColumnFill::Balance, -25.),
        (Some(10.), ColumnFill::Auto, -15.),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, height, fill));
        let mut relative = block(None);
        relative.position = Position::Relative;
        relative.margin[2] = LengthValue::Px(margin);
        let outer = tree.insert(Some(root), relative);
        let inner = tree.insert(Some(outer), block(None));
        let absolute = trailing_position(&mut tree, inner, 5.);
        let sibling = tree.insert(Some(root), block(Some(20.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        for node in [outer, inner] {
            assert_eq!(
                geometry(&job, id, node),
                [(0, 0, 0, w, 10 * 64), (1, w, 0, w, 0)]
            );
        }
        let continuation = job
            .arena()
            .get(id)
            .children
            .iter()
            .map(|c| job.arena().get(c.fragment))
            .find(|piece| piece.node == outer && piece.index == 1)
            .unwrap();
        assert_eq!(continuation.overflow.height, LayoutUnit::ZERO);
        assert_eq!(geometry(&job, id, absolute), [(0, w, 0, 20 * 64, 5 * 64)]);
        assert_eq!(
            geometry(&job, id, sibling),
            [(0, w, 0, w, 10 * 64), (1, 2 * w, 0, w, 10 * 64)]
        );
    }
}

fn left_float(height: f32) -> BoxStyle {
    let mut float = block(Some(height));
    float.float = FloatSide::Left;
    float.size[0] = LengthValue::Px(50.);
    float
}

#[test]
fn a_float_follows_the_deferred_piece_of_its_preceding_sibling() {
    for (height, inside, margin, expected) in [
        (Some(20.), true, 0, 8),
        (Some(30.), true, 0, 8),
        (Some(30.), false, 0, 10),
        (Some(20.), true, -3, 5),
        (Some(30.), true, 6, 14),
        (None, true, -3, 5),
        (None, true, 6, 14),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
        let parent = tree.insert(Some(root), relative_block(height, 0.));
        let mut outer = block(None);
        outer.padding[2] = LengthValue::Px(2.);
        let outer = tree.insert(Some(parent), outer);
        let mut inner = block(None);
        inner.padding[2] = LengthValue::Px(8.);
        inner.margin[2] = LengthValue::Px(margin as f32);
        let inner = tree.insert(Some(outer), inner);
        tree.insert(Some(inner), block(Some(10.)));
        let mut last = contained(14.);
        last.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), last);
        let host = if inside { outer } else { parent };
        let float = tree.insert(Some(host), left_float(3.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(
            geometry(&job, id, outer),
            [
                (0, 0, 0, w, 20 * 64),
                (1, w, 0, w, 14 * 64),
                (2, 2 * w, 0, w, (10 + margin) * 64)
            ]
        );
        assert_eq!(
            geometry(&job, id, float),
            [(0, 400 * 64, expected * 64, 50 * 64, 3 * 64)]
        );
    }
}

#[test]
fn a_float_uses_only_the_deferred_padding_before_it() {
    for (inside, padding, float_padding, y) in [
        (false, 6., 3, Some(6)),
        (true, 6., 3, Some(0)),
        (false, 5., 3, Some(0)),
        (false, 10., 8, None),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(20.), ColumnFill::Auto));
        for _ in 0..3 {
            tree.insert(Some(root), contained(10.));
        }
        let parent = tree.insert(Some(root), relative_block(Some(20.), 0.));
        let mut padded = block(None);
        padded.padding[2] = LengthValue::Px(padding);
        let inner = tree.insert(Some(parent), padded);
        tree.insert(Some(inner), block(Some(10.)));
        let mut last = contained(15.);
        last.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), last);
        let mut float = left_float(3.);
        float.padding[2] = LengthValue::Px(float_padding as f32);
        let float = tree.insert(Some(if inside { inner } else { parent }), float);
        let sibling = tree.insert(Some(root), contained(8.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        let Some(y) = y else {
            assert!(matches!(
                result,
                Err(LayoutRefusal::UnsupportedFragmentation(
                    "a float across a column boundary"
                ))
            ));
            continue;
        };
        let id = result.unwrap();
        let x = 450 * 64;
        assert_eq!(geometry(&job, id, sibling), [(0, x, 0, 150 * 64, 8 * 64)]);
        assert_eq!(
            geometry(&job, id, float),
            [(0, x, y * 64, 50 * 64, (3 + float_padding) * 64)]
        );
    }
}

#[test]
fn a_lifted_sibling_cannot_charge_the_previous_pieces_padding_again() {
    let w = 200 * 64;
    for (contained, margin, height, expected) in [
        (true, -15., 20., 14),
        (false, -15., 20., 14),
        (false, -10., 4., 7),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut relative = block(None);
        relative.position = Position::Relative;
        relative.padding[2] = LengthValue::Px(4.);
        relative.margin[2] = LengthValue::Px(margin);
        let parent = tree.insert(Some(root), relative);
        let mut first = block(Some(10.));
        if contained {
            first.size_containment_mut();
        }
        let absolute = position_after(&mut tree, parent, first, 5.);
        let next = tree.insert(Some(root), block(Some(height)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.raw(), expected * 64);
        let x = if expected == 14 { w } else { 2 * w };
        assert_eq!(geometry(&job, id, absolute), [(0, x, 0, 20 * 64, 5 * 64)]);
        let pieces = geometry(&job, id, next);
        if expected == 14 {
            assert_eq!(pieces, [(0, w, 0, w, 14 * 64), (1, 2 * w, 0, w, 6 * 64)]);
        } else {
            assert_eq!(pieces, [(0, 2 * w, 0, w, 4 * 64)]);
        }
    }
}

#[test]
fn a_float_after_a_static_break_starts_before_the_ancestors_end_padding() {
    for (height, followed) in [(5, false), (9, true), (14, true)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
        let mut relative = block(None);
        relative.position = Position::Relative;
        relative.padding[2] = LengthValue::Px(6.);
        let outer = tree.insert(Some(root), relative);
        let inner = tree.insert(Some(outer), block(None));
        let absolute = trailing_position(&mut tree, inner, 5.);
        let float = tree.insert(Some(outer), left_float(height as f32));
        let sibling = followed.then(|| tree.insert(Some(root), block(Some(10.))));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(geometry(&job, id, float), [(0, w, 0, 50 * 64, height * 64)]);
        if let Some(sibling) = sibling {
            assert_eq!(geometry(&job, id, sibling), [(0, w, 0, w, 10 * 64)]);
        }
        assert_eq!(geometry(&job, id, absolute), [(0, w, 0, 20 * 64, 5 * 64)]);
        assert_eq!(
            geometry(&job, id, outer),
            [(0, 0, 0, w, 16 * 64), (1, w, 0, w, 0)]
        );
    }
}

#[test]
fn a_float_after_a_static_break_keeps_the_following_clearance() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
    let mut relative = block(None);
    relative.position = Position::Relative;
    let parent = tree.insert(Some(root), relative);
    trailing_position(&mut tree, parent, 5.);
    let float = tree.insert(Some(root), left_float(5.));
    let mut clear = block(Some(10.));
    clear.clear = ClearSide::Left;
    let clear = tree.insert(Some(root), clear);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(geometry(&job, id, float), [(0, w, 0, 50 * 64, 5 * 64)]);
    assert_eq!(geometry(&job, id, clear), [(0, w, 5 * 64, w, 10 * 64)]);
}

#[test]
fn clearance_after_a_static_break_cannot_make_a_split_float_fit() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut relative = block(None);
    relative.position = Position::Relative;
    let parent = tree.insert(Some(root), relative);
    trailing_position(&mut tree, parent, 5.);
    tree.insert(Some(root), left_float(14.));
    let mut clear = block(Some(10.));
    clear.clear = ClearSide::Left;
    tree.insert(Some(root), clear);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "a float across a column boundary"
        ))
    );
}

#[test]
fn a_margin_beside_a_float_uses_the_smaller_column_shortage() {
    for (count, float_height, margin, height, expected) in [
        (3, 11, 10, 5, 11),
        (3, 11, 12, 5, 16),
        (4, 23, 16, 15, 23),
        (4, 30, 26, 5, 30),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        let mut relative = block(None);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        trailing_position(&mut tree, parent, 5.);
        let float = tree.insert(Some(root), left_float(float_height as f32));
        let mut next = block(Some(height as f32));
        next.margin[0] = LengthValue::Px(margin as f32);
        let next = tree.insert(Some(root), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        let first = expected - margin;
        assert_eq!(job.arena().get(id).size.height.raw(), expected * 64);
        assert_eq!(
            geometry(&job, id, float),
            [(0, w, 0, 50 * 64, float_height * 64)]
        );
        assert_eq!(
            geometry(&job, id, next),
            [
                (0, w, margin * 64, w, first * 64),
                (1, 2 * w, 0, w, (height - first) * 64)
            ]
        );
    }
}

#[test]
fn a_static_break_leaves_nested_end_padding_whole() {
    for (outer_padding, inner_padding, pieces) in [
        (2, 0, &[8, 4][..]),
        (0, 2, &[8, 4]),
        (2, 2, &[8, 6]),
        (6, 2, &[8, 4, 6]),
        (10, 2, &[9, 4, 10]),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(9.), ColumnFill::Auto));
        let mut relative = block(None);
        relative.position = Position::Relative;
        relative.padding[2] = LengthValue::Px(outer_padding as f32);
        let outer = tree.insert(Some(root), relative);
        let mut padded = block(None);
        padded.padding[2] = LengthValue::Px(2.);
        let middle = tree.insert(Some(outer), padded);
        let mut nested = block(None);
        nested.padding[2] = LengthValue::Px(inner_padding as f32);
        let inner = tree.insert(Some(middle), nested);
        let mut first = block(Some(8.));
        first.size_containment_mut();
        let absolute = position_after(&mut tree, inner, first, 3.);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        let expected: Vec<_> = pieces
            .iter()
            .enumerate()
            .map(|(i, h)| (i as u32, i as i32 * w, 0, w, h * 64))
            .collect();
        assert_eq!(geometry(&job, id, outer), expected);
        for (node, remaining) in [(inner, inner_padding), (middle, inner_padding + 2)] {
            assert_eq!(
                geometry(&job, id, node),
                [(0, 0, 0, w, 8 * 64), (1, w, 0, w, remaining * 64)]
            );
        }
        assert_eq!(geometry(&job, id, absolute), [(0, w, 0, 20 * 64, 3 * 64)]);
    }
}

#[test]
fn a_deferred_edge_keeps_the_margin_between_unfinished_blocks() {
    for (margin, height) in [(-3., 3), (2., 8)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let outer = tree.insert(Some(root), relative_block(None, 0.));
        let mut middle = block(None);
        middle.padding[2] = LengthValue::Px(2.);
        let middle = tree.insert(Some(outer), middle);
        let mut inner = block(None);
        inner.padding[2] = LengthValue::Px(4.);
        inner.margin[2] = LengthValue::Px(margin);
        let inner = tree.insert(Some(middle), inner);
        position_after(&mut tree, inner, contained(8.), 3.);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        for (node, end) in [(inner, 4), (middle, height), (outer, height)] {
            assert_eq!(
                geometry(&job, id, node),
                [(0, 0, 0, w, 8 * 64), (1, w, 0, w, end * 64)]
            );
        }
    }
}

fn two_floats(tree: &mut SimpleTree, parent: NodeKey, height: f32) -> [NodeKey; 2] {
    let mut first = left_float(height);
    first.size[0] = LengthValue::Px(40.);
    first.margin[0] = LengthValue::Px(-2.);
    let mut second = left_float(4.);
    second.size[0] = LengthValue::Px(45.);
    [
        tree.insert(Some(parent), first),
        tree.insert(Some(parent), second),
    ]
}

fn column_with_floats(
    tree: &mut SimpleTree,
    padding: f32,
    nested: bool,
) -> (NodeKey, NodeKey, NodeKey) {
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut relative = block(None);
    relative.position = Position::Relative;
    relative.padding[2] = LengthValue::Px(padding);
    let outer = tree.insert(Some(root), relative);
    let mut padded = block(None);
    padded.padding[2] = LengthValue::Px(2.);
    let middle = tree.insert(Some(outer), padded);
    let inner = tree.insert(Some(middle), block(None));
    let mut first = block(Some(8.));
    first.size_containment_mut();
    position_after(tree, inner, first, 3.);
    let parent = if nested { middle } else { outer };
    two_floats(tree, parent, 5.);
    (root, outer, parent)
}

#[test]
fn a_deferred_child_ends_the_first_piece_before_later_siblings() {
    let mut tree = SimpleTree::default();
    let (root, outer, parent) = column_with_floats(&mut tree, 3., false);
    let sibling = tree.insert(Some(parent), block(Some(6.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 9 * 64);
    assert_eq!(
        geometry(&job, id, outer),
        [
            (0, 0, 0, w, 8 * 64),
            (1, w, 0, w, 9 * 64),
            (2, 2 * w, 0, w, 9 * 64)
        ]
    );
    assert_eq!(geometry(&job, id, sibling), [(0, 2 * w, 0, w, 6 * 64)]);
}

#[test]
fn clearance_can_free_room_for_the_same_blocks_padding() {
    for (padding, nested, height, column, y) in [
        (3., false, 10, 2, 0),
        (9., false, 15, 2, 0),
        (9., true, 21, 1, 4),
    ] {
        let mut tree = SimpleTree::default();
        let (root, _, parent) = column_with_floats(&mut tree, padding, nested);
        let mut cleared = block(Some(6.));
        cleared.margin[0] = LengthValue::Px(-4.);
        cleared.clear = ClearSide::Left;
        let cleared = tree.insert(Some(parent), cleared);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(
            geometry(&job, id, cleared),
            [(0, column * w, y * 64, w, 6 * 64)]
        );
    }
}

#[test]
fn a_forced_break_before_floats_preserves_the_next_blocks_margin() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut relative = block(None);
    relative.position = Position::Relative;
    relative.padding[2] = LengthValue::Px(9.);
    let outer = tree.insert(Some(root), relative);
    let inner = tree.insert(Some(outer), block(None));
    let mut first = block(Some(8.));
    first.size_containment_mut();
    position_after(&mut tree, inner, first, 3.);
    two_floats(&mut tree, inner, 5.);
    let mut sibling = block(Some(6.));
    sibling.margin[0] = LengthValue::Px(3.);
    let sibling = tree.insert(Some(inner), sibling);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 18 * 64);
    assert_eq!(geometry(&job, id, sibling), [(0, w, 3 * 64, w, 6 * 64)]);
}

#[test]
fn a_forced_break_before_trailing_floats_is_taken_once() {
    let w = 200 * 64;
    for (height, margin, expected, start) in [
        (None, -4., 8, -1),
        (None, 0., 8, 3),
        (None, 3., 9, 6),
        (Some(20.), -4., 20, -4),
    ] {
        let mut tree = SimpleTree::default();
        let fill = if height.is_some() {
            ColumnFill::Auto
        } else {
            ColumnFill::Balance
        };
        let root = tree.insert(None, container(3, height, fill));
        let mut relative = block(None);
        relative.position = Position::Relative;
        relative.padding[2] = LengthValue::Px(3.);
        let parent = tree.insert(Some(root), relative);
        let inner = tree.insert(Some(parent), block(None));
        let mut first = block(Some(8.));
        first.size_containment_mut();
        let absolute = position_after(&mut tree, inner, first, 3.);
        let [a, b] = two_floats(&mut tree, inner, 5.);
        let mut next = block(Some(6.));
        next.margin[0] = LengthValue::Px(margin);
        let next = tree.insert(Some(root), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.raw(), expected * 64);
        assert_eq!(geometry(&job, id, absolute), [(0, w, 0, 20 * 64, 3 * 64)]);
        assert_eq!(geometry(&job, id, a), [(0, w, -2 * 64, 40 * 64, 5 * 64)]);
        assert_eq!(
            geometry(&job, id, b),
            [(0, w + 40 * 64, 0, 45 * 64, 4 * 64)]
        );
        let first = 6.min(expected - start);
        let mut pieces = vec![(0, w, start * 64, w, first * 64)];
        if first < 6 {
            pieces.push((1, 2 * w, 0, w, (6 - first) * 64));
        }
        assert_eq!(geometry(&job, id, next), pieces);
    }
}

#[test]
fn a_lifted_sibling_can_start_beside_oversized_end_padding() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(8.), ColumnFill::Auto));
    let mut relative = block(None);
    relative.position = Position::Relative;
    relative.padding[2] = LengthValue::Px(9.);
    let parent = tree.insert(Some(root), relative);
    let mut first = block(Some(8.));
    first.size_containment_mut();
    position_after(&mut tree, parent, first, 3.);
    two_floats(&mut tree, parent, 4.);
    let mut next = block(Some(6.));
    next.margin[0] = LengthValue::Px(-4.);
    let next = tree.insert(Some(root), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 0, w, 8 * 64), (1, w, 0, w, 9 * 64)]
    );
    assert_eq!(
        geometry(&job, id, next),
        [(0, w, 5 * 64, w, 3 * 64), (1, 2 * w, 0, w, 3 * 64)]
    );
}

#[test]
fn a_resumed_float_keeps_only_its_own_start_margin() {
    for (end, start, nested) in [(-4., 0, false), (6., 3, true), (-4., -2, true)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, Some(45.), ColumnFill::Auto));
        let mut padded = block(None);
        padded.padding[2] = LengthValue::Px(5.);
        let parent = tree.insert(Some(root), padded);
        let inner = if nested {
            tree.insert(Some(parent), block(None))
        } else {
            parent
        };
        let mut first = block(Some(15.));
        first.size_containment_mut();
        first.margin[2] = LengthValue::Px(end);
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), first);
        let mut float = left_float(5.);
        float.margin[0] = LengthValue::Px(start as f32);
        let float = tree.insert(Some(parent), float);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            geometry(&job, id, float),
            [(0, 300 * 64, start * 64, 50 * 64, 5 * 64)]
        );
    }
}

#[test]
fn a_resumed_float_cannot_start_beyond_its_column() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, Some(45.), ColumnFill::Auto));
    let parent = tree.insert(Some(root), block(None));
    let mut first = block(Some(15.));
    first.size_containment_mut();
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(parent), first);
    for _ in 0..2 {
        let mut float = left_float(45.);
        float.size[0] = LengthValue::Px(160.);
        tree.insert(Some(parent), float);
    }
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "a float across a column boundary"
        ))
    );
}

#[test]
fn a_trailing_float_can_take_the_break_without_a_positioned_child() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut padded = block(None);
    padded.padding[2] = LengthValue::Px(4.);
    let parent = tree.insert(Some(root), padded);
    let mut first = block(Some(8.));
    first.size_containment_mut();
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(parent), first);
    let mut float = left_float(4.);
    float.size[0] = LengthValue::Px(40.);
    let float = tree.insert(Some(parent), float);
    let sibling = tree.insert(Some(root), block(Some(10.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 10 * 64);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 0, w, 8 * 64), (1, w, 0, w, 4 * 64)]
    );
    assert_eq!(geometry(&job, id, float), [(0, w, 0, 40 * 64, 4 * 64)]);
    assert_eq!(
        geometry(&job, id, sibling),
        [(0, w, 4 * 64, w, 6 * 64), (1, 2 * w, 0, w, 4 * 64)]
    );
}

#[test]
fn an_empty_sibling_consumes_the_adjacent_forced_break() {
    for nested in [false, true] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
        let mut relative = block(None);
        relative.position = Position::Relative;
        if nested {
            relative.padding[2] = LengthValue::Px(6.);
        }
        let outer = tree.insert(Some(root), relative);
        let parent = if nested {
            tree.insert(Some(outer), block(None))
        } else {
            outer
        };
        let absolute = trailing_position(&mut tree, parent, 5.);
        let mut empty = block(Some(0.));
        empty.size_containment_mut();
        if !nested {
            empty.margin[2] = LengthValue::Px(20.);
        }
        let empty = tree.insert(Some(if nested { outer } else { root }), empty);
        let next = (!nested).then(|| tree.insert(Some(root), block(Some(10.))));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(geometry(&job, id, empty), [(0, w, 0, w, 0)]);
        assert_eq!(geometry(&job, id, absolute), [(0, w, 0, 20 * 64, 5 * 64)]);
        if let Some(next) = next {
            assert_eq!(geometry(&job, id, next), [(0, 2 * w, 0, w, 10 * 64)]);
        } else {
            assert_eq!(
                geometry(&job, id, outer),
                [(0, 0, 0, w, 20 * 64), (1, w, 0, w, 6 * 64)]
            );
        }
    }
}

#[test]
fn an_empty_continuation_can_still_need_its_ancestors_padding() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut relative = block(None);
    relative.position = Position::Relative;
    relative.padding[2] = LengthValue::Px(6.);
    let outer = tree.insert(Some(root), relative);
    let middle = tree.insert(Some(outer), block(None));
    let inner = tree.insert(Some(middle), block(None));
    trailing_position(&mut tree, inner, 5.);
    let mut lifted = block(Some(4.));
    lifted.margin[0] = LengthValue::Px(-4.);
    lifted.column_style_mut().breaks[0] = ColumnBreak::Force;
    let lifted = tree.insert(Some(middle), lifted);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(geometry(&job, id, lifted), [(0, w, -4 * 64, w, 4 * 64)]);
    assert_eq!(
        geometry(&job, id, outer),
        [(0, 0, 0, w, 10 * 64), (1, w, 0, w, 6 * 64)]
    );
}

#[test]
fn the_run_with_the_last_in_flow_box_counts_the_end_margin() {
    for later in [false, true] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut relative = block(None);
        relative.position = Position::Relative;
        if !later {
            relative.margin[2] = LengthValue::Px(30.);
        }
        let outer = tree.insert(Some(root), relative);
        let parent = if later {
            tree.insert(Some(outer), block(None))
        } else {
            outer
        };
        let absolute = trailing_position(&mut tree, parent, 2.);
        if later {
            let mut last = block(Some(0.));
            last.size_containment_mut();
            last.margin[2] = LengthValue::Px(40.);
            tree.insert(Some(outer), last);
        }
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            job.arena().get(id).size.height.raw(),
            20 * 64,
            "later {later}"
        );
        assert_eq!(
            geometry(&job, id, absolute),
            [(0, 200 * 64, 0, 20 * 64, 2 * 64)]
        );
    }
}

#[test]
fn a_zero_height_positioned_child_fits_at_the_preceding_column_end() {
    for (top, x, y) in [
        (None, 0, 20),
        (Some(20.), 0, 20),
        (Some(40.), 200, 20),
        (Some(60.), 600, 0),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
        let mut relative = block(None);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        let child = trailing_position(&mut tree, parent, 0.);
        if let Some(top) = top {
            let mut style = tree.style(child).clone();
            style.inset[0] = LengthValue::Px(top);
            tree.set_style(child, style);
        }
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            geometry(&job, id, child),
            [(0, x * 64, y * 64, 20 * 64, 0)],
            "top {top:?}"
        );
    }
}

#[test]
fn an_enclosing_blocks_deferred_padding_does_not_repeat_a_forced_break() {
    for (height, padding, margin, second, remainder, y) in [
        (20., 0., -3., 10, 0, 0),
        (28., 4., 0., 20, 2, 2),
        (29., 3., -3., 20, 2, -1),
        (30., 3., -3., 20, 3, 0),
        (31., 0., -3., 20, 1, -2),
        (31., 3., -3., 20, 4, 1),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(20.), ColumnFill::Auto));
        for _ in 0..3 {
            tree.insert(Some(root), contained(10.));
        }
        let mut parent = relative_block(Some(height), padding);
        parent.margin[2] = LengthValue::Px(margin);
        let parent = tree.insert(Some(root), parent);
        let mut nested = parent;
        for padding in [2., 2., 5.] {
            let mut padded = block(None);
            padded.padding[2] = LengthValue::Px(padding);
            nested = tree.insert(Some(nested), padded);
        }
        tree.insert(Some(nested), block(Some(10.)));
        let child = position_after(&mut tree, nested, contained(12.), 10.);
        let next = tree.insert(Some(root), contained(8.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        assert_eq!(geometry(&job, id, child), [(0, 3 * w, 0, 20 * 64, 10 * 64)]);
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, w, 10 * 64, w, 10 * 64),
                (1, 2 * w, 0, w, second * 64),
                (2, 3 * w, 0, w, remainder * 64)
            ]
        );
        assert_eq!(geometry(&job, id, next), [(0, 3 * w, y * 64, w, 8 * 64)]);
    }
}

#[test]
fn a_wrapper_cannot_repeat_a_break_inside_a_previous_piece() {
    for own in [false, true] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(10.), ColumnFill::Auto));
        let wrapper = tree.insert(Some(root), block(None));
        let mut parent = block(Some(15.));
        if own {
            parent.column_style_mut().breaks[1] = ColumnBreak::Force;
        }
        let parent = tree.insert(Some(wrapper), parent);
        let mut first = block(Some(6.));
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), first);
        let mut next = block(Some(5.));
        next.margin[0] = LengthValue::Px(8.);
        let next = tree.insert(Some(root), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        let pieces = geometry(&job, id, next);
        if own {
            assert_eq!(
                pieces,
                [(0, 2 * w, 8 * 64, w, 2 * 64), (1, 3 * w, 0, w, 3 * 64)]
            );
        } else {
            assert_eq!(pieces, [(0, 2 * w, 0, w, 5 * 64)]);
        }
    }
}

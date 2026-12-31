use super::*;

#[test]
fn an_overlapping_whole_child_keeps_the_enclosing_break() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(5.));
    let mut parent = block(None);
    parent.max_size[1] = LengthValue::Px(15.);
    let parent = tree.insert(Some(root), parent);
    let mut first = contained(13.);
    first.margin[2] = LengthValue::Px(-8.);
    tree.insert(Some(parent), first);
    let lifted = tree.insert(Some(parent), contained(2.));
    let next = tree.insert(Some(root), contained(15.));
    tree.insert(Some(root), contained(3.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 2 * w, 18 * 64)]);
    assert_eq!(geometry(&job, id, parent), [(0, 0, 5 * 64, w, 7 * 64)]);
    assert_eq!(geometry(&job, id, lifted), [(0, 0, 10 * 64, w, 2 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, w, 0, w, 15 * 64)]);
}

#[test]
fn an_overlapping_whole_child_fits_beside_a_resumed_leaf() {
    let mut tree = SimpleTree::default();
    let mut columns = container(4, Some(15.), ColumnFill::Auto);
    columns.position = Position::Relative;
    let root = tree.insert(None, columns);
    let mut parent = block(None);
    parent.margin[2] = LengthValue::Px(-4.);
    let parent = tree.insert(Some(root), parent);
    let mut first = block(Some(28.));
    first.margin[2] = LengthValue::Px(-5.);
    tree.insert(Some(parent), first);
    let lifted = tree.insert(Some(parent), contained(2.));
    let mut absolute = block(Some(2.));
    absolute.position = Position::Absolute;
    absolute.size[0] = LengthValue::Px(10.);
    let position = tree.insert(Some(root), absolute);
    let mut next = contained(15.);
    next.margin[0] = LengthValue::Px(-4.);
    let next = tree.insert(Some(root), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(geometry(&job, id, lifted), [(0, w, 8 * 64, w, 2 * 64)]);
    assert_eq!(
        geometry(&job, id, position),
        [(0, w, 6 * 64, 10 * 64, 2 * 64)]
    );
    assert_eq!(geometry(&job, id, next), [(0, 2 * w, 0, w, 15 * 64)]);
}

#[test]
fn an_overlapping_whole_child_shares_an_oversized_siblings_column() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, Some(15.), ColumnFill::Auto));
    let outer = tree.insert(Some(root), block(None));
    let parent = tree.insert(Some(outer), relative_block(None, 0.));
    let inner = tree.insert(Some(parent), block(None));
    tree.insert(Some(inner), block(Some(2.)));
    let mut whole = contained(16.);
    whole.margin[2] = LengthValue::Px(-6.);
    tree.insert(Some(inner), whole);
    let lifted = tree.insert(Some(inner), contained(2.));
    let next = tree.insert(Some(root), contained(5.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(geometry(&job, id, lifted), [(0, w, 10 * 64, w, 2 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, 2 * w, 0, w, 5 * 64)]);
}

#[test]
fn a_whole_child_in_a_leafs_negative_margin_keeps_its_padding_when_balancing() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(5.));
    let mut padded = block(None);
    padded.padding[2] = LengthValue::Px(4.);
    let parent = tree.insert(Some(root), padded);
    let mut leaf = block(Some(15.));
    leaf.margin[2] = LengthValue::Px(-4.);
    let first = tree.insert(Some(parent), leaf);
    let last = tree.insert(Some(parent), contained(2.));
    let next = tree.insert(Some(root), block(Some(14.)));
    tree.insert(Some(root), contained(4.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 2 * w, 22 * 64)]);
    assert_eq!(geometry(&job, id, parent), [(0, 0, 5 * 64, w, 17 * 64)]);
    assert_eq!(geometry(&job, id, first), [(0, 0, 5 * 64, w, 15 * 64)]);
    assert_eq!(geometry(&job, id, last), [(0, 0, 16 * 64, w, 2 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, w, 0, w, 14 * 64)]);
}

#[test]
fn a_lifted_last_child_still_needs_room_for_the_end_padding() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(6.));
    let outer = tree.insert(Some(root), block(None));
    let mut padded = block(None);
    padded.max_size[1] = LengthValue::Px(19.);
    padded.padding[2] = LengthValue::Px(2.);
    let parent = tree.insert(Some(outer), padded);
    let mut first = contained(18.);
    first.margin[2] = LengthValue::Px(-3.);
    tree.insert(Some(parent), first);
    let lifted = tree.insert(Some(parent), contained(2.));
    let mut next = contained(18.);
    next.margin[0] = LengthValue::Px(3.);
    tree.insert(Some(outer), next);
    tree.insert(Some(outer), contained(2.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, 19 * 64)]);
    assert_eq!(geometry(&job, id, parent), [(0, w, 0, w, 19 * 64)]);
    assert_eq!(geometry(&job, id, lifted), [(0, w, 15 * 64, w, 2 * 64)]);
}

#[test]
fn a_whole_sibling_fits_after_the_last_piece_of_a_moved_block() {
    for count in [4, 5] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(11.));
        let (parent, _, whole) =
            capped_block_with_a_divisible_leaf(&mut tree, root, 29., [5., 6.], 20., 14.);
        let next = tree.insert(Some(root), contained(2.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, 14 * 64)]);
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, w, 0, w, 14 * 64),
                (1, 2 * w, 0, w, 14 * 64),
                (2, 3 * w, 0, w, 12 * 64)
            ]
        );
        assert_eq!(geometry(&job, id, whole), [(0, 3 * w, 0, w, 14 * 64)]);
        assert_eq!(geometry(&job, id, next), [(0, 3 * w, 12 * 64, w, 2 * 64)]);
    }
}

#[test]
fn a_divided_leaf_can_make_an_unused_maximum_bind_at_the_break() {
    for (maximum, height, size, margin, following, end) in
        [(51., 31., 20, -2., 2, 16), (46., 30., 14, 0., 5, 11)]
    {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(18.));
        let mut style = block(None);
        style.max_size[1] = LengthValue::Px(maximum);
        style.padding[0] = LengthValue::Px(5.);
        style.padding[2] = LengthValue::Px(4.);
        let parent = tree.insert(Some(root), style);
        tree.insert(Some(parent), block(Some(height)));
        let mut moved = contained(size as f32);
        moved.margin[2] = LengthValue::Px(margin);
        let whole = tree.insert(Some(parent), moved);
        let next = tree.insert(Some(root), block(Some(following as f32)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, 22 * 64)]);
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, w, 0, w, 22 * 64),
                (1, 2 * w, 0, w, 22 * 64),
                (2, 3 * w, 0, w, end * 64)
            ]
        );
        assert_eq!(geometry(&job, id, whole), [(0, 3 * w, 0, w, size * 64)]);
        assert_eq!(
            geometry(&job, id, next),
            [(0, 3 * w, end * 64, w, following * 64)]
        );
    }
}

#[test]
fn a_capped_block_at_the_column_start_spends_the_gap_before_its_whole_child() {
    for height in [Some(21.), None] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, height, ColumnFill::Balance));
        tree.insert(Some(root), contained(20.));
        let (parent, leaf, whole) =
            capped_block_with_a_divisible_leaf(&mut tree, root, 41., [0., 10.], 30., 12.);
        let next = tree.insert(Some(root), contained(8.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        let row = if height.is_some() { 21 } else { 20 };
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, row * 64)]);
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, w, 0, w, 20 * 64),
                (1, 2 * w, 0, w, 20 * 64),
                (2, 3 * w, 0, w, 11 * 64),
            ]
        );
        assert_eq!(
            geometry(&job, id, leaf),
            [(0, w, 0, w, 20 * 64), (1, 2 * w, 0, w, 10 * 64)]
        );
        assert_eq!(geometry(&job, id, whole), [(0, 3 * w, 0, w, 12 * 64)]);
        assert_eq!(geometry(&job, id, next), [(0, 3 * w, 11 * 64, w, 8 * 64)]);
    }
}

#[test]
fn a_later_sibling_can_still_grow_a_column_after_an_exact_fit() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(6, Some(10.), ColumnFill::Balance));
    tree.insert(Some(root), contained(8.));
    let (parent, _, whole) =
        capped_block_with_a_divisible_leaf(&mut tree, root, 15., [0., 4.], 10., 5.);
    tree.insert(Some(root), contained(6.));
    let mut lifted = contained(8.);
    lifted.margin[0] = LengthValue::Px(-2.);
    tree.insert(Some(root), lifted);
    let tail = tree.insert(Some(root), block(Some(6.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 100 * 64;
    assert_eq!(
        geometry(&job, id, parent),
        [
            (0, 0, 8 * 64, w, 64),
            (1, w, 0, w, 9 * 64),
            (2, 2 * w, 0, w, 9 * 64)
        ]
    );
    assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 0, w, 5 * 64)]);
    assert_eq!(
        geometry(&job, id, tail),
        [(0, 4 * w, 8 * 64, w, 64), (1, 5 * w, 0, w, 5 * 64)]
    );
}

#[test]
fn an_unspent_maximum_separates_the_following_whole_siblings() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(5.));
    let mut capped = block(None);
    capped.max_size[1] = LengthValue::Px(15.);
    let parent = tree.insert(Some(root), capped);
    tree.insert(Some(parent), contained(13.));
    let moved = tree.insert(Some(parent), contained(2.));
    let next = tree.insert(Some(root), contained(15.));
    let last = tree.insert(Some(root), contained(3.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 2 * w, 19 * 64)]);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 5 * 64, w, 14 * 64), (1, w, 0, w, 64)]
    );
    assert_eq!(geometry(&job, id, moved), [(0, w, 0, w, 2 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, w, 64, w, 15 * 64)]);
    assert_eq!(geometry(&job, id, last), [(0, w, 16 * 64, w, 3 * 64)]);
}

#[test]
fn an_unspent_maximum_can_leave_room_beside_an_overflowing_child() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
    tree.insert(Some(root), contained(12.));
    let outer = tree.insert(Some(root), block(None));
    let mut capped = block(None);
    capped.max_size[1] = LengthValue::Px(24.);
    let parent = tree.insert(Some(outer), capped);
    tree.insert(Some(parent), block(Some(5.)));
    let moved = tree.insert(Some(parent), contained(21.));
    let mut next = contained(5.);
    next.margin[0] = LengthValue::Px(-2.);
    let next = tree.insert(Some(outer), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    let first = (0, 0, 12 * 64, w, 8 * 64);
    assert_eq!(geometry(&job, id, parent), [first, (1, w, 0, w, 16 * 64)]);
    assert_eq!(geometry(&job, id, moved), [(0, w, 0, w, 21 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, w, 14 * 64, w, 5 * 64)]);
    assert_eq!(geometry(&job, id, outer), [first, (1, w, 0, w, 19 * 64)]);
}

#[test]
fn an_unspent_maximum_leaves_space_for_part_of_the_next_sibling() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(12.));
    let outer = tree.insert(Some(root), block(None));
    let mut capped = block(None);
    capped.max_size[1] = LengthValue::Px(28.);
    capped.padding[2] = LengthValue::Px(4.);
    let parent = tree.insert(Some(outer), capped);
    tree.insert(Some(parent), block(Some(5.)));
    let whole = tree.insert(Some(parent), contained(25.));
    let mut next = block(Some(50.));
    next.margin[0] = LengthValue::Px(3.);
    let next = tree.insert(Some(outer), next);
    let last = tree.insert(Some(outer), contained(6.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    let height = (103 * 64 + 2) / 3;
    let remaining = (12 + 28 + 4) * 64 - height;
    let offset = remaining + 3 * 64;
    let rest = 50 * 64 - (height - offset);
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 3 * w, height)]);
    assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 25 * 64)]);
    assert_eq!(
        geometry(&job, id, next),
        [(0, w, offset, w, height - offset), (1, 2 * w, 0, w, rest)]
    );
    assert_eq!(geometry(&job, id, last), [(0, 2 * w, rest, w, 6 * 64)]);
}

#[test]
fn a_nested_sibling_starts_after_the_remaining_border_box() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
    tree.insert(Some(root), contained(12.));
    let outer = tree.insert(Some(root), block(None));
    let mut capped = block(None);
    capped.max_size[1] = LengthValue::Px(13.);
    capped.padding[2] = LengthValue::Px(4.);
    let parent = tree.insert(Some(outer), capped);
    tree.insert(Some(parent), block(Some(5.)));
    let whole = tree.insert(Some(parent), contained(16.));
    let sibling = tree.insert(Some(outer), block(Some(50.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    let first = (0, 0, 12 * 64, w, 8 * 64);
    assert_eq!(geometry(&job, id, parent), [first, (1, w, 0, w, 9 * 64)]);
    assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 16 * 64)]);
    assert_eq!(
        geometry(&job, id, sibling),
        [
            (0, w, 9 * 64, w, 11 * 64),
            (1, 2 * w, 0, w, 20 * 64),
            (2, 3 * w, 0, w, 19 * 64),
        ]
    );
    assert_eq!(
        geometry(&job, id, outer),
        [
            first,
            (1, w, 0, w, 20 * 64),
            (2, 2 * w, 0, w, 20 * 64),
            (3, 3 * w, 0, w, 19 * 64),
        ]
    );
}

fn lifted_sibling(
    maximum: f32,
    height: f32,
    mut sibling: BoxStyle,
) -> (
    LiveJob<SimpleTree, LayoutReleases>,
    FragmentId,
    [NodeKey; 5],
) {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
    tree.insert(Some(root), contained(5.));
    let mut padded = block(None);
    padded.padding[2] = LengthValue::Px(2.);
    let outer = tree.insert(Some(root), padded.clone());
    let inner = tree.insert(Some(outer), padded);
    let mut capped = block(None);
    capped.max_size[1] = LengthValue::Px(maximum);
    capped.padding[2] = LengthValue::Px(4.);
    let parent = tree.insert(Some(inner), capped);
    tree.insert(Some(parent), block(Some(5.)));
    let whole = tree.insert(Some(parent), contained(height));
    sibling.margin[0] = LengthValue::Px(-2.);
    let last = tree.insert(Some(inner), sibling);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    (job, id, [outer, inner, parent, whole, last])
}

#[test]
fn a_lifted_sibling_moves_with_the_enclosing_end_padding() {
    for sibling in [contained(5.), block(Some(5.))] {
        let (job, id, [outer, inner, parent, whole, last]) = lifted_sibling(28., 16., sibling);
        let w = 200 * 64;
        let first = (0, 0, 5 * 64, w, 15 * 64);
        assert_eq!(geometry(&job, id, parent), [first, (1, w, 0, w, 17 * 64)]);
        assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 16 * 64)]);
        assert_eq!(geometry(&job, id, last), [(0, 2 * w, 0, w, 5 * 64)]);
        for (node, rest) in [(inner, 7), (outer, 9)] {
            assert_eq!(
                geometry(&job, id, node),
                [first, (1, w, 0, w, 20 * 64), (2, 2 * w, 0, w, rest * 64)]
            );
        }
    }
}

#[test]
fn a_lifted_sibling_can_leave_only_the_outer_padding_for_the_next_column() {
    let (job, id, [outer, inner, parent, whole, last]) = lifted_sibling(13., 12., block(Some(17.)));
    let w = 200 * 64;
    let first = (0, 0, 5 * 64, w, 15 * 64);
    let second = (1, w, 0, w, 19 * 64);
    assert_eq!(geometry(&job, id, parent), [first, (1, w, 0, w, 2 * 64)]);
    assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 12 * 64)]);
    assert_eq!(geometry(&job, id, last), [(0, w, 0, w, 17 * 64)]);
    assert_eq!(geometry(&job, id, inner), [first, second]);
    assert_eq!(
        geometry(&job, id, outer),
        [first, second, (2, 2 * w, 0, w, 2 * 64)]
    );
}

#[test]
fn a_placed_block_keeps_its_sibling_at_the_lifted_edge_of_a_static_break() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, Some(15.), ColumnFill::Auto));
    let outer = tree.insert(Some(root), relative_block(None, 0.));
    let mut padded = block(None);
    padded.padding[2] = LengthValue::Px(2.);
    let inner = tree.insert(Some(outer), padded);
    let mut whole = contained(16.);
    whole.margin[2] = LengthValue::Px(-10.);
    whole.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(inner), whole);
    let tail = tree.insert(Some(inner), at_static_position(5., 0.));
    let next = tree.insert(Some(root), contained(5.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    assert_eq!(
        geometry(&job, id, outer),
        [(0, 0, 0, w, 8 * 64), (1, w, 0, w, 0)]
    );
    assert_eq!(geometry(&job, id, tail), [(0, w, 0, 20 * 64, 5 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, w, 0, w, 5 * 64)]);
}

#[test]
fn a_forced_static_break_keeps_the_inner_edge_when_a_negative_margin_shortens_the_box() {
    for fits in [true, false] {
        let mut tree = SimpleTree::default();
        let count = if fits { 3 } else { 4 };
        let root = tree.insert(None, container(count, Some(15.), ColumnFill::Auto));
        if !fits {
            tree.insert(Some(root), contained(20.));
        }
        let mut capped = relative_block(None, if fits { 2. } else { 0. });
        capped.max_size[1] = LengthValue::Px(if fits { 48. } else { 80. });
        let outer = tree.insert(Some(root), capped);
        let parent = if fits {
            tree.insert(Some(outer), block(None))
        } else {
            outer
        };
        let mut padded = block(None);
        padded.padding[2] = LengthValue::Px(if fits { 8. } else { 1. });
        let inner = tree.insert(Some(parent), padded);
        let mut first = contained(if fits { 16. } else { 30. });
        first.margin[2] = LengthValue::Px(if fits { -10. } else { -5. });
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), first);
        let absolute = tree.insert(Some(inner), at_static_position(5., 0.));
        let mut next = contained(if fits { 15. } else { 10. });
        next.margin[0] = LengthValue::Px(-2.);
        let next = tree.insert(Some(root), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        let (x, h, tail, end, y, height) = if fits {
            (0, 14, 0, 2, 0, 15)
        } else {
            (w, 25, 1, 1, -1, 10)
        };
        assert_eq!(
            geometry(&job, id, inner),
            [(0, x, 0, w, h * 64), (1, x + w, 0, w, tail * 64)]
        );
        assert_eq!(
            geometry(&job, id, outer),
            [(0, x, 0, w, h * 64), (1, x + w, 0, w, end * 64)]
        );
        assert_eq!(
            geometry(&job, id, absolute),
            [(0, x + w, 0, 20 * 64, 5 * 64)]
        );
        assert_eq!(
            geometry(&job, id, next),
            [(0, x + w, y * 64, w, height * 64)]
        );
    }
}

#[test]
fn the_following_margin_survives_a_static_break_exactly_at_the_column_end() {
    for padding in [0, 2] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(15.), ColumnFill::Auto));
        tree.insert(Some(root), contained(20.));
        let mut capped = relative_block(None, padding as f32);
        capped.max_size[1] = LengthValue::Px(80.);
        let outer = tree.insert(Some(root), capped);
        let inner = tree.insert(Some(outer), block(None));
        let mut whole = contained(30.);
        whole.margin[2] = LengthValue::Px(-15.);
        whole.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), whole);
        let mut absolute = block(Some(5.));
        absolute.position = Position::Absolute;
        absolute.size[0] = LengthValue::Px(20.);
        let position = tree.insert(Some(inner), absolute);
        let mut sibling = contained(10.);
        sibling.margin[0] = LengthValue::Px(-2.);
        let sibling = tree.insert(Some(root), sibling);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        assert_eq!(
            geometry(&job, id, position),
            [(0, 2 * w, 0, 20 * 64, 5 * 64)]
        );
        assert_eq!(
            geometry(&job, id, sibling),
            [(0, 2 * w, (padding - 2) * 64, w, 10 * 64)]
        );
    }
}

#[test]
fn a_placed_block_leaves_inner_padding_with_the_static_position() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(20.));
    let mut capped = relative_block(None, 0.);
    capped.max_size[1] = LengthValue::Px(41.);
    let outer = tree.insert(Some(root), capped);
    let mut padded = block(None);
    padded.padding[2] = LengthValue::Px(1.);
    let inner = tree.insert(Some(outer), padded);
    tree.insert(Some(inner), block(Some(10.)));
    let mut whole = contained(30.);
    whole.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(inner), whole);
    let tail = tree.insert(Some(inner), at_static_position(5., 0.));
    let mut next = contained(5.);
    next.margin[0] = LengthValue::Px(-2.);
    let next = tree.insert(Some(root), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    let first = (0, 0, 20 * 64, w, 10 * 64 + 32);
    let second = (1, w, 0, w, 30 * 64);
    assert_eq!(
        geometry(&job, id, outer),
        [first, second, (2, 2 * w, 0, w, 0)]
    );
    assert_eq!(
        geometry(&job, id, inner),
        [first, second, (2, 2 * w, 0, w, 64)]
    );
    assert_eq!(geometry(&job, id, tail), [(0, 2 * w, 0, 20 * 64, 5 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, 2 * w, -2 * 64, w, 5 * 64)]);
}

#[test]
fn a_static_break_keeps_only_the_unspent_height_before_the_next_sibling() {
    let w = 200 * 64;
    for (limit, middle, end) in [(45., 30, 0), (30., 15, 0), (46., 30, 1), (49., 30, 4)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(12.));
        let mut capped = relative_block(None, 3.);
        capped.max_size[1] = LengthValue::Px(limit);
        let parent = tree.insert(Some(root), capped);
        let mut inner = block(None);
        inner.padding[2] = LengthValue::Px(1.);
        let inner = tree.insert(Some(parent), inner);
        tree.insert(Some(inner), block(Some(10.)));
        let mut whole = contained(30.);
        whole.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), whole);
        let tail = tree.insert(Some(inner), at_static_position(5., 0.));
        let sibling = tree.insert(Some(root), contained(5.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let first = (0, 0, 12 * 64, w, 18 * 64);
        assert_eq!(
            geometry(&job, id, sibling),
            [(0, 2 * w, end * 64, w, 5 * 64)]
        );
        assert_eq!(geometry(&job, id, tail), [(0, 2 * w, 0, 20 * 64, 5 * 64)]);
        assert_eq!(
            geometry(&job, id, inner),
            [first, (1, w, 0, w, 30 * 64), (2, 2 * w, 0, w, 64)]
        );
        assert_eq!(
            geometry(&job, id, parent),
            [first, (1, w, 0, w, middle * 64), (2, 2 * w, 0, w, end * 64)]
        );
    }
}

#[test]
fn a_sibling_follows_the_margin_after_a_deferred_inner_edge() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(15.), ColumnFill::Auto));
    let outer = tree.insert(Some(root), relative_block(None, 0.));
    let mut inner = block(None);
    inner.padding[2] = LengthValue::Px(10.);
    inner.margin[2] = LengthValue::Px(-3.);
    let inner = tree.insert(Some(outer), inner);
    tree.insert(Some(inner), block(Some(5.)));
    let mut whole = contained(20.);
    whole.margin[2] = LengthValue::Px(-5.);
    whole.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(inner), whole);
    let tail = tree.insert(Some(inner), at_static_position(5., 0.));
    let sibling = tree.insert(Some(root), contained(5.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(geometry(&job, id, sibling), [(0, 2 * w, 7 * 64, w, 5 * 64)]);
    assert_eq!(geometry(&job, id, tail), [(0, 2 * w, 0, 20 * 64, 5 * 64)]);
    for node in [outer, inner] {
        assert_eq!(
            geometry(&job, id, node),
            [
                (0, 0, 0, w, 15 * 64),
                (1, w, 0, w, 15 * 64),
                (2, 2 * w, 0, w, 10 * 64)
            ]
        );
    }
}

#[test]
fn an_oversized_child_leaves_both_end_edges_after_the_forced_break() {
    for limit in [LengthValue::Auto, LengthValue::Px(1000.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, Some(15.), ColumnFill::Auto));
        let parent = tree.insert(Some(root), relative_block(None, 3.));
        let mut inner = block(None);
        inner.max_size[1] = limit;
        inner.padding[2] = LengthValue::Px(10.);
        let inner = tree.insert(Some(parent), inner);
        let mut whole = contained(20.);
        whole.margin[2] = LengthValue::Px(-5.);
        whole.column_style_mut().breaks[1] = ColumnBreak::Force;
        let child = tree.insert(Some(inner), whole);
        let tail = tree.insert(Some(inner), at_static_position(5., 0.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 300 * 64;
        let first = (0, 0, 0, w, 15 * 64);
        assert_eq!(geometry(&job, id, parent), [first, (1, w, 0, w, 13 * 64)]);
        assert_eq!(geometry(&job, id, inner), [first, (1, w, 0, w, 10 * 64)]);
        assert_eq!(geometry(&job, id, child), [(0, 0, 0, w, 20 * 64)]);
        assert_eq!(geometry(&job, id, tail), [(0, w, 0, 20 * 64, 5 * 64)]);
    }
}

#[test]
fn a_negative_margin_cannot_hide_a_split_inside_a_decorated_or_nested_block() {
    for wrapped in [false, true] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(15.), ColumnFill::Auto));
        let [_, _, _, first, _] = lifted_child(&mut tree, root, 10., 2.);
        let mut style = tree.style(first).clone();
        if wrapped {
            style.size[1] = LengthValue::Auto;
            tree.insert(Some(first), block(Some(16.)));
        } else {
            style.size[1] = LengthValue::Px(15.);
            style.padding[0] = LengthValue::Px(1.);
        }
        tree.set_style(first, style);
        tree.insert(Some(root), contained(5.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        assert_eq!(
            run(&mut job, root).0,
            Err(LayoutRefusal::UnsupportedFragmentation(
                "in-flow overflow across an uncut column end"
            ))
        );
    }
}

#[test]
fn a_negative_margin_cannot_keep_an_oversized_second_child_in_the_column() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, Some(15.), ColumnFill::Auto));
    let [_, _, inner, first, lifted] = lifted_child(&mut tree, root, 10., 2.);
    tree.set_style(first, block(Some(2.)));
    let mut whole = contained(16.);
    whole.margin[2] = LengthValue::Px(-6.);
    tree.set_style(lifted, whole);
    tree.insert(Some(inner), contained(2.));
    tree.insert(Some(root), contained(5.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "in-flow overflow across an uncut column end"
        ))
    );
}

fn lifted_child(tree: &mut SimpleTree, root: NodeKey, limit: f32, height: f32) -> [NodeKey; 5] {
    let outer = tree.insert(Some(root), block(None));
    let mut capped = relative_block(None, 0.);
    capped.max_size[1] = LengthValue::Px(limit);
    let parent = tree.insert(Some(outer), capped);
    let inner = tree.insert(Some(parent), block(None));
    let mut first = block(Some(16.));
    first.margin[2] = LengthValue::Px(-5.);
    let first = tree.insert(Some(inner), first);
    let lifted = tree.insert(Some(inner), contained(height));
    [outer, parent, inner, first, lifted]
}

fn following_a_nested_maximum(with_float: bool) -> Result<FragmentId, LayoutRefusal> {
    let mut tree = SimpleTree::default();
    let mut columns = container(4, Some(15.), ColumnFill::Auto);
    columns.position = Position::Relative;
    let root = tree.insert(None, columns);
    lifted_child(&mut tree, root, 10., 2.);
    if with_float {
        let mut float = block(Some(1.));
        float.float = FloatSide::Left;
        float.size[0] = LengthValue::Px(20.);
        tree.insert(Some(root), float);
        let mut sibling = contained(15.);
        sibling.margin[0] = LengthValue::Px(-2.);
        tree.insert(Some(root), sibling);
    } else {
        tree.insert(Some(root), block(Some(15.)));
    }
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    run(&mut job, root).0
}

#[test]
fn a_nested_maximum_cannot_move_a_float_out_of_the_preceding_column() {
    assert_eq!(
        following_a_nested_maximum(true),
        Err(LayoutRefusal::UnsupportedFragmentation(
            "overflow across a following column sibling"
        ))
    );
}

#[test]
fn a_nested_maximum_cannot_drop_the_first_piece_of_a_divisible_sibling() {
    assert_eq!(
        following_a_nested_maximum(false),
        Err(LayoutRefusal::UnsupportedFragmentation(
            "overflow across a following column sibling"
        ))
    );
}

#[test]
fn a_nested_limit_keeps_a_sibling_after_the_moved_child() {
    for limit in [16., 10.] {
        let mut tree = SimpleTree::default();
        let mut columns = container(3, None, ColumnFill::Balance);
        columns.position = Position::Relative;
        let root = tree.insert(None, columns);
        tree.insert(Some(root), contained(12.));
        let outer = tree.insert(Some(root), block(None));
        let mut capped = block(None);
        capped.max_size[1] = LengthValue::Px(limit);
        capped.padding[2] = LengthValue::Px(2.);
        let parent = tree.insert(Some(outer), capped);
        tree.insert(Some(parent), contained(16.));
        tree.insert(Some(parent), contained(12.));
        let mut absolute = block(Some(2.));
        absolute.position = Position::Absolute;
        absolute.size[0] = LengthValue::Px(10.);
        tree.insert(Some(outer), absolute);
        let next = tree.insert(Some(outer), contained(40.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        if limit == 16. {
            let w = 200 * 64;
            assert_eq!(
                geometry(&job, result.unwrap(), next),
                [(0, w, 0, w, 40 * 64)]
            );
        } else {
            assert_eq!(
                result,
                Err(LayoutRefusal::UnsupportedFragmentation(
                    "overflow across a following column sibling"
                ))
            );
        }
    }
}

#[test]
fn a_float_and_a_divisible_sibling_follow_the_remaining_border_edge() {
    for (nested, limit, padding, row, y) in [
        (true, 20., 4., 21, 9),
        (false, 24., 4., 25, 4),
        (false, 28., 1., 26, 4),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(5.));
        let (parent, first, whole, leaf) = if nested {
            let outer = tree.insert(Some(root), block(None));
            let inner = tree.insert(Some(outer), block(None));
            (inner, block(Some(13.)), 21., 15.)
        } else {
            (root, contained(21.), 6., 17.)
        };
        let mut capped = block(None);
        capped.max_size[1] = LengthValue::Px(limit);
        capped.padding[0] = LengthValue::Px(1.);
        capped.padding[2] = LengthValue::Px(padding);
        let capped = tree.insert(Some(parent), capped);
        tree.insert(Some(capped), first);
        tree.insert(Some(capped), contained(whole));
        let mut float = block(Some(3.));
        float.float = FloatSide::Left;
        float.size[0] = LengthValue::Px(10.);
        let float = tree.insert(Some(parent), float);
        let next = tree.insert(Some(parent), block(Some(leaf)));
        let last = tree.insert(Some(parent), contained(3.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        let x = if nested { w } else { 2 * w };
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 3 * w, row * 64)]);
        assert_eq!(geometry(&job, id, float), [(0, x, y * 64, 10 * 64, 3 * 64)]);
        if nested {
            assert_eq!(
                geometry(&job, id, next),
                [(0, w, 9 * 64, w, 12 * 64), (1, 2 * w, 0, w, 3 * 64)]
            );
        } else {
            assert_eq!(geometry(&job, id, next), [(0, 2 * w, 4 * 64, w, 17 * 64)]);
        }
        let end = if nested { 3 } else { 21 };
        assert_eq!(geometry(&job, id, last), [(0, 2 * w, end * 64, w, 3 * 64)]);
    }
}

#[test]
fn a_float_can_stay_in_the_column_where_a_continuing_block_spent_its_maximum() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(12.));
    let outer = tree.insert(Some(root), block(None));
    let inner = tree.insert(Some(outer), block(None));
    let mut capped = block(None);
    capped.max_size[1] = LengthValue::Px(18.);
    capped.padding[0] = LengthValue::Px(1.);
    let parent = tree.insert(Some(inner), capped);
    let mut first = block(Some(21.));
    first.margin[2] = LengthValue::Px(-4.);
    tree.insert(Some(parent), first);
    tree.insert(Some(parent), contained(21.));
    let mut float = block(Some(3.));
    float.float = FloatSide::Left;
    float.size[0] = LengthValue::Px(10.);
    tree.insert(Some(inner), float);
    let mut next = contained(17.);
    next.margin[0] = LengthValue::Px(2.);
    tree.insert(Some(inner), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "overflow across a following column sibling"
        ))
    );
}

#[test]
fn a_nested_limit_cannot_separate_a_float_and_an_adjoining_sibling() {
    for limit in [14., 12., 10.] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(5.));
        let outer = tree.insert(Some(root), block(None));
        let inner = tree.insert(Some(outer), block(None));
        let mut capped = block(None);
        capped.max_size[1] = LengthValue::Px(limit);
        let parent = tree.insert(Some(inner), capped);
        let mut first = contained(10.);
        first.margin[2] = LengthValue::Px(2.);
        tree.insert(Some(parent), first);
        tree.insert(Some(parent), contained(2.));
        let mut float = block(Some(3.));
        float.float = FloatSide::Left;
        float.size[0] = LengthValue::Px(10.);
        let float = tree.insert(Some(inner), float);
        let next = tree.insert(Some(inner), contained(2.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        if limit == 14. {
            let id = result.unwrap();
            let w = 200 * 64;
            assert_eq!(
                geometry(&job, id, float),
                [(0, 2 * w, 2 * 64, 10 * 64, 3 * 64)]
            );
            assert_eq!(geometry(&job, id, next), [(0, 2 * w, 2 * 64, w, 2 * 64)]);
        } else {
            assert_eq!(
                result,
                Err(LayoutRefusal::UnsupportedFragmentation(
                    "overflow across a following column sibling"
                ))
            );
        }
    }
}

#[test]
fn an_empty_continuation_cannot_lift_its_following_sibling() {
    for (limit, gap, y) in [(10., 0., 0), (15., 0., 0), (15., 2., 0), (16., 2., 2)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(15.), ColumnFill::Auto));
        let [outer, parent, inner, first, lifted] = lifted_child(&mut tree, root, limit, 2.);
        let mut sibling = contained(5.);
        sibling.margin[0] = LengthValue::Px(gap);
        let last = tree.insert(Some(root), sibling);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        if limit == 10. {
            assert_eq!(
                result,
                Err(LayoutRefusal::UnsupportedFragmentation(
                    "in-flow overflow across an uncut column end"
                ))
            );
            continue;
        }
        let id = result.unwrap();
        let w = 150 * 64;
        assert_eq!(
            geometry(&job, id, first),
            [(0, 0, 0, w, 15 * 64), (1, w, 0, w, 64)]
        );
        assert_eq!(geometry(&job, id, lifted), [(0, w, -4 * 64, w, 2 * 64)]);
        assert_eq!(geometry(&job, id, last), [(0, w, y * 64, w, 5 * 64)]);
        for node in [outer, parent, inner] {
            assert_eq!(
                geometry(&job, id, node),
                [(0, 0, 0, w, 15 * 64), (1, w, 0, w, 0)]
            );
        }
    }
}

#[test]
fn a_divisible_sibling_cannot_overflow_an_empty_continuation_uncut() {
    for limit in [15., 16.] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(15.), ColumnFill::Auto));
        lifted_child(&mut tree, root, limit, 2.);
        tree.insert(Some(root), block(Some(16.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        assert_eq!(
            run(&mut job, root).0,
            Err(LayoutRefusal::UnsupportedFragmentation(
                "overflow across a following column sibling"
            ))
        );
    }
}

#[test]
fn a_float_before_a_whole_sibling_moves_only_at_the_column_end() {
    let w = 300 * 64;
    for (height, x, y) in [(24., 0, 20 * 64), (20., w, 0)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, Some(height), ColumnFill::Auto));
        tree.insert(Some(root), contained(20.));
        let float = trailing_float(&mut tree, root);
        let last = tree.insert(Some(root), contained(7.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(geometry(&job, id, float), [(0, x, y, 22 * 64, 4 * 64)]);
        assert_eq!(geometry(&job, id, last), [(0, w, 0, w, 7 * 64)]);
    }
}

#[test]
fn a_float_at_the_column_end_starts_beside_a_divided_sibling() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, Some(20.), ColumnFill::Auto));
    tree.insert(Some(root), contained(20.));
    let float = trailing_float(&mut tree, root);
    let mut lifted = block(Some(17.));
    lifted.margin[0] = LengthValue::Px(-2.);
    let sibling = tree.insert(Some(root), lifted);
    let last = tree.insert(Some(root), contained(3.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    assert_eq!(geometry(&job, id, float), [(0, w, 0, 22 * 64, 4 * 64)]);
    assert_eq!(
        geometry(&job, id, sibling),
        [(0, 0, 18 * 64, w, 2 * 64), (1, w, 0, w, 15 * 64)]
    );
    assert_eq!(geometry(&job, id, last), [(0, w, 15 * 64, w, 3 * 64)]);
}

#[test]
fn a_float_at_the_column_end_can_start_with_a_balanced_leaf() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(5.));
    let mut padded = block(None);
    padded.padding[2] = LengthValue::Px(2.);
    let outer = tree.insert(Some(root), padded.clone());
    let inner = tree.insert(Some(outer), padded);
    let mut capped = block(None);
    capped.max_size[1] = LengthValue::Px(13.);
    capped.padding[2] = LengthValue::Px(4.);
    let parent = tree.insert(Some(inner), capped);
    let mut first = block(Some(5.));
    first.margin[2] = LengthValue::Px(-4.);
    tree.insert(Some(parent), first);
    tree.insert(Some(parent), contained(6.));
    let float = trailing_float(&mut tree, inner);
    let next = tree.insert(Some(inner), block(Some(5.)));
    tree.insert(Some(inner), contained(6.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 2 * w, 16 * 64)]);
    assert_eq!(geometry(&job, id, parent), [(0, 0, 5 * 64, w, 11 * 64)]);
    assert_eq!(geometry(&job, id, float), [(0, w, 0, 22 * 64, 4 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, w, 0, w, 5 * 64)]);
}

#[test]
fn a_float_and_the_next_block_follow_an_empty_continuation() {
    for (limit, gap, y, margin) in [
        (13., 0., 0, 3),
        (15., 0., 0, 0),
        (15., 2., 0, 2),
        (16., 2., 2, 0),
        (16., 2., 2, -2),
    ] {
        let mut tree = SimpleTree::default();
        let mut columns = container(4, Some(15.), ColumnFill::Auto);
        columns.position = Position::Relative;
        let root = tree.insert(None, columns);
        lifted_child(&mut tree, root, limit, 2.);
        let mut float = block(Some(1.));
        float.float = FloatSide::Left;
        float.margin[0] = LengthValue::Px(margin as f32);
        float.size[0] = LengthValue::Px(20.);
        let float = tree.insert(Some(root), float);
        let mut sibling = contained(5.);
        sibling.margin[0] = LengthValue::Px(gap);
        let sibling = tree.insert(Some(root), sibling);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        assert_eq!(
            geometry(&job, id, float),
            [(0, w, margin * 64, 20 * 64, 64)]
        );
        assert_eq!(geometry(&job, id, sibling), [(0, w, y * 64, w, 5 * 64)]);
    }
}

#[test]
fn a_later_float_follows_the_start_margin_kept_by_its_preceding_block() {
    for (limit, y, gap) in [(15., 0, 0), (15., 0, -10), (15., 0, 3), (16., 6, 0)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(15.), ColumnFill::Auto));
        lifted_child(&mut tree, root, limit, 2.);
        let mut next = contained(2.);
        next.margin[0] = LengthValue::Px(6.);
        let next = tree.insert(Some(root), next);
        let mut float = block(Some(3.));
        float.float = FloatSide::Left;
        float.size[0] = LengthValue::Px(10.);
        float.margin[0] = LengthValue::Px(gap as f32);
        let float = tree.insert(Some(root), float);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        assert_eq!(geometry(&job, id, next), [(0, w, y * 64, w, 2 * 64)]);
        assert_eq!(
            geometry(&job, id, float),
            [(0, w, (y + 2 + gap) * 64, 10 * 64, 3 * 64)]
        );
    }
}

#[test]
fn a_float_can_need_a_separate_break_after_a_shifted_block_that_still_fits() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, Some(15.), ColumnFill::Auto));
    lifted_child(&mut tree, root, 16., 2.);
    let mut next = contained(8.);
    next.margin[0] = LengthValue::Px(6.);
    tree.insert(Some(root), next);
    let mut float = block(Some(3.));
    float.float = FloatSide::Left;
    float.size[0] = LengthValue::Px(10.);
    float.margin[0] = LengthValue::Px(3.);
    tree.insert(Some(root), float);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "overflow across a following column sibling"
        ))
    );
}

#[test]
fn a_direct_static_position_follows_the_last_piece_with_height_left() {
    for (limit, height, x, y) in [(10., 15., 0, 10), (15., 5., 0, 15), (16., 5., 150, 0)] {
        let mut tree = SimpleTree::default();
        let mut columns = container(4, Some(15.), ColumnFill::Auto);
        columns.position = Position::Relative;
        let root = tree.insert(None, columns);
        lifted_child(&mut tree, root, limit, 2.);
        let mut absolute = at_static_position(2., 0.);
        absolute.inset[3] = LengthValue::Auto;
        let child = tree.insert(Some(root), absolute);
        tree.insert(Some(root), contained(height));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            geometry(&job, id, child),
            [(0, x * 64, y * 64, 20 * 64, 2 * 64)]
        );
    }
}

#[test]
fn a_direct_static_position_keeps_the_margin_before_a_lifted_sibling() {
    for margin in [-4, 4] {
        let mut tree = SimpleTree::default();
        let mut columns = container(4, Some(15.), ColumnFill::Auto);
        columns.position = Position::Relative;
        let root = tree.insert(None, columns);
        let mut first = contained(13.);
        first.margin[2] = LengthValue::Px(margin as f32);
        tree.insert(Some(root), first);
        let mut absolute = at_static_position(2., 0.);
        absolute.inset[3] = LengthValue::Auto;
        let child = tree.insert(Some(root), absolute);
        let mut last = contained(15.);
        last.margin[0] = LengthValue::Px(-4.);
        let last = tree.insert(Some(root), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        assert_eq!(
            geometry(&job, id, child),
            [(0, 0, (13 + margin) * 64, 20 * 64, 2 * 64)]
        );
        assert_eq!(geometry(&job, id, last), [(0, w, 0, w, 15 * 64)]);
    }
}

#[test]
fn a_negative_margin_before_a_moved_child_can_shorten_the_piece_under_a_limit() {
    for (margin, height, padding) in [(-4., 16., 2.), (-4., 9., 0.), (0., 9., 2.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(15.), ColumnFill::Auto));
        tree.insert(Some(root), contained(4.));
        let mut padded = block(None);
        padded.max_size[1] = LengthValue::Px(28.);
        padded.padding[2] = LengthValue::Px(padding);
        let parent = tree.insert(Some(root), padded);
        let mut first = contained(13.);
        first.margin[2] = LengthValue::Px(margin);
        tree.insert(Some(parent), first);
        let whole = tree.insert(Some(parent), contained(height));
        let mut next = contained(8.);
        next.margin[0] = LengthValue::Px(3.);
        let next = tree.insert(Some(root), next);
        tree.insert(Some(root), contained(8.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        if margin < 0. && padding > 0. {
            assert_eq!(
                result,
                Err(LayoutRefusal::UnsupportedFragmentation(
                    "a negative margin before a moved child in a padded column block"
                ))
            );
        } else {
            let id = result.unwrap();
            let w = 150 * 64;
            let end = (9 + padding as i32) * 64;
            assert_eq!(
                geometry(&job, id, parent),
                [(0, w, 0, w, 15 * 64), (1, 2 * w, 0, w, end)]
            );
            assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 0, w, 9 * 64)]);
            assert_eq!(geometry(&job, id, next), [(0, 3 * w, 0, w, 8 * 64)]);
        }
    }
}

#[test]
fn a_piece_with_only_end_padding_can_require_a_taller_final_column() {
    for maximum in [
        LengthValue::Auto,
        LengthValue::Px(10.),
        LengthValue::Px(15.),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(5.));
        let mut padded = block(None);
        padded.max_size[1] = maximum;
        padded.padding[2] = LengthValue::Px(2.);
        let parent = tree.insert(Some(root), padded);
        let mut first = block(Some(13.));
        first.margin[2] = LengthValue::Px(-8.);
        let first = tree.insert(Some(parent), first);
        let lifted = tree.insert(Some(parent), contained(2.));
        let next = tree.insert(Some(root), block(Some(15.)));
        let last = tree.insert(Some(root), contained(3.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 300 * 64;
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 2 * w, 18 * 64)]);
        assert_eq!(geometry(&job, id, parent), [(0, 0, 5 * 64, w, 9 * 64)]);
        assert_eq!(geometry(&job, id, first), [(0, 0, 5 * 64, w, 13 * 64)]);
        assert_eq!(geometry(&job, id, lifted), [(0, 0, 10 * 64, w, 2 * 64)]);
        assert_eq!(
            geometry(&job, id, next),
            [(0, 0, 14 * 64, w, 4 * 64), (1, w, 0, w, 11 * 64)]
        );
        assert_eq!(geometry(&job, id, last), [(0, w, 11 * 64, w, 3 * 64)]);
    }
}

#[test]
fn a_lifted_whole_child_can_leave_room_for_the_end_padding_under_a_limit() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, None, ColumnFill::Balance));
    let mut padded = block(None);
    padded.max_size[1] = LengthValue::Px(15.);
    padded.padding[2] = LengthValue::Px(2.);
    let parent = tree.insert(Some(root), padded);
    let mut first = contained(16.);
    first.margin[2] = LengthValue::Px(-8.);
    tree.insert(Some(parent), first);
    let lifted = tree.insert(Some(parent), contained(2.));
    let next = tree.insert(Some(root), contained(15.));
    tree.insert(Some(root), contained(3.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 2 * w, 18 * 64)]);
    assert_eq!(geometry(&job, id, parent), [(0, 0, 0, w, 12 * 64)]);
    assert_eq!(geometry(&job, id, lifted), [(0, 0, 8 * 64, w, 2 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, w, 0, w, 15 * 64)]);
}

#[test]
fn a_sibling_follows_the_padding_left_between_two_column_breaks() {
    for (height, lifted, margin, next, row) in [(13, 1, 1, 11, 17), (23, 3, -2, 20, 26)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(9.));
        let mut padded = block(None);
        padded.padding[2] = LengthValue::Px(4.);
        let parent = tree.insert(Some(root), padded);
        let mut first = block(Some(height as f32));
        first.margin[2] = LengthValue::Px(-10.);
        tree.insert(Some(parent), first);
        tree.insert(Some(parent), contained(lifted as f32));
        let mut sibling = contained(next as f32);
        sibling.margin[0] = LengthValue::Px(margin as f32);
        let sibling = tree.insert(Some(root), sibling);
        let last = tree.insert(Some(root), contained(6.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 3 * w, row * 64)]);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 9 * 64, w, (row - 9) * 64), (1, w, 0, w, 4 * 64)]
        );
        assert_eq!(
            geometry(&job, id, sibling),
            [(0, w, (4 + margin) * 64, w, next * 64)]
        );
        assert_eq!(geometry(&job, id, last), [(0, 2 * w, 0, w, 6 * 64)]);
    }
}

#[test]
fn a_partial_end_edge_cannot_shift_a_sibling_across_an_earlier_break() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(5.));
    let mut padded = block(None);
    padded.max_size[1] = LengthValue::Px(9.);
    padded.padding[2] = LengthValue::Px(2.);
    let parent = tree.insert(Some(root), padded);
    let mut first = block(Some(11.));
    first.margin[2] = LengthValue::Px(-4.);
    tree.insert(Some(parent), first);
    tree.insert(Some(parent), contained(1.));
    tree.insert(Some(root), contained(14.));
    tree.insert(Some(root), contained(4.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "overflow across a following column sibling"
        ))
    );
}

#[test]
fn a_piece_with_only_end_padding_cannot_grow_the_row_past_an_available_break() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(12.));
    let mut padded = block(None);
    padded.padding[2] = LengthValue::Px(2.);
    let parent = tree.insert(Some(root), padded);
    let mut first = block(Some(13.));
    first.margin[2] = LengthValue::Px(-13.);
    tree.insert(Some(parent), first);
    tree.insert(Some(parent), contained(3.));
    tree.insert(Some(root), block(Some(11.)));
    tree.insert(Some(root), contained(2.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "overflow across a following column sibling"
        ))
    );
}

#[test]
fn balancing_grows_past_a_sibling_shifted_by_an_empty_continuation() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, None, ColumnFill::Balance));
    let [outer, _, _, first, _] = lifted_child(&mut tree, root, 15., 2.);
    let middle = tree.insert(Some(root), contained(14.));
    let last = tree.insert(Some(root), contained(2.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 2 * w, 16 * 64)]);
    assert_eq!(geometry(&job, id, outer), [(0, 0, 0, w, 13 * 64)]);
    assert_eq!(geometry(&job, id, first), [(0, 0, 0, w, 16 * 64)]);
    assert_eq!(geometry(&job, id, middle), [(0, w, 0, w, 14 * 64)]);
    assert_eq!(geometry(&job, id, last), [(0, w, 14 * 64, w, 2 * 64)]);
}

#[test]
fn a_lifted_divisible_sibling_needs_its_own_column_break() {
    for margin in [-2, 0] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, None, ColumnFill::Balance));
        lifted_child(&mut tree, root, 15., 2.);
        let mut middle = block(Some(15.));
        middle.margin[0] = LengthValue::Px(margin as f32);
        let middle = tree.insert(Some(root), middle);
        let last = tree.insert(Some(root), contained(2.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        if margin < 0 {
            assert_eq!(
                result,
                Err(LayoutRefusal::UnsupportedFragmentation(
                    "overflow across a following column sibling"
                ))
            );
        } else {
            let id = result.unwrap();
            let w = 300 * 64;
            assert_eq!(geometry(&job, id, root), [(0, 0, 0, 2 * w, 16 * 64)]);
            assert_eq!(
                geometry(&job, id, middle),
                [(0, 0, 13 * 64, w, 3 * 64), (1, w, 0, w, 12 * 64)]
            );
            assert_eq!(geometry(&job, id, last), [(0, w, 12 * 64, w, 2 * 64)]);
        }
    }
}

#[test]
fn a_divisible_sibling_can_start_before_the_overflow_of_a_capped_block_ends() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, None, ColumnFill::Balance));
    let mut parent = block(None);
    parent.max_size[1] = LengthValue::Px(10.);
    let parent = tree.insert(Some(root), parent);
    let mut first = block(Some(16.));
    first.margin[2] = LengthValue::Px(-4.);
    tree.insert(Some(parent), first);
    tree.insert(Some(parent), contained(2.));
    tree.insert(Some(root), block(Some(15.)));
    tree.insert(Some(root), contained(3.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "overflow across a following column sibling"
        ))
    );
}

#[test]
fn shifting_an_empty_piece_cannot_change_the_column_of_a_sibling() {
    for (limit, gap, height, lifted, extra) in [
        (10., 0., 5., 2., true),
        (15., 0., 14., 2., true),
        (15., 2., 14., 5., false),
        (16., 2., 14., 2., false),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(15.), ColumnFill::Auto));
        lifted_child(&mut tree, root, limit, lifted);
        let mut sibling = contained(height);
        sibling.margin[0] = LengthValue::Px(gap);
        tree.insert(Some(root), sibling);
        if extra {
            tree.insert(Some(root), contained(3.));
        }
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        assert_eq!(
            run(&mut job, root).0,
            Err(LayoutRefusal::UnsupportedFragmentation(
                "overflow across a following column sibling"
            ))
        );
    }
}

#[test]
fn a_discarded_margin_can_move_a_later_sibling_across_a_soft_break() {
    for height in [2, 8, 12] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(15.), ColumnFill::Auto));
        lifted_child(&mut tree, root, 15., 2.);
        let mut sibling = contained(5.);
        sibling.margin[0] = LengthValue::Px(6.);
        let sibling = tree.insert(Some(root), sibling);
        let last = tree.insert(Some(root), contained(height as f32));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        if height == 8 {
            assert_eq!(
                result,
                Err(LayoutRefusal::UnsupportedFragmentation(
                    "overflow across a following column sibling"
                ))
            );
        } else {
            let id = result.unwrap();
            let w = 150 * 64;
            assert_eq!(geometry(&job, id, sibling), [(0, w, 0, w, 5 * 64)]);
            let (x, y) = if height == 2 { (w, 5 * 64) } else { (2 * w, 0) };
            assert_eq!(geometry(&job, id, last), [(0, x, y, w, height * 64)]);
        }
    }
}

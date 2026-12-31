use super::*;

fn from_bottom(height: f32, inset: f32) -> BoxStyle {
    let mut style = block(Some(height));
    style.position = Position::Absolute;
    style.size[0] = LengthValue::Px(20.);
    style.inset[2] = LengthValue::Px(inset);
    style
}

fn inset_parent(tree: &mut SimpleTree, root: NodeKey, height: f32) -> NodeKey {
    let mut relative = block(None);
    relative.position = Position::Relative;
    let parent = tree.insert(Some(root), relative);
    tree.insert(Some(parent), contained(height));
    parent
}

fn first_block() -> BoxStyle {
    let mut style = contained(10.);
    style.column_style_mut().breaks[1] = ColumnBreak::Force;
    style
}

fn nested_break(
    columns: BoxStyle,
    relative: BoxStyle,
    inset: BoxStyle,
    height: f32,
) -> (
    LiveJob<SimpleTree, LayoutReleases>,
    FragmentId,
    [NodeKey; 4],
) {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, columns);
    let parent = tree.insert(Some(root), relative);
    let inner = tree.insert(Some(parent), block(None));
    tree.insert(Some(inner), first_block());
    let child = tree.insert(Some(inner), inset);
    let sibling = tree.insert(Some(parent), block(Some(height)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    (job, id, [parent, inner, child, sibling])
}

fn spanner() -> BoxStyle {
    let mut style = block(Some(5.));
    style.column_style_mut().spans_all = true;
    style
}

#[test]
fn a_positioned_sibling_keeps_the_nested_break_in_its_row() {
    for (height, row_start) in [(45., 0), (50., 5)] {
        for (earlier, float) in [(false, true), (true, true), (false, false), (true, false)] {
            let mut tree = SimpleTree::default();
            let mut columns = container(2, Some(height), ColumnFill::Auto);
            columns.size[0] = LengthValue::Px(200.);
            let root = tree.insert(None, columns);
            if row_start > 0 {
                tree.insert(Some(root), spanner());
            }
            let parent = tree.insert(Some(root), relative_block(None, 0.));
            let mut inset = from_top(40., 0., 0.);
            inset.size[0] = LengthValue::Px(10.);
            let child = earlier.then(|| tree.insert(Some(parent), inset.clone()));
            let mut wrapper = block(None);
            wrapper.padding[2] = LengthValue::Px(20.);
            let inner = tree.insert(Some(parent), wrapper);
            let mut first = contained(30.);
            first.column_style_mut().breaks[1] = ColumnBreak::Force;
            tree.insert(Some(inner), first);
            let tail = float.then(|| {
                let mut style = block(Some(5.));
                style.float = FloatSide::Left;
                style.size[0] = LengthValue::Px(10.);
                tree.insert(Some(inner), style)
            });
            let child = child.unwrap_or_else(|| tree.insert(Some(parent), inset));

            let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
            let id = run(&mut job, root).0.unwrap();
            let w = 100 * 64;
            let y = row_start * 64;
            for node in [parent, inner] {
                assert_eq!(
                    geometry(&job, id, node),
                    [(0, 0, y, w, 30 * 64), (1, w, y, w, 20 * 64)]
                );
            }
            if let Some(tail) = tail {
                assert_eq!(geometry(&job, id, tail), [(0, w, y, 10 * 64, 5 * 64)]);
            }
            if earlier {
                assert_eq!(geometry(&job, id, child), [(0, 0, y, 10 * 64, 40 * 64)]);
            } else {
                assert_eq!(
                    geometry(&job, id, child),
                    [
                        (0, 0, y + 15 * 64, 10 * 64, 30 * 64),
                        (1, w, y, 10 * 64, 10 * 64)
                    ]
                );
            }
        }
    }
}

#[test]
fn moving_an_intact_wrapper_takes_precedence_over_splitting_its_padding() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, Some(45.), ColumnFill::Auto));
    tree.insert(Some(root), block(Some(4.)));
    let parent = tree.insert(Some(root), relative_block(None, 0.));
    let child = tree.insert(Some(parent), from_top(4., 0., 0.));
    let mut wrapper = block(None);
    wrapper.padding[2] = LengthValue::Px(16.);
    let inner = tree.insert(Some(parent), wrapper);
    let mut first = contained(16.);
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(inner), first);
    let span = tree.insert(Some(root), spanner());

    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    assert_eq!(geometry(&job, id, span), [(0, 0, 32 * 64, 2 * w, 5 * 64)]);
    assert_eq!(geometry(&job, id, inner), [(0, w, 0, w, 32 * 64)]);
    assert_eq!(geometry(&job, id, child), [(0, w, 0, 20 * 64, 4 * 64)]);
}

#[test]
fn a_break_between_children_keeps_the_last_child_with_the_padding() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, Some(45.), ColumnFill::Auto));
    let mut wrapper = block(None);
    wrapper.padding[2] = LengthValue::Px(20.);
    let inner = tree.insert(Some(root), wrapper);
    tree.insert(Some(inner), block(Some(10.)));
    let mut last = contained(20.);
    last.column_style_mut().breaks[1] = ColumnBreak::Force;
    let last = tree.insert(Some(inner), last);

    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    assert_eq!(
        geometry(&job, id, inner),
        [(0, 0, 0, w, 45 * 64), (1, w, 0, w, 40 * 64)]
    );
    assert_eq!(geometry(&job, id, last), [(0, w, 0, w, 20 * 64)]);
}

#[test]
fn oversized_padding_consumes_the_nested_break_once() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, Some(30.), ColumnFill::Auto));
    let parent = tree.insert(Some(root), relative_block(None, 0.));
    let mut wrapper = block(None);
    wrapper.padding[2] = LengthValue::Px(40.);
    let inner = tree.insert(Some(parent), wrapper);
    let mut first = contained(30.);
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(inner), first);
    tree.insert(Some(parent), from_top(10., 0., 0.));
    let next = tree.insert(Some(root), contained(3.));

    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    for node in [inner, parent] {
        assert_eq!(
            geometry(&job, id, node),
            [(0, 0, 0, w, 30 * 64), (1, w, 0, w, 40 * 64)]
        );
    }
    assert_eq!(geometry(&job, id, next), [(0, 2 * w, 0, w, 3 * 64)]);
}

#[test]
fn positioned_overflow_can_move_a_whole_block_back_to_the_first_column() {
    for before_spanner in [false, true] {
        for inset in [at_static_position(4., 0.), from_top(4., 16., 0.)] {
            let mut tree = SimpleTree::default();
            let columns = if before_spanner {
                container(2, Some(45.), ColumnFill::Auto)
            } else {
                container(2, None, ColumnFill::Balance)
            };
            let root = tree.insert(None, columns);
            tree.insert(Some(root), block(Some(4.)));
            let parent = inset_parent(&mut tree, root, 16.);
            let child = tree.insert(Some(parent), inset);
            let span = before_spanner.then(|| tree.insert(Some(root), spanner()));

            let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
            let id = run(&mut job, root).0.unwrap();
            if let Some(span) = span {
                assert_eq!(
                    geometry(&job, id, span),
                    [(0, 0, 20 * 64, 600 * 64, 5 * 64)]
                );
            } else {
                assert_eq!(job.arena().get(id).size.height.raw(), 20 * 64);
            }
            assert_eq!(
                geometry(&job, id, parent),
                [(0, 0, 4 * 64, 300 * 64, 16 * 64)]
            );
            assert_eq!(
                geometry(&job, id, child),
                [(0, 300 * 64, 0, 20 * 64, 4 * 64)]
            );
        }
    }
}

#[test]
fn positioned_overflow_uses_the_column_on_its_side_of_a_forced_break() {
    for (before, height, row) in [(true, 1, 33), (false, 30, 30)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(5, None, ColumnFill::Balance));
        for _ in 0..3 {
            tree.insert(Some(root), contained(20.));
        }
        let parent = tree.insert(Some(root), relative_block(None, 0.));
        let earlier = before.then(|| tree.insert(Some(parent), from_top(44., 20., 0.)));
        let mut last = contained(20.);
        last.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), last);
        let later = tree.insert(Some(parent), at_static_position(height as f32, 0.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 120 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), row * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 3 * w, 0, w, 20 * 64), (1, 4 * w, 0, w, 0)]
        );
        if let Some(earlier) = earlier {
            assert_eq!(
                geometry(&job, id, earlier),
                [
                    (0, 3 * w, 20 * 64, 20 * 64, 13 * 64),
                    (1, 4 * w, 0, 20 * 64, 31 * 64)
                ]
            );
        }
        assert_eq!(
            geometry(&job, id, later),
            [(0, 4 * w, 0, 20 * 64, height * 64)]
        );
    }
}

#[test]
fn a_resumed_child_can_overflow_its_parent_before_a_static_position() {
    for padding in [0, 2, 6] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, None, ColumnFill::Balance));
        for _ in 0..3 {
            tree.insert(Some(root), contained(10.));
        }
        let parent = tree.insert(Some(root), relative_block(Some(20.), padding as f32));
        let inner = tree.insert(Some(parent), block(None));
        tree.insert(Some(inner), block(Some(10.)));
        let mut last = contained(15.);
        last.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), last);
        let child = tree.insert(Some(inner), at_static_position(10., 0.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), 20 * 64);
        for (node, height) in [(parent, 10 + padding), (inner, 15)] {
            assert_eq!(
                geometry(&job, id, node),
                [
                    (0, w, 10 * 64, w, 10 * 64),
                    (1, 2 * w, 0, w, height * 64),
                    (2, 3 * w, 0, w, 0)
                ]
            );
        }
        assert_eq!(geometry(&job, id, child), [(0, 3 * w, 0, 20 * 64, 10 * 64)]);
    }
}

#[test]
fn a_break_before_the_last_child_leaves_only_the_unused_parent_height() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(15.), ColumnFill::Auto));
    let parent = tree.insert(Some(root), relative_block(Some(16.), 0.));
    tree.insert(Some(parent), contained(8.));
    let inner = tree.insert(Some(parent), block(None));
    let mut last = contained(12.);
    last.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(inner), last);
    let child = tree.insert(Some(inner), from_top(10., 0., 0.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 0, w, 15 * 64), (1, w, 0, w, 64), (2, 2 * w, 0, w, 0)]
    );
    assert_eq!(
        geometry(&job, id, inner),
        [(0, w, 0, w, 12 * 64), (1, 2 * w, 0, w, 0)]
    );
    assert_eq!(geometry(&job, id, child), [(0, 0, 0, 20 * 64, 10 * 64)]);
}

#[test]
fn a_resumed_block_can_break_before_its_last_whole_child() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(6, None, ColumnFill::Balance));
    for _ in 0..3 {
        tree.insert(Some(root), contained(10.));
    }
    let parent = tree.insert(Some(root), relative_block(Some(20.), 0.));
    let first = tree.insert(Some(parent), block(Some(10.)));
    let mut last = contained(15.);
    last.column_style_mut().breaks[1] = ColumnBreak::Force;
    let whole = tree.insert(Some(parent), last);
    let child = tree.insert(Some(parent), from_top(10., 20., 0.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 100 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 15 * 64);
    assert_eq!(
        geometry(&job, id, first),
        [(0, 2 * w, 10 * 64, w, 5 * 64), (1, 3 * w, 0, w, 5 * 64)]
    );
    assert_eq!(geometry(&job, id, whole), [(0, 4 * w, 0, w, 15 * 64)]);
    assert_eq!(geometry(&job, id, child), [(0, 4 * w, 0, 20 * 64, 10 * 64)]);
    assert_eq!(
        geometry(&job, id, parent),
        [
            (0, 2 * w, 10 * 64, w, 5 * 64),
            (1, 3 * w, 0, w, 15 * 64),
            (2, 4 * w, 0, w, 0),
            (3, 5 * w, 0, w, 0)
        ]
    );
}

fn forced_child(tree: &mut SimpleTree, parent: NodeKey, height: f32) -> NodeKey {
    let inner = tree.insert(Some(parent), block(None));
    let mut whole = contained(height);
    whole.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(inner), whole);
    inner
}

#[test]
fn the_last_nested_break_can_divide_the_free_space_in_a_definite_block() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    for _ in 0..3 {
        tree.insert(Some(root), contained(20.));
    }
    let parent = tree.insert(Some(root), relative_block(Some(20.), 0.));
    let inner = forced_child(&mut tree, parent, 15.);
    let child = tree.insert(Some(inner), at_static_position(10., 0.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 35 * 64);
    for (node, rest) in [(parent, 5), (inner, 0)] {
        assert_eq!(
            geometry(&job, id, node),
            [(0, 2 * w, 20 * 64, w, 15 * 64), (1, 3 * w, 0, w, rest * 64)]
        );
    }
    assert_eq!(geometry(&job, id, child), [(0, 3 * w, 0, 20 * 64, 10 * 64)]);
}

#[test]
fn the_last_nested_break_keeps_the_whole_child_at_the_column_end() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, Some(18.), ColumnFill::Auto));
    for _ in 0..3 {
        tree.insert(Some(root), contained(7.));
    }
    let parent = tree.insert(Some(root), relative_block(Some(15.), 0.));
    let inner = forced_child(&mut tree, parent, 18.);
    let child = tree.insert(Some(inner), from_top(45., 14., 0.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    for (node, height) in [(parent, 15), (inner, 18)] {
        assert_eq!(
            geometry(&job, id, node),
            [(0, 2 * w, 0, w, height * 64), (1, 3 * w, 0, w, 0)]
        );
    }
    assert_eq!(
        geometry(&job, id, child),
        [
            (0, 2 * w, 14 * 64, 20 * 64, 4 * 64),
            (1, 3 * w, 0, 20 * 64, 18 * 64),
            (2, 4 * w, 0, 20 * 64, 18 * 64),
            (3, 5 * w, 0, 20 * 64, 5 * 64)
        ]
    );
}

#[test]
fn the_last_nested_break_leaves_room_for_an_earlier_positioned_child() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(5, None, ColumnFill::Balance));
    for _ in 0..3 {
        tree.insert(Some(root), contained(7.));
    }
    let parent = tree.insert(Some(root), relative_block(Some(15.), 0.));
    let first = tree.insert(Some(parent), at_static_position(25., 0.));
    let inner = forced_child(&mut tree, parent, 12.);
    let last = tree.insert(Some(inner), at_static_position(1., 0.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 120 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 13 * 64);
    for (node, height, rest) in [(parent, 13, 2), (inner, 12, 0)] {
        assert_eq!(
            geometry(&job, id, node),
            [(0, 3 * w, 0, w, height * 64), (1, 4 * w, 0, w, rest * 64)]
        );
    }
    assert_eq!(
        geometry(&job, id, first),
        [
            (0, 3 * w, 0, 20 * 64, 13 * 64),
            (1, 4 * w, 0, 20 * 64, 12 * 64)
        ]
    );
    assert_eq!(geometry(&job, id, last), [(0, 4 * w, 0, 20 * 64, 64)]);
}

#[test]
fn a_break_between_siblings_does_not_advance_a_later_static_position() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    for _ in 0..3 {
        tree.insert(Some(root), contained(10.));
    }
    let parent = tree.insert(Some(root), relative_block(Some(20.), 0.));
    tree.insert(Some(parent), contained(5.));
    let mut last = contained(15.);
    last.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(parent), last);
    let child = tree.insert(Some(parent), at_static_position(50., 0.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    assert_eq!(job.arena().get(id).size.height.raw(), 30 * 64);
    let w = 150 * 64;
    assert_eq!(
        geometry(&job, id, child),
        [
            (0, 2 * w, 0, 20 * 64, 30 * 64),
            (1, 3 * w, 0, 20 * 64, 20 * 64)
        ]
    );
}

#[test]
fn a_static_position_counts_from_the_break_before_free_space() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(6, None, ColumnFill::Balance));
    for _ in 0..3 {
        tree.insert(Some(root), contained(12.));
    }
    let parent = tree.insert(Some(root), relative_block(Some(20.), 0.));
    let mut last = contained(12.);
    last.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(parent), last);
    let child = tree.insert(Some(parent), at_static_position(44., 0.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    assert_eq!(job.arena().get(id).size.height.raw(), 24 * 64);
    let w = 100 * 64;
    assert_eq!(
        geometry(&job, id, child),
        [
            (0, 2 * w, 0, 20 * 64, 24 * 64),
            (1, 3 * w, 0, 20 * 64, 20 * 64)
        ]
    );
}

#[test]
fn a_definite_block_can_move_back_before_a_spanner_to_fit_its_overflow() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(45.), ColumnFill::Auto));
    tree.insert(Some(root), block(Some(18.)));
    let parent = tree.insert(Some(root), relative_block(Some(16.), 0.));
    tree.insert(Some(parent), contained(16.));
    let child = tree.insert(Some(parent), from_top(35., 48., 0.));
    let span = tree.insert(Some(root), spanner());
    tree.insert(Some(root), contained(4.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(
        geometry(&job, id, span),
        [(0, 0, 34 * 64, 600 * 64, 5 * 64)]
    );
    assert_eq!(geometry(&job, id, parent), [(0, 0, 18 * 64, w, 16 * 64)]);
    assert_eq!(
        geometry(&job, id, child),
        [
            (0, w, 32 * 64, 20 * 64, 2 * 64),
            (1, 2 * w, 0, 20 * 64, 33 * 64)
        ]
    );
}

#[test]
fn a_definite_block_can_divide_in_the_space_after_its_whole_child() {
    for (count, lead, height, top, extent) in [(2, 18, 16., 8., 17.), (4, 8, 12., 0., 35.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        tree.insert(Some(root), block(Some(lead as f32)));
        let parent = tree.insert(Some(root), relative_block(Some(height), 0.));
        tree.insert(Some(parent), contained(4.));
        let child = tree.insert(Some(parent), from_top(extent, top, 0.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        assert_eq!(job.arena().get(id).size.height.raw(), (lead + 4) * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, lead * 64, w, 4 * 64),
                (1, w, 0, w, (height as i32 - 4) * 64)
            ]
        );
        if count == 2 {
            assert_eq!(
                geometry(&job, id, child),
                [(0, w, 4 * 64, 20 * 64, 17 * 64)]
            );
        } else {
            assert_eq!(
                geometry(&job, id, child),
                [
                    (0, 0, 8 * 64, 20 * 64, 4 * 64),
                    (1, w, 0, 20 * 64, 12 * 64),
                    (2, 2 * w, 0, 20 * 64, 12 * 64),
                    (3, 3 * w, 0, 20 * 64, 7 * 64)
                ]
            );
        }
    }
}

#[test]
fn an_empty_position_at_the_row_end_can_use_the_last_in_flow_column() {
    for (lead, trailing, top, height, column, y) in [
        (4., false, 8., 8, 1, 4),
        (4., true, 8., 4, 2, 4),
        (18., false, 24., 18, 2, 6),
        (12., false, 48., 20, 3, 0),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        tree.insert(Some(root), block(Some(lead)));
        let parent = inset_parent(&mut tree, root, 4.);
        let empty = tree.insert(Some(parent), from_top(0., top, 0.));
        if trailing {
            tree.insert(Some(root), contained(2.));
        }
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(
            geometry(&job, id, empty),
            [(0, column * 200 * 64, y * 64, 20 * 64, 0)]
        );
    }
}

#[test]
fn an_empty_position_can_use_a_shortage_from_an_earlier_or_later_sibling() {
    for first in [true, false] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let parent = inset_parent(&mut tree, root, 4.);
        let mut children = [from_top(0., 12., 0.), from_top(6., 3., 0.)];
        if !first {
            children.reverse();
        }
        let nodes = children.map(|style| tree.insert(Some(parent), style));
        let empty = nodes[usize::from(!first)];
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.raw(), 5 * 64);
        assert_eq!(
            geometry(&job, id, empty),
            [(0, 400 * 64, 2 * 64, 20 * 64, 0)]
        );
    }
}

#[test]
fn a_positioned_child_can_use_all_balanced_tracks_before_a_spanner() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(45.), ColumnFill::Auto));
    tree.insert(Some(root), block(Some(4.)));
    let parent = inset_parent(&mut tree, root, 4.);
    let child = tree.insert(Some(parent), from_top(17., 0., 0.));
    let span = tree.insert(Some(root), spanner());
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    assert_eq!(geometry(&job, id, span), [(0, 0, 8 * 64, 600 * 64, 5 * 64)]);
    let w = 200 * 64;
    assert_eq!(
        geometry(&job, id, child),
        [
            (0, 0, 4 * 64, 20 * 64, 4 * 64),
            (1, w, 0, 20 * 64, 8 * 64),
            (2, 2 * w, 0, 20 * 64, 5 * 64)
        ]
    );
}

#[test]
fn a_forced_break_after_a_spanner_can_leave_only_a_static_position() {
    let layout = |style: BoxStyle, start: f32, float: bool| {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, Some(50.), ColumnFill::Auto));
        tree.insert(Some(root), spanner());
        let mut relative = relative_block(None, 0.);
        relative.margin[0] = LengthValue::Px(start);
        let parent = tree.insert(Some(root), relative);
        let inner = tree.insert(Some(parent), block(None));
        let mut first = contained(15.);
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        if float {
            first.margin[2] = LengthValue::Px(6.);
        }
        tree.insert(Some(inner), first);
        if float {
            let mut tail = block(Some(5.));
            tail.size[0] = LengthValue::Px(10.);
            tail.float = FloatSide::Left;
            tree.insert(Some(parent), tail);
        }
        let child = tree.insert(Some(parent), style);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        result.map(|id| (geometry(&job, id, parent), geometry(&job, id, child)))
    };
    let w = 300 * 64;
    let row = 5 * 64;
    let (pieces, child) = layout(at_static_position(5., 0.), 0., false).unwrap();
    assert_eq!(pieces, [(0, 0, row, w, 15 * 64), (1, w, row, w, 0)]);
    assert_eq!(child, [(0, w, row, 20 * 64, 5 * 64)]);
    let (explicit, child) = layout(from_top(40., 30., 0.), 0., false).unwrap();
    assert_eq!(explicit, pieces);
    assert_eq!(
        child,
        [
            (0, 0, 35 * 64, 20 * 64, 15 * 64),
            (1, w, row, 20 * 64, 25 * 64)
        ]
    );
    for result in [
        layout(from_bottom(25., 0.), 0., false),
        layout(from_top(40., 0., 0.), -3., false),
        layout(at_static_position(5., 0.), 0., true),
    ] {
        assert!(matches!(
            result,
            Err(LayoutRefusal::UnsupportedFragmentation(
                "positioned box outside its fragmented containing block"
            ))
        ));
    }
}

#[test]
fn a_nested_float_can_outlast_the_block_before_a_static_position() {
    let layout = |mut float: BoxStyle, inset, span: bool, lead: f32| {
        let mut tree = SimpleTree::default();
        let height = if span { 50. } else { 45. };
        let root = tree.insert(None, container(2, Some(height), ColumnFill::Auto));
        if span {
            tree.insert(Some(root), spanner());
        }
        let parent = tree.insert(Some(root), relative_block(None, 0.));
        if lead > 0. {
            tree.insert(Some(parent), block(Some(lead)));
        }
        let inner = tree.insert(Some(parent), block(None));
        float.float = FloatSide::Left;
        float.size[0] = LengthValue::Px(10.);
        let float = tree.insert(Some(inner), float);
        let mut first = contained(15.);
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), first);
        let child = tree.insert(Some(parent), inset);

        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        result.map(|id| (geometry(&job, id, float), geometry(&job, id, child)))
    };
    for (style, height) in [(block(Some(45.)), 45), (contained(50.), 50)] {
        let (float, child) = layout(style.clone(), at_static_position(5., 0.), true, 0.).unwrap();
        assert_eq!(float, [(0, 0, 5 * 64, 10 * 64, height * 64)]);
        assert_eq!(child, [(0, 300 * 64, 5 * 64, 20 * 64, 5 * 64)]);
        let (float, child) = layout(style, from_top(5., 0., 0.), true, 0.).unwrap();
        assert_eq!(float, [(0, 0, 5 * 64, 10 * 64, height * 64)]);
        assert_eq!(child, [(0, 0, 5 * 64, 20 * 64, 5 * 64)]);
    }
    let top = || from_top(5., 0., 0.);
    let (float, _) = layout(contained(50.), top(), false, 0.).unwrap();
    assert_eq!(float, [(0, 0, 0, 10 * 64, 50 * 64)]);
    let (float, _) = layout(block(Some(40.)), top(), true, 50.).unwrap();
    assert_eq!(float, [(0, 300 * 64, 10 * 64, 10 * 64, 40 * 64)]);
    for (inset, span, lead) in [
        (top(), true, 0.),
        (at_static_position(5., 0.), true, 0.),
        (top(), false, 0.),
        (at_static_position(5., 0.), false, 0.),
        (top(), true, 50.),
    ] {
        assert!(matches!(
            layout(block(Some(50.)), inset, span, lead),
            Err(LayoutRefusal::UnsupportedFragmentation(
                "nested overflow before a static position in another column"
            ))
        ));
    }
}

#[test]
fn a_zero_height_position_at_a_spanner_fits_the_previous_column() {
    for (preceding, consecutive, x, end) in [
        (false, false, 0, 1),
        (true, false, 300, 10),
        (true, true, 300, 10),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, Some(60.), ColumnFill::Auto));
        if preceding {
            tree.insert(Some(root), first_block());
            tree.insert(Some(root), contained(5.));
        }
        tree.insert(Some(root), spanner());
        if consecutive {
            tree.insert(Some(root), spanner());
        }
        let parent = tree.insert(Some(root), relative_block(None, 0.));
        let empty = tree.insert(Some(parent), at_static_position(0., 0.));
        let nonempty = tree.insert(Some(parent), from_top(1., 0., 0.));
        tree.insert(Some(parent), contained(100.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let y = if preceding { 10 } else { 0 } + if consecutive { 10 } else { 5 };
        assert_eq!(geometry(&job, id, nonempty), [(0, 0, y * 64, 20 * 64, 64)]);
        assert_eq!(
            geometry(&job, id, empty),
            [(0, x * 64, end * 64, 20 * 64, 0)]
        );
    }
}

#[test]
fn a_static_position_after_a_spanner_uses_only_its_own_row() {
    for following in [false, true] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, Some(45.), ColumnFill::Auto));
        tree.insert(Some(root), contained(10.));
        tree.insert(Some(root), contained(10.));
        tree.insert(Some(root), spanner());
        let parent = tree.insert(Some(root), relative_block(None, 0.));
        let inner = tree.insert(Some(parent), block(None));
        tree.insert(Some(inner), contained(16.));
        let mut inset = at_static_position(4., 0.);
        inset.size[0] = LengthValue::Px(10.);
        let child = tree.insert(Some(parent), inset);
        if following {
            tree.insert(Some(root), spanner());
            tree.insert(Some(root), contained(4.));
        }
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let (x, y) = if following { (300, 15) } else { (0, 31) };
        assert_eq!(
            geometry(&job, id, child),
            [(0, x * 64, y * 64, 10 * 64, 4 * 64)]
        );
    }
}

#[test]
fn a_nested_break_before_an_absolute_child_moves_the_next_sibling() {
    for bottom in [false, true] {
        let inset = if bottom {
            from_bottom(5., 0.)
        } else {
            from_top(5., 0., 0.)
        };
        let (job, id, [parent, inner, child, sibling]) = nested_break(
            container(3, Some(20.), ColumnFill::Auto),
            relative_block(Some(22.), 0.),
            inset,
            4.,
        );
        let w = 200 * 64;
        assert_eq!(geometry(&job, id, sibling), [(0, w, 0, w, 4 * 64)]);
        assert_eq!(
            geometry(&job, id, inner),
            [(0, 0, 0, w, 10 * 64), (1, w, 0, w, 0)]
        );
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 0, w, 20 * 64), (1, w, 0, w, 2 * 64)]
        );
        if bottom {
            assert_eq!(
                geometry(&job, id, child),
                [(0, 0, 17 * 64, 20 * 64, 3 * 64), (1, w, 0, 20 * 64, 2 * 64)]
            );
        } else {
            assert_eq!(geometry(&job, id, child), [(0, 0, 0, 20 * 64, 5 * 64)]);
        }
    }
}

#[test]
fn a_nested_break_shares_the_definite_height_before_counting_the_sibling() {
    for (height, first) in [(4, 37 * 64 / 2), (24, 24 * 64)] {
        let (job, id, [parent, _, child, sibling]) = nested_break(
            container(3, None, ColumnFill::Balance),
            relative_block(Some(37.), 0.),
            from_bottom(5., 0.),
            height as f32,
        );
        let w = 200 * 64;
        let rest = 37 * 64 - first;
        assert_eq!(job.arena().get(id).size.height.raw(), first);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 0, w, first), (1, w, 0, w, rest)]
        );
        assert_eq!(
            geometry(&job, id, child),
            [(0, w, rest - 5 * 64, 20 * 64, 5 * 64)]
        );
        assert_eq!(geometry(&job, id, sibling), [(0, w, 0, w, height * 64)]);
    }
}

#[test]
fn a_nested_break_leaves_room_for_the_sibling_and_the_end_padding() {
    for height in [4, 24] {
        let (job, id, [parent, _, child, sibling]) = nested_break(
            container(3, Some(20.), ColumnFill::Auto),
            relative_block(Some(37.), 6.),
            from_bottom(5., 0.),
            height as f32,
        );
        let w = 200 * 64;
        let (middle, end) = if height == 4 { (17, 6) } else { (20, 3) };
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, 0, w, 20 * 64),
                (1, w, 0, w, middle * 64),
                (2, 2 * w, 0, w, end * 64),
            ]
        );
        let next = geometry(&job, id, sibling);
        if height == 4 {
            assert_eq!(next, [(0, w, 0, w, 4 * 64)]);
        } else {
            assert_eq!(next, [(0, w, 0, w, 20 * 64), (1, 2 * w, 0, w, 4 * 64)]);
        }
        assert_eq!(
            geometry(&job, id, child),
            [
                (0, w, 18 * 64, 20 * 64, 2 * 64),
                (1, 2 * w, 0, 20 * 64, 3 * 64),
            ]
        );
    }
}

#[test]
fn a_break_after_the_end_padding_shifts_only_the_later_inset_origin() {
    for (height, before, shift) in [(10., 5., -6), (4., 5., 0), (0., 0., -6)] {
        for bottom in [false, true] {
            let mut tree = SimpleTree::default();
            let root = tree.insert(None, container(3, Some(10.), ColumnFill::Auto));
            let parent = tree.insert(Some(root), relative_block(Some(height), 6.));
            if before > 0. {
                tree.insert(Some(parent), block(Some(before)));
            }
            let inner = tree.insert(Some(parent), block(None));
            tree.insert(Some(inner), first_block());
            let inset = if bottom {
                from_bottom(5., 0.)
            } else {
                from_top(5., 0., 0.)
            };
            let child = tree.insert(Some(inner), inset);
            tree.insert(Some(parent), block(Some(4.)));
            let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
            let id = run(&mut job, root).0.unwrap();
            let y = if bottom { height as i32 + 6 - 5 } else { 0 };
            assert_eq!(
                geometry(&job, id, child),
                [(0, 0, (y + shift) * 64, 20 * 64, 5 * 64)]
            );
        }
    }
}

#[test]
fn a_nested_break_survives_an_earlier_cut_in_the_containing_block() {
    for height in [10, 12] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let parent = tree.insert(Some(root), relative_block(Some(height as f32), 0.));
        tree.insert(Some(parent), block(Some(5.)));
        let inner = tree.insert(Some(parent), block(None));
        let whole = tree.insert(Some(inner), first_block());
        tree.insert(Some(inner), from_top(5., 0., 0.));
        let sibling = tree.insert(Some(parent), block(Some(12.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 10 * 64)]);
        assert_eq!(geometry(&job, id, sibling), [(0, 2 * w, 0, w, 12 * 64)]);
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, 0, w, height * 64),
                (1, w, 0, w, 0),
                (2, 2 * w, 0, w, 0)
            ]
        );
    }
}

#[test]
fn a_nested_break_keeps_the_last_sibling_clear_of_the_end_padding() {
    let w = 120 * 64;
    for (height, padding, first, pieces) in [
        (22., 12., 12, &[12 * 64, 10 * 64, 12 * 64][..]),
        (15., 12., 15, &[15 * 64, 12 * 64]),
        (15., 11., 15, &[15 * 64, 11 * 64]),
    ] {
        let (job, id, [parent, _, _, sibling]) = nested_break(
            container(5, None, ColumnFill::Balance),
            relative_block(Some(height), padding),
            from_top(5., 0., 0.),
            4.,
        );
        assert_eq!(job.arena().get(id).size.height.raw(), first * 64);
        let heights: Vec<_> = geometry(&job, id, parent)
            .into_iter()
            .map(|r| r.4)
            .collect();
        assert_eq!(heights, pieces);
        assert_eq!(geometry(&job, id, sibling), [(0, w, 0, w, 4 * 64)]);
    }
}

#[test]
fn a_top_inset_counts_unused_space_before_deferred_padding() {
    for (height, padding) in [(Some(15.), 6.), (None, 12.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
        let parent = tree.insert(Some(root), relative_block(height, padding));
        tree.insert(Some(parent), first_block());
        let child = tree.insert(Some(parent), from_top(25., 14., 0.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        let pieces = geometry(&job, id, child);
        if height.is_some() {
            assert_eq!(
                pieces,
                [
                    (0, 0, 19 * 64, 20 * 64, 64),
                    (1, w, 0, 20 * 64, 20 * 64),
                    (2, 2 * w, 0, 20 * 64, 4 * 64),
                ]
            );
        } else {
            assert_eq!(
                pieces,
                [
                    (0, w, 4 * 64, 20 * 64, 16 * 64),
                    (1, 2 * w, 0, 20 * 64, 9 * 64),
                ]
            );
        }
    }
}

#[test]
fn positioned_siblings_share_the_origin_of_the_first_positioned_child() {
    for earlier in [true, false] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
        let parent = tree.insert(Some(root), relative_block(Some(15.), 12.));
        if earlier {
            tree.insert(Some(parent), from_top(4., 3., 0.));
        }
        let inner = tree.insert(Some(parent), block(None));
        tree.insert(Some(inner), first_block());
        let a = tree.insert(Some(inner), from_top(5., 0., 20.));
        let b = tree.insert(Some(inner), from_top(10., 7., 40.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let y = if earlier { 0 } else { 5 * 64 };
        assert_eq!(geometry(&job, id, a), [(0, 20 * 64, y, 20 * 64, 5 * 64)]);
        if earlier {
            assert_eq!(
                geometry(&job, id, b),
                [(0, 40 * 64, 7 * 64, 20 * 64, 10 * 64)]
            );
        } else {
            assert_eq!(
                geometry(&job, id, b),
                [
                    (0, 40 * 64, 12 * 64, 20 * 64, 8 * 64),
                    (1, 240 * 64, 0, 20 * 64, 2 * 64),
                ]
            );
        }
    }
}

#[test]
fn bottom_insets_share_the_first_positioned_origin_across_deferred_padding() {
    for (height, column_height, fill, row, unshifted) in [
        (Some(15.), Some(20.), ColumnFill::Auto, 20, 22),
        (None, Some(20.), ColumnFill::Auto, 20, 17),
        (Some(10.), None, ColumnFill::Balance, 12, 17),
    ] {
        for earlier in [false, true] {
            let mut tree = SimpleTree::default();
            let root = tree.insert(None, container(3, column_height, fill));
            let parent = tree.insert(Some(root), relative_block(height, 12.));
            if earlier {
                tree.insert(Some(parent), at_static_position(2., 25.));
            }
            tree.insert(Some(parent), first_block());
            let child = tree.insert(Some(parent), from_bottom(5., 0.));
            let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
            let id = run(&mut job, root).0.unwrap();
            assert_eq!(job.arena().get(id).size.height.raw(), row * 64);
            let w = 200 * 64;
            let pieces = geometry(&job, id, child);
            if earlier && unshifted < row {
                assert_eq!(
                    pieces,
                    [(0, 0, 17 * 64, 20 * 64, 3 * 64), (1, w, 0, 20 * 64, 2 * 64)]
                );
            } else {
                let y = if earlier { unshifted - row } else { 7 };
                assert_eq!(pieces, [(0, w, y * 64, 20 * 64, 5 * 64)]);
            }
        }
    }
}

#[test]
fn a_static_continuation_does_not_move_the_bottom_of_an_automatic_block() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
    let parent = tree.insert(Some(root), relative_block(None, 6.));
    tree.insert(Some(parent), first_block());
    let child = tree.insert(Some(parent), from_bottom(5., 0.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 0, w, 16 * 64), (1, w, 0, w, 0)]
    );
    assert_eq!(
        geometry(&job, id, child),
        [(0, 0, 11 * 64, 20 * 64, 5 * 64)]
    );
}

#[test]
fn an_earlier_column_uses_definite_height_before_the_forced_break() {
    for (height, second) in [(22., 10), (15., 3)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(5, None, ColumnFill::Balance));
        let parent = tree.insert(Some(root), relative_block(Some(height), 12.));
        tree.insert(Some(parent), block(Some(5.)));
        let whole = tree.insert(Some(parent), first_block());
        let child = tree.insert(Some(parent), from_bottom(5., 0.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 120 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), 12 * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, 0, w, 12 * 64),
                (1, w, 0, w, second * 64),
                (2, 2 * w, 0, w, 12 * 64)
            ]
        );
        assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 10 * 64)]);
        assert_eq!(
            geometry(&job, id, child),
            [(0, 2 * w, 7 * 64, 20 * 64, 5 * 64)]
        );
    }
}

#[test]
fn a_break_after_the_last_piece_discards_only_the_preceding_margin() {
    for (before, after) in [(10., 0), (-10., 0), (20., 0), (10., 4), (10., -2)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(15.), ColumnFill::Auto));
        let mut relative = relative_block(Some(22.), 0.);
        relative.margin[2] = LengthValue::Px(before);
        let parent = tree.insert(Some(root), relative);
        tree.insert(Some(parent), block(Some(5.)));
        let mut last = contained(12.);
        last.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), last);
        let child = tree.insert(Some(parent), from_bottom(5., 0.));
        let mut next = block(Some(4.));
        next.margin[0] = LengthValue::Px(after as f32);
        let sibling = tree.insert(Some(root), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(
            geometry(&job, id, sibling),
            [(0, 2 * w, after * 64, w, 4 * 64)]
        );
        assert_eq!(geometry(&job, id, child), [(0, w, 2 * 64, 20 * 64, 5 * 64)]);
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, 0, w, 15 * 64),
                (1, w, 0, w, 7 * 64),
                (2, 2 * w, 0, w, 0),
            ]
        );
    }
}

#[test]
fn a_sibling_resumes_beside_the_static_position_after_the_end_padding_fits() {
    for (height, padding, margin) in [
        (10., 6., 0.),
        (16., 0., 0.),
        (10., 6., -10.),
        (16., 0., -10.),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(5, None, ColumnFill::Balance));
        let mut relative = relative_block(Some(height), padding);
        relative.margin[2] = LengthValue::Px(margin);
        let parent = tree.insert(Some(root), relative);
        let inner = tree.insert(Some(parent), block(None));
        let mut first = block(Some(8.));
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), first);
        let mut last = contained(5.);
        last.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), last);
        let child = tree.insert(Some(inner), at_static_position(6., 0.));
        let sibling = tree.insert(Some(root), block(Some(4.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 120 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), 6 * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, 0, w, 6 * 64),
                (1, w, 0, w, 6 * 64),
                (2, 2 * w, 0, w, 4 * 64),
                (3, 3 * w, 0, w, 0)
            ]
        );
        assert_eq!(geometry(&job, id, child), [(0, 3 * w, 0, 20 * 64, 6 * 64)]);
        assert_eq!(geometry(&job, id, sibling), [(0, 3 * w, 0, w, 4 * 64)]);
    }
}

#[test]
fn an_earlier_static_position_excludes_the_gap_before_the_last_padding() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let parent = tree.insert(Some(root), relative_block(None, 6.));
    tree.insert(Some(parent), at_static_position(3., 40.));
    tree.insert(Some(parent), block(Some(5.)));
    tree.insert(Some(parent), first_block());
    let child = tree.insert(Some(parent), from_bottom(5., 0.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    assert_eq!(job.arena().get(id).size.height.raw(), 10 * 64 + 32);
    assert_eq!(
        geometry(&job, id, child),
        [(0, 400 * 64, 32, 20 * 64, 5 * 64)]
    );
}

#[test]
fn a_bottom_inset_uses_only_the_remaining_definite_height() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut relative = block(Some(20.));
    relative.position = Position::Relative;
    let parent = tree.insert(Some(root), relative);
    let inner = tree.insert(Some(parent), block(Some(15.)));
    tree.insert(Some(inner), first_block());
    let child = tree.insert(Some(parent), from_bottom(6., 0.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 10 * 64);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 0, w, 10 * 64), (1, w, 0, w, 10 * 64)]
    );
    assert_eq!(geometry(&job, id, child), [(0, w, 4 * 64, 20 * 64, 6 * 64)]);
}

#[test]
fn positioned_overflow_can_use_empty_balanced_columns() {
    for (count, before) in [(3, true), (3, false), (4, true), (4, false)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        let mut relative = block(None);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        let positioned = from_bottom(15., -12.);
        let child = if before {
            let child = tree.insert(Some(parent), positioned);
            tree.insert(Some(parent), contained(10.));
            child
        } else {
            tree.insert(Some(parent), contained(10.));
            tree.insert(Some(parent), positioned)
        };
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let width = 600 * 64 / i32::from(count);
        assert_eq!(job.arena().get(id).size.height.raw(), 10 * 64);
        assert_eq!(
            geometry(&job, id, child),
            [
                (0, 0, 7 * 64, 20 * 64, 3 * 64),
                (1, width, 0, 20 * 64, 10 * 64),
                (2, 2 * width, 0, 20 * 64, 2 * 64),
            ]
        );
    }
}

#[test]
fn a_block_moved_whole_must_still_fit_its_bottom_inset() {
    for (inset, height, parent_x, parent_y, y) in [(-2., 12, 300, 0, 7), (-8., 15, 0, 5, 3)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, None, ColumnFill::Balance));
        tree.insert(Some(root), block(Some(5.)));
        let mut relative = block(None);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        let child = tree.insert(Some(parent), from_bottom(5., inset));
        tree.insert(Some(parent), contained(10.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 300 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, parent_x * 64, parent_y * 64, w, 10 * 64)]
        );
        assert_eq!(geometry(&job, id, child), [(0, w, y * 64, 20 * 64, 5 * 64)]);
    }
}

#[test]
fn a_static_continuation_does_not_spend_a_column_of_bottom_overflow() {
    let mut tree = SimpleTree::default();
    let mut columns = container(4, None, ColumnFill::Balance);
    columns.size[0] = LengthValue::Px(800.);
    let root = tree.insert(None, columns);
    tree.insert(Some(root), contained(16.));
    tree.insert(Some(root), contained(16.));
    let parent = tree.insert(Some(root), relative_block(None, 0.));
    let inset = tree.insert(Some(parent), from_bottom(5., -25.));
    tree.insert(Some(parent), first_block());
    let tail = tree.insert(Some(parent), at_static_position(2., 0.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    let share = (67 * 64 + 2) / 3;
    assert_eq!(job.arena().get(id).size.height.raw(), share);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 2 * w, 0, w, 10 * 64), (1, 3 * w, 0, w, 0)]
    );
    assert_eq!(
        geometry(&job, id, inset),
        [(0, 3 * w, 30 * 64 - share, 20 * 64, 5 * 64)]
    );
    assert_eq!(geometry(&job, id, tail), [(0, 3 * w, 0, 20 * 64, 2 * 64)]);
}

#[test]
fn a_bottom_inset_can_outgrow_the_columns_after_a_finished_block() {
    for (count, inset, height, y) in [
        (3, -12., 11 * 64 + 21, 5 * 64 + 43),
        (3, -13., 12 * 64, 6 * 64),
        (4, -24., 12 * 64, 5 * 64),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(10.));
        let parent = inset_parent(&mut tree, root, 10.);
        let child = tree.insert(Some(parent), from_bottom(5., inset));
        tree.insert(Some(root), contained(10.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        assert_eq!(job.arena().get(id).size.height.raw(), height);
        assert_eq!(geometry(&job, id, parent), [(0, w, 0, w, 10 * 64)]);
        assert_eq!(
            geometry(&job, id, child),
            [(0, 600 * 64 - w, y, 20 * 64, 5 * 64)]
        );
    }
}

#[test]
fn a_child_past_the_last_column_leaves_the_next_break_to_in_flow_boxes() {
    for (count, inset, height, parent_x, parent_y, x, y) in [
        (3, -19., 19, 200, 0, 400, 10),
        (3, -20., 25, 0, 10, 200, 15),
        (3, -24., 25, 0, 10, 200, 19),
        (4, -35., 25, 0, 10, 300, 5),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(10.));
        let parent = inset_parent(&mut tree, root, 15.);
        let child = tree.insert(Some(parent), from_bottom(5., inset));
        tree.insert(Some(root), contained(10.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, parent_x * 64, parent_y * 64, w, 15 * 64)]
        );
        assert_eq!(
            geometry(&job, id, child),
            [(0, x * 64, y * 64, 20 * 64, 5 * 64)]
        );
    }
}

#[test]
fn a_shorter_bottom_overflow_can_set_the_next_balanced_height() {
    for (count, inset, second_height, height, x, y, second_y) in
        [(3, -16., 4, 19, 400, 9, 12), (4, -35., 12, 20, 450, 7, 3)]
    {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(8.));
        let parent = inset_parent(&mut tree, root, 15.);
        let first = tree.insert(Some(parent), from_bottom(3., inset));
        let mut other = from_bottom(second_height as f32, -20.);
        other.inset[3] = LengthValue::Px(20.);
        let second = tree.insert(Some(parent), other);
        tree.insert(Some(root), contained(10.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(
            geometry(&job, id, first),
            [(0, x * 64, y * 64, 20 * 64, 3 * 64)]
        );
        assert_eq!(
            geometry(&job, id, second),
            [(
                0,
                2 * w + 20 * 64,
                second_y * 64,
                20 * 64,
                second_height * 64
            )]
        );
    }
}

#[test]
fn an_earlier_block_can_supply_the_smallest_shortage() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let a = inset_parent(&mut tree, root, 10.);
    let first = tree.insert(Some(a), from_bottom(12., -8.));
    let b = inset_parent(&mut tree, root, 15.);
    let second = tree.insert(Some(b), from_bottom(5., -20.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    assert_eq!(job.arena().get(id).size.height.raw(), 18 * 64);
    assert_eq!(
        geometry(&job, id, first),
        [(0, 0, 6 * 64, 20 * 64, 12 * 64)]
    );
    assert_eq!(
        geometry(&job, id, second),
        [(0, 400 * 64, 12 * 64, 20 * 64, 5 * 64)]
    );
}

#[test]
fn a_negative_bottom_inset_can_extend_the_last_column() {
    for (count, inset, expected) in [(2, -12., 22), (3, -12., 15), (4, -15., 15)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        if count > 2 {
            tree.insert(Some(root), block(Some(5.)));
        }
        let mut relative = block(None);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        let child = if count == 2 {
            tree.insert(Some(parent), first_block());
            tree.insert(Some(parent), from_bottom(15., inset))
        } else {
            let child = tree.insert(Some(parent), from_bottom(15., inset));
            tree.insert(Some(parent), first_block());
            child
        };
        tree.insert(Some(parent), block(Some(10.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.raw(), expected * 64);
        let pieces = geometry(&job, id, child);
        match count {
            2 => assert_eq!(pieces, [(0, 300 * 64, 7 * 64, 20 * 64, 15 * 64)]),
            3 => assert_eq!(
                pieces,
                [
                    (0, 200 * 64, 7 * 64, 20 * 64, 8 * 64),
                    (1, 400 * 64, 0, 20 * 64, 7 * 64)
                ]
            ),
            _ => assert_eq!(
                pieces,
                [
                    (0, 150 * 64, 10 * 64, 20 * 64, 5 * 64),
                    (1, 300 * 64, 0, 20 * 64, 10 * 64)
                ]
            ),
        }
    }
}

#[test]
fn a_bottom_inset_measures_the_piece_holding_its_static_position() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, None, ColumnFill::Balance));
    let mut relative = block(None);
    relative.position = Position::Relative;
    let parent = tree.insert(Some(root), relative);
    let child = tree.insert(Some(parent), from_bottom(15., 0.));
    tree.insert(Some(parent), first_block());
    tree.insert(Some(parent), block(Some(10.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    assert_eq!(job.arena().get(id).size.height.raw(), 10 * 64);
    assert_eq!(
        geometry(&job, id, child),
        [
            (0, 0, 5 * 64, 20 * 64, 5 * 64),
            (1, 300 * 64, 0, 20 * 64, 10 * 64)
        ]
    );
}

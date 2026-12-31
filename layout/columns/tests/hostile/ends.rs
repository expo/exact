use super::*;

fn nested_break_with_padding(
    tree: &mut SimpleTree,
    parent: NodeKey,
    edges: &[f32],
    whole: f32,
) -> (NodeKey, NodeKey) {
    let mut nested = parent;
    for &edge in edges {
        let mut style = block(None);
        style.padding[2] = LengthValue::Px(edge);
        nested = tree.insert(Some(nested), style);
    }
    tree.insert(Some(nested), block(Some(10.)));
    let mut child = contained(whole);
    child.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(nested), child);
    let position = tree.insert(Some(nested), at_static_position(10., 0.));
    (tree.children(parent)[0], position)
}

#[test]
fn the_last_block_resumes_at_its_innermost_deferred_edge() {
    let w = 150 * 64;
    for (block_height, padding, whole, used, left) in [
        (15., 0., 12, 5, 0),
        (28., 0., 18, 18, 0),
        (28., 3., 18, 20, 1),
    ] {
        for (edge, height, rest) in [(20., 20, 4), (18., 20, 2), (22., 22, 4), (30., 30, 4)] {
            let mut tree = SimpleTree::default();
            let root = tree.insert(None, container(4, Some(20.), ColumnFill::Auto));
            for _ in 0..3 {
                tree.insert(Some(root), contained(10.));
            }
            let parent = tree.insert(Some(root), relative_block(Some(block_height), padding));
            let (outer, position) =
                nested_break_with_padding(&mut tree, parent, &[2., 2., edge], whole as f32);
            let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
            let id = run(&mut job, root).0.unwrap();
            assert_eq!(
                geometry(&job, id, outer),
                [
                    (0, w, 10 * 64, w, 10 * 64),
                    (1, 2 * w, 0, w, whole * 64),
                    (2, 3 * w, 0, w, height * 64),
                    (3, 4 * w, 0, w, rest * 64),
                ]
            );
            assert_eq!(
                geometry(&job, id, parent),
                [
                    (0, w, 10 * 64, w, 10 * 64),
                    (1, 2 * w, 0, w, used * 64),
                    (2, 3 * w, 0, w, left * 64),
                    (3, 4 * w, 0, w, 0),
                ]
            );
            assert_eq!(
                geometry(&job, id, position),
                [(0, 3 * w, 0, 20 * 64, 10 * 64)]
            );
        }
    }
}

#[test]
fn a_deferred_edge_cannot_move_the_origin_of_a_following_sibling() {
    for (height, whole, edge) in [(28., 18., 5.), (28., 18., 30.), (40., 12., 20.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(20.), ColumnFill::Auto));
        for _ in 0..3 {
            tree.insert(Some(root), contained(10.));
        }
        let parent = tree.insert(Some(root), relative_block(Some(height), 3.));
        nested_break_with_padding(&mut tree, parent, &[2., 2., edge], whole);
        let sibling = tree.insert(Some(root), contained(8.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        if edge == 5. {
            assert_eq!(
                geometry(&job, result.unwrap(), sibling),
                [(0, 450 * 64, 64, 150 * 64, 8 * 64)]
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
fn balancing_includes_overflowing_padding_beyond_a_nested_forced_break() {
    for (height, padding, margin, whole, edges, following, [length, middle, rest]) in [
        (30., 3., -3., 12., &[2., 2., 10.][..], true, [66, 22, 4]),
        (31., 4., 0., 18., &[8., 4.][..], true, [70, 22, 8]),
        (30., 3., 0., 18., &[2., 4.][..], false, [64, 18, 6]),
        (23., 8., 5., 18., &[4., 4., 5.][..], false, [71, 23, 8]),
        (35., 0., -4., 12., &[2., 2., 10.][..], false, [66, 22, 4]),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, None, ColumnFill::Balance));
        for _ in 0..3 {
            tree.insert(Some(root), contained(10.));
        }
        let mut parent = relative_block(Some(height), padding);
        parent.margin[2] = LengthValue::Px(margin);
        let parent = tree.insert(Some(root), parent);
        let (outer, position) = nested_break_with_padding(&mut tree, parent, edges, whole);
        let next = following.then(|| tree.insert(Some(root), contained(8.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        let share = (length * 64 + 2) / 3;
        assert_eq!(job.arena().get(id).size.height.raw(), share);
        assert_eq!(
            geometry(&job, id, outer),
            [
                (0, w, 10 * 64, w, share - 10 * 64),
                (1, 2 * w, 0, w, middle * 64),
                (2, 3 * w, 0, w, rest * 64),
            ]
        );
        assert_eq!(
            geometry(&job, id, position),
            [(0, 3 * w, 0, 20 * 64, 10 * 64)]
        );
        if let Some(next) = next {
            assert_eq!(geometry(&job, id, next), [(0, 3 * w, 0, w, 8 * 64)]);
        }
    }
}

#[test]
fn a_nested_forced_break_keeps_only_unspent_padding_before_a_sibling() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, Some(20.), ColumnFill::Auto));
    for _ in 0..3 {
        tree.insert(Some(root), contained(10.));
    }
    let parent = tree.insert(Some(root), relative_block(Some(25.), 8.));
    let (outer, position) = nested_break_with_padding(&mut tree, parent, &[4., 4., 5.], 15.);
    let inner = tree.children(tree.children(outer)[0])[0];
    let sibling = tree.insert(Some(root), contained(8.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    for (node, rest) in [(parent, 3), (outer, 8), (inner, 0)] {
        assert_eq!(
            geometry(&job, id, node),
            [
                (0, w, 10 * 64, w, 10 * 64),
                (1, 2 * w, 0, w, 20 * 64),
                (2, 3 * w, 0, w, rest * 64),
            ]
        );
    }
    assert_eq!(
        geometry(&job, id, position),
        [(0, 3 * w, 0, 20 * 64, 10 * 64)]
    );
    assert_eq!(geometry(&job, id, sibling), [(0, 3 * w, 3 * 64, w, 8 * 64)]);
}

#[test]
fn a_nested_forced_break_beyond_the_parent_is_not_deferred_padding() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(5, None, ColumnFill::Balance));
    for _ in 0..3 {
        tree.insert(Some(root), contained(10.));
    }
    let parent = tree.insert(Some(root), relative_block(Some(16.), 0.));
    let nested = tree.insert(Some(parent), block(None));
    tree.insert(Some(nested), block(Some(10.)));
    let mut child = contained(12.);
    child.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(nested), child);
    tree.insert(Some(nested), at_static_position(10., 0.));
    tree.insert(Some(root), contained(8.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "uncut block containing an indivisible box across the column end"
        ))
    );
}

#[test]
fn end_padding_keeps_the_collapsed_margin_before_a_forced_break() {
    for (padding, margin, kept) in [(0., 8., 0), (10., 8., 8), (10., 0., 0)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(20.));
        let mut outer = block(None);
        outer.padding[2] = LengthValue::Px(padding);
        let outer = tree.insert(Some(root), outer);
        let inner = tree.insert(Some(outer), block(None));
        let mut whole = contained(20.);
        whole.margin[2] = LengthValue::Px(margin);
        whole.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), whole);
        tree.insert(Some(outer), block(Some(8.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 300 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), (40 + kept) * 64);
        assert_eq!(
            geometry(&job, id, outer),
            [
                (0, 0, 20 * 64, w, (20 + kept) * 64),
                (1, w, 0, w, (8 + padding as i32) * 64)
            ]
        );
    }
}

#[test]
fn a_forced_sibling_break_stops_at_the_containing_blocks_end() {
    for (height, first_piece, remaining) in [(15., 15, 0), (25., 20, 5)] {
        for mut first in [block(Some(10.)), contained(10.)] {
            let mut tree = SimpleTree::default();
            let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
            let parent = tree.insert(Some(root), relative_block(Some(height), 0.));
            first.column_style_mut().breaks[1] = ColumnBreak::Force;
            tree.insert(Some(parent), first);
            let last = tree.insert(Some(parent), block(Some(4.)));
            let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
            let id = run(&mut job, root).0.unwrap();
            let w = 200 * 64;
            assert_eq!(
                geometry(&job, id, parent),
                [(0, 0, 0, w, first_piece * 64), (1, w, 0, w, remaining * 64)]
            );
            assert_eq!(geometry(&job, id, last), [(0, w, 0, w, 4 * 64)]);
        }
    }
}

#[test]
fn a_final_child_keeps_dividing_after_the_parent_runs_out_of_height() {
    for depth in 0..=2 {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(20.), ColumnFill::Auto));
        let parent = tree.insert(Some(root), relative_block(Some(45.), 0.));
        tree.insert(Some(parent), block(Some(10.)));
        tree.insert(Some(parent), contained(15.));
        let mut current = parent;
        for _ in 0..depth {
            current = tree.insert(Some(current), block(None));
        }
        let child = tree.insert(Some(current), block(Some(49.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        assert_eq!(
            geometry(&job, id, child),
            [
                (0, w, 15 * 64, w, 5 * 64),
                (1, 2 * w, 0, w, 20 * 64),
                (2, 3 * w, 0, w, 20 * 64),
                (3, 4 * w, 0, w, 4 * 64),
            ]
        );
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, 0, w, 20 * 64),
                (1, w, 0, w, 20 * 64),
                (2, 2 * w, 0, w, 5 * 64),
                (3, 3 * w, 0, w, 0),
                (4, 4 * w, 0, w, 0),
            ]
        );
    }
}

#[test]
fn a_forced_break_can_leave_two_siblings_with_independent_origins() {
    for (height, last, following, fits) in [
        (10., 4., 10., true),
        (15., 4., 10., false),
        (10., 24., 24., false),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
        let parent = tree.insert(Some(root), relative_block(Some(height), 0.));
        let mut first = contained(10.);
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), first);
        let inner = tree.insert(Some(parent), block(Some(last)));
        let sibling = tree.insert(Some(root), block(Some(following)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        if fits {
            let id = result.unwrap();
            let w = 200 * 64;
            assert_eq!(geometry(&job, id, inner), [(0, w, 0, w, 4 * 64)]);
            assert_eq!(geometry(&job, id, sibling), [(0, w, 0, w, 10 * 64)]);
        } else {
            assert_eq!(
                result,
                Err(LayoutRefusal::UnsupportedFragmentation(
                    "overlapping siblings after a forced column break"
                ))
            );
        }
    }
}

#[test]
fn a_trailing_position_has_its_own_break_before_a_lifted_sibling() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(15.), ColumnFill::Auto));
    let mut parent = relative_block(Some(22.), 0.);
    parent.margin[2] = LengthValue::Px(-10.);
    let parent = tree.insert(Some(root), parent);
    for mut child in [block(Some(8.)), contained(12.)] {
        child.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), child);
    }
    let mut absolute = at_static_position(5., 0.);
    absolute.inset[2] = LengthValue::Px(0.);
    let position = tree.insert(Some(parent), absolute);
    let sibling = tree.insert(Some(root), block(Some(4.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(
        geometry(&job, id, position),
        [(0, w, 2 * 64, 20 * 64, 5 * 64)]
    );
    assert_eq!(geometry(&job, id, sibling), [(0, 2 * w, 0, w, 4 * 64)]);
}

#[test]
fn a_later_sibling_cannot_hide_the_break_before_a_whole_child() {
    for forced in [false, true] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
        tree.insert(Some(root), contained(15.));
        let parent = tree.insert(Some(root), relative_block(Some(18.), 0.));
        tree.insert(Some(parent), contained(10.));
        let mut middle = contained(11.);
        if forced {
            middle.column_style_mut().breaks[1] = ColumnBreak::Force;
        }
        let middle = tree.insert(Some(parent), middle);
        let last = tree.insert(Some(parent), block(Some(2.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        let mut pieces = vec![(0, w, 0, w, 18 * 64), (1, 2 * w, 0, w, 0)];
        let (x, y) = if forced {
            pieces.push((2, 3 * w, 0, w, 0));
            (3 * w, 0)
        } else {
            (2 * w, 11 * 64)
        };
        assert_eq!(geometry(&job, id, parent), pieces);
        assert_eq!(geometry(&job, id, middle), [(0, 2 * w, 0, w, 11 * 64)]);
        assert_eq!(geometry(&job, id, last), [(0, x, y, w, 2 * 64)]);
    }
}

fn nested_end_margin(
    tree: &mut SimpleTree,
    root: NodeKey,
    [outer_edge, inner_edge]: [f32; 2],
    margin: f32,
    height: f32,
) -> [NodeKey; 3] {
    let parent = tree.insert(Some(root), relative_block(None, 0.));
    let mut outer = block(None);
    outer.padding[2] = LengthValue::Px(outer_edge);
    let outer = tree.insert(Some(parent), outer);
    let mut inner = block(None);
    inner.padding[2] = LengthValue::Px(inner_edge);
    inner.margin[2] = LengthValue::Px(margin);
    let inner = tree.insert(Some(outer), inner);
    tree.insert(Some(inner), block(Some(10.)));
    let mut whole = contained(height);
    whole.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(inner), whole);
    [parent, outer, inner]
}

fn limit_height(tree: &mut SimpleTree, node: NodeKey, limit: Option<f32>) {
    let mut style = tree.style(node).clone();
    style.max_size[1] = limit.map_or(LengthValue::Auto, LengthValue::Px);
    tree.set_style(node, style);
}

#[test]
fn a_child_keeps_dividing_after_the_maximum_height_is_spent() {
    for (height, count, lead, limit, first, last, second, trailing) in [
        (Some(25.), 3, 12., 21., 5., 50., 25, None),
        (Some(25.), 3, 12., 21., 5., 50., 25, Some(Display::None)),
        (None, 4, 0., 7., 0., 17., 7, None),
        (None, 4, 0., 7., 0., 17., 7, Some(Display::Contents)),
    ] {
        let mut tree = SimpleTree::default();
        let fill = if height.is_some() {
            ColumnFill::Auto
        } else {
            ColumnFill::Balance
        };
        let root = tree.insert(None, container(count, height, fill));
        if lead > 0. {
            tree.insert(Some(root), contained(lead));
        }
        let mut parent = relative_block(None, 0.);
        parent.max_size[1] = LengthValue::Px(limit);
        let mut inner = block(None);
        if height.is_none() {
            parent.padding[2] = LengthValue::Px(3.);
            inner.margin[2] = LengthValue::Px(-3.);
        }
        let parent = tree.insert(Some(root), parent);
        let group = if trailing == Some(Display::Contents) {
            let mut group = block(None);
            group.display = Display::Contents;
            tree.insert(Some(parent), group)
        } else {
            parent
        };
        let inner = tree.insert(Some(group), inner);
        if first > 0. {
            tree.insert(Some(inner), block(Some(first)));
        }
        let mut whole = contained(10.);
        whole.margin[2] = LengthValue::Px(-5.);
        whole.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), whole);
        let child = tree.insert(Some(inner), block(Some(last)));
        if let Some(display) = trailing {
            let mut empty = block(None);
            empty.display = display;
            tree.insert(Some(parent), empty);
        }
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / count as i32;
        let x = if lead > 0. { 2 * w } else { w };
        assert_eq!(
            geometry(&job, id, child),
            [
                (0, x, 0, w, (last as i32 - second) * 64),
                (1, x + w, 0, w, second * 64)
            ]
        );
        assert_eq!(geometry(&job, id, parent).last().unwrap().4, 0);
    }
}

#[test]
fn a_float_waits_for_the_last_piece_of_an_overflowing_child() {
    for limit in [None, Some(7.), Some(1000.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, None, ColumnFill::Balance));
        let mut outer = block(None);
        outer.padding[2] = LengthValue::Px(3.);
        let outer = tree.insert(Some(root), outer);
        let mut inner = block(None);
        inner.padding[2] = LengthValue::Px(4.);
        inner.margin[2] = LengthValue::Px(-3.);
        inner.max_size[1] = limit.map_or(LengthValue::Auto, LengthValue::Px);
        let inner = tree.insert(Some(outer), inner);
        tree.insert(Some(inner), block(Some(10.)));
        let mut child = block(Some(30.));
        child.margin[2] = LengthValue::Px(-5.);
        child.column_style_mut().breaks[1] = ColumnBreak::Force;
        let child = tree.insert(Some(inner), child);
        let float = trailing_float(&mut tree, outer);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        let h = (40 * 64 + 2) / 3;
        assert_eq!(
            geometry(&job, id, child),
            [
                (0, 0, 10 * 64, w, h - 10 * 64),
                (1, w, 0, w, h),
                (2, 2 * w, 0, w, 40 * 64 - 2 * h)
            ]
        );
        let [first, second, third] = if limit == Some(7.) {
            [11 * 64, 0, 0]
        } else {
            [h, h, 39 * 64 - 2 * h]
        };
        assert_eq!(
            geometry(&job, id, outer),
            [
                (0, 0, 0, w, first),
                (1, w, 0, w, second),
                (2, 2 * w, 0, w, third),
                (3, 3 * w, 0, w, 0)
            ]
        );
        assert_eq!(geometry(&job, id, float), [(0, 3 * w, 0, 22 * 64, 4 * 64)]);
    }
}

#[test]
fn the_balancing_floor_uses_only_the_padding_left_under_the_maximum() {
    for (limit, height, rest, sibling) in [
        (45., 30, 19, None),
        (56., 30, 30, None),
        (57., 31, 30, None),
        (60., 34, 30, None),
        (60., 32, 32, Some(0)),
        (60., 32, 32, Some(1)),
        (64., 34, 34, Some(1)),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, None, ColumnFill::Balance));
        if sibling == Some(0) {
            tree.insert(Some(root), contained(32.));
        }
        let mut outer = relative_block(None, 0.);
        outer.padding[2] = LengthValue::Px(3.);
        let outer = tree.insert(Some(root), outer);
        let mut inner = block(None);
        inner.max_size[1] = LengthValue::Px(limit);
        inner.padding[2] = LengthValue::Px(4.);
        inner.margin[2] = LengthValue::Px(-3.);
        let inner = tree.insert(Some(outer), inner);
        tree.insert(Some(inner), block(Some(10.)));
        let mut whole = contained(30.);
        whole.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), whole);
        let float = trailing_float(&mut tree, outer);
        if sibling == Some(1) {
            tree.insert(Some(root), contained(32.));
        }
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        let x = if sibling == Some(0) { w } else { 0 };
        let first = [(0, x, 0, w, height * 64), (1, x + w, 0, w, rest * 64)];
        assert_eq!(geometry(&job, id, inner), first);
        assert_eq!(
            geometry(&job, id, outer),
            [first[0], first[1], (2, x + 2 * w, 0, w, 0)]
        );
        assert_eq!(
            geometry(&job, id, float),
            [(0, x + 2 * w, 0, 22 * 64, 4 * 64)]
        );
    }
}

#[test]
fn padding_after_a_capped_child_can_move_to_the_float_column() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, Some(15.), ColumnFill::Auto));
    tree.insert(Some(root), contained(35.));
    let mut outer = block(None);
    outer.padding[2] = LengthValue::Px(10.);
    let outer = tree.insert(Some(root), outer);
    let mut inner = block(None);
    inner.padding[2] = LengthValue::Px(4.);
    inner.margin[2] = LengthValue::Px(-3.);
    inner.max_size[1] = LengthValue::Px(21.);
    let inner = tree.insert(Some(outer), inner);
    tree.insert(Some(inner), block(Some(10.)));
    let mut whole = contained(20.);
    whole.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(inner), whole);
    let float = trailing_float(&mut tree, outer);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    assert_eq!(
        geometry(&job, id, outer),
        [
            (0, w, 0, w, 15 * 64),
            (1, 2 * w, 0, w, 7 * 64),
            (2, 3 * w, 0, w, 10 * 64)
        ]
    );
    assert_eq!(geometry(&job, id, float), [(0, 3 * w, 0, 22 * 64, 4 * 64)]);
}

#[test]
fn the_capped_piece_and_the_float_share_the_following_siblings_break() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, Some(25.), ColumnFill::Auto));
    let outer = tree.insert(Some(root), block(None));
    let mut inner = block(None);
    inner.padding[2] = LengthValue::Px(10.);
    inner.margin[2] = LengthValue::Px(-3.);
    inner.max_size[1] = LengthValue::Px(21.);
    let inner = tree.insert(Some(outer), inner);
    tree.insert(Some(inner), block(Some(5.)));
    let mut child = block(Some(20.));
    child.margin[2] = LengthValue::Px(8.);
    child.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(inner), child);
    let float = trailing_float(&mut tree, outer);
    let sibling = tree.insert(Some(root), contained(5.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    assert_eq!(
        geometry(&job, id, outer),
        [
            (0, 0, 0, w, 25 * 64),
            (1, w, 0, w, 6 * 64),
            (2, 2 * w, 0, w, 0)
        ]
    );
    assert_eq!(geometry(&job, id, float), [(0, 2 * w, 0, 22 * 64, 4 * 64)]);
    assert_eq!(geometry(&job, id, sibling), [(0, 2 * w, 0, w, 5 * 64)]);
}

#[test]
fn a_lifted_float_and_sibling_wait_for_overflow_past_the_maximum() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(12.));
    let mut outer = block(None);
    outer.max_size[1] = LengthValue::Px(13.);
    let outer = tree.insert(Some(root), outer);
    let mut inner = block(None);
    inner.padding[2] = LengthValue::Px(4.);
    inner.margin[2] = LengthValue::Px(-3.);
    let inner = tree.insert(Some(outer), inner);
    tree.insert(Some(inner), block(Some(15.)));
    let mut last = block(Some(5.));
    last.margin[2] = LengthValue::Px(-5.);
    last.column_style_mut().breaks[1] = ColumnBreak::Force;
    let last = tree.insert(Some(inner), last);
    let float = trailing_float(&mut tree, outer);
    let sibling = tree.insert(Some(root), contained(5.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 16 * 64);
    assert_eq!(geometry(&job, id, last), [(0, w, 11 * 64, w, 5 * 64)]);
    assert_eq!(geometry(&job, id, float), [(0, 2 * w, 0, 22 * 64, 4 * 64)]);
    assert_eq!(geometry(&job, id, sibling), [(0, 2 * w, 0, w, 5 * 64)]);
}

#[test]
fn a_whole_child_and_its_margin_can_reach_deferred_padding() {
    for limit in [13, 16, 17, 19, 20] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(20.), ColumnFill::Auto));
        tree.insert(Some(root), contained(20.));
        let outer = tree.insert(Some(root), block(None));
        let mut inner = block(None);
        inner.max_size[1] = LengthValue::Px(limit as f32);
        inner.padding[2] = LengthValue::Px(10.);
        inner.margin[2] = LengthValue::Px(-3.);
        let inner = tree.insert(Some(outer), inner);
        let mut whole = contained(16.);
        whole.margin[2] = LengthValue::Px(8.);
        whole.column_style_mut().breaks[1] = ColumnBreak::Force;
        let whole = tree.insert(Some(inner), whole);
        let float = trailing_float(&mut tree, outer);
        let sibling = tree.insert(Some(root), contained(5.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        assert_eq!(
            geometry(&job, id, inner),
            [(0, w, 0, w, limit * 64), (1, 2 * w, 0, w, 10 * 64)]
        );
        assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 16 * 64)]);
        assert_eq!(
            geometry(&job, id, float),
            [(0, 2 * w, 7 * 64, 22 * 64, 4 * 64)]
        );
        assert_eq!(geometry(&job, id, sibling), [(0, 2 * w, 7 * 64, w, 5 * 64)]);
    }
}

#[test]
fn a_float_after_a_forced_break_does_not_repeat_padding_that_fit() {
    for limit in [None, Some(21.), Some(1000.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, None, ColumnFill::Balance));
        let mut outer = block(None);
        outer.padding[2] = LengthValue::Px(3.);
        let outer = tree.insert(Some(root), outer);
        limit_height(&mut tree, outer, limit);
        let mut inner = block(None);
        inner.margin[2] = LengthValue::Px(-3.);
        inner.padding[2] = LengthValue::Px(4.);
        let inner = tree.insert(Some(outer), inner);
        tree.insert(Some(inner), block(Some(5.)));
        let mut child = contained(10.);
        child.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), child);
        let float = trailing_float(&mut tree, outer);
        let sibling = tree.insert(Some(root), contained(5.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 300 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), 19 * 64);
        assert_eq!(
            geometry(&job, id, outer),
            [(0, 0, 0, w, 19 * 64), (1, w, 0, w, 0)]
        );
        assert_eq!(geometry(&job, id, float), [(0, w, 0, 22 * 64, 4 * 64)]);
        assert_eq!(geometry(&job, id, sibling), [(0, w, 0, w, 5 * 64)]);
    }
}

#[test]
fn a_percentage_maximum_uses_the_containing_height_across_a_forced_break() {
    for nested in [false, true] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(20.), ColumnFill::Auto));
        let parent = if nested {
            tree.insert(Some(root), relative_block(Some(30.), 0.))
        } else {
            root
        };
        let mut capped = block(None);
        capped.max_size[1] = LengthValue::Percent(0.25);
        let capped = tree.insert(Some(parent), capped);
        if nested {
            tree.insert(Some(capped), block(Some(10.)));
        }
        let mut first = contained(10.);
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(capped), first);
        let last = tree.insert(Some(capped), block(Some(17.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        let limit = if nested { 30 * 16 } else { 20 * 16 };
        assert_eq!(
            geometry(&job, id, capped),
            [(0, 0, 0, w, limit), (1, w, 0, w, 0)]
        );
        assert_eq!(geometry(&job, id, last), [(0, w, 0, w, 17 * 64)]);
    }
}

#[test]
fn a_spent_maximum_keeps_the_same_break_before_a_float() {
    for maximum in [LengthValue::Px(7.5), LengthValue::Percent(0.25)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(20.), ColumnFill::Auto));
        let parent = tree.insert(Some(root), relative_block(Some(30.), 0.));
        let mut capped = block(None);
        capped.max_size[1] = maximum;
        let capped = tree.insert(Some(parent), capped);
        let mut first = contained(10.);
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(capped), first);
        let mut float = block(Some(17.));
        float.float = FloatSide::Left;
        float.size[0] = LengthValue::Px(22.);
        let float = tree.insert(Some(capped), float);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 0, w, 20 * 64), (1, w, 0, w, 10 * 64)]
        );
        assert_eq!(
            geometry(&job, id, capped),
            [(0, 0, 0, w, 30 * 16), (1, w, 0, w, 0)]
        );
        assert_eq!(geometry(&job, id, float), [(0, w, 0, 22 * 64, 17 * 64)]);
    }
}

#[test]
fn an_unused_maximum_keeps_the_break_before_a_static_position() {
    for (level, limit) in [(0, None), (0, Some(1000.)), (1, Some(1000.))] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(20.), ColumnFill::Auto));
        let blocks = nested_end_margin(&mut tree, root, [0., 2.], -6., 12.);
        limit_height(&mut tree, blocks[level], limit);
        let position = tree.insert(Some(blocks[2]), at_static_position(10., 0.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        for node in blocks {
            assert_eq!(
                geometry(&job, id, node),
                [
                    (0, 0, 0, w, 20 * 64),
                    (1, w, 0, w, 14 * 64),
                    (2, 2 * w, 0, w, 0),
                ]
            );
        }
        assert_eq!(
            geometry(&job, id, position),
            [(0, 2 * w, 0, 20 * 64, 10 * 64)]
        );
    }
}

#[test]
fn resumed_blocks_keep_a_negative_margin_between_deferred_edges() {
    for (limit, middle, last) in [
        (None, 18, 4),
        (Some(10.), 4, 0),
        (Some(26.), 20, 0),
        (Some(27.), 18, 3),
        (Some(28.), 18, 4),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(20.), ColumnFill::Auto));
        for _ in 0..3 {
            tree.insert(Some(root), contained(10.));
        }
        let [parent, outer, inner] = nested_end_margin(&mut tree, root, [4., 4.], -6., 18.);
        limit_height(&mut tree, outer, limit);
        let position = tree.insert(Some(inner), at_static_position(10., 0.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        for (node, second, third) in [
            (parent, middle, last),
            (outer, middle, last),
            (inner, 18, 4),
        ] {
            assert_eq!(
                geometry(&job, id, node),
                [
                    (0, w, 10 * 64, w, 10 * 64),
                    (1, 2 * w, 0, w, second * 64),
                    (2, 3 * w, 0, w, third * 64),
                ]
            );
        }
        assert_eq!(
            geometry(&job, id, position),
            [(0, 3 * w, 0, 20 * 64, 10 * 64)]
        );
    }
}

#[test]
fn a_float_follows_a_negative_margin_between_deferred_edges() {
    for (inside, limit, middle, last, y) in [
        (true, None, 14, 4, 2),
        (false, None, 14, 4, 4),
        (false, Some(29.), 11, 0, 0),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
        let [parent, outer, inner] = nested_end_margin(&mut tree, root, [2., 8.], -6., 14.);
        limit_height(&mut tree, outer, limit);
        let mut float = block(Some(3.));
        float.float = FloatSide::Left;
        float.size[0] = LengthValue::Px(50.);
        let float = tree.insert(Some(if inside { outer } else { parent }), float);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        for (node, second, end) in [
            (parent, middle, last),
            (outer, middle, last),
            (inner, 14, 8),
        ] {
            assert_eq!(
                geometry(&job, id, node),
                [
                    (0, 0, 0, w, 20 * 64),
                    (1, w, 0, w, second * 64),
                    (2, 2 * w, 0, w, end * 64),
                ]
            );
        }
        assert_eq!(
            geometry(&job, id, float),
            [(0, 2 * w, y * 64, 50 * 64, 3 * 64)]
        );
    }
}

#[test]
fn a_float_after_a_capped_block_keeps_only_the_remaining_height() {
    let w = 150 * 64;
    for (lead, limit, column, y, second) in [(10., 40., 0, 10, 20), (30., 30., 1, 0, 10)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(20.), ColumnFill::Auto));
        tree.insert(Some(root), contained(lead));
        let [parent, outer, inner] = nested_end_margin(&mut tree, root, [0., 2.], -2., 18.);
        limit_height(
            &mut tree,
            if column == 0 { parent } else { outer },
            Some(limit),
        );
        let mut float = block(Some(3.));
        float.float = FloatSide::Left;
        float.size[0] = LengthValue::Px(50.);
        let float = tree.insert(Some(parent), float);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let x = column * w;
        for (node, height) in [(outer, second), (inner, 20), (parent, second)] {
            let mut pieces = vec![
                (0, x, y * 64, w, (20 - y) * 64),
                (1, x + w, 0, w, height * 64),
            ];
            if node == parent {
                pieces.push((2, x + 2 * w, 0, w, 0));
            }
            assert_eq!(geometry(&job, id, node), pieces);
        }
        assert_eq!(
            geometry(&job, id, float),
            [(0, x + 2 * w, 0, 50 * 64, 3 * 64)]
        );
    }
}

#[test]
fn a_later_sibling_uses_only_the_remaining_end_padding() {
    for (lead, height, first, last, forced) in [(10, 8., 10., 1., false), (20, 18., 15., 10., true)]
    {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
        tree.insert(Some(root), contained(lead as f32));
        let parent = tree.insert(Some(root), relative_block(Some(height), 5.));
        tree.insert(Some(parent), contained(first));
        let mut middle = contained(5.);
        if forced {
            middle.column_style_mut().breaks[1] = ColumnBreak::Force;
        }
        tree.insert(Some(parent), middle);
        tree.insert(Some(parent), block(Some(last)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        let (x, y) = if forced { (w, 0) } else { (0, 10 * 64) };
        assert_eq!(
            geometry(&job, id, parent),
            [(0, x, y, w, 20 * 64 - y), (1, x + w, 0, w, 3 * 64)]
        );
    }
}

#[test]
fn a_nested_static_position_needs_a_column_after_its_forced_break() {
    for forced in [false, true] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, None, ColumnFill::Balance));
        let outer = tree.insert(Some(root), block(None));
        let mut parent = block(None);
        parent.max_size[1] = LengthValue::Px(30.);
        parent.padding[2] = LengthValue::Px(1.);
        let parent = tree.insert(Some(outer), parent);
        let mut child = contained(30.);
        if forced {
            child.column_style_mut().breaks[1] = ColumnBreak::Force;
        }
        tree.insert(Some(parent), child);
        let absolute = tree.insert(Some(parent), at_static_position(5., 0.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        if forced {
            assert_eq!(
                result,
                Err(LayoutRefusal::UnsupportedFragmentation(
                    "static position of a nested box or subtree past the first column"
                ))
            );
        } else {
            assert_eq!(
                geometry(&job, result.unwrap(), absolute),
                [(0, 0, 30 * 64, 20 * 64, 5 * 64)]
            );
        }
    }
}

#[test]
fn a_maximum_cannot_hide_a_break_before_an_overflowing_whole_child() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    let mut parent = block(None);
    parent.padding[2] = LengthValue::Px(3.);
    let parent = tree.insert(Some(root), parent);
    let mut inner = block(None);
    inner.max_size[1] = LengthValue::Px(21.);
    let inner = tree.insert(Some(parent), inner);
    tree.insert(Some(inner), block(Some(15.)));
    let mut last = contained(30.);
    last.margin[2] = LengthValue::Px(8.);
    last.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(inner), last);
    tree.insert(Some(inner), at_static_position(5., 0.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "in-flow overflow across an uncut maximum height"
        ))
    );
}

#[test]
fn an_uncut_maximum_cannot_hide_a_break_in_a_nested_block() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, Some(20.), ColumnFill::Auto));
    for _ in 0..3 {
        tree.insert(Some(root), contained(10.));
    }
    let [_, middle, inner] = nested_end_margin(&mut tree, root, [4., 4.], -6., 18.);
    limit_height(&mut tree, middle, Some(0.));
    tree.insert(Some(inner), at_static_position(10., 0.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "in-flow overflow across an uncut maximum height"
        ))
    );
}

#[test]
fn a_whole_first_child_can_overflow_its_maximum_from_its_own_start() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, Some(20.), ColumnFill::Auto));
    tree.insert(Some(root), contained(5.));
    let parent = tree.insert(Some(root), relative_block(None, 3.));
    let mut inner = block(None);
    inner.max_size[1] = LengthValue::Px(15.);
    let inner = tree.insert(Some(parent), inner);
    let mut whole = contained(16.);
    whole.column_style_mut().breaks[1] = ColumnBreak::Force;
    let child = tree.insert(Some(inner), whole);
    let next = tree.insert(Some(parent), block(Some(50.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    assert_eq!(geometry(&job, id, child), [(0, 0, 5 * 64, w, 16 * 64)]);
    assert_eq!(
        geometry(&job, id, next),
        [
            (0, w, 0, w, 20 * 64),
            (1, 2 * w, 0, w, 20 * 64),
            (2, 3 * w, 0, w, 10 * 64)
        ]
    );
}

#[test]
fn an_oversized_child_can_leave_a_static_position_beyond_the_maximum() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
    tree.insert(Some(root), contained(5.));
    let parent = tree.insert(Some(root), relative_block(None, 0.));
    let mut inner = block(None);
    inner.padding[2] = LengthValue::Px(4.);
    inner.margin[2] = LengthValue::Px(-3.);
    inner.max_size[1] = LengthValue::Px(13.);
    let inner = tree.insert(Some(parent), inner);
    tree.insert(Some(inner), block(Some(5.)));
    let mut whole = contained(30.);
    whole.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(inner), whole);
    let absolute = tree.insert(Some(inner), at_static_position(5., 0.));
    let sibling = tree.insert(Some(root), contained(5.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    for node in [inner, parent] {
        assert_eq!(
            geometry(&job, id, node),
            [
                (0, 0, 5 * 64, w, 15 * 64),
                (1, w, 0, w, 2 * 64),
                (2, 2 * w, 0, w, 0)
            ]
        );
    }
    assert_eq!(
        geometry(&job, id, absolute),
        [(0, 2 * w, 0, 20 * 64, 5 * 64)]
    );
    assert_eq!(geometry(&job, id, sibling), [(0, 2 * w, 0, w, 5 * 64)]);
}

#[test]
fn overlapping_end_edges_can_leave_a_float_beside_the_following_sibling() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    let parent = tree.insert(Some(root), relative_block(None, 10.));
    let mut inner = block(None);
    inner.padding[2] = LengthValue::Px(10.);
    inner.margin[2] = LengthValue::Px(-3.);
    inner.max_size[1] = LengthValue::Px(13.);
    let inner = tree.insert(Some(parent), inner);
    let first = tree.insert(Some(inner), block(Some(15.)));
    let mut whole = contained(5.);
    whole.margin[2] = LengthValue::Px(-5.);
    whole.column_style_mut().breaks[1] = ColumnBreak::Force;
    let whole = tree.insert(Some(inner), whole);
    let float = trailing_float(&mut tree, parent);
    let sibling = tree.insert(Some(root), contained(5.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(
        geometry(&job, id, first),
        [(0, 0, 0, w, 10 * 64), (1, w, 0, w, 5 * 64)]
    );
    assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 0, w, 5 * 64)]);
    assert_eq!(geometry(&job, id, float), [(0, 3 * w, 0, 22 * 64, 4 * 64)]);
    assert_eq!(geometry(&job, id, sibling), [(0, 3 * w, 0, w, 5 * 64)]);
}

#[test]
fn a_float_cannot_use_an_unbroken_offset_after_a_split_end_margin() {
    for balanced in [false, true] {
        let mut tree = SimpleTree::default();
        let style = if balanced {
            container(3, None, ColumnFill::Balance)
        } else {
            container(3, Some(20.), ColumnFill::Auto)
        };
        let root = tree.insert(None, style);
        if !balanced {
            tree.insert(Some(root), contained(20.));
        }
        let mut parent = block(None);
        parent.max_size[1] = LengthValue::Px(45.);
        if balanced {
            parent.padding[2] = LengthValue::Px(3.);
        }
        let parent = tree.insert(Some(root), parent);
        let mut inner = block(None);
        inner.margin[2] = LengthValue::Px(-3.);
        inner.padding[2] = LengthValue::Px(if balanced { 10. } else { 4. });
        let inner = tree.insert(Some(parent), inner);
        tree.insert(Some(inner), block(Some(if balanced { 5. } else { 10. })));
        let mut last = if balanced {
            block(Some(10.))
        } else {
            contained(20.)
        };
        last.margin[2] = LengthValue::Px(8.);
        tree.insert(Some(inner), last);
        trailing_float(&mut tree, parent);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        assert_eq!(
            run(&mut job, root).0,
            Err(LayoutRefusal::UnsupportedFragmentation(
                "a float after a split end margin"
            ))
        );
    }
}

#[test]
fn a_trailing_float_starts_at_the_end_of_a_zero_height_continuation() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(5.));
    let parent = tree.insert(Some(root), relative_block(None, 10.));
    let mut inner = block(None);
    inner.padding[2] = LengthValue::Px(1.);
    inner.max_size[1] = LengthValue::Px(7.);
    let inner = tree.insert(Some(parent), inner);
    tree.insert(Some(inner), block(Some(5.)));
    tree.insert(Some(inner), contained(10.));
    let float = trailing_float(&mut tree, parent);
    tree.insert(Some(root), contained(5.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(geometry(&job, id, float), [(0, w, 0, 22 * 64, 4 * 64)]);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 5 * 64, w, 8 * 64), (1, w, 0, w, 10 * 64)]
    );
}

#[test]
fn a_resumed_block_cannot_hide_a_whole_child_after_a_division() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(15.), ColumnFill::Auto));
    tree.insert(Some(root), contained(12.));
    let parent = tree.insert(Some(root), relative_block(None, 0.));
    let nested = tree.insert(Some(parent), block(None));
    limit_height(&mut tree, nested, Some(7.));
    tree.insert(Some(nested), block(Some(10.)));
    let mut last = contained(20.);
    last.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(nested), last);
    trailing_float(&mut tree, parent);
    tree.insert(Some(root), contained(5.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "uncut overflow inside a resumed column block"
        ))
    );
}

#[test]
fn a_resumed_block_cannot_hide_an_overflowing_end_edge() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, Some(20.), ColumnFill::Auto));
    tree.insert(Some(root), contained(5.));
    let parent = tree.insert(Some(root), block(None));
    limit_height(&mut tree, parent, Some(30.));
    let mut nested = block(None);
    nested.padding[2] = LengthValue::Px(10.);
    let nested = tree.insert(Some(parent), nested);
    let mut first = contained(16.);
    first.margin[2] = LengthValue::Px(-5.);
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(nested), first);
    tree.insert(Some(nested), block(Some(17.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "uncut overflow inside a resumed column block"
        ))
    );
}

#[test]
fn a_cut_inside_a_sibling_cannot_abandon_an_overflowing_child() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, Some(15.), ColumnFill::Auto));
    tree.insert(Some(root), contained(12.));
    let parent = tree.insert(Some(root), block(None));
    let mut inner = block(None);
    inner.max_size[1] = LengthValue::Px(7.);
    inner.padding[2] = LengthValue::Px(4.);
    let inner = tree.insert(Some(parent), inner);
    tree.insert(Some(inner), block(Some(15.)));
    tree.insert(Some(inner), block(Some(16.)));
    tree.insert(Some(parent), block(Some(17.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "overflow across a following column sibling"
        ))
    );
}

#[test]
fn a_negative_margin_cannot_erase_a_block_before_a_trailing_float() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    let mut parent = block(None);
    parent.max_size[1] = LengthValue::Px(45.);
    parent.padding[2] = LengthValue::Px(10.);
    let parent = tree.insert(Some(root), parent);
    let inner = tree.insert(Some(parent), block(None));
    tree.insert(Some(inner), block(Some(15.)));
    let mut last = block(Some(5.));
    last.margin[2] = LengthValue::Px(-5.);
    last.column_style_mut().breaks[1] = ColumnBreak::Force;
    let last = tree.insert(Some(inner), last);
    let float = trailing_float(&mut tree, parent);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(geometry(&job, id, last), [(0, w, 5 * 64, w, 5 * 64)]);
    assert_eq!(geometry(&job, id, float), [(0, 2 * w, 0, 22 * 64, 4 * 64)]);
}

#[test]
fn end_padding_holds_a_split_childs_negative_margin_at_a_forced_break() {
    for (lead, height, padding) in [(12., 30., 4.), (5., 17., 4.), (5., 17., 0.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(20.), ColumnFill::Auto));
        tree.insert(Some(root), contained(lead));
        let mut parent = block(None);
        parent.max_size[1] = LengthValue::Px(45.);
        parent.padding[2] = LengthValue::Px(3.);
        let parent = tree.insert(Some(root), parent);
        let mut nested = block(None);
        nested.padding[2] = LengthValue::Px(padding);
        let nested = tree.insert(Some(parent), nested);
        let mut child = block(Some(height));
        child.margin[2] = LengthValue::Px(-5.);
        child.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(nested), child);
        tree.insert(Some(nested), block(Some(1.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        if padding == 0. {
            let w = 150 * 64;
            assert_eq!(
                geometry(&job, result.unwrap(), nested),
                [
                    (0, 0, 5 * 64, w, 15 * 64),
                    (1, w, 0, w, 20 * 64),
                    (2, 2 * w, 0, w, 64),
                ]
            );
        } else {
            assert_eq!(
                result,
                Err(LayoutRefusal::UnsupportedFragmentation(
                    "a box that starts beside the rest of a cut one"
                ))
            );
        }
    }
}

#[test]
fn a_float_cannot_delay_a_sibling_beside_an_overflowing_child() {
    for limit in [13., 31., 32.] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(35.));
        let parent = tree.insert(Some(root), relative_block(None, 0.));
        let mut inner = block(None);
        inner.max_size[1] = LengthValue::Px(limit);
        inner.padding[2] = LengthValue::Px(4.);
        let inner = tree.insert(Some(parent), inner);
        tree.insert(Some(inner), block(Some(10.)));
        let mut child = block(Some(30.));
        child.margin[2] = LengthValue::Px(8.);
        child.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), child);
        trailing_float(&mut tree, parent);
        let sibling = tree.insert(Some(root), contained(5.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        if limit == 32. {
            assert_eq!(
                geometry(&job, result.unwrap(), sibling),
                [(0, 450 * 64, 0, 150 * 64, 5 * 64)]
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
fn a_forced_break_cannot_hide_a_division_beside_a_following_sibling() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    let mut parent = relative_block(None, 10.);
    parent.max_size[1] = LengthValue::Px(21.);
    let parent = tree.insert(Some(root), parent);
    let mut inner = block(None);
    inner.margin[2] = LengthValue::Px(-3.);
    let inner = tree.insert(Some(parent), inner);
    tree.insert(Some(inner), block(Some(5.)));
    let mut last = contained(20.);
    last.margin[2] = LengthValue::Px(-5.);
    last.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(inner), last);
    tree.insert(Some(parent), block(Some(50.)));
    tree.insert(Some(root), contained(5.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "in-flow overflow across an exhausted maximum height"
        ))
    );
}

#[test]
fn a_forced_break_cannot_leave_a_divided_float_in_an_uncut_block() {
    for (lead, following) in [(0., false), (55., false), (0., true)] {
        let mut tree = SimpleTree::default();
        let height = if lead > 0. { 50. } else { 45. };
        let root = tree.insert(None, container(2, Some(height), ColumnFill::Auto));
        let parent = tree.insert(Some(root), relative_block(None, 0.));
        let wrapper = tree.insert(Some(parent), block(None));
        if lead > 0. {
            tree.insert(Some(wrapper), block(Some(lead)));
        }
        let host = tree.insert(Some(wrapper), block(Some(0.)));
        let mut float = block(Some(50.));
        float.float = FloatSide::Left;
        float.size[0] = LengthValue::Px(10.);
        tree.insert(Some(host), float);
        let owner = if lead > 0. || following {
            parent
        } else {
            wrapper
        };
        let mut breaker = contained(5.);
        breaker.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(owner), breaker);
        if following {
            tree.insert(Some(owner), block(Some(10.)));
        } else {
            tree.insert(Some(owner), at_static_position(5., 0.));
        }
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        assert!(matches!(
            run(&mut job, root).0,
            Err(LayoutRefusal::UnsupportedFragmentation(
                "nested float across a column end"
            ))
        ));
    }
}

#[test]
fn a_whole_float_can_overflow_only_from_its_own_column_start_or_a_fitting_margin() {
    for (lead, before, after, height, stays) in [
        (0., 5., 0., 50., true),
        (5., 1., 0., 38., true),
        (5., 1., 0., 39., false),
        (5., 0., 4., 36., true),
        (5., 0., 4., 37., false),
        (20., 3., -4., 23., true),
        (20., 3., -4., 24., false),
        (20., 0., 0., 50., false),
    ] {
        for (depth, forced) in [(3, true), (3, false), (1, true), (0, false)] {
            let mut tree = SimpleTree::default();
            let root = tree.insert(None, container(2, Some(45.), ColumnFill::Auto));
            let parent = if depth == 0 {
                root
            } else {
                tree.insert(Some(root), relative_block(None, 0.))
            };
            let mut host = parent;
            for _ in 1..depth {
                host = tree.insert(Some(host), block(None));
            }
            if lead > 0. {
                tree.insert(Some(host), block(Some(lead)));
            }
            let mut float = contained(height);
            float.float = FloatSide::Left;
            float.size[0] = LengthValue::Px(10.);
            float.margin[0] = LengthValue::Px(before);
            float.margin[2] = LengthValue::Px(after);
            let child = tree.insert(Some(host), float);
            if forced {
                let mut breaker = contained(5.);
                breaker.column_style_mut().breaks[1] = ColumnBreak::Force;
                tree.insert(Some(parent), breaker);
                tree.insert(Some(parent), block(Some(10.)));
            } else {
                tree.insert(Some(parent), block(Some(45.)));
            }
            let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
            let result = run(&mut job, root).0;
            if depth <= 1 && lead + before + height > 45. {
                assert_eq!(
                    result,
                    Err(LayoutRefusal::UnsupportedFragmentation(
                        "a float across a column boundary"
                    ))
                );
            } else if stays {
                let y = (lead + before) as i32 * 64;
                assert_eq!(
                    geometry(&job, result.unwrap(), child),
                    [(0, 0, y, 10 * 64, height as i32 * 64)]
                );
            } else {
                assert_eq!(
                    result,
                    Err(LayoutRefusal::UnsupportedFragmentation(
                        "nested float across a column end"
                    ))
                );
            }
        }
    }
}

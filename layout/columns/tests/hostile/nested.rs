use super::*;

fn nested_position() -> BoxStyle {
    let mut absolute = block(Some(2.));
    absolute.position = Position::Absolute;
    absolute.size[0] = LengthValue::Px(10.);
    absolute
}

#[test]
fn balancing_a_nested_limit_spends_the_gap_before_the_moved_child() {
    for (fill, positioned, span) in [
        (ColumnFill::Balance, false, false),
        (ColumnFill::Balance, true, false),
        (ColumnFill::Balance, false, true),
        (ColumnFill::Auto, false, true),
    ] {
        let mut tree = SimpleTree::default();
        let mut columns = container(2, None, fill);
        columns.position = Position::Relative;
        let root = tree.insert(None, columns);
        tree.insert(Some(root), contained(5.));
        let outer = tree.insert(Some(root), block(None));
        let mut capped = block(None);
        capped.padding[0] = LengthValue::Px(1.);
        capped.padding[2] = LengthValue::Px(4.);
        capped.max_size[1] = LengthValue::Px(13.);
        let capped = tree.insert(Some(outer), capped);
        tree.insert(Some(capped), contained(5.));
        let whole = tree.insert(Some(capped), contained(6.));
        if positioned {
            tree.insert(Some(outer), nested_position());
        }
        let next = tree.insert(Some(outer), block(Some(2.)));
        tree.insert(Some(outer), contained(12.));
        let span = span.then(|| {
            let mut style = block(Some(2.));
            style.column_style_mut().spans_all = true;
            tree.insert(Some(root), style)
        });
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        if positioned {
            assert_eq!(
                result,
                Err(LayoutRefusal::UnsupportedFragmentation(
                    "static position of a nested box or subtree past the first column"
                ))
            );
        } else {
            let id = result.unwrap();
            let w = 300 * 64;
            let row = 19 * 64 + 32;
            let height = if let Some(span) = span {
                assert_eq!(geometry(&job, id, span), [(0, 0, row, 2 * w, 2 * 64)]);
                row + 2 * 64
            } else {
                row
            };
            assert_eq!(geometry(&job, id, root), [(0, 0, 0, 2 * w, height)]);
            assert_eq!(
                geometry(&job, id, capped),
                [(0, 0, 5 * 64, w, 14 * 64 + 32), (1, w, 0, w, 3 * 64 + 32)]
            );
            assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 6 * 64)]);
            assert_eq!(geometry(&job, id, next), [(0, w, 3 * 64 + 32, w, 2 * 64)]);
        }
    }
}

#[test]
fn balancing_a_nested_limit_tries_the_last_child_before_the_enclosing_padding() {
    for (limit, positioned, row) in [(24., false, 31), (27., true, 35)] {
        let mut tree = SimpleTree::default();
        let mut columns = container(3, None, ColumnFill::Balance);
        columns.position = Position::Relative;
        let root = tree.insert(None, columns);
        tree.insert(Some(root), contained(12.));
        let mut padded = block(None);
        padded.padding[2] = LengthValue::Px(2.);
        let outer = tree.insert(Some(root), padded.clone());
        let parent = tree.insert(Some(outer), padded);
        let mut capped = block(None);
        capped.max_size[1] = LengthValue::Px(limit);
        let capped = tree.insert(Some(parent), capped);
        tree.insert(Some(capped), contained(5.));
        let whole = tree.insert(Some(capped), contained(16.));
        let position = positioned.then(|| tree.insert(Some(parent), nested_position()));
        let next = tree.insert(Some(parent), contained(25.));
        let last = tree.insert(Some(parent), contained(6.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 3 * w, row * 64)]);
        if let Some(node) = position {
            assert_eq!(geometry(&job, id, node), [(0, 0, 33 * 64, 10 * 64, 2 * 64)]);
            assert_eq!(geometry(&job, id, whole), [(0, 0, 17 * 64, w, 16 * 64)]);
            assert_eq!(geometry(&job, id, next), [(0, w, 0, w, 25 * 64)]);
            assert_eq!(geometry(&job, id, last), [(0, w, 25 * 64, w, 6 * 64)]);
        } else {
            assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 16 * 64)]);
            assert_eq!(geometry(&job, id, next), [(0, w, 5 * 64, w, 25 * 64)]);
            assert_eq!(geometry(&job, id, last), [(0, 2 * w, 0, w, 6 * 64)]);
        }
    }
}

#[test]
fn balancing_a_nested_limit_keeps_the_margin_before_the_moved_child() {
    for (padding, row, first_height, last_height) in [
        (0., 25 * 64, 13 * 64, 12 * 64),
        (1., 25 * 64 + 22, 9 * 64 + 22, 13 * 64),
        (2., 25 * 64 + 43, 9 * 64 + 43, 14 * 64),
        (4., 27 * 64, 11 * 64, 16 * 64),
    ] {
        let mut tree = SimpleTree::default();
        let mut columns = container(3, None, ColumnFill::Balance);
        columns.position = Position::Relative;
        let root = tree.insert(None, columns);
        tree.insert(Some(root), contained(12.));
        let mut padded = block(None);
        padded.padding[2] = LengthValue::Px(2.);
        let outer = tree.insert(Some(root), padded.clone());
        let parent = tree.insert(Some(outer), padded);
        let mut capped = block(None);
        capped.padding[0] = LengthValue::Px(1.);
        capped.padding[2] = LengthValue::Px(padding);
        capped.max_size[1] = LengthValue::Px(24.);
        let capped = tree.insert(Some(parent), capped);
        let mut first = block(Some(5.));
        first.margin[2] = LengthValue::Px(-4.);
        tree.insert(Some(capped), first);
        let whole = tree.insert(Some(capped), contained(12.));
        let mut next = block(Some(25.));
        next.margin[0] = LengthValue::Px(2.);
        let next = tree.insert(Some(parent), next);
        tree.insert(Some(parent), contained(6.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 3 * w, row)]);
        assert_eq!(
            geometry(&job, id, capped),
            [(0, 0, 12 * 64, w, first_height), (1, w, 0, w, last_height)]
        );
        assert_eq!(
            geometry(&job, id, outer)[0],
            (0, 0, 12 * 64, w, first_height)
        );
        assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 12 * 64)]);
        let y = last_height + 2 * 64;
        let taken = row - y;
        assert_eq!(
            geometry(&job, id, next),
            [(0, w, y, w, taken), (1, 2 * w, 0, w, 25 * 64 - taken)]
        );
    }
}

#[test]
fn a_divided_leaf_keeps_the_overlap_in_its_continuation() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(17.));
    let mut padded = block(None);
    padded.padding[2] = LengthValue::Px(2.);
    let outer = tree.insert(Some(root), padded.clone());
    let parent = tree.insert(Some(outer), padded);
    let mut capped = block(None);
    capped.padding[2] = LengthValue::Px(4.);
    capped.max_size[1] = LengthValue::Px(30.);
    let capped = tree.insert(Some(parent), capped);
    let mut leaf = block(Some(5.));
    leaf.margin[2] = LengthValue::Px(-4.);
    let leaf = tree.insert(Some(capped), leaf);
    let whole = tree.insert(Some(capped), contained(15.));
    let mut next = contained(10.);
    next.margin[0] = LengthValue::Px(2.);
    tree.insert(Some(parent), next);
    tree.insert(Some(parent), contained(6.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, 20 * 64)]);
    assert_eq!(
        geometry(&job, id, leaf),
        [(0, 0, 17 * 64, w, 3 * 64), (1, w, 0, w, 2 * 64)]
    );
    assert_eq!(geometry(&job, id, whole), [(0, w, -2 * 64, w, 15 * 64)]);
}

#[test]
fn a_new_block_in_a_resumed_parent_can_defer_its_end_padding() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let parent = tree.insert(Some(root), block(None));
    tree.insert(Some(parent), contained(15.));
    let mut capped = block(None);
    capped.max_size[1] = LengthValue::Px(22.);
    capped.padding[2] = LengthValue::Px(5.);
    let capped = tree.insert(Some(parent), capped);
    tree.insert(Some(capped), contained(15.));
    let whole = tree.insert(Some(capped), contained(8.));
    let next = tree.insert(Some(parent), block(Some(20.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 3 * w, 24 * 64)]);
    assert_eq!(
        geometry(&job, id, capped),
        [(0, w, 0, w, 24 * 64), (1, 2 * w, 0, w, 3 * 64)]
    );
    assert_eq!(geometry(&job, id, whole), [(0, 2 * w, 0, w, 8 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, 2 * w, 3 * 64, w, 20 * 64)]);
}

#[test]
fn a_block_lifted_across_the_column_start_keeps_its_earlier_break() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let parent = tree.insert(Some(root), block(None));
    tree.insert(Some(parent), contained(9.));
    let mut capped = block(None);
    capped.max_size[1] = LengthValue::Px(29.);
    capped.padding[2] = LengthValue::Px(7.);
    capped.margin[0] = LengthValue::Px(-1.);
    let capped = tree.insert(Some(parent), capped);
    tree.insert(Some(capped), contained(18.));
    let whole = tree.insert(Some(capped), contained(8.));
    let next = tree.insert(Some(parent), contained(12.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 3 * w, 26 * 64)]);
    assert_eq!(
        geometry(&job, id, capped),
        [(0, 0, 8 * 64, w, 18 * 64), (1, w, 0, w, 15 * 64)]
    );
    assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 8 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, 2 * w, 0, w, 12 * 64)]);
}

#[test]
fn a_block_above_the_first_column_can_still_defer_its_end_padding() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let parent = tree.insert(Some(root), block(None));
    tree.insert(Some(parent), contained(3.));
    let mut padded = block(None);
    padded.padding[2] = LengthValue::Px(7.);
    padded.margin[0] = LengthValue::Px(-6.);
    let padded = tree.insert(Some(parent), padded);
    tree.insert(Some(padded), contained(17.));
    let whole = tree.insert(Some(padded), contained(4.));
    let next = tree.insert(Some(parent), block(Some(28.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 3 * w, 21 * 64)]);
    assert_eq!(
        geometry(&job, id, padded),
        [(0, 0, -3 * 64, w, 24 * 64), (1, w, 0, w, 11 * 64)]
    );
    assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 4 * 64)]);
    assert_eq!(
        geometry(&job, id, next),
        [(0, w, 11 * 64, w, 10 * 64), (1, 2 * w, 0, w, 18 * 64)]
    );
}

#[test]
fn a_whole_sibling_lifted_above_the_column_stays_with_the_preceding_leaf() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, None, ColumnFill::Balance));
    let mut padded = block(None);
    padded.padding[2] = LengthValue::Px(1.);
    let parent = tree.insert(Some(root), padded);
    let mut first = block(Some(11.));
    first.margin[2] = LengthValue::Px(-13.);
    tree.insert(Some(parent), first);
    let whole = tree.insert(Some(parent), contained(1.));
    let mut next = contained(20.);
    next.margin[0] = LengthValue::Px(1.);
    let next = tree.insert(Some(root), next);
    let last = tree.insert(Some(root), contained(2.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 2 * w, 22 * 64)]);
    assert_eq!(geometry(&job, id, parent), [(0, 0, 0, w, 64)]);
    assert_eq!(geometry(&job, id, whole), [(0, 0, -2 * 64, w, 64)]);
    assert_eq!(geometry(&job, id, next), [(0, 0, 2 * 64, w, 20 * 64)]);
    assert_eq!(geometry(&job, id, last), [(0, w, 0, w, 2 * 64)]);
}

#[test]
fn a_lifted_child_under_a_maximum_keeps_the_room_for_its_end_padding() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut padded = block(None);
    padded.padding[2] = LengthValue::Px(9.);
    padded.max_size[1] = LengthValue::Px(15.);
    let parent = tree.insert(Some(root), padded);
    let mut first = block(Some(6.));
    first.margin[2] = LengthValue::Px(-8.);
    tree.insert(Some(parent), first);
    let whole = tree.insert(Some(parent), contained(6.));
    let next = tree.insert(Some(root), block(Some(20.)));
    tree.insert(Some(root), contained(5.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 3 * w, 13 * 64)]);
    assert_eq!(geometry(&job, id, whole), [(0, 0, -2 * 64, w, 6 * 64)]);
    assert_eq!(
        geometry(&job, id, next),
        [(0, w, 0, w, 13 * 64), (1, 2 * w, 0, w, 7 * 64)]
    );
}

#[test]
fn a_forced_break_before_a_static_position_discards_the_positive_end_margin() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
    let parent = tree.insert(Some(root), relative_block(None, 5.));
    let mut first = contained(26.);
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    first.margin[2] = LengthValue::Px(3.);
    tree.insert(Some(parent), first);
    let position = tree.insert(Some(parent), at_static_position(5., 0.));
    let mut next = contained(5.);
    next.margin[0] = LengthValue::Px(2.);
    let next = tree.insert(Some(root), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 0, w, 26 * 64), (1, w, 0, w, 5 * 64)]
    );
    assert_eq!(geometry(&job, id, position), [(0, w, 0, 20 * 64, 5 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, w, 7 * 64, w, 5 * 64)]);
}

#[test]
fn a_negative_end_margin_lifts_the_start_of_deferred_padding() {
    for (height, margin, edge, first, following, next_margin, maximum) in [
        (26, -10, 1, 16, 10, 0, LengthValue::Auto),
        (25, -5, 8, 20, 15, -2, LengthValue::Px(48.)),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(15.), ColumnFill::Auto));
        let mut wrapper = relative_block(None, 0.);
        wrapper.max_size[1] = maximum;
        let outer = tree.insert(Some(root), wrapper);
        let middle = tree.insert(Some(outer), block(None));
        let mut padded = block(None);
        padded.padding[2] = LengthValue::Px(edge as f32);
        let inner = tree.insert(Some(middle), padded);
        let mut whole = contained(height as f32);
        whole.margin[2] = LengthValue::Px(margin as f32);
        whole.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), whole);
        let position = tree.insert(Some(inner), at_static_position(5., 0.));
        let mut next = contained(following as f32);
        next.margin[0] = LengthValue::Px(next_margin as f32);
        let next = tree.insert(Some(root), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        for node in [inner, middle, outer] {
            assert_eq!(
                geometry(&job, id, node),
                [(0, 0, 0, w, first * 64), (1, w, 0, w, edge * 64)]
            );
        }
        assert_eq!(geometry(&job, id, position), [(0, w, 0, 20 * 64, 5 * 64)]);
        let (x, y) = if following == 15 { (2 * w, 0) } else { (w, 64) };
        assert_eq!(geometry(&job, id, next), [(0, x, y, w, following * 64)]);
    }
}

#[test]
fn a_padded_block_keeps_only_its_remaining_height_beside_a_whole_child() {
    use LengthValue::{Auto, Percent, Px};
    let w = 300 * 64;
    for (by_width, height, maximum, outer, remaining, tail) in [
        (false, Auto, Auto, 30, 9, (w, 22)),
        (true, Auto, Auto, 30, 9, (w, 22)),
        (false, Percent(1.), Auto, 30, 9, (w, 22)),
        (true, Auto, Percent(1.), 30, 9, (w, 22)),
        (false, Px(39.), Auto, 39, 9, (w, 22)),
        (false, Px(26.), Auto, 26, 13, (2 * w, 0)),
        (true, Auto, Px(26.), 26, 13, (2 * w, 0)),
    ] {
        let mut tree = SimpleTree::default();
        let mut columns = container(2, None, ColumnFill::Balance);
        columns.size[1] = height;
        columns.max_size[1] = maximum;
        if by_width {
            columns.column_style_mut().count = None;
            columns.column_style_mut().width = Some(LayoutUnit::from_raw(w));
        }
        let root = tree.insert(None, columns);
        tree.insert(Some(root), contained(6.));
        let mut capped = block(None);
        capped.max_size[1] = LengthValue::Px(31.);
        capped.padding[2] = LengthValue::Px(2.);
        let parent = tree.insert(Some(root), capped);
        tree.insert(Some(parent), block(Some(6.)));
        let whole = tree.insert(Some(parent), contained(25.));
        let next = tree.insert(Some(root), contained(13.));
        let last = tree.insert(Some(root), contained(8.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let first = 33 - remaining;
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 2 * w, outer * 64)]);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 6 * 64, w, first * 64), (1, w, 0, w, remaining * 64)]
        );
        assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 25 * 64)]);
        assert_eq!(
            geometry(&job, id, next),
            [(0, w, remaining * 64, w, 13 * 64)]
        );
        assert_eq!(
            geometry(&job, id, last),
            [(0, tail.0, tail.1 * 64, w, 8 * 64)]
        );
    }
}

fn flex_registry() -> SolverRegistry {
    let mut solvers = registry();
    exact_layout_flex::register_flex(&mut solvers);
    solvers
}

fn spanner(tree: &mut SimpleTree, parent: NodeKey) -> NodeKey {
    let mut span = block(None);
    span.column_style_mut().spans_all = true;
    tree.insert(Some(parent), span)
}

#[test]
fn a_forced_break_in_a_flex_item_balances_before_a_spanner() {
    for fill in [ColumnFill::Auto, ColumnFill::Balance] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, block(None));
        let mut flex = block(None);
        flex.display = Display::Flex;
        flex.size[0] = LengthValue::Px(200.);
        let parent = tree.insert(Some(root), flex);
        let mut columns = container(2, None, fill);
        columns.size[0] = LengthValue::Px(200.);
        let row = tree.insert(Some(parent), columns);
        let inner = tree.insert(Some(row), block(None));
        let mut first = block(Some(20.));
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), first);
        let last = tree.insert(Some(inner), block(Some(20.)));
        let span = spanner(&mut tree, row);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, flex_registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(geometry(&job, id, row), [(0, 0, 0, 200 * 64, 20 * 64)]);
        assert_eq!(
            geometry(&job, id, last),
            [(0, 100 * 64, 0, 100 * 64, 20 * 64)]
        );
        assert_eq!(geometry(&job, id, span), [(0, 0, 20 * 64, 200 * 64, 0)]);
    }
}

#[test]
fn a_parallel_flex_row_split_after_a_margin_is_refused_before_a_spanner() {
    for fill in [ColumnFill::Auto, ColumnFill::Balance] {
        for height in [Some(100.), None] {
            let mut tree = SimpleTree::default();
            let mut columns = container(2, height, fill);
            columns.size[0] = LengthValue::Px(200.);
            let root = tree.insert(None, columns);
            let mut flex = block(Some(60.));
            flex.display = Display::Flex;
            flex.margin[0] = LengthValue::Px(10.);
            let row = tree.insert(Some(root), flex);
            for _ in 0..2 {
                let mut item = block(Some(60.));
                item.size[0] = LengthValue::Px(50.);
                tree.insert(Some(row), item);
            }
            spanner(&mut tree, root);
            let mut job = LayoutReleases::default().into_job(1, 1, tree, flex_registry());
            assert_eq!(
                run(&mut job, root).0,
                Err(LayoutRefusal::UnsupportedFragmentation(
                    "balanced parallel row divided after its leading margin"
                ))
            );
        }
    }
}

#[test]
fn a_margin_can_fill_the_first_column_before_a_spanner_in_either_fill_mode() {
    for fill in [ColumnFill::Auto, ColumnFill::Balance] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, Some(12.), fill));
        let mut empty = contained(0.);
        empty.margin[0] = LengthValue::Px(30.);
        let empty = tree.insert(Some(root), empty);
        let inner = tree.insert(Some(empty), block(Some(2.)));
        let mut span = block(Some(3.));
        span.column_style_mut().spans_all = true;
        let span = tree.insert(Some(root), span);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 300 * 64;
        assert_eq!(geometry(&job, id, empty), [(0, w, 0, w, 0)]);
        assert_eq!(geometry(&job, id, inner), [(0, w, 0, w, 2 * 64)]);
        assert_eq!(geometry(&job, id, span), [(0, 0, 12 * 64, 2 * w, 3 * 64)]);
    }
}

#[test]
fn an_oversized_resumed_child_cannot_take_its_parents_padding_into_overflow() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(16.), ColumnFill::Balance));
    let mut parent = relative_block(None, 4.);
    parent.max_size[1] = LengthValue::Px(35.);
    let parent = tree.insert(Some(root), parent);
    let mut leaf = block(Some(7.));
    leaf.margin[2] = LengthValue::Px(-5.);
    tree.insert(Some(parent), leaf);
    tree.insert(Some(parent), contained(20.));
    tree.insert(Some(root), block(Some(14.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "uncut overflow inside a resumed column block"
        ))
    );
}

#[test]
fn an_absolute_child_before_a_whole_leaf_keeps_the_break_in_flow_order() {
    for fill in [ColumnFill::Auto, ColumnFill::Balance] {
        let mut tree = SimpleTree::default();
        let height = (fill == ColumnFill::Auto).then_some(16.);
        let root = tree.insert(None, container(2, height, fill));
        let mut parent = relative_block(None, 4.);
        parent.max_size[1] = LengthValue::Px(24.);
        let parent = tree.insert(Some(root), parent);
        let mut absolute = from_top(2., 0., 0.);
        absolute.size[0] = LengthValue::Px(10.);
        let absolute = tree.insert(Some(parent), absolute);
        let mut leaf = block(Some(10.));
        leaf.margin[2] = LengthValue::Px(-4.);
        tree.insert(Some(parent), leaf);
        let whole = tree.insert(Some(parent), contained(12.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        if fill == ColumnFill::Auto {
            assert_eq!(
                result,
                Err(LayoutRefusal::UnsupportedFragmentation(
                    "a negative margin before a moved child in a padded column block"
                ))
            );
        } else {
            let id = result.unwrap();
            let w = 300 * 64;
            assert_eq!(
                geometry(&job, id, parent),
                [(0, 0, 0, w, 12 * 64), (1, w, 0, w, 16 * 64)]
            );
            assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 12 * 64)]);
            assert_eq!(geometry(&job, id, absolute), [(0, 0, 0, 10 * 64, 2 * 64)]);
        }
    }
}

#[test]
fn the_first_whole_child_keeps_its_negative_end_margin_at_a_balanced_break() {
    for (height, pad, maximum, first, margin, last, before, after) in [
        (None, 2., 15., 4., -2., 3., 3, 5),
        (Some(30.), 4., 7., 5., -5., 4., 4, 7),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, height, ColumnFill::Balance));
        let mut parent = relative_block(None, pad);
        parent.max_size[1] = LengthValue::Px(maximum);
        let parent = tree.insert(Some(root), parent);
        let mut absolute = from_top(2., 0., 0.);
        absolute.size[0] = LengthValue::Px(10.);
        tree.insert(Some(parent), absolute);
        let mut leaf = contained(first);
        leaf.margin[2] = LengthValue::Px(margin);
        let earlier = tree.insert(Some(parent), leaf);
        let later = tree.insert(Some(parent), contained(last));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 0, w, before * 64), (1, w, 0, w, after * 64)]
        );
        assert_eq!(
            geometry(&job, id, earlier),
            [(0, 0, 0, w, first as i32 * 64)]
        );
        assert_eq!(geometry(&job, id, later), [(0, w, 0, w, last as i32 * 64)]);
    }
}

#[test]
fn a_padded_block_must_resolve_the_overlap_before_raising_the_balancing_floor() {
    for (count, height, maximum, pad, first, margin, last, fits) in [
        (3, None, 15., 7., 10., -4., 7., false),
        (4, Some(15.), 35., 38., 34., -2., 1., false),
        (3, Some(10.), 10., 10., 10., -6., 6., true),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, height, ColumnFill::Balance));
        let mut parent = relative_block(None, pad);
        parent.max_size[1] = LengthValue::Px(maximum);
        let parent = tree.insert(Some(root), parent);
        let mut leaf = block(Some(first));
        leaf.margin[2] = LengthValue::Px(margin);
        let earlier = tree.insert(Some(parent), leaf);
        let later = tree.insert(Some(parent), contained(last));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        if fits {
            let id = result.unwrap();
            let w = 200 * 64;
            assert_eq!(
                geometry(&job, id, parent),
                [(0, 0, 0, w, 10 * 64), (1, w, 0, w, 10 * 64)]
            );
            assert_eq!(geometry(&job, id, earlier), [(0, 0, 0, w, 10 * 64)]);
            assert_eq!(geometry(&job, id, later), [(0, w, 0, w, 6 * 64)]);
        } else {
            assert_eq!(
                result,
                Err(LayoutRefusal::UnsupportedFragmentation(
                    "overlap across the first share of a padded block"
                ))
            );
        }
    }
}

#[test]
fn a_soft_break_before_a_padded_block_discards_its_negative_margin() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(7.));
    let mut padded = block(None);
    padded.margin[0] = LengthValue::Px(-1.);
    padded.padding[0] = LengthValue::Px(1.);
    padded.padding[2] = LengthValue::Px(3.);
    let parent = tree.insert(Some(root), padded);
    let first = tree.insert(Some(parent), contained(9.));
    let last = tree.insert(Some(parent), contained(2.));
    tree.insert(Some(root), block(Some(18.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, 12 * 64)]);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, w, 0, w, 12 * 64), (1, 2 * w, 0, w, 5 * 64)]
    );
    assert_eq!(geometry(&job, id, first), [(0, w, 64, w, 9 * 64)]);
    assert_eq!(geometry(&job, id, last), [(0, 2 * w, 0, w, 2 * 64)]);
}

#[test]
fn a_lifted_block_can_split_its_first_leaf_before_the_whole_child() {
    for (count, lead, margin, pad, first, last, tail, height, slice) in [
        (4, 10., -2., 8., 7, 3, block(Some(16.)), 14, 2),
        (3, 18., -1., 3., 2, 17, contained(8.), 22, 1),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(lead));
        let mut padded = block(None);
        padded.margin[0] = LengthValue::Px(margin);
        padded.padding[0] = LengthValue::Px(4.);
        padded.padding[2] = LengthValue::Px(pad);
        let parent = tree.insert(Some(root), padded);
        let leaf = tree.insert(Some(parent), block(Some(first as f32)));
        let whole = tree.insert(Some(parent), contained(last as f32));
        tree.insert(Some(root), tail);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, height * 64)]);
        assert_eq!(
            geometry(&job, id, leaf),
            [
                (0, 0, (height - slice) * 64, w, slice * 64),
                (1, w, 0, w, (first - slice) * 64),
            ]
        );
        let (x, y) = if count == 4 { (2 * w, 0) } else { (w, 64) };
        assert_eq!(geometry(&job, id, whole), [(0, x, y, w, last * 64)]);
    }
}

#[test]
fn a_fully_overlapping_start_edge_leaves_the_leaf_in_the_first_column() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(20.));
    let mut padded = block(None);
    padded.margin[0] = LengthValue::Px(-1.);
    padded.padding[0] = LengthValue::Px(1.);
    padded.padding[2] = LengthValue::Px(1.);
    let parent = tree.insert(Some(root), padded);
    let leaf = tree.insert(Some(parent), block(Some(3.)));
    let whole = tree.insert(Some(parent), contained(19.));
    tree.insert(Some(root), block(Some(9.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 3 * w, 23 * 64)]);
    assert_eq!(geometry(&job, id, leaf), [(0, 0, 20 * 64, w, 3 * 64)]);
    assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 19 * 64)]);
}

#[test]
fn equal_block_edges_can_leave_room_for_a_break_inside_a_lifted_leaf() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    tree.insert(Some(root), contained(14.));
    let mut padded = block(None);
    padded.margin[0] = LengthValue::Px(-6.);
    padded.padding[0] = LengthValue::Px(9.);
    padded.padding[2] = LengthValue::Px(9.);
    let parent = tree.insert(Some(root), padded);
    let leaf = tree.insert(Some(parent), block(Some(11.)));
    let whole = tree.insert(Some(parent), contained(4.));
    tree.insert(Some(root), block(Some(10.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 3 * w, 21 * 64)]);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 8 * 64, w, 13 * 64), (1, w, 0, w, 20 * 64)]
    );
    assert_eq!(
        geometry(&job, id, leaf),
        [(0, 0, 17 * 64, w, 4 * 64), (1, w, 0, w, 7 * 64)]
    );
    assert_eq!(geometry(&job, id, whole), [(0, w, 7 * 64, w, 4 * 64)]);
}

#[test]
fn a_lifted_leaf_stays_beside_the_previous_sibling_when_its_whole_sibling_moves() {
    for (count, previous, top, tail, height, x) in [
        (3, contained(12.), 0, 1., 12, 0),
        (4, block(Some(25.)), 4, 5., 13, 150),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        tree.insert(Some(root), previous);
        let mut padded = block(None);
        padded.margin[0] = LengthValue::Px(-11.);
        padded.padding[0] = LengthValue::Px(top as f32);
        padded.padding[2] = LengthValue::Px(8.);
        let parent = tree.insert(Some(root), padded);
        let leaf = tree.insert(Some(parent), block(Some(6.)));
        let whole = tree.insert(Some(parent), contained(3.));
        tree.insert(Some(root), contained(tail));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        let x = x * 64;
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 600 * 64, height * 64)]);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, x, 64, w, (height - 1) * 64), (1, x + w, 0, w, 11 * 64)]
        );
        assert_eq!(
            geometry(&job, id, leaf),
            [(0, x, (1 + top) * 64, w, 6 * 64)]
        );
        assert_eq!(geometry(&job, id, whole), [(0, x + w, 0, w, 3 * 64)]);
    }
}

#[test]
fn the_last_slice_of_a_divided_leaf_can_share_a_column_with_a_lifted_whole_child() {
    for (lead, margin, top, bottom, first, last, tail, height) in [
        (17, -11, 0, 8, 2, 12, 12, 16),
        (27, -20, 5, 12, 2, 16, 8, 22),
        (15, -24, 3, 12, 5, 15, 7, 14),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, None, ColumnFill::Balance));
        let previous = tree.insert(Some(root), block(Some(lead as f32)));
        let mut padded = block(None);
        padded.margin[0] = LengthValue::Px(margin as f32);
        padded.padding[0] = LengthValue::Px(top as f32);
        padded.padding[2] = LengthValue::Px(bottom as f32);
        let parent = tree.insert(Some(root), padded);
        tree.insert(Some(parent), contained(first as f32));
        let whole = tree.insert(Some(parent), contained(last as f32));
        let next = tree.insert(Some(root), contained(tail as f32));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        let continued = lead - height;
        let y = continued + margin;
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, height * 64)]);
        assert_eq!(
            geometry(&job, id, previous),
            [(0, 0, 0, w, height * 64), (1, w, 0, w, continued * 64)]
        );
        assert_eq!(
            geometry(&job, id, parent),
            [(0, w, y * 64, w, (top + first + last + bottom) * 64)]
        );
        assert_eq!(
            geometry(&job, id, whole),
            [(0, w, (y + top + first) * 64, w, last * 64)]
        );
        assert_eq!(geometry(&job, id, next), [(0, 2 * w, 0, w, tail * 64)]);
    }
}

#[test]
fn a_lifted_whole_child_can_start_at_the_origin_of_the_previous_leafs_last_slice() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(5, None, ColumnFill::Balance));
    let previous = tree.insert(Some(root), block(Some(31.)));
    let mut padded = block(None);
    padded.margin[0] = LengthValue::Px(-17.);
    padded.padding[2] = LengthValue::Px(13.);
    let parent = tree.insert(Some(root), padded);
    tree.insert(Some(parent), block(Some(2.)));
    let whole = tree.insert(Some(parent), contained(16.));
    let tail = tree.insert(Some(root), block(Some(23.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 120 * 64;
    assert_eq!(geometry(&job, id, root), [(0, 0, 0, 5 * w, 25 * 64)]);
    assert_eq!(
        geometry(&job, id, previous),
        [(0, 0, 0, w, 25 * 64), (1, w, 0, w, 6 * 64)]
    );
    assert_eq!(geometry(&job, id, whole), [(0, w, -9 * 64, w, 16 * 64)]);
    assert_eq!(
        geometry(&job, id, tail),
        [(0, w, 20 * 64, w, 5 * 64), (1, 2 * w, 0, w, 18 * 64)]
    );
}

#[test]
fn a_block_starting_above_the_row_can_keep_its_first_leaf_beside_an_unsplit_sibling() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), block(Some(16.)));
    let mut padded = block(None);
    padded.margin[0] = LengthValue::Px(-20.);
    padded.padding[0] = LengthValue::Px(5.);
    padded.padding[2] = LengthValue::Px(12.);
    let parent = tree.insert(Some(root), padded);
    let leaf = tree.insert(Some(parent), block(Some(2.)));
    let whole = tree.insert(Some(parent), contained(16.));
    tree.insert(Some(root), contained(8.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, -4 * 64, w, 32 * 64), (1, w, 0, w, 28 * 64)]
    );
    assert_eq!(geometry(&job, id, leaf), [(0, 0, 64, w, 2 * 64)]);
    assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 16 * 64)]);
}

#[test]
fn a_short_sibling_can_leave_the_overlap_across_the_first_share() {
    for (count, leading, pad, max, divides) in [
        (1, 0., 7., 15., true),
        (2, 0., 7., 15., true),
        (1, 1., 9., 13., true),
        (2, 1., 7., 15., false),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        for _ in 0..count {
            tree.insert(Some(root), block(Some(leading)));
        }
        let mut parent = relative_block(None, pad);
        parent.max_size[1] = LengthValue::Px(max);
        let parent = tree.insert(Some(root), parent);
        let mut leaf = block(Some(10.));
        leaf.margin[2] = LengthValue::Px(-4.);
        tree.insert(Some(parent), leaf);
        let whole = tree.insert(Some(parent), contained(7.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        if divides {
            assert_eq!(
                result,
                Err(LayoutRefusal::UnsupportedFragmentation(
                    "overlap across the first share of a padded block"
                ))
            );
        } else {
            let id = result.unwrap();
            let w = 200 * 64;
            assert_eq!(geometry(&job, id, root), [(0, 0, 0, 3 * w, 14 * 64)]);
            assert_eq!(
                geometry(&job, id, parent),
                [(0, 0, 2 * 64, w, 8 * 64), (1, w, 0, w, 14 * 64)]
            );
            assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 7 * 64)]);
        }
    }
}

#[test]
fn a_shortened_fit_edge_preserves_the_start_of_a_sibling_when_balancing() {
    for wrapped in [false, true] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(12.), ColumnFill::Balance));
        let owner = if wrapped {
            tree.insert(Some(root), block(None))
        } else {
            root
        };
        let previous = tree.insert(Some(owner), contained(20.));
        let mut padded = block(None);
        padded.margin[0] = LengthValue::Px(-10.);
        padded.padding[0] = LengthValue::Px(1.);
        padded.padding[2] = LengthValue::Px(3.);
        let parent = tree.insert(Some(root), padded);
        let first = tree.insert(Some(parent), contained(9.));
        let last = tree.insert(Some(parent), contained(2.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(geometry(&job, id, previous), [(0, 0, 0, w, 20 * 64)]);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, w, 0, w, 12 * 64), (1, 2 * w, 0, w, 5 * 64)]
        );
        assert_eq!(geometry(&job, id, first), [(0, w, 64, w, 9 * 64)]);
        assert_eq!(geometry(&job, id, last), [(0, 2 * w, 0, w, 2 * 64)]);
    }
}

#[test]
fn a_forced_break_before_a_float_reaches_the_bottom_of_the_whole_child() {
    for (height, margin) in [(16, 8.), (20, 8.), (30, 0.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(15.), ColumnFill::Auto));
        let mut padded = block(None);
        padded.padding[2] = LengthValue::Px(3.);
        let parent = tree.insert(Some(root), padded);
        let wrapper = tree.insert(Some(parent), block(None));
        let mut whole = contained(height as f32);
        whole.margin[2] = LengthValue::Px(margin);
        whole.column_style_mut().breaks[1] = ColumnBreak::Force;
        let whole = tree.insert(Some(wrapper), whole);
        let mut float = block(Some(4.));
        float.size[0] = LengthValue::Px(22.);
        float.float = FloatSide::Left;
        let float = tree.insert(Some(parent), float);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 0, w, height * 64), (1, w, 0, w, 3 * 64)]
        );
        for node in [wrapper, whole] {
            assert_eq!(geometry(&job, id, node), [(0, 0, 0, w, height * 64)]);
        }
        assert_eq!(geometry(&job, id, float), [(0, w, 0, 22 * 64, 4 * 64)]);
    }
}

#[test]
fn a_trailing_absolute_needs_its_own_origin_across_a_negative_break_margin() {
    for parent_positions in [false, true] {
        for fill in [ColumnFill::Auto, ColumnFill::Balance] {
            let mut tree = SimpleTree::default();
            let height = (fill == ColumnFill::Auto).then_some(16.);
            let mut columns = container(2, height, fill);
            let mut parent = block(None);
            if parent_positions {
                parent.position = Position::Relative;
            } else {
                columns.position = Position::Relative;
            }
            let root = tree.insert(None, columns);
            parent.padding[2] = LengthValue::Px(4.);
            parent.max_size[1] = LengthValue::Px(24.);
            let parent = tree.insert(Some(root), parent);
            let mut leaf = block(Some(10.));
            leaf.margin[2] = LengthValue::Px(-4.);
            tree.insert(Some(parent), leaf);
            tree.insert(Some(parent), contained(12.));
            let mut absolute = from_top(2., 0., 0.);
            absolute.size[0] = LengthValue::Px(10.);
            tree.insert(Some(parent), absolute);
            let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
            assert_eq!(
                run(&mut job, root).0,
                Err(LayoutRefusal::UnsupportedFragmentation(
                    "a negative margin before a moved child in a padded column block"
                ))
            );
        }
    }
}

#[test]
fn a_soft_break_after_a_wrapped_whole_child_discards_the_lift() {
    for (fill, height, lead, lift, start, end) in [
        (ColumnFill::Auto, 10, 20., 12., 1, 3),
        (ColumnFill::Balance, 16, 12., 4., 6, 2),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, Some(height as f32), fill));
        let wrapper = tree.insert(Some(root), block(None));
        tree.insert(Some(wrapper), contained(lead));
        let float = (fill == ColumnFill::Balance).then(|| {
            let mut float = block(Some(3.));
            float.size[0] = LengthValue::Px(20.);
            float.float = FloatSide::Left;
            tree.insert(Some(root), float)
        });
        let mut padded = block(None);
        padded.margin[0] = LengthValue::Px(-lift);
        padded.padding[0] = LengthValue::Px(start as f32);
        padded.padding[2] = LengthValue::Px(end as f32);
        let parent = tree.insert(Some(root), padded);
        let first = tree.insert(Some(parent), contained(9.));
        let last = tree.insert(Some(parent), contained(2.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 300 * 64;
        if let Some(node) = float {
            assert_eq!(geometry(&job, id, node), [(0, 0, 12 * 64, 20 * 64, 3 * 64)]);
        }
        assert_eq!(
            geometry(&job, id, parent),
            [(0, w, 0, w, height * 64), (1, 2 * w, 0, w, (end + 2) * 64)]
        );
        assert_eq!(geometry(&job, id, first), [(0, w, start * 64, w, 9 * 64)]);
        assert_eq!(geometry(&job, id, last), [(0, 2 * w, 0, w, 2 * 64)]);
    }
}

#[test]
fn a_forced_break_can_leave_the_start_padding_before_the_first_whole_child() {
    for (limit, whole, lift, start, middle) in [(10, 9, 4, 6, 10), (12, 20, 9, 12, 20)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(limit as f32), ColumnFill::Balance));
        let mut preceding = block(None);
        preceding.column_style_mut().breaks[1] = ColumnBreak::Force;
        let preceding = tree.insert(Some(root), preceding);
        tree.insert(Some(preceding), contained(whole as f32));
        let mut padded = block(None);
        padded.margin[0] = LengthValue::Px(-lift as f32);
        padded.padding[0] = LengthValue::Px(start as f32);
        padded.padding[2] = LengthValue::Px(2.);
        let parent = tree.insert(Some(root), padded);
        let first = tree.insert(Some(parent), contained(whole as f32));
        let last = tree.insert(Some(parent), contained(2.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 150 * 64;
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, w, -lift * 64, w, (limit + lift) * 64),
                (1, 2 * w, 0, w, middle * 64),
                (2, 3 * w, 0, w, 4 * 64)
            ]
        );
        assert_eq!(geometry(&job, id, first), [(0, 2 * w, 0, w, whole * 64)]);
        assert_eq!(geometry(&job, id, last), [(0, 3 * w, 0, w, 2 * 64)]);
    }
}

#[test]
fn a_whole_child_in_a_lifted_block_can_leave_only_the_end_padding() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, Some(10.), ColumnFill::Balance));
    let mut preceding = block(None);
    preceding.column_style_mut().breaks[1] = ColumnBreak::Force;
    let preceding = tree.insert(Some(root), preceding);
    tree.insert(Some(preceding), contained(9.));
    let mut padded = block(None);
    padded.margin[0] = LengthValue::Px(-9.);
    padded.padding[0] = LengthValue::Px(9.);
    padded.padding[2] = LengthValue::Px(2.);
    let parent = tree.insert(Some(root), padded);
    let whole = tree.insert(Some(parent), contained(9.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(
        geometry(&job, id, parent),
        [(0, w, -9 * 64, w, 18 * 64), (1, 2 * w, 0, w, 2 * 64)]
    );
    assert_eq!(geometry(&job, id, whole), [(0, w, 0, w, 9 * 64)]);
}

#[test]
fn a_lifted_sibling_can_use_the_space_beside_a_whole_box() {
    for (height, margin, size) in [(12, -5, 1), (10, -5, 1), (10, -14, 14)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, Some(height as f32), ColumnFill::Balance));
        let first = tree.insert(Some(root), contained(12.));
        let mut lifted = contained(size as f32);
        lifted.margin[0] = LengthValue::Px(margin as f32);
        let second = tree.insert(Some(root), lifted);
        let last = tree.insert(Some(root), contained(8.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 300 * 64;
        assert_eq!(geometry(&job, id, first), [(0, 0, 0, w, 12 * 64)]);
        assert_eq!(
            geometry(&job, id, second),
            [(0, 0, (12 + margin) * 64, w, size * 64)]
        );
        assert_eq!(geometry(&job, id, last), [(0, w, 0, w, 8 * 64)]);
    }
}

#[test]
fn an_oversized_box_leaves_each_lifted_leaf_its_remaining_space() {
    let w = 300 * 64;
    for (height, first, last) in [
        (31., (0, 29), (0, 30)),
        (30., (0, 29), (w, 0)),
        (29., (w, 0), (w, 1)),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, Some(height), ColumnFill::Balance));
        let whole = tree.insert(Some(root), contained(34.));
        let mut lifted = block(Some(1.));
        lifted.margin[0] = LengthValue::Px(-5.);
        let a = tree.insert(Some(root), lifted);
        let b = tree.insert(Some(root), block(Some(1.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(geometry(&job, id, whole), [(0, 0, 0, w, 34 * 64)]);
        for (node, (x, y)) in [(a, first), (b, last)] {
            assert_eq!(geometry(&job, id, node), [(0, x, y * 64, w, 64)]);
        }
    }
}

fn before_forced_break(mut style: BoxStyle, margin: f32) -> BoxStyle {
    style.margin[2] = LengthValue::Px(margin);
    style.column_style_mut().breaks[1] = ColumnBreak::Force;
    style
}

#[test]
fn a_shortened_piece_shifts_the_inset_origin_after_a_forced_break() {
    enum Anchor {
        BeforeBreak,
        AfterBreak,
        AfterWhole,
    }
    for (limit, height, anchor, top, (x, y), remaining) in [
        (Some(10.), Some(16.), Anchor::AfterWhole, 0., (0, 0), 0),
        (None, None, Anchor::BeforeBreak, 4., (0, 4), 16),
        (Some(20.), None, Anchor::AfterWhole, 0., (0, 2), 10),
        (None, None, Anchor::AfterBreak, 4., (0, 6), 16),
        (Some(20.), Some(16.), Anchor::AfterWhole, 15., (300, 1), 10),
    ] {
        let mut tree = SimpleTree::default();
        let fill = if height.is_some() {
            ColumnFill::Auto
        } else {
            ColumnFill::Balance
        };
        let root = tree.insert(None, container(2, height, fill));
        let mut parent = relative_block(None, 4.);
        parent.max_size[1] = limit.map_or(LengthValue::Auto, LengthValue::Px);
        let parent = tree.insert(Some(root), parent);
        let mut leaf = block(Some(10.));
        leaf.margin[2] = LengthValue::Px(-2.);
        let mut whole = contained(12.);
        if matches!(anchor, Anchor::BeforeBreak) {
            whole.column_style_mut().breaks[0] = ColumnBreak::Force;
        } else {
            leaf.column_style_mut().breaks[1] = ColumnBreak::Force;
        }
        tree.insert(Some(parent), leaf);
        let mut absolute = from_top(2., top, 0.);
        absolute.size[0] = LengthValue::Px(10.);
        let absolute = if matches!(anchor, Anchor::AfterWhole) {
            tree.insert(Some(parent), whole);
            tree.insert(Some(parent), absolute)
        } else {
            let id = tree.insert(Some(parent), absolute);
            tree.insert(Some(parent), whole);
            id
        };
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 300 * 64;
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 0, w, 14 * 64), (1, w, 0, w, remaining * 64)]
        );
        assert_eq!(
            geometry(&job, id, absolute),
            [(0, x * 64, y * 64, 10 * 64, 2 * 64)]
        );
    }
}

#[test]
fn insets_use_only_the_forced_breaks_between_their_anchor_and_static_position() {
    for (break_before, y) in [(true, 2), (false, 6)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let parent = tree.insert(Some(root), relative_block(None, 4.));
        tree.insert(Some(parent), before_forced_break(block(Some(10.)), -2.));
        let mut middle = contained(12.);
        middle.margin[2] = LengthValue::Px(-4.);
        let mut last = contained(7.);
        if break_before {
            last.column_style_mut().breaks[0] = ColumnBreak::Force;
        } else {
            middle.column_style_mut().breaks[1] = ColumnBreak::Force;
        }
        tree.insert(Some(parent), middle);
        let child = tree.insert(Some(parent), from_top(2., 0., 0.));
        tree.insert(Some(parent), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, 0, w, 10 * 64),
                (1, w, 0, w, 8 * 64),
                (2, 2 * w, 0, w, 11 * 64)
            ]
        );
        assert_eq!(geometry(&job, id, child), [(0, 0, y * 64, 20 * 64, 2 * 64)]);
    }
}

#[test]
fn a_bottom_inset_before_the_break_excludes_the_gap_after_a_shortened_piece() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, None, ColumnFill::Balance));
    let parent = tree.insert(Some(root), relative_block(None, 4.));
    let mut absolute = at_static_position(2., 0.);
    absolute.inset[2] = LengthValue::Px(0.);
    let child = tree.insert(Some(parent), absolute);
    tree.insert(Some(parent), before_forced_break(block(Some(10.)), -2.));
    tree.insert(Some(parent), contained(12.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    assert_eq!(
        geometry(&job, id, child),
        [(0, 300 * 64, 12 * 64, 20 * 64, 2 * 64)]
    );
}

#[test]
fn a_static_position_after_the_last_padding_uses_its_inner_edge() {
    for (margin, y) in [(0., -2), (-2., 0), (-5., 2)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut parent = relative_block(None, 4.);
        parent.max_size[1] = LengthValue::Px(10.);
        let parent = tree.insert(Some(root), parent);
        tree.insert(Some(parent), before_forced_break(block(Some(10.)), -2.));
        tree.insert(Some(parent), before_forced_break(contained(12.), margin));
        let child = tree.insert(Some(parent), from_top(2., 0., 0.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, 0, w, 10 * 64),
                (1, w, 0, w, 4 * 64),
                (2, 2 * w, 0, w, 0)
            ]
        );
        assert_eq!(geometry(&job, id, child), [(0, 0, y * 64, 20 * 64, 2 * 64)]);
    }
}

#[test]
fn overflow_after_a_spent_maximum_does_not_move_a_bottom_inset() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut parent = relative_block(None, 0.);
    parent.max_size[1] = LengthValue::Px(10.);
    let parent = tree.insert(Some(root), parent);
    let mut absolute = at_static_position(2., 0.);
    absolute.inset[2] = LengthValue::Px(0.);
    let child = tree.insert(Some(parent), absolute);
    tree.insert(Some(parent), before_forced_break(block(Some(10.)), -4.));
    tree.insert(Some(parent), before_forced_break(contained(12.), -2.));
    let tail = tree.insert(Some(parent), at_static_position(3., 10.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    assert_eq!(geometry(&job, id, child), [(0, 0, 8 * 64, 20 * 64, 2 * 64)]);
    assert_eq!(
        geometry(&job, id, tail),
        [(0, 410 * 64, 0, 20 * 64, 3 * 64)]
    );
}

#[test]
fn a_trailing_inset_counts_only_the_end_padding_past_the_break() {
    for (height, limit, lift, margin, y) in [(16., 11., 2., 2., -2), (12., 15., 4., 0., 9)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(height), ColumnFill::Auto));
        let mut parent = relative_block(None, 6.);
        parent.max_size[1] = LengthValue::Px(limit);
        let parent = tree.insert(Some(root), parent);
        tree.insert(Some(parent), before_forced_break(block(Some(10.)), -lift));
        tree.insert(Some(parent), before_forced_break(contained(12.), margin));
        let child = tree.insert(Some(parent), from_top(2., 0., 0.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(geometry(&job, id, child), [(0, 0, y * 64, 20 * 64, 2 * 64)]);
    }
}

#[test]
fn a_bottom_inset_uses_the_shortened_first_piece_after_the_maximum_is_spent() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut parent = relative_block(None, 2.);
    parent.max_size[1] = LengthValue::Px(9.);
    let parent = tree.insert(Some(root), parent);
    tree.insert(Some(parent), before_forced_break(block(Some(10.)), -4.));
    let mut whole = contained(12.);
    whole.margin[2] = LengthValue::Px(-5.);
    tree.insert(Some(parent), whole);
    let mut absolute = at_static_position(2., 0.);
    absolute.inset[2] = LengthValue::Px(0.);
    let child = tree.insert(Some(parent), absolute);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    assert_eq!(geometry(&job, id, child), [(0, 0, 8 * 64, 20 * 64, 2 * 64)]);
}

#[test]
fn a_whole_sibling_past_the_maximum_keeps_the_inner_padding_edge() {
    for (margin, y) in [(0., -2), (-2., 0), (-4., 2)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(16.), ColumnFill::Auto));
        let mut parent = relative_block(None, 4.);
        parent.max_size[1] = LengthValue::Px(13.);
        let parent = tree.insert(Some(root), parent);
        tree.insert(Some(parent), before_forced_break(block(Some(10.)), -2.));
        tree.insert(Some(parent), before_forced_break(contained(12.), margin));
        tree.insert(Some(parent), contained(7.));
        let child = tree.insert(Some(parent), from_top(2., 0., 0.));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(geometry(&job, id, child), [(0, 0, y * 64, 20 * 64, 2 * 64)]);
    }
}

fn check_shared_break(
    count: u16,
    [start, end, limit]: [f32; 3],
    [height, overlap, padding]: [f32; 3],
    [margin, last]: [i32; 2],
    row: i32,
    pieces: &[i32],
) {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(count, None, ColumnFill::Balance));
    let mut capped = relative_block(None, end);
    capped.padding[0] = LengthValue::Px(start);
    capped.max_size[1] = LengthValue::Px(limit);
    let outer = tree.insert(Some(root), capped);
    let mut wrapper = block(None);
    wrapper.padding[2] = LengthValue::Px(padding);
    let inner = tree.insert(Some(outer), wrapper);
    let mut first = block(Some(height));
    first.margin[2] = LengthValue::Px(overlap);
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(inner), first);
    let absolute = tree.insert(Some(inner), at_static_position(3., 0.));
    let mut next = contained(last as f32);
    next.margin[0] = LengthValue::Px(margin as f32);
    let whole = tree.insert(Some(outer), next);

    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 600 * 64 / i32::from(count);
    let x = (pieces.len() as i32 - 1) * w;
    assert_eq!(job.arena().get(id).size.height.raw(), row * 64);
    let bounds: Vec<_> = pieces
        .iter()
        .enumerate()
        .map(|(i, h)| (i as u32, i as i32 * w, 0, w, h * 64))
        .collect();
    assert_eq!(geometry(&job, id, outer), bounds);
    assert_eq!(geometry(&job, id, absolute), [(0, x, 0, 20 * 64, 3 * 64)]);
    assert_eq!(
        geometry(&job, id, whole),
        [(0, x, margin * 64, w, last * 64)]
    );
}

#[test]
fn a_shared_static_break_keeps_the_following_margin_in_the_balanced_height() {
    check_shared_break(3, [0., 7., 16.], [10., 0., 0.], [-2, 8], 13, &[13, 10]);
}

#[test]
fn only_a_lifted_static_break_shortens_the_measured_remainder() {
    check_shared_break(3, [3., 7., 0.], [3., -5., 0.], [0, 2], 7, &[7, 3]);
    check_shared_break(2, [0., 4., 4.], [7., -7., 1.], [0, 4], 7, &[7, 1]);
}

#[test]
fn a_shared_break_after_a_divided_leaf_keeps_the_spent_end_edge() {
    check_shared_break(3, [0., 7., 9.], [10., -5., 0.], [-2, 8], 9, &[9, 7, 0]);
    check_shared_break(3, [0., 2., 3.], [3., -5., 0.], [-2, 8], 6, &[3, 0]);
}

#[test]
fn the_final_child_fits_beside_a_finished_static_continuation() {
    check_shared_break(3, [0., 2., 3.], [3., -5., 0.], [3, 2], 5, &[2, 0]);
    check_shared_break(3, [0., 2., 9.], [3., -5., 3.], [3, 2], 6, &[6, 5]);
}

#[test]
fn an_unfinished_inner_edge_still_needs_its_own_break() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut capped = relative_block(None, 2.);
    capped.max_size[1] = LengthValue::Px(0.);
    let outer = tree.insert(Some(root), capped);
    let mut inner = block(None);
    inner.padding[2] = LengthValue::Px(3.);
    let inner = tree.insert(Some(outer), inner);
    let mut first = block(Some(3.));
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(inner), first);
    tree.insert(Some(outer), contained(2.));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "uncut overflow inside a resumed column block"
        ))
    );
}

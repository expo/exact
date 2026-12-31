use super::*;

#[test]
fn a_lifted_sibling_needs_a_separate_resume_position_in_a_padded_block() {
    let refusal =
        LayoutRefusal::UnsupportedFragmentation("a box that starts beside the rest of a cut one");
    for (after, before) in [(false, false), (true, false), (false, true)] {
        for (wrapped, whole) in [(false, false), (false, true), (true, false), (true, true)] {
            let case = format!(
                "break after {after}, before {before}, wrapped {wrapped}, contained {whole}"
            );
            let check = |end: f32, start: f32| {
                let (mut tree, root, parent) = padded_row(3, [2., 10.]);
                let holder = if wrapped {
                    tree.insert(Some(parent), block(None))
                } else {
                    parent
                };
                let mut first = block(Some(5.));
                first.margin[2] = LengthValue::Px(end);
                if after {
                    first.column_style_mut().breaks[1] = ColumnBreak::Force;
                }
                let first = tree.insert(Some(holder), first);
                let mut last = if whole {
                    contained(4.)
                } else {
                    block(Some(4.))
                };
                last.margin[0] = LengthValue::Px(start);
                if before {
                    last.column_style_mut().breaks[0] = ColumnBreak::Force;
                }
                let last = tree.insert(Some(parent), last);
                let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
                run(&mut job, root).0.map(|id| {
                    (
                        job.arena().get(id).size.height.raw(),
                        [parent, first, last].map(|node| geometry(&job, id, node)),
                    )
                })
            };
            let w = 200 * 64;
            let fits = |height, first, offset| {
                Ok((
                    height * 64,
                    [
                        vec![(0, 0, 0, w, first * 64), (1, w, 0, w, height * 64)],
                        vec![(0, 0, 2 * 64, w, 5 * 64)],
                        vec![(0, w, offset * 64, w, 4 * 64)],
                    ],
                ))
            };
            assert_eq!(check(0., 0.), fits(14, 14, 0), "{case}");
            if after || before {
                assert_eq!(check(-12., 2.), fits(16, 12, 2), "{case}");
                assert_eq!(check(-12., 0.), Err(refusal), "{case}");
                assert_eq!(check(-12., -2.), Err(refusal), "{case}");
            } else {
                assert_eq!(check(-2., 0.), Err(refusal), "{case}");
                assert_eq!(check(0., -2.), Err(refusal), "{case}");
            }
        }
    }
}

fn padded_row(count: u16, padding: [f32; 2]) -> (SimpleTree, NodeKey, NodeKey) {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(count, None, ColumnFill::Balance));
    let mut parent = block(None);
    parent.padding[0] = LengthValue::Px(padding[0]);
    parent.padding[2] = LengthValue::Px(padding[1]);
    let parent = tree.insert(Some(root), parent);
    (tree, root, parent)
}

#[test]
fn an_inactive_maximum_does_not_resolve_an_overlap_between_divisible_boxes() {
    let (mut tree, root, parent) = padded_row(3, [2., 10.]);
    let mut style = tree.style(parent).clone();
    style.max_size[1] = LengthValue::Px(100.);
    tree.set_style(parent, style);
    let mut first = block(Some(5.));
    first.margin[2] = LengthValue::Px(-2.);
    tree.insert(Some(parent), first);
    tree.insert(Some(parent), block(Some(4.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "a box that starts beside the rest of a cut one"
        ))
    );
}

#[test]
fn refuse_a_soft_break_when_a_positive_margin_leaves_an_overlap() {
    for (padding, height, end, mut next, start) in [
        ([9., 15.], 19., -14., block(Some(12.)), 4.),
        ([4., 9.], 14., -24., contained(16.), 8.),
    ] {
        let (mut tree, root, parent) = padded_row(4, padding);
        let mut first = block(Some(height));
        first.margin[2] = LengthValue::Px(end);
        tree.insert(Some(parent), first);
        next.margin[0] = LengthValue::Px(start);
        tree.insert(Some(parent), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        assert_eq!(
            run(&mut job, root).0,
            Err(LayoutRefusal::UnsupportedFragmentation(
                "a box that starts beside the rest of a cut one"
            )),
            "adjoining margins {end} and {start}"
        );
    }
}

#[test]
fn avoiding_a_cut_inside_the_next_box_leaves_the_overlap_before_it() {
    for (count, padding, mut first, margin, mut next, start) in [
        (6, [5., 16.], block(Some(8.)), -4., contained(12.), 0.),
        (3, [6., 11.], contained(23.), -20., block(Some(19.)), 0.),
        (3, [8., 9.], block(Some(15.)), -7., block(Some(21.)), -3.),
        (3, [1., 6.], block(Some(2.)), -7., contained(0.), 0.),
    ] {
        let (mut tree, root, parent) = padded_row(count, padding);
        first.margin[2] = LengthValue::Px(margin);
        tree.insert(Some(parent), first);
        next.margin[0] = LengthValue::Px(start);
        next.column_style_mut().avoid_inside = true;
        tree.insert(Some(parent), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        assert_eq!(
            run(&mut job, root).0,
            Err(LayoutRefusal::UnsupportedFragmentation(
                "a box that starts beside the rest of a cut one"
            )),
            "padding {padding:?}, margins {margin} and {start}"
        );
    }
}

#[test]
fn the_following_start_margin_can_account_for_the_entire_overlap() {
    let (mut tree, root, parent) = padded_row(5, [8., 18.]);
    let mut first = block(Some(12.));
    first.column_style_mut().avoid_inside = true;
    first.margin[2] = LengthValue::Px(-3.);
    tree.insert(Some(parent), first);
    let mut next = contained(8.);
    next.column_style_mut().avoid_inside = true;
    next.column_style_mut().breaks[0] = ColumnBreak::Force;
    next.margin[0] = LengthValue::Px(-8.);
    let last = tree.insert(Some(parent), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 120 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 20 * 64);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 0, w, 20 * 64), (1, w, 0, w, 18 * 64)]
    );
    assert_eq!(geometry(&job, id, last), [(0, w, -8 * 64, w, 8 * 64)]);
}

#[test]
fn a_divisible_sibling_can_start_before_the_first_cut_and_continue_after_it() {
    let (mut tree, root, parent) = padded_row(3, [2., 13.]);
    let mut first = block(Some(15.));
    first.margin[2] = LengthValue::Px(-10.);
    tree.insert(Some(parent), first);
    let mut next = block(Some(10.));
    next.margin[0] = LengthValue::Px(4.);
    let last = tree.insert(Some(parent), next);
    tree.insert(Some(root), block(Some(4.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 17 * 64);
    assert_eq!(
        geometry(&job, id, last),
        [(0, 0, 11 * 64, w, 6 * 64), (1, w, 0, w, 4 * 64)]
    );
}

#[test]
fn the_end_decoration_can_belong_to_an_enclosing_block() {
    for (forced, margin, whole) in [(false, -2., false), (false, -2., true), (true, -12., false)] {
        let check = |end| {
            let (mut tree, root, outer) = padded_row(3, [2., 10.]);
            let inner = tree.insert(Some(outer), block(None));
            let mut first = block(Some(5.));
            first.margin[2] = LengthValue::Px(end);
            if forced {
                first.column_style_mut().breaks[1] = ColumnBreak::Force;
            }
            tree.insert(Some(inner), first);
            let next = if whole {
                contained(4.)
            } else {
                block(Some(4.))
            };
            let last = tree.insert(Some(inner), next);
            let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
            run(&mut job, root).0.map(|id| {
                (
                    job.arena().get(id).size.height.raw(),
                    geometry(&job, id, outer),
                    geometry(&job, id, last),
                )
            })
        };
        let w = 200 * 64;
        let h = 14 * 64;
        assert_eq!(
            check(0.),
            Ok((
                h,
                vec![(0, 0, 0, w, h), (1, w, 0, w, h)],
                vec![(0, w, 0, w, 4 * 64)],
            ))
        );
        assert_eq!(
            check(margin),
            Err(LayoutRefusal::UnsupportedFragmentation(
                "a box that starts beside the rest of a cut one"
            )),
            "forced {forced}, contained {whole}"
        );
    }
}

#[test]
fn a_forced_break_can_leave_only_the_edges_of_the_unbroken_block() {
    for (count, padding, height, margin, mut next, followed) in [
        (6, [0., 11.], 4., -25., contained(9.), false),
        (3, [5., 6.], 8., -19., block(Some(4.)), true),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        let outer = if followed {
            root
        } else {
            tree.insert(Some(root), block(None))
        };
        let mut style = block(None);
        style.padding[0] = LengthValue::Px(padding[0]);
        style.padding[2] = LengthValue::Px(padding[1]);
        let parent = tree.insert(Some(outer), style);
        tree.insert(Some(parent), force_after(block(Some(height)), margin));
        next.margin[0] = LengthValue::Px(4.);
        tree.insert(Some(parent), next);
        if followed {
            tree.insert(Some(root), block(Some(12.)));
        }
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        assert_eq!(
            run(&mut job, root).0,
            Err(LayoutRefusal::UnsupportedFragmentation(
                "a box that starts beside the rest of a cut one"
            )),
            "block followed by a sibling {followed}"
        );
    }
}

#[test]
fn a_maximum_can_leave_a_forced_overlap_unresolved_before_a_sibling() {
    let (mut tree, root, parent) = padded_row(3, [2., 10.]);
    let mut style = tree.style(parent).clone();
    style.max_size[1] = LengthValue::Px(12.);
    tree.set_style(parent, style);
    tree.insert(Some(parent), force_after(block(Some(5.)), -12.));
    tree.insert(Some(parent), block(Some(4.)));
    tree.insert(Some(root), block(Some(0.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "a box that starts beside the rest of a cut one"
        ))
    );
}

#[test]
fn a_child_avoiding_a_break_can_cover_the_entire_block() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(5, None, ColumnFill::Balance));
    tree.insert(Some(root), block(Some(28.)));
    let outer = tree.insert(Some(root), block(None));
    let mut padded = block(None);
    padded.padding[0] = LengthValue::Px(3.);
    padded.padding[2] = LengthValue::Px(3.);
    let parent = tree.insert(Some(outer), padded);
    let mut first = block(Some(2.));
    first.margin[2] = LengthValue::Px(-13.);
    tree.insert(Some(parent), first);
    let mut next = block(Some(24.));
    next.column_style_mut().avoid_inside = true;
    let last = tree.insert(Some(parent), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 120 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 24 * 64);
    assert_eq!(geometry(&job, id, parent), [(0, w, 4 * 64, w, 19 * 64)]);
    assert_eq!(geometry(&job, id, last), [(0, w, -4 * 64, w, 24 * 64)]);
}

#[test]
fn an_avoided_sibling_at_the_column_start_leaves_the_cut_to_the_next_child() {
    for (count, top, end, height, next_height, tail) in [(4, 6, 12, 3, 19, 1), (2, 5, 11, 8, 14, 0)]
    {
        let (mut tree, root, parent) = padded_row(count, [top as f32, end as f32]);
        let mut first = contained(height as f32);
        first.margin[2] = LengthValue::Px(-((top + height) as f32));
        let first = tree.insert(Some(parent), first);
        let mut next = block(Some(next_height as f32));
        next.column_style_mut().avoid_inside = true;
        let next = tree.insert(Some(parent), next);
        let last = tree.insert(Some(parent), block(Some(tail as f32)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        let h = next_height * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), h);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 0, w, h), (1, w, 0, w, (tail + end) * 64)]
        );
        assert_eq!(
            geometry(&job, id, first),
            [(0, 0, top * 64, w, height * 64)]
        );
        assert_eq!(geometry(&job, id, next), [(0, 0, 0, w, h)]);
        assert_eq!(geometry(&job, id, last), [(0, w, 0, w, tail * 64)]);
    }
}

#[test]
fn an_avoided_sibling_can_cross_the_start_when_the_first_box_sets_the_height() {
    let (mut tree, root, parent) = padded_row(2, [4., 14.]);
    let mut first = contained(16.);
    first.margin[2] = LengthValue::Px(-30.);
    let first = tree.insert(Some(parent), first);
    let mut next = block(Some(20.));
    next.column_style_mut().avoid_inside = true;
    next.margin[0] = LengthValue::Px(-2.);
    let next = tree.insert(Some(parent), next);
    let last = tree.insert(Some(parent), block(Some(12.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    let h = 20 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), h);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 0, w, h), (1, w, 0, w, 16 * 64)]
    );
    assert_eq!(geometry(&job, id, first), [(0, 0, 4 * 64, w, 16 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, 0, -10 * 64, w, h)]);
    assert_eq!(
        geometry(&job, id, last),
        [(0, 0, 10 * 64, w, 10 * 64), (1, w, 0, w, 2 * 64)]
    );
}

#[test]
fn a_later_leaf_cannot_resolve_an_overlap_that_outgrows_the_avoided_box() {
    let (mut tree, root, parent) = padded_row(3, [1., 11.]);
    let mut first = contained(13.);
    first.margin[2] = LengthValue::Px(-18.);
    tree.insert(Some(parent), first);
    let mut next = block(Some(11.));
    next.margin[0] = LengthValue::Px(4.);
    next.column_style_mut().avoid_inside = true;
    tree.insert(Some(parent), next);
    tree.insert(Some(parent), block(Some(1.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "a box that starts beside the rest of a cut one"
        ))
    );
}

fn refuse_overlap(tree: SimpleTree, root: NodeKey) {
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    assert_eq!(
        run(&mut job, root).0,
        Err(LayoutRefusal::UnsupportedFragmentation(
            "a box that starts beside the rest of a cut one"
        ))
    );
}

#[test]
fn a_forced_break_starts_a_fresh_trial_for_the_next_block() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    let lead = tree.insert(Some(root), force_after(contained(50.), 0.));
    let mut padded = block(None);
    padded.padding[2] = LengthValue::Px(26.);
    let parent = tree.insert(Some(root), padded);
    let mut first = block(Some(5.));
    first.margin[2] = LengthValue::Px(-2.);
    let first = tree.insert(Some(parent), first);
    let next = tree.insert(Some(parent), block(Some(4.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 50 * 64);
    assert_eq!(geometry(&job, id, lead), [(0, 0, 0, w, 50 * 64)]);
    assert_eq!(geometry(&job, id, parent), [(0, w, 0, w, 33 * 64)]);
    assert_eq!(geometry(&job, id, first), [(0, w, 0, w, 5 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, w, 3 * 64, w, 4 * 64)]);
}

#[test]
fn a_later_run_can_still_need_a_cut_before_its_decoration() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    tree.insert(Some(root), force_after(contained(24.), 0.));
    let mut padded = block(None);
    padded.padding[0] = LengthValue::Px(3.);
    padded.padding[2] = LengthValue::Px(32.);
    let parent = tree.insert(Some(root), padded);
    let mut first = block(Some(10.));
    first.margin[2] = LengthValue::Px(-17.);
    tree.insert(Some(parent), first);
    tree.insert(Some(parent), block(Some(3.)));
    refuse_overlap(tree, root);
}

#[test]
fn a_soft_break_can_truncate_a_margin_after_a_whole_box() {
    let (mut tree, root, parent) = padded_row(4, [1., 10.]);
    let mut first = contained(19.);
    first.margin[2] = LengthValue::Px(-1.);
    tree.insert(Some(parent), first);
    let mut next = block(Some(7.));
    next.margin[0] = LengthValue::Px(-8.);
    tree.insert(Some(parent), next);
    refuse_overlap(tree, root);
}

#[test]
fn a_box_ending_above_the_column_cannot_cover_its_first_piece() {
    let (mut tree, root, parent) = padded_row(5, [0., 9.]);
    let mut first = contained(6.);
    first.margin[2] = LengthValue::Px(-29.);
    tree.insert(Some(parent), first);
    let mut next = block(Some(15.));
    next.margin[0] = LengthValue::Px(-3.);
    next.column_style_mut().avoid_inside = true;
    tree.insert(Some(parent), next);
    refuse_overlap(tree, root);
}

#[test]
fn the_end_padding_can_push_the_cut_past_the_first_leaf() {
    let (mut tree, root, parent) = padded_row(5, [0., 14.]);
    let mut first = block(Some(13.));
    first.margin[2] = LengthValue::Px(-14.);
    tree.insert(Some(parent), first);
    let mut next = block(Some(15.));
    next.margin[0] = LengthValue::Px(2.);
    tree.insert(Some(parent), next);
    refuse_overlap(tree, root);
}

#[test]
fn a_later_run_can_split_a_leaf_at_the_preceding_border_edge() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), force_after(contained(24.), 0.));
    let mut padded = block(None);
    padded.padding[0] = LengthValue::Px(3.);
    padded.padding[2] = LengthValue::Px(24.);
    let parent = tree.insert(Some(root), padded);
    let mut first = contained(25.);
    first.margin[2] = LengthValue::Px(-5.);
    tree.insert(Some(parent), first);
    let mut next = block(Some(6.));
    next.margin[0] = LengthValue::Px(-1.);
    let next = tree.insert(Some(parent), next);
    let last = tree.insert(Some(root), block(Some(5.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 28 * 64);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, w, 0, w, 28 * 64), (1, 2 * w, 0, w, 25 * 64)]
    );
    assert_eq!(
        geometry(&job, id, next),
        [(0, w, 23 * 64, w, 5 * 64), (1, 2 * w, 0, w, 64)]
    );
    assert_eq!(
        geometry(&job, id, last),
        [(0, 2 * w, 25 * 64, w, 3 * 64), (1, 3 * w, 0, w, 2 * 64)]
    );
}

#[test]
fn a_whole_child_above_a_fresh_run_can_leave_just_the_end_padding() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    tree.insert(Some(root), force_after(contained(27.), 0.));
    let outer = tree.insert(Some(root), block(None));
    let mut padded = block(None);
    padded.padding[2] = LengthValue::Px(34.);
    let parent = tree.insert(Some(outer), padded);
    let mut first = contained(3.);
    first.margin[2] = LengthValue::Px(-7.);
    tree.insert(Some(parent), first);
    let next = tree.insert(Some(parent), contained(1.));
    let last = tree.insert(Some(root), block(Some(5.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 34 * 64);
    assert_eq!(geometry(&job, id, parent), [(0, w, 0, w, 34 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, w, -4 * 64, w, 64)]);
    assert_eq!(geometry(&job, id, last), [(0, 2 * w, 0, w, 5 * 64)]);
}

#[test]
fn a_zero_height_child_can_collapse_an_overlap_through_a_plain_block() {
    let (mut tree, root, outer) = padded_row(3, [1., 6.]);
    let parent = tree.insert(Some(outer), block(None));
    let mut first = block(Some(2.));
    first.margin[2] = LengthValue::Px(-7.);
    tree.insert(Some(parent), first);
    let mut next = contained(0.);
    next.column_style_mut().avoid_inside = true;
    tree.insert(Some(parent), next);
    refuse_overlap(tree, root);
}

#[test]
fn a_forced_break_can_leave_an_enclosing_block_with_only_its_edges() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(6, None, ColumnFill::Balance));
    tree.insert(Some(root), block(Some(28.)));
    let mut padded = block(None);
    padded.padding[0] = LengthValue::Px(1.);
    padded.padding[2] = LengthValue::Px(1.);
    let outer = tree.insert(Some(root), padded);
    let parent = tree.insert(Some(outer), block(None));
    tree.insert(Some(parent), force_after(block(Some(6.)), -19.));
    tree.insert(Some(parent), contained(0.));
    refuse_overlap(tree, root);
}

#[test]
fn an_unused_maximum_does_not_separate_an_outer_edge_from_a_plain_block() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), block(Some(4.)));
    let mut padded = block(None);
    padded.padding[0] = LengthValue::Px(7.);
    padded.padding[2] = LengthValue::Px(13.);
    padded.max_size[1] = LengthValue::Px(32.);
    let outer = tree.insert(Some(root), padded);
    let parent = tree.insert(Some(outer), block(None));
    let mut first = block(Some(16.));
    first.margin[2] = LengthValue::Px(-4.);
    tree.insert(Some(parent), first);
    tree.insert(Some(parent), block(Some(15.)));
    refuse_overlap(tree, root);
}

#[test]
fn an_avoided_child_must_cover_the_enclosing_block_too() {
    let (mut tree, root, outer) = padded_row(3, [3., 6.]);
    let parent = tree.insert(Some(outer), block(None));
    let mut first = contained(4.);
    first.margin[2] = LengthValue::Px(-7.);
    tree.insert(Some(parent), first);
    let mut next = contained(5.);
    next.column_style_mut().avoid_inside = true;
    next.margin[0] = LengthValue::Px(2.);
    tree.insert(Some(parent), next);
    refuse_overlap(tree, root);
}

#[test]
fn a_child_ending_at_the_run_start_takes_no_space_before_a_forced_break() {
    let (mut tree, root, parent) = padded_row(2, [1., 15.]);
    let mut first = force_after(block(Some(12.)), -2.);
    first.margin[0] = LengthValue::Px(-13.);
    let first = tree.insert(Some(parent), first);
    let mut next = block(Some(6.));
    next.column_style_mut().avoid_inside = true;
    let next = tree.insert(Some(parent), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 21 * 64);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 0, w, 19 * 64), (1, w, 0, w, 21 * 64)]
    );
    assert_eq!(geometry(&job, id, first), [(0, 0, -12 * 64, w, 12 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, w, 0, w, 6 * 64)]);
}

#[test]
fn a_retained_negative_margin_can_hide_the_child_behind_the_end_padding() {
    let (mut tree, root, parent) = padded_row(4, [3., 20.]);
    let mut first = block(Some(11.));
    first.margin[0] = LengthValue::Px(-1.);
    first.margin[2] = LengthValue::Px(-11.);
    tree.insert(Some(parent), first);
    let mut next = block(Some(2.));
    next.margin[0] = LengthValue::Px(-8.);
    next.column_style_mut().breaks[0] = ColumnBreak::Force;
    tree.insert(Some(parent), next);
    tree.insert(Some(root), block(Some(0.)));
    refuse_overlap(tree, root);
}

#[test]
fn a_forced_break_after_an_empty_block_starts_a_new_run_at_the_same_offset() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), force_after(contained(0.), 0.));
    let mut padded = block(None);
    padded.padding[0] = LengthValue::Px(1.);
    padded.padding[2] = LengthValue::Px(5.);
    let parent = tree.insert(Some(root), padded);
    let mut first = block(Some(1.));
    first.margin[2] = LengthValue::Px(-12.);
    tree.insert(Some(parent), first);
    let mut next = block(Some(10.));
    next.margin[0] = LengthValue::Px(-1.);
    tree.insert(Some(parent), next);
    refuse_overlap(tree, root);
}

#[test]
fn a_divisible_child_ending_at_the_run_start_can_move_to_the_next_column() {
    let (mut tree, root, parent) = padded_row(5, [4., 19.]);
    let mut first = contained(2.);
    first.margin[2] = LengthValue::Px(-8.);
    tree.insert(Some(parent), first);
    let mut next = block(Some(2.));
    next.margin[0] = LengthValue::Px(-8.);
    tree.insert(Some(parent), next);
    refuse_overlap(tree, root);
}

#[test]
fn a_leaf_touching_the_first_cut_can_still_move_past_the_outer_edge() {
    let (mut tree, root, outer) = padded_row(3, [0., 5.]);
    let parent = tree.insert(Some(outer), block(None));
    let mut first = block(Some(5.));
    first.margin[2] = LengthValue::Px(-2.);
    tree.insert(Some(parent), first);
    tree.insert(Some(parent), block(Some(4.)));
    refuse_overlap(tree, root);
}

#[test]
fn a_middle_child_cannot_set_the_resumed_end_after_a_forced_break() {
    let (mut tree, root, parent) = padded_row(4, [2., 10.]);
    tree.insert(Some(parent), force_after(block(Some(5.)), -12.));
    let mut next = block(Some(4.));
    next.margin[0] = LengthValue::Px(2.);
    tree.insert(Some(parent), next);
    tree.insert(Some(parent), block(Some(0.)));
    refuse_overlap(tree, root);
}

#[test]
fn a_positive_start_margin_cannot_resume_a_child_lifted_past_the_cut() {
    let (mut tree, root, parent) = padded_row(3, [2., 10.]);
    let mut first = block(Some(12.));
    first.margin[2] = LengthValue::Px(-32.);
    tree.insert(Some(parent), first);
    let mut next = block(Some(1.));
    next.margin[0] = LengthValue::Px(6.);
    next.column_style_mut().breaks[0] = ColumnBreak::Force;
    tree.insert(Some(parent), next);
    refuse_overlap(tree, root);
}

#[test]
fn a_maximum_cannot_make_an_avoided_middle_child_cover_the_first_piece() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut padded = block(None);
    padded.padding[0] = LengthValue::Px(2.);
    padded.padding[2] = LengthValue::Px(15.);
    padded.max_size[1] = LengthValue::Px(30.);
    let parent = tree.insert(Some(root), padded);
    let mut first = contained(13.);
    first.margin[2] = LengthValue::Px(-15.);
    tree.insert(Some(parent), first);
    let mut next = contained(12.);
    next.column_style_mut().avoid_inside = true;
    tree.insert(Some(parent), next);
    tree.insert(Some(parent), block(Some(0.)));
    refuse_overlap(tree, root);
}

#[test]
fn avoiding_a_break_in_the_first_box_does_not_keep_a_lifted_sibling_with_it() {
    for (next, maximum) in [
        (block(Some(4.)), LengthValue::Auto),
        (contained(4.), LengthValue::Auto),
        (contained(4.), LengthValue::Percent(1.)),
        (contained(4.), LengthValue::Px(30.)),
    ] {
        let (mut tree, root, parent) = padded_row(3, [2., 10.]);
        let mut padded = tree.style(parent).clone();
        padded.max_size[1] = maximum;
        tree.set_style(parent, padded);
        let mut first = block(Some(5.));
        first.column_style_mut().avoid_inside = true;
        first.margin[2] = LengthValue::Px(-2.);
        tree.insert(Some(parent), first);
        tree.insert(Some(parent), next);
        refuse_overlap(tree, root);
    }
}

#[test]
fn a_scroll_container_does_not_use_the_break_before_a_size_contained_child() {
    let (mut tree, root, parent) = padded_row(3, [2., 10.]);
    let mut style = tree.style(parent).clone();
    style.max_size[1] = LengthValue::Px(10.);
    tree.set_style(parent, style);
    let mut first = block(Some(5.));
    first.margin[2] = LengthValue::Px(-2.);
    tree.insert(Some(parent), first);
    let mut next = block(Some(4.));
    next.overflow = [Overflow::Hidden; 2];
    tree.insert(Some(parent), next);
    refuse_overlap(tree, root);
}

#[test]
fn a_previous_run_can_fit_both_children_but_leave_the_end_edge_across_a_cut() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    tree.insert(Some(root), force_after(contained(23.), 0.));
    let mut padded = block(None);
    padded.padding[2] = LengthValue::Px(9.);
    let parent = tree.insert(Some(root), padded);
    let mut first = contained(6.);
    first.margin[2] = LengthValue::Px(-11.);
    tree.insert(Some(parent), first);
    tree.insert(Some(parent), block(Some(21.)));
    refuse_overlap(tree, root);
}

#[test]
fn a_percentage_without_a_basis_cannot_bound_the_resumed_piece() {
    for forced in [false, true] {
        let (mut tree, root, parent) = padded_row(3, [2., 10.]);
        let mut style = tree.style(parent).clone();
        style.max_size[1] = LengthValue::Percent(1.);
        tree.set_style(parent, style);
        let mut first = block(Some(5.));
        let next = if forced {
            first = force_after(first, -12.);
            block(Some(4.))
        } else {
            first.margin[2] = LengthValue::Px(-2.);
            contained(4.)
        };
        tree.insert(Some(parent), first);
        tree.insert(Some(parent), next);
        refuse_overlap(tree, root);
    }
}

#[test]
fn an_outer_limit_cannot_place_an_inner_sibling_after_a_forced_break() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(5, None, ColumnFill::Balance));
    tree.insert(Some(root), block(Some(0.)));
    let mut padded = block(None);
    padded.padding[0] = LengthValue::Px(2.);
    padded.padding[2] = LengthValue::Px(11.);
    padded.max_size[1] = LengthValue::Px(32.);
    let outer = tree.insert(Some(root), padded);
    let parent = tree.insert(Some(outer), block(None));
    let mut first = block(Some(9.));
    first.margin[2] = LengthValue::Px(-20.);
    tree.insert(Some(parent), first);
    let mut next = block(Some(24.));
    next.column_style_mut().breaks[0] = ColumnBreak::Force;
    tree.insert(Some(parent), next);
    refuse_overlap(tree, root);
}

#[test]
fn a_trailing_margin_can_hide_the_cost_of_a_forced_break() {
    for (padding, margin, tail) in [([0., 5.], -12., 3.), ([2., 2.], -13., -3.)] {
        let (mut tree, root, parent) = padded_row(3, padding);
        tree.insert(Some(parent), force_after(block(Some(5.)), margin));
        let mut next = block(Some(4.));
        next.margin[2] = LengthValue::Px(tail);
        tree.insert(Some(parent), next);
        refuse_overlap(tree, root);
    }
}

#[test]
fn a_forced_break_can_lift_the_inner_block_above_its_outer_padding() {
    let (mut tree, root, outer) = padded_row(3, [2., 10.]);
    let mut before = block(Some(4.));
    before.margin[2] = LengthValue::Px(-14.);
    tree.insert(Some(outer), before);
    let parent = tree.insert(Some(outer), block(None));
    tree.insert(Some(parent), force_after(block(Some(12.)), -10.));
    tree.insert(Some(parent), block(Some(4.)));
    refuse_overlap(tree, root);
}

#[test]
fn the_first_cut_can_precede_both_overlapping_leaf_edges() {
    let (mut tree, root, parent) = padded_row(3, [1., 17.]);
    let mut first = block(Some(24.));
    first.margin[2] = LengthValue::Px(-5.);
    let first = tree.insert(Some(parent), first);
    let mut next = block(Some(16.));
    next.margin[2] = LengthValue::Px(-2.);
    let next = tree.insert(Some(parent), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 17 * 64);
    assert_eq!(
        geometry(&job, id, first),
        [(0, 0, 64, w, 16 * 64), (1, w, 0, w, 8 * 64)]
    );
    assert_eq!(
        geometry(&job, id, next),
        [(0, w, 3 * 64, w, 14 * 64), (1, 2 * w, 0, w, 2 * 64)]
    );
}

#[test]
fn an_independent_box_can_stay_above_the_break_in_a_single_piece() {
    let (mut tree, root, outer) = padded_row(4, [1., 6.]);
    let parent = tree.insert(Some(outer), block(None));
    let mut first = block(Some(1.));
    first.margin[2] = LengthValue::Px(-9.);
    tree.insert(Some(parent), first);
    let mut next = block(Some(7.));
    next.overflow = [Overflow::Hidden; 2];
    next.column_style_mut().avoid_inside = true;
    let next = tree.insert(Some(parent), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 7 * 64);
    assert_eq!(geometry(&job, id, outer), [(0, 0, 0, w, 7 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, 0, -7 * 64, w, 7 * 64)]);
}

#[test]
fn a_later_block_can_still_need_space_after_a_capped_piece() {
    let (mut tree, root, parent) = padded_row(5, [4., 5.]);
    let mut style = tree.style(parent).clone();
    style.max_size[1] = LengthValue::Px(10.);
    tree.set_style(parent, style);
    let mut first = contained(9.);
    first.margin[2] = LengthValue::Px(-11.);
    tree.insert(Some(parent), first);
    let mut next = contained(7.);
    next.margin[0] = LengthValue::Px(4.);
    tree.insert(Some(parent), next);
    tree.insert(Some(root), block(Some(4.)));
    refuse_overlap(tree, root);
}

#[test]
fn a_split_beyond_the_second_share_can_still_move_the_overlapping_leaf() {
    let (mut tree, root, parent) = padded_row(4, [2., 10.]);
    let mut first = block(Some(24.));
    first.margin[2] = LengthValue::Px(-12.);
    tree.insert(Some(parent), first);
    tree.insert(Some(parent), block(Some(16.)));
    refuse_overlap(tree, root);
}

#[test]
fn an_avoided_grandchild_can_hold_the_whole_block_in_one_column() {
    let (mut tree, root, outer) = padded_row(3, [2., 2.]);
    let mut before = block(Some(4.));
    before.margin[2] = LengthValue::Px(-6.);
    tree.insert(Some(outer), before);
    let parent = tree.insert(Some(outer), block(None));
    let mut first = block(Some(21.));
    first.column_style_mut().avoid_inside = true;
    first.margin[2] = LengthValue::Px(-25.);
    tree.insert(Some(parent), first);
    let mut next = block(Some(6.));
    next.overflow = [Overflow::Hidden; 2];
    next.margin[2] = LengthValue::Px(1.);
    let next = tree.insert(Some(parent), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 21 * 64);
    assert_eq!(geometry(&job, id, outer), [(0, 0, 0, w, 5 * 64)]);
    assert_eq!(geometry(&job, id, next), [(0, 0, -4 * 64, w, 6 * 64)]);
}

#[test]
fn an_uncut_block_can_hide_a_break_before_a_lifted_sibling() {
    for nested in [false, true] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, None, ColumnFill::Balance));
        tree.insert(Some(root), block(Some(28.)));
        let mut padded = block(None);
        padded.padding[0] = LengthValue::Px(10.);
        padded.padding[2] = LengthValue::Px(8.);
        let outer = tree.insert(Some(root), padded);
        let parent = if nested {
            tree.insert(Some(outer), block(None))
        } else {
            outer
        };
        let mut first = contained(2.);
        first.column_style_mut().avoid_inside = true;
        first.margin[2] = LengthValue::Px(-24.);
        tree.insert(Some(parent), first);
        let mut next = contained(4.);
        next.margin[0] = LengthValue::Px(-1.);
        tree.insert(Some(parent), next);
        refuse_overlap(tree, root);
    }
}

#[test]
fn a_retained_margin_can_leave_a_divided_leaf_across_the_next_cut() {
    for (edge, height, end, start, next) in [(16., 8., -32., 9., 19.), (9., 21., -16., 9., 5.)] {
        let (mut tree, root, parent) = padded_row(6, [0., edge]);
        let mut first = block(Some(height));
        first.margin[2] = LengthValue::Px(end);
        tree.insert(Some(parent), first);
        let mut child = block(Some(next));
        child.margin[0] = LengthValue::Px(start);
        child.column_style_mut().breaks[0] = ColumnBreak::Force;
        tree.insert(Some(parent), child);
        refuse_overlap(tree, root);
    }
}

#[test]
fn both_sides_of_a_forced_overlap_can_fit_the_first_trial() {
    let (mut tree, root, parent) = padded_row(2, [0., 2.]);
    let first = tree.insert(Some(parent), force_after(block(Some(5.)), -16.));
    let second = tree.insert(Some(parent), block(Some(4.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 300 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 6 * 64);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 0, w, 2 * 64), (1, w, 0, w, 6 * 64)]
    );
    assert_eq!(geometry(&job, id, first), [(0, 0, 0, w, 5 * 64)]);
    assert_eq!(geometry(&job, id, second), [(0, w, 0, w, 4 * 64)]);
}

#[test]
fn a_collapsed_margin_can_separate_the_last_child_from_its_outer_padding() {
    for (padding, before, height, end, last, tail, whole) in [
        ([2., 10.], -14., 12., -8., 4., 3., false),
        ([2., 10.], -14., 12., -6., 4., -3., false),
        ([9., 12.], 1., 8., -22., 2., -1., true),
    ] {
        let (mut tree, root, outer) = padded_row(3, padding);
        let mut prior = block(Some(4.));
        prior.margin[2] = LengthValue::Px(before);
        tree.insert(Some(outer), prior);
        let parent = tree.insert(Some(outer), block(None));
        let child = |h| if whole { contained(h) } else { block(Some(h)) };
        tree.insert(Some(parent), force_after(child(height), end));
        let mut next = child(last);
        next.margin[2] = LengthValue::Px(tail);
        tree.insert(Some(parent), next);
        refuse_overlap(tree, root);
    }
}

#[test]
fn a_maximum_can_split_the_enclosing_edge_from_the_collapsed_margin() {
    let (mut tree, root, outer) = padded_row(3, [4., 13.]);
    let mut style = tree.style(outer).clone();
    style.max_size[1] = LengthValue::Px(25.);
    tree.set_style(outer, style);
    let inner = tree.insert(Some(outer), block(None));
    tree.insert(Some(inner), force_after(block(Some(24.)), -20.));
    let mut last = contained(21.);
    last.margin[2] = LengthValue::Px(1.);
    tree.insert(Some(inner), last);
    refuse_overlap(tree, root);
}

#[test]
fn a_collapsed_end_margin_can_follow_a_forced_cut_at_the_row_start() {
    let (mut tree, root, outer) = padded_row(3, [2., 10.]);
    let mut prior = block(Some(4.));
    prior.margin[2] = LengthValue::Px(-10.);
    tree.insert(Some(outer), prior);
    let inner = tree.insert(Some(outer), block(None));
    tree.insert(Some(inner), force_after(block(Some(12.)), -8.));
    let mut last = block(Some(4.));
    last.margin[2] = LengthValue::Px(-1.);
    let last = tree.insert(Some(inner), last);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 13 * 64);
    assert_eq!(
        geometry(&job, id, outer),
        [(0, 0, 0, w, 13 * 64), (1, w, 0, w, 13 * 64)]
    );
    assert_eq!(geometry(&job, id, last), [(0, w, 0, w, 4 * 64)]);
}

#[test]
fn a_split_in_the_preceding_leaf_can_lift_the_next_box_above_the_cut() {
    for (count, padding, lead, height, end, next, start, limit, trailing) in [
        (
            4,
            [6., 10.],
            None,
            17.,
            -18.,
            block(Some(21.)),
            3.,
            None,
            false,
        ),
        (
            5,
            [4., 13.],
            None,
            24.,
            -11.,
            contained(7.),
            0.,
            Some(32.),
            true,
        ),
        (
            6,
            [8., 11.],
            Some(28.),
            25.,
            -25.,
            contained(20.),
            0.,
            Some(32.),
            false,
        ),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        if let Some(lead) = lead {
            tree.insert(Some(root), block(Some(lead)));
        }
        let mut style = block(None);
        style.padding[0] = LengthValue::Px(padding[0]);
        style.padding[2] = LengthValue::Px(padding[1]);
        if let Some(limit) = limit {
            style.max_size[1] = LengthValue::Px(limit);
        }
        let parent = tree.insert(Some(root), style);
        let mut first = block(Some(height));
        first.margin[2] = LengthValue::Px(end);
        tree.insert(Some(parent), first);
        let mut next = next;
        next.margin[0] = LengthValue::Px(start);
        tree.insert(Some(parent), next);
        if trailing {
            tree.insert(Some(root), block(Some(0.)));
        }
        refuse_overlap(tree, root);
    }
}

#[test]
fn lifting_a_scroll_container_can_leave_only_the_padding_for_the_next_column() {
    for (count, padding, height, end, last, start, avoid) in [
        (4, [3., 17.], 24., -22., 20., 0., false),
        (5, [8., 12.], 12., -20., 16., 3., true),
    ] {
        let (mut tree, root, outer) = padded_row(count, padding);
        let mut style = tree.style(outer).clone();
        style.max_size[1] = LengthValue::Percent(1.);
        tree.set_style(outer, style);
        let mut first = contained(height);
        first.margin[2] = LengthValue::Px(end);
        tree.insert(Some(outer), first);
        let mut next = block(Some(last));
        next.overflow = [Overflow::Hidden; 2];
        next.margin[0] = LengthValue::Px(start);
        next.margin[2] = LengthValue::Px(3.);
        next.column_style_mut().avoid_inside = avoid;
        tree.insert(Some(outer), next);
        refuse_overlap(tree, root);
    }
}

#[test]
fn a_scroll_container_inside_the_last_child_can_overlap_an_outer_edge() {
    let (mut tree, root, outer) = padded_row(6, [3., 9.]);
    let inner = tree.insert(Some(outer), block(None));
    let mut first = contained(15.);
    first.margin[2] = LengthValue::Px(-12.);
    tree.insert(Some(inner), first);
    let mut last = block(Some(8.));
    last.overflow = [Overflow::Hidden; 2];
    last.column_style_mut().avoid_inside = true;
    last.margin[0] = LengthValue::Px(3.);
    last.margin[2] = LengthValue::Px(3.);
    tree.insert(Some(inner), last);
    refuse_overlap(tree, root);
}

#[test]
fn two_overlapping_whole_boxes_can_fit_with_the_outer_padding() {
    let (mut tree, root, outer) = padded_row(4, [6., 8.]);
    let inner = tree.insert(Some(outer), block(None));
    let mut first = contained(13.);
    first.column_style_mut().avoid_inside = true;
    first.margin[2] = LengthValue::Px(-18.);
    tree.insert(Some(inner), first);
    let mut last = block(Some(12.));
    last.overflow = [Overflow::Hidden; 2];
    last.column_style_mut().avoid_inside = true;
    last.margin[2] = LengthValue::Px(-2.);
    let last = tree.insert(Some(inner), last);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 19 * 64);
    assert_eq!(geometry(&job, id, outer), [(0, 0, 0, w, 19 * 64)]);
    assert_eq!(geometry(&job, id, last), [(0, 0, 64, w, 12 * 64)]);
}

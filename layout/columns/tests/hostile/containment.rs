use super::*;

#[test]
fn a_fitting_parent_can_leave_a_whole_child_for_the_next_column() {
    for height in [11, 15, 20] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
        tree.insert(Some(root), contained(15.));
        let parent = tree.insert(Some(root), relative_block(Some(18.), 0.));
        let first = tree.insert(Some(parent), contained(10.));
        let last = tree.insert(Some(parent), contained(height as f32));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(
            geometry(&job, id, parent),
            [(0, w, 0, w, 18 * 64), (1, 2 * w, 0, w, 0)]
        );
        assert_eq!(geometry(&job, id, first), [(0, w, 0, w, 10 * 64)]);
        assert_eq!(geometry(&job, id, last), [(0, 2 * w, 0, w, height * 64)]);
    }
}

#[test]
fn size_containment_keeps_a_block_whole_in_columns() {
    for (height, fill, initial) in [
        (None, ColumnFill::Balance, 12),
        (Some(15.), ColumnFill::Auto, 15),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, height, fill));
        let child = tree.insert(Some(root), block(Some(36.)));
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.raw(), initial * 64);
        assert_eq!(job.arena().get(id).children.len(), 3);
        assert_eq!(
            job.write(move |tree| {
                let mut style = tree.style(child).clone();
                style.size_containment_mut();
                tree.set_style(child, style);
            }),
            WriteDisposition::Applied
        );
        let id = run(&mut job, root).0.unwrap();
        let columns = job.arena().get(id);
        assert_eq!(
            columns.size.height.to_f64(),
            f64::from(height.unwrap_or(36.))
        );
        assert_eq!(columns.children.len(), 1);
        let piece = job.arena().get(columns.children.get(0).unwrap().fragment);
        assert_eq!(piece.size.height.to_f64(), 36.);
    }
}

#[test]
fn changing_column_fill_restarts_the_constrained_block() {
    let scene = |fill| {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, Some(40.), fill));
        let wrapper = tree.insert(Some(root), block(Some(80.)));
        let mut child = block(Some(20.));
        child.size_containment_mut();
        tree.insert(Some(wrapper), child);
        let job = LayoutReleases::default().into_job(1, 1, tree, registry());
        (job, root, wrapper)
    };
    let (mut job, root, wrapper) = scene(ColumnFill::Auto);
    let id = run(&mut job, root).0.unwrap();
    assert_eq!(geometry(&job, id, wrapper).len(), 2);
    assert_eq!(
        job.write(move |tree| tree.set_style(root, container(2, Some(40.), ColumnFill::Balance))),
        WriteDisposition::Applied
    );
    let updated = run(&mut job, root).0.unwrap();
    let (mut cold, cold_root, cold_wrapper) = scene(ColumnFill::Balance);
    let fresh = run(&mut cold, cold_root).0.unwrap();
    assert_eq!(
        geometry(&job, updated, wrapper),
        geometry(&cold, fresh, cold_wrapper)
    );
}

#[test]
fn changing_the_column_height_limit_matches_a_fresh_cut() {
    let columns = |limit| {
        let mut style = container(5, None, ColumnFill::Balance);
        style.max_size[1] = LengthValue::Px(limit);
        style
    };
    let scene = |limit| {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, columns(limit));
        let mut wrapper = block(Some(19.));
        wrapper.padding[2] = LengthValue::Px(10.);
        let parent = tree.insert(Some(root), wrapper);
        let mut child = block(Some(0.));
        child.size_containment_mut();
        child.margin[0] = LengthValue::Px(20.);
        let empty = tree.insert(Some(parent), child);
        let job = LayoutReleases::default().into_job(1, 1, tree, registry());
        (job, root, parent, empty)
    };
    for (before, after, height, x, y) in [(20., 30., 29., 0, 20), (30., 20., 20., 120, 0)] {
        let (mut job, root, parent, child) = scene(before);
        run(&mut job, root).0.unwrap();
        assert_eq!(
            job.write(move |tree| tree.set_style(root, columns(after))),
            WriteDisposition::Applied
        );
        let updated = run(&mut job, root).0.unwrap();
        let (mut cold, cold_root, cold_parent, cold_child) = scene(after);
        let fresh = run(&mut cold, cold_root).0.unwrap();
        assert_eq!(job.arena().get(updated).size.height.to_f64(), height);
        assert_eq!(
            geometry(&job, updated, child),
            [(0, x * 64, y * 64, 120 * 64, 0)]
        );
        assert_eq!(
            geometry(&job, updated, parent),
            geometry(&cold, fresh, cold_parent)
        );
        assert_eq!(
            geometry(&job, updated, child),
            geometry(&cold, fresh, cold_child)
        );
    }
}

#[test]
fn size_containment_stops_break_propagation_at_the_box() {
    for force_on_box in [false, true] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, Some(60.), ColumnFill::Auto));
        tree.insert(Some(root), block(Some(10.)));
        let mut outer = block(Some(36.));
        outer.size_containment_mut();
        let mut inner = block(Some(16.));
        let forced = if force_on_box { &mut outer } else { &mut inner };
        forced.column_style_mut().breaks[0] = ColumnBreak::Force;
        let child = tree.insert(Some(root), outer);
        tree.insert(Some(child), inner);
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let columns = job.arena().get(id);
        let at = columns.children.get(1).unwrap().offset;
        let expected = if force_on_box { (150., 0.) } else { (0., 10.) };
        assert_eq!((at.x.to_f64(), at.y.to_f64()), expected);
    }
}

#[test]
fn size_containment_keeps_positioned_content_in_one_column() {
    for (parent_contained, child_contained, width, height, expected) in [
        (
            true,
            false,
            LengthValue::Percent(0.5),
            18.,
            &[(0., 20., 100., 18.)][..],
        ),
        (
            false,
            true,
            LengthValue::Px(40.),
            18.,
            &[(200., 5., 40., 18.)],
        ),
        (
            false,
            true,
            LengthValue::Px(40.),
            33_554_420.,
            &[(200., 5., 40., 33_554_420.)],
        ),
        (
            false,
            false,
            LengthValue::Px(40.),
            18.,
            &[(200., 5., 40., 10.), (400., 0., 40., 8.)],
        ),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(15.), ColumnFill::Auto));
        let mut relative = block(Some(36.));
        relative.position = Position::Relative;
        if parent_contained {
            relative.size_containment_mut();
        }
        let parent = tree.insert(Some(root), relative);
        let mut absolute = block(Some(height));
        absolute.position = Position::Absolute;
        absolute.inset[0] = LengthValue::Px(20.);
        absolute.inset[3] = LengthValue::Px(0.);
        absolute.size[0] = width;
        if child_contained {
            absolute.size_containment_mut();
        }
        let child = tree.insert(Some(parent), absolute);
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let mut pieces = Vec::new();
        for p in job.arena().get(id).children.iter() {
            let f = job.arena().get(p.fragment);
            assert_eq!(f.node, parent);
            for c in f.children.iter() {
                let item = job.arena().get(c.fragment);
                assert_eq!(item.node, child);
                pieces.push((
                    (p.offset.x + c.offset.x).to_f64(),
                    (p.offset.y + c.offset.y).to_f64(),
                    item.size.width.to_f64(),
                    item.size.height.to_f64(),
                ));
            }
        }
        assert_eq!(pieces, expected);
    }
}

#[test]
fn size_containment_balances_with_the_edges_that_cannot_break_away() {
    for (display, count, margin, start, end, heights, expected) in [
        (Display::Block, 3, 0., 9., 13., &[36.][..], 58),
        (Display::FlowRoot, 3, 0., 9., 13., &[36.], 58),
        (Display::InlineBlock, 3, 0., 9., 13., &[36., 15.], 45),
        (Display::Block, 3, 0., 9., 13., &[36., 15.], 45),
        (Display::Block, 3, 0., 9., 13., &[15., 36.], 49),
        (Display::Block, 4, 16., 0., 0., &[36., 15.], 52),
        (Display::Block, 2, 0., 9., 13., &[20., 20., 20.], 49),
    ] {
        let mut tree = SimpleTree::default();
        let mut columns = container(count, None, ColumnFill::Balance);
        columns.display = display;
        let root = tree.insert(None, columns);
        let mut wrapper = block(None);
        wrapper.margin[0] = LengthValue::Px(margin);
        wrapper.padding[0] = LengthValue::Px(start);
        wrapper.padding[2] = LengthValue::Px(end);
        let parent = tree.insert(Some(root), wrapper);
        for &height in heights {
            let mut child = block(Some(height));
            child.size_containment_mut();
            tree.insert(Some(parent), child);
        }
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            job.arena().get(id).size.height.raw(),
            expected * 64,
            "{display:?} {heights:?}"
        );
    }
}

#[test]
fn size_containment_keeps_only_the_outer_edges_on_each_piece() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut parent = root;
    for (start, end) in [(5., 12.), (2., 3.)] {
        let mut wrapper = block(None);
        wrapper.padding[0] = LengthValue::Px(start);
        wrapper.padding[2] = LengthValue::Px(end);
        parent = tree.insert(Some(parent), wrapper);
    }
    for height in [20., 22.] {
        let mut child = block(Some(height));
        child.size_containment_mut();
        tree.insert(Some(parent), child);
    }
    let releases = LayoutReleases::default();
    let mut job = releases.job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let row = job.arena().get(id);
    assert_eq!(row.size.height.raw(), 37 * 64);
    assert_eq!(row.children.len(), 2);
}

#[test]
fn size_containment_measures_from_the_row_after_a_spanner() {
    for (margin, heights, expected) in [
        (20., &[36.][..], 88),
        (20., &[36., 15.], 75),
        (-9., &[36.], 59),
        (-9., &[15., 36.], 59),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut spanner = block(Some(10.));
        spanner.column_style_mut().spans_all = true;
        tree.insert(Some(root), spanner);
        let mut wrapper = block(None);
        wrapper.margin[0] = LengthValue::Px(margin);
        wrapper.padding[0] = LengthValue::Px(9.);
        wrapper.padding[2] = LengthValue::Px(13.);
        let parent = tree.insert(Some(root), wrapper);
        for &height in heights {
            let mut child = block(Some(height));
            child.size_containment_mut();
            tree.insert(Some(parent), child);
        }
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let columns = job.arena().get(id);
        assert_eq!(columns.size.height.raw(), expected * 64);
        let piece = columns.children.get(1).unwrap();
        assert_eq!(job.arena().get(piece.fragment).node, parent);
        assert_eq!(piece.offset.y.to_f64(), 10. + f64::from(margin));
    }
}

#[test]
fn an_empty_child_keeps_its_collapsed_margin_after_a_spanner() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, None, ColumnFill::Balance));
    let mut span = block(Some(10.));
    span.column_style_mut().spans_all = true;
    tree.insert(Some(root), span);
    let parent = tree.insert(Some(root), block(None));
    let mut spacer = block(None);
    spacer.margin[2] = LengthValue::Px(20.);
    let empty = tree.insert(Some(parent), spacer);
    let mut child = block(Some(30.));
    child.size_containment_mut();
    let whole = tree.insert(Some(parent), child);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    assert_eq!(job.arena().get(id).size.height.to_f64(), 40.);
    assert_eq!(geometry(&job, id, empty), [(0, 0, 30 * 64, 300 * 64, 0)]);
    assert_eq!(
        geometry(&job, id, whole),
        [(0, 300 * 64, 10 * 64, 300 * 64, 30 * 64)]
    );
}

#[test]
fn an_empty_child_at_the_column_end_needs_room_for_the_next_block() {
    for (span, margin, height, offset, x, y) in [
        (false, 15., 20., 15, 400, 0),
        (false, 20., 40., 20, 200, 20),
        (true, 10., 50., 20, 0, 20),
        (true, 30., 70., 50, 200, 20),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut before = block(Some(if span { 20. } else { 5. }));
        let mut wrapper = block(None);
        if span {
            before.column_style_mut().spans_all = true;
            wrapper.padding[2] = LengthValue::Px(10.);
        } else {
            before.column_style_mut().breaks[1] = ColumnBreak::Force;
        }
        tree.insert(Some(root), before);
        let parent = tree.insert(Some(root), wrapper);
        let mut first = block(Some(0.));
        first.size_containment_mut();
        let empty = tree.insert(Some(parent), first);
        let mut last = block(Some(20.));
        last.size_containment_mut();
        last.margin[0] = LengthValue::Px(margin);
        let whole = tree.insert(Some(parent), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.to_f64(), height);
        let left = if span { 0 } else { 200 };
        assert_eq!(
            geometry(&job, id, empty),
            [(0, left * 64, offset * 64, 200 * 64, 0)]
        );
        assert_eq!(
            geometry(&job, id, whole),
            [(0, x * 64, y * 64, 200 * 64, 20 * 64)]
        );
    }
}

#[test]
fn only_a_margin_at_the_resumed_start_can_require_a_taller_column() {
    for (prior, height, x, y) in [(5., 22.5, 400, 0), (0., 40., 200, 20)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut before = block(Some(5.));
        before.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(root), before);
        let outer = tree.insert(Some(root), block(None));
        tree.insert(Some(outer), block(Some(prior)));
        let inner = tree.insert(Some(outer), block(None));
        let mut empty = block(Some(0.));
        empty.size_containment_mut();
        tree.insert(Some(inner), empty);
        let mut last = block(Some(20.));
        last.size_containment_mut();
        last.margin[0] = LengthValue::Px(20.);
        let whole = tree.insert(Some(inner), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.to_f64(), height);
        assert_eq!(
            geometry(&job, id, whole),
            [(0, x * 64, y * 64, 200 * 64, 20 * 64)]
        );
    }
}

#[test]
fn a_lifted_sibling_after_a_spanner_counts_only_its_part_below_the_row_start() {
    for (height, first_height, padding) in [
        (0., 10., 10.),
        (100., 10., 10.),
        (100., 0., 10.),
        (100., 10., 0.),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut span = block(Some(height));
        span.column_style_mut().spans_all = true;
        tree.insert(Some(root), span);
        let mut wrapper = block(None);
        wrapper.padding[2] = LengthValue::Px(padding);
        let parent = tree.insert(Some(root), wrapper);
        let mut first = block(Some(first_height));
        first.size_containment_mut();
        tree.insert(Some(parent), first);
        let mut last = block(Some(20.));
        last.size_containment_mut();
        last.margin[0] = LengthValue::Px(-30.);
        let lifted = tree.insert(Some(parent), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            job.arena().get(id).size.height.to_f64(),
            f64::from(height + 10.)
        );
        assert_eq!(
            geometry(&job, id, lifted),
            [(
                0,
                0,
                (height as i32 + first_height as i32 - 30) * 64,
                200 * 64,
                20 * 64
            )]
        );
    }
}

#[test]
fn a_negative_margin_can_lift_a_whole_block_above_the_row_after_a_spanner() {
    for (fill, height, nested, expected) in [
        (ColumnFill::Auto, Some(60.), false, 60.),
        (ColumnFill::Balance, None, false, 15.),
        (ColumnFill::Auto, Some(60.), true, 60.),
        (ColumnFill::Balance, None, true, 15.),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, height, fill));
        let mut spanner = block(Some(10.));
        spanner.column_style_mut().spans_all = true;
        spanner.margin[2] = LengthValue::Px(5.);
        tree.insert(Some(root), spanner);
        let mut child = block(Some(5.));
        child.size_containment_mut();
        child.margin[0] = LengthValue::Px(-7.);
        let parent = if nested {
            tree.insert(Some(root), block(None))
        } else {
            root
        };
        let node = tree.insert(Some(parent), child);
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let columns = job.arena().get(id);
        assert_eq!(columns.size.height.to_f64(), expected);
        assert_eq!(columns.children.len(), 2);
        let piece = columns.children.get(1).unwrap();
        let fragment = job.arena().get(piece.fragment);
        assert_eq!(fragment.node, if nested { parent } else { node });
        assert_eq!(piece.offset.y.to_f64(), 8.);
        assert_eq!(fragment.size.height.to_f64(), 5.);
    }
}

#[test]
fn a_child_after_a_forced_break_uses_the_new_column_start() {
    for (prev, margin, first_height, child_margin, height, x, y) in [
        (0., 0., 0., -10., 20., 200, -10),
        (0., 0., 5., -30., 10., 400, -25),
        (10., 0., 5., -10., 25., 200, -5),
        (10., 10., 5., -30., 20., 200, -15),
        (0., -10., 5., -30., 10., 400, -35),
        (30., -10., 0., 10., 30., 200, 0),
        (0., -15., 0., 5., 20., 200, -10),
        (0., 0., 0., 10., 30., 200, 0),
        (0., 0., 0., 15., 30., 400, 0),
        (0., -15., 0., 20., 25., 200, -15),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut preceding = block(Some(20.));
        preceding.margin[2] = LengthValue::Px(prev);
        preceding.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(root), preceding);
        let mut wrapper = block(None);
        wrapper.margin[0] = LengthValue::Px(margin);
        wrapper.padding[2] = LengthValue::Px(10.);
        let parent = tree.insert(Some(root), wrapper);
        let mut first = block(Some(first_height));
        first.size_containment_mut();
        tree.insert(Some(parent), first);
        let mut last = block(Some(20.));
        last.size_containment_mut();
        last.margin[0] = LengthValue::Px(child_margin);
        let node = tree.insert(Some(parent), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.to_f64(), height);
        assert_eq!(
            geometry(&job, id, node),
            [(0, x * 64, y * 64, 200 * 64, 20 * 64)]
        );
    }
}

#[test]
fn end_padding_can_preserve_a_signed_margin_through_an_empty_child() {
    for (count, before, padding, size, margin, height, x, y) in [
        (3, 20., 40., 20, 9., 54., 200, -6),
        (4, 30., 20., 20, 9., 25., 300, -15),
        (4, 20., 10., 10, 6., 10., 300, -15),
        (4, 20., 10., 20, 1., 16., 300, -14),
        (4, 30., 10., 20, 1., 15., 300, -15),
        (4, 20., 10., 20, 6., 20., 150, -15),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        let mut preceding = block(Some(before));
        preceding.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(root), preceding);
        let mut wrapper = block(None);
        wrapper.margin[0] = LengthValue::Px(-15.);
        wrapper.padding[2] = LengthValue::Px(padding);
        let parent = tree.insert(Some(root), wrapper);
        tree.insert(Some(parent), block(Some(0.)));
        let mut last = block(Some(size as f32));
        last.size_containment_mut();
        last.margin[0] = LengthValue::Px(margin);
        let node = tree.insert(Some(parent), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.to_f64(), height);
        let width = 600 / i32::from(count);
        assert_eq!(
            geometry(&job, id, node),
            [(0, x * 64, y * 64, width * 64, size * 64)]
        );
    }
}

#[test]
fn a_percentage_margin_after_a_forced_break_uses_the_content_width() {
    for (border, padding) in [(0, 0), (0, 10), (10, 0), (10, 10)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut wrapper = block(None);
        wrapper.border.left = LayoutUnit::from_raw(border * 64);
        wrapper.border.right = wrapper.border.left;
        wrapper.padding[1] = LengthValue::Px(padding as f32);
        wrapper.padding[3] = wrapper.padding[1];
        let parent = tree.insert(Some(root), wrapper);
        let mut first = block(Some(10.));
        first.size_containment_mut();
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), first);
        let mut last = block(Some(20.));
        last.size_containment_mut();
        last.margin[0] = LengthValue::Percent(0.1);
        let child = tree.insert(Some(parent), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let width = 200 - 2 * (border + padding);
        assert_eq!(
            job.arena().get(id).size.height.raw(),
            (width / 10 + 20) * 64
        );
        assert_eq!(
            geometry(&job, id, child),
            [(
                0,
                (200 + border + padding) * 64,
                width / 10 * 64,
                width * 64,
                20 * 64
            )]
        );
    }
}

#[test]
fn size_containment_keeps_the_margin_after_a_forced_break_with_the_end_padding() {
    for (before, margin, nested, expected) in [
        (0., 20., false, 69.),
        (0., 20., true, 77.),
        (0., -9., false, 40.),
        (0., -9., true, 48.),
        (20., -9., false, 40.),
        (20., -30., false, 19.5),
        (5., -30., false, 19.),
        (-20., 25., false, 74.),
        (-30., -9., false, 40.),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut wrapper = block(None);
        wrapper.padding[0] = LengthValue::Px(9.);
        wrapper.padding[2] = LengthValue::Px(13.);
        let parent = tree.insert(Some(root), wrapper);
        let mut first = block(Some(10.));
        first.margin[2] = LengthValue::Px(before);
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), first);
        let mut next = block(None);
        next.margin[0] = LengthValue::Px(margin);
        if nested {
            next.padding[0] = LengthValue::Px(3.);
            next.padding[2] = LengthValue::Px(5.);
            let inner = tree.insert(Some(parent), next);
            let mut child = block(Some(36.));
            child.size_containment_mut();
            tree.insert(Some(inner), child);
        } else {
            next.size[1] = LengthValue::Px(36.);
            next.size_containment_mut();
            tree.insert(Some(parent), next);
        }
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let row = job.arena().get(id);
        assert_eq!(
            row.size.height.to_f64(),
            expected,
            "{before} {margin} {nested}"
        );
        assert_eq!(row.children.len(), 2);
        let continuation = row.children.get(1).unwrap();
        assert_eq!(continuation.offset.y, LayoutUnit::ZERO);
        let second = job.arena().get(continuation.fragment);
        assert_eq!(
            second.children.get(0).unwrap().offset.y.to_f64(),
            f64::from(margin)
        );
    }
}

#[test]
fn a_split_after_a_negative_margin_cannot_revisit_a_forced_break() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, Some(20.), ColumnFill::Auto));
    tree.insert(Some(root), block(Some(10.)));
    let mut wrapper = block(None);
    wrapper.column_style_mut().breaks[0] = ColumnBreak::Force;
    let parent = tree.insert(Some(root), wrapper);
    let mut first = block(Some(7.));
    first.size_containment_mut();
    first.margin[2] = LengthValue::Px(-32.);
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(parent), first);
    let last = tree.insert(Some(parent), block(Some(35.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    job.start(root, ConstraintSpace::default(), Solver::Block)
        .unwrap();
    // The final division starts at 5 px in the unbroken flow, before
    // the 10 px break that started the second column.
    let Poll::Done(layout) = job.step(&mut Budget::new(1024)) else {
        panic!("four columns must complete within one layout budget");
    };
    let row = job.arena().get(layout.root);
    assert_eq!(row.children.len(), 4);
    for (i, height) in [(2, 20.), (3, 15.)] {
        let piece = row.children.get(i).unwrap();
        assert_eq!(piece.offset.x.to_f64(), 150. * i as f64);
        let part = job.arena().get(piece.fragment);
        assert_eq!(part.node, parent);
        assert_eq!(part.children.len(), 1);
        let child = job.arena().get(part.children.get(0).unwrap().fragment);
        assert_eq!(child.node, last);
        assert_eq!(child.size.height.to_f64(), height);
    }
}

#[test]
fn a_forced_break_can_truncate_the_margin_before_an_indivisible_box() {
    for trailing in [0., 31.] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(45.), ColumnFill::Auto));
        let mut first = block(Some(21.));
        first.margin[2] = LengthValue::Px(trailing);
        tree.insert(Some(root), first);
        let mut last = block(Some(35.));
        last.size_containment_mut();
        last.column_style_mut().breaks[0] = ColumnBreak::Force;
        last.margin[0] = LengthValue::Px(12.);
        let node = tree.insert(Some(root), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let row = job.arena().get(id);
        assert_eq!(row.children.len(), 2);
        let c = row.children.get(1).unwrap();
        assert_eq!(job.arena().get(c.fragment).node, node);
        assert_eq!(c.offset.x.to_f64(), 400., "trailing margin {trailing}");
        assert_eq!(c.offset.y.to_f64(), 0.);
    }
}

#[test]
fn an_earlier_column_does_not_consume_space_after_a_negative_margin() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
    let mut first = block(Some(10.));
    first.size_containment_mut();
    first.margin[2] = LengthValue::Px(-51.);
    tree.insert(Some(root), first);
    let mut second = block(Some(16.));
    second.size_containment_mut();
    second.column_style_mut().breaks[0] = ColumnBreak::Force;
    second.margin[0] = LengthValue::Px(-9.);
    tree.insert(Some(root), second);
    let mut last = block(Some(7.));
    last.size_containment_mut();
    tree.insert(Some(root), last);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let row = job.arena().get(id);
    let offsets: Vec<_> = row
        .children
        .iter()
        .map(|c| (c.offset.x.to_f64(), c.offset.y.to_f64()))
        .collect();
    assert_eq!(offsets, [(0., 0.), (200., -9.), (200., 7.)]);
}

#[test]
fn forced_breaks_advance_even_when_the_next_column_starts_earlier() {
    for (end, start) in [(-20., 0.), (0., -20.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        for (i, height) in [10., 15., 20.].into_iter().enumerate() {
            let mut child = block(Some(height));
            child.size_containment_mut();
            if i < 2 {
                child.column_style_mut().breaks[1] = ColumnBreak::Force;
            }
            if i == 1 {
                child.margin[0] = LengthValue::Px(start);
                child.margin[2] = LengthValue::Px(end);
            }
            tree.insert(Some(root), child);
        }
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let row = job.arena().get(id);
        assert_eq!(row.size.height.to_f64(), 20.);
        let offsets: Vec<_> = row
            .children
            .iter()
            .map(|c| (c.offset.x.to_f64(), c.offset.y.to_f64()))
            .collect();
        assert_eq!(offsets, [(0., 0.), (200., f64::from(start)), (400., 0.)]);
    }
}

#[test]
fn a_trailing_margin_can_reach_below_a_lifted_block() {
    for (height, start, end, expected) in [
        (1., -1., 40., 20.),
        (1., -6., 10., 2.5),
        (1., -6., 2., 0.),
        (0., 1., 2., 1.),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, None, ColumnFill::Balance));
        let mut last = block(Some(height));
        last.margin[0] = LengthValue::Px(start);
        last.margin[2] = LengthValue::Px(end);
        tree.insert(Some(root), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.to_f64(), expected);
    }
}

#[test]
fn an_empty_first_child_keeps_its_leading_margin() {
    for (end, height) in [(0., 5.), (5., 5.), (20., 10.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, None, ColumnFill::Balance));
        let mut first = block(Some(0.));
        first.margin[0] = LengthValue::Px(5.);
        tree.insert(Some(root), first);
        let mut last = block(Some(0.));
        last.margin[2] = LengthValue::Px(end);
        let node = tree.insert(Some(root), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.to_f64(), height);
        assert_eq!(geometry(&job, id, node), [(0, 0, 5 * 64, 300 * 64, 0)]);
    }
}

#[test]
fn the_last_margin_contributes_to_the_balancing_estimate() {
    for (force, expected) in [(false, 25.), (true, 40.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, None, ColumnFill::Balance));
        let mut first = block(Some(10.));
        first.size_containment_mut();
        if force {
            first.column_style_mut().breaks[1] = ColumnBreak::Force;
        }
        tree.insert(Some(root), first);
        let mut last = block(Some(20.));
        last.size_containment_mut();
        last.margin[2] = LengthValue::Px(20.);
        tree.insert(Some(root), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.to_f64(), expected);
    }
}

#[test]
fn a_nested_break_keeps_the_children_on_each_side_in_tree_order() {
    for (margin, end_padding) in [(-15., 0.), (0., 10.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut wrapper = block(None);
        wrapper.padding[2] = LengthValue::Px(end_padding);
        let parent = tree.insert(Some(root), wrapper);
        let mut first = block(Some(10.));
        first.size_containment_mut();
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        let start = tree.insert(Some(parent), first);
        let mut next = block(Some(15.));
        next.size_containment_mut();
        next.margin[0] = LengthValue::Px(margin);
        if end_padding > 0. {
            next.margin[2] = LengthValue::Px(-30.);
        }
        let lifted = tree.insert(Some(parent), next);
        let mut last = block(Some(20.));
        last.size_containment_mut();
        last.column_style_mut().breaks[0] = ColumnBreak::Force;
        let end = tree.insert(Some(root), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let row = job.arena().get(id);
        assert_eq!(row.size.height.to_f64(), 20.);
        assert_eq!(row.children.len(), 3);
        for (i, node, y) in [(0, start, 0.), (1, lifted, margin)] {
            let c = row.children.get(i).unwrap();
            assert_eq!(c.offset.x.to_f64(), 200. * i as f64);
            let part = job.arena().get(c.fragment);
            assert_eq!(part.node, parent);
            assert_eq!(part.children.len(), 1);
            let piece = part.children.get(0).unwrap();
            assert_eq!(job.arena().get(piece.fragment).node, node);
            assert_eq!(piece.offset.y.to_f64(), f64::from(y));
            if i == 1 {
                assert_eq!(part.size.height.to_f64(), f64::from(end_padding));
            }
        }
        let c = row.children.get(2).unwrap();
        assert_eq!(job.arena().get(c.fragment).node, end);
        assert_eq!(c.offset.x.to_f64(), 400.);
    }
}

#[test]
fn balancing_measures_the_run_before_a_negative_margin_at_a_forced_break() {
    for (prefix, padding, expected) in [(false, 5., 15.), (true, 0., 30.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        if prefix {
            let mut first = block(Some(10.));
            first.size_containment_mut();
            first.column_style_mut().breaks[1] = ColumnBreak::Force;
            tree.insert(Some(root), first);
        }
        let mut sibling = block(Some(if prefix { 20. } else { 10. }));
        sibling.size_containment_mut();
        tree.insert(Some(root), sibling);
        let mut wrapper = block(None);
        wrapper.padding[0] = LengthValue::Px(padding);
        let parent = tree.insert(Some(root), wrapper);
        let mut first = block(Some(10.));
        first.size_containment_mut();
        first.margin[2] = LengthValue::Px(-30.);
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), first);
        let mut last = block(Some(15.));
        last.size_containment_mut();
        tree.insert(Some(parent), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.to_f64(), expected);
    }
}

#[test]
fn lifted_siblings_keep_the_break_before_a_size_contained_block() {
    for (force, before, after, expected, offset) in [
        (false, 0., 25., 40., 0.),
        (true, 0., 25., 65., 25.),
        (true, -30., -9., 31., -9.),
        (true, -30., 0., 40., 0.),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut wrapper = block(None);
        wrapper.padding[2] = LengthValue::Px(10.);
        let parent = tree.insert(Some(root), wrapper);
        let mut first = block(Some(10.));
        first.size_containment_mut();
        first.margin[0] = LengthValue::Px(-20.);
        first.margin[2] = LengthValue::Px(before);
        if force {
            first.column_style_mut().breaks[1] = ColumnBreak::Force;
        }
        tree.insert(Some(parent), first);
        let mut last = block(Some(30.));
        last.size_containment_mut();
        last.margin[0] = LengthValue::Px(after);
        let node = tree.insert(Some(parent), last);
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let row = job.arena().get(id);
        assert_eq!(row.size.height.to_f64(), expected);
        assert_eq!(row.children.len(), 2);
        let second = job.arena().get(row.children.get(1).unwrap().fragment);
        let piece = second.children.get(0).unwrap();
        assert_eq!(job.arena().get(piece.fragment).node, node);
        assert_eq!(piece.offset.y.to_f64(), offset);
    }
}

#[test]
fn size_containment_counts_the_part_below_the_column_start() {
    for (padding, margin, height, child_margin, expected) in [
        ([0., 22.], 10., 17., [-12., 11.], 48),
        ([0., 22.], 10., 17., [-32., 11.], 28),
        ([0., 22.], 10., 17., [-42., 11.], 22),
        ([7., 20.], 1., 40., [-10., 12.], 70),
        ([0., 0.], 2., 19., [-8., 0.], 13),
        ([5., 0.], 3., 15., [-30., 0.], 8),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut wrapper = block(None);
        wrapper.padding[0] = LengthValue::Px(padding[0]);
        wrapper.padding[2] = LengthValue::Px(padding[1]);
        wrapper.margin[0] = LengthValue::Px(margin);
        let parent = tree.insert(Some(root), wrapper);
        let mut child = block(Some(height));
        child.size_containment_mut();
        child.margin[0] = LengthValue::Px(child_margin[0]);
        child.margin[2] = LengthValue::Px(child_margin[1]);
        tree.insert(Some(parent), child);
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.raw(), expected * 64);
    }
}

#[test]
fn lifted_contents_leave_their_enclosing_decoration_in_the_column() {
    for (nested, scroll, margin) in [(true, false, -32.), (false, true, -32.), (true, true, -17.)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut wrapper = block(None);
        wrapper.padding[2] = LengthValue::Px(22.);
        wrapper.margin[0] = LengthValue::Px(margin);
        let parent = tree.insert(Some(root), wrapper);
        let parent = if nested {
            tree.insert(Some(parent), block(None))
        } else {
            parent
        };
        let mut child = block(Some(17.));
        if scroll {
            child.overflow = [Overflow::Hidden; 2];
        } else {
            child.size_containment_mut();
        }
        tree.insert(Some(parent), child);
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            job.arena().get(id).size.height.raw(),
            22 * 64,
            "{nested} {scroll}"
        );
    }
}

#[test]
fn a_fully_lifted_block_still_needs_room_for_each_decoration() {
    for (depth, start, end, expected) in [
        (1, 14., 11., Some(14)),
        (8, 0., 22., Some(22)),
        (1, 0., 0., Some(0)),
        (72, 0., 22., None),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut wrapper = block(None);
        wrapper.margin[0] = LengthValue::Px(-70.);
        let mut parent = tree.insert(Some(root), wrapper);
        for _ in 1..depth {
            parent = tree.insert(Some(parent), block(None));
        }
        let mut inner = block(None);
        inner.padding[0] = LengthValue::Px(start);
        inner.padding[2] = LengthValue::Px(end);
        let inner = tree.insert(Some(parent), inner);
        let mut child = block(Some(17.));
        child.size_containment_mut();
        tree.insert(Some(inner), child);
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let result = run(&mut job, root).0;
        if let Some(height) = expected {
            assert_eq!(
                job.arena().get(result.unwrap()).size.height.raw(),
                height * 64
            );
        } else {
            assert_eq!(
                result,
                Err(LayoutRefusal::UnsupportedFragmentation(
                    "boxes nested deeper than a cut visits"
                ))
            );
        }
    }
}

#[test]
fn size_containment_overflow_can_share_space_with_an_outer_edge() {
    for (height, maximum, padding, expected) in [
        (None, LengthValue::Px(50.), 20., 80),
        (None, LengthValue::Px(50.), 40., 90),
        (Some(50.), LengthValue::Auto, 40., 90),
        (Some(0.), LengthValue::Auto, 40., 80),
        (Some(81.), LengthValue::Auto, 40., 80),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut outer = block(None);
        outer.padding[2] = LengthValue::Px(padding);
        let parent = tree.insert(Some(root), outer);
        let mut inner = block(height);
        inner.max_size[1] = maximum;
        let inner = tree.insert(Some(parent), inner);
        let mut child = block(Some(80.));
        child.size_containment_mut();
        tree.insert(Some(inner), child);
        let releases = LayoutReleases::default();
        let mut job = releases.job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            job.arena().get(id).size.height.raw(),
            expected * 64,
            "{height:?} {maximum:?} {padding}"
        );
    }
}

fn balance_with_end_margin(
    mut wrapper: BoxStyle,
    first: Option<f32>,
    start: f32,
    margin: f32,
) -> LayoutUnit {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(6, None, ColumnFill::Balance));
    wrapper.margin[0] = LengthValue::Px(start);
    wrapper.padding[0] = LengthValue::Px(4.);
    wrapper.padding[2] = LengthValue::Px(7.);
    let parent = tree.insert(Some(root), wrapper);
    if let Some(height) = first {
        let mut sibling = block(Some(height));
        sibling.size_containment_mut();
        tree.insert(Some(parent), sibling);
    }
    let mut child = block(Some(29.));
    child.size_containment_mut();
    child.margin[0] = LengthValue::Px(margin);
    child.margin[2] = LengthValue::Px(12.);
    tree.insert(Some(parent), child);
    let releases = LayoutReleases::default();
    let mut job = releases.job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    job.arena().get(id).size.height
}

#[test]
fn size_containment_can_drop_an_adjoining_margin_at_a_sibling_break() {
    use LengthValue::{Auto, Px};
    for (height, minimum, first, start, margin, expected) in [
        (None, Px(17.), 8., 14., 4., 48),
        (None, Px(30.), 8., 14., 4., 48),
        (None, Px(40.), 8., 14., 4., 48),
        (None, Px(41.), 8., 14., 4., 29),
        (None, Px(38.), 8., 0., 0., 41),
        (Some(31.), Auto, 8., 14., 0., 29),
        (Some(34.), Auto, 8., 14., 4., 30),
        (Some(40.), Auto, 8., 14., 4., 36),
        (Some(41.), Auto, 8., 14., 4., 29),
        (Some(37.), Auto, 8., 0., 0., 29),
        (Some(4.), Auto, 18., 14., 4., 29),
        (Some(5.), Auto, 18., 14., 4., 36),
    ] {
        let mut wrapper = block(height);
        wrapper.min_size[1] = minimum;
        let balanced = balance_with_end_margin(wrapper, Some(first), start, margin);
        assert_eq!(
            balanced.raw(),
            expected * 64,
            "{height:?} {minimum:?} {start} {margin}"
        );
    }
}

#[test]
fn size_containment_keeps_in_flow_margins_but_not_the_wrappers_free_space() {
    use BoxSizing::{BorderBox, ContentBox};
    use LengthValue::{Auto, Px};
    for (sizing, height, minimum, expected) in [
        (ContentBox, None, Auto, 70),
        (ContentBox, None, Px(0.), 70),
        (ContentBox, None, Px(17.), 70),
        (ContentBox, None, Px(33.), 70),
        (ContentBox, None, Px(34.), 51),
        (BorderBox, None, Px(44.), 70),
        (BorderBox, None, Px(45.), 51),
        (ContentBox, Some(4.), Auto, 29),
        (ContentBox, Some(5.), Auto, 51),
        (ContentBox, Some(90.), Auto, 51),
        (ContentBox, None, Px(90.), 51),
    ] {
        let mut wrapper = block(height);
        wrapper.box_sizing = sizing;
        wrapper.min_size[1] = minimum;
        let balanced = balance_with_end_margin(wrapper, None, 14., 4.);
        assert_eq!(
            balanced.raw(),
            expected * 64,
            "{sizing:?} {height:?} {minimum:?}"
        );
    }
}

fn balanced_pieces(
    count: u16,
    mut wrapper: BoxStyle,
    [margin, start, end]: [f32; 3],
    heights: &[f32],
    [before, after]: [f32; 2],
) -> (f64, Vec<(f64, f64, f64, usize)>) {
    let mut tree = SimpleTree::default();
    let mut columns = container(count, None, ColumnFill::Balance);
    columns.size[0] = LengthValue::Px(120.);
    let root = tree.insert(None, columns);
    wrapper.margin[0] = LengthValue::Px(margin);
    wrapper.padding[0] = LengthValue::Px(start);
    wrapper.padding[2] = LengthValue::Px(end);
    let parent = tree.insert(Some(root), wrapper);
    for (index, &height) in heights.iter().enumerate() {
        let mut child = block(Some(height));
        child.size_containment_mut();
        if index + 1 == heights.len() {
            child.margin[0] = LengthValue::Px(before);
            child.margin[2] = LengthValue::Px(after);
        }
        tree.insert(Some(parent), child);
    }
    let releases = LayoutReleases::default();
    let mut job = releases.job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let row = job.arena().get(id);
    let pieces = row
        .children
        .iter()
        .map(|c| {
            let piece = job.arena().get(c.fragment);
            assert_eq!(piece.node, parent);
            (
                c.offset.x.to_f64(),
                c.offset.y.to_f64(),
                piece.size.height.to_f64(),
                piece.children.len(),
            )
        })
        .collect();
    (row.size.height.to_f64(), pieces)
}

fn capped_pieces(wrapper: BoxStyle, children: &[f32]) -> Vec<(f64, f64, usize)> {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(40.), ColumnFill::Balance));
    let parent = tree.insert(Some(root), wrapper);
    for &h in children {
        let mut child = block(Some(h));
        child.size_containment_mut();
        tree.insert(Some(parent), child);
    }
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let row = job.arena().get(id);
    row.children
        .iter()
        .map(|p| {
            let f = job.arena().get(p.fragment);
            (
                f.size.height.to_f64(),
                f.padding.bottom.to_f64(),
                f.children.len(),
            )
        })
        .collect()
}

#[test]
fn an_empty_child_leaves_the_minimum_height_to_divide() {
    let mut wrapper = block(None);
    wrapper.min_size[1] = LengthValue::Px(1.);
    assert_eq!(
        balanced_pieces(2, wrapper, [0.; 3], &[0.], [10., 0.]),
        (10.5, vec![(0., 10., 0.5, 1), (60., 0., 0.5, 0)])
    );
}

#[test]
fn an_empty_child_moves_with_the_only_decorated_edge() {
    let mut wrapper = block(Some(0.));
    wrapper.margin[0] = LengthValue::Px(35.);
    wrapper.padding[2] = LengthValue::Px(10.);
    assert_eq!(capped_pieces(wrapper, &[0.]), [(10., 10., 1)]);
}

#[test]
fn capped_columns_account_for_the_size_of_each_indivisible_child() {
    for (height, padding, children, expected) in [
        (70., 10., &[90., 10.][..], &[(80., 10., 1), (0., 0., 1)][..]),
        (95., 5., &[60., 5.], &[(60., 0., 1), (40., 5., 1)]),
        (95., 10., &[90.], &[(90., 0., 1), (15., 10., 0)]),
        (
            100.,
            10.,
            &[20., 60., 5.],
            &[(40., 0., 1), (60., 0., 1), (10., 10., 1)],
        ),
        (
            190.,
            10.,
            &[60., 60., 30.],
            &[(60., 0., 1), (60., 0., 1), (40., 0., 1), (40., 10., 0)],
        ),
    ] {
        let mut wrapper = block(Some(height));
        wrapper.padding[2] = LengthValue::Px(padding);
        assert_eq!(
            capped_pieces(wrapper, children),
            expected,
            "{height} {padding} {children:?}"
        );
    }
}

#[test]
fn a_column_can_discard_a_start_margin_but_must_keep_the_start_padding() {
    for (margin, padding, height, start, pieces, child_x, child_y) in [
        (25., 0., 50., 1, &[20, 20, 10][..], 200, 0),
        (20., 0., 50., 1, &[20, 20, 10], 200, 0),
        (100., 0., 20., 1, &[20, 0], 200, 0),
        (0., 25., 50., 0, &[25, 20, 20, 10], 200, 0),
        (0., 100., 20., 0, &[100, 20, 0], 200, 0),
        (5., 16., 50., 1, &[20, 20, 20, 6], 400, 0),
        (25., 5., 50., 1, &[20, 20, 15], 200, 5),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Balance));
        let mut wrapper = block(Some(height));
        wrapper.margin[0] = LengthValue::Px(margin);
        wrapper.padding[0] = LengthValue::Px(padding);
        let parent = tree.insert(Some(root), wrapper);
        let mut child = block(Some(15.));
        child.size_containment_mut();
        let first = tree.insert(Some(parent), child.clone());
        child.size[1] = LengthValue::Px(10.);
        tree.insert(Some(parent), child);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let expected: Vec<_> = pieces
            .iter()
            .enumerate()
            .map(|(i, h)| (i as u32, (start + i as i32) * 200 * 64, 0, 200 * 64, h * 64))
            .collect();
        assert_eq!(geometry(&job, id, parent), expected, "{margin} {padding}");
        assert_eq!(
            geometry(&job, id, first),
            [(0, child_x * 64, child_y * 64, 200 * 64, 15 * 64)]
        );
    }
}

#[test]
fn capped_columns_can_separate_the_edges_from_the_first_child() {
    let mut minimum = block(None);
    minimum.min_size[1] = LengthValue::Px(100.);
    for mut wrapper in [block(Some(100.)), minimum, block(None)] {
        wrapper.padding[0] = LengthValue::Px(5.);
        wrapper.padding[2] = LengthValue::Px(5.);
        assert_eq!(
            capped_pieces(wrapper, &[60., 5.]),
            [(40., 0., 0), (60., 0., 1), (10., 5., 1)]
        );
    }
    let mut natural = block(None);
    natural.padding[2] = LengthValue::Px(5.);
    assert_eq!(
        capped_pieces(natural.clone(), &[39.]),
        [(39., 0., 1), (5., 5., 0)]
    );
    assert_eq!(
        capped_pieces(natural, &[90., 10., 30.]),
        [(90., 0., 1), (40., 0., 1), (35., 5., 1)]
    );
}

#[test]
fn a_continuation_deducts_the_full_height_of_the_earlier_column() {
    for fixed in [false, true] {
        let mut wrapper = block(fixed.then_some(77.));
        if !fixed {
            wrapper.min_size[1] = LengthValue::Px(77.);
        }
        assert_eq!(
            balanced_pieces(2, wrapper, [1., 2., 0.], &[5., 4., 39.], [0., 7.]),
            (40., vec![(0., 1., 39., 2), (60., 0., 40., 1)])
        );
    }
}

#[test]
fn a_break_in_trailing_space_cannot_replay_an_earlier_empty_child() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut wrapper = block(None);
    wrapper.min_size[1] = LengthValue::Px(20.);
    wrapper.margin[0] = LengthValue::Px(25.);
    wrapper.padding[0] = LengthValue::Px(5.);
    wrapper.padding[2] = LengthValue::Px(11.);
    let parent = tree.insert(Some(root), wrapper);
    let mut empty = block(Some(0.));
    empty.size_containment_mut();
    empty.margin[0] = LengthValue::Px(20.);
    empty.margin[2] = LengthValue::Px(-10.);
    let first = tree.insert(Some(parent), empty.clone());
    empty.margin[0] = LengthValue::Px(-25.);
    empty.margin[2] = LengthValue::Px(-50.);
    empty.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(parent), empty);
    let mut last = block(Some(5.));
    last.size_containment_mut();
    last.margin[2] = LengthValue::Px(-25.);
    let node = tree.insert(Some(parent), last);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    assert_eq!(geometry(&job, id, first), [(0, 0, 50 * 64, 200 * 64, 0)]);
    assert_eq!(
        geometry(&job, id, node),
        [(0, 200 * 64, 0, 200 * 64, 5 * 64)]
    );
}

#[test]
fn a_break_in_free_space_leaves_room_for_the_entire_end_decoration() {
    let mut minimum = block(None);
    minimum.min_size[1] = LengthValue::Px(62.);
    for wrapper in [minimum, block(Some(62.))] {
        assert_eq!(
            balanced_pieces(4, wrapper, [1., 0., 13.], &[31., 19.], [0., 7.]),
            (
                32.,
                vec![(0., 1., 31., 1), (30., 0., 31., 1), (60., 0., 13., 0)]
            )
        );
    }
}

#[test]
fn a_short_block_keeps_its_border_size_while_its_children_continue() {
    assert_eq!(
        balanced_pieces(
            3,
            block(Some(0.)),
            [7., 4., 0.],
            &[8., 16., 6., 13.],
            [0., 0.]
        ),
        (
            19.,
            vec![(0., 7., 4., 1), (40., 0., 0., 1), (80., 0., 0., 2)]
        )
    );
    assert_eq!(
        balanced_pieces(2, block(Some(23.)), [3., 8., 5.], &[31., 39.], [3., 1.]),
        (42., vec![(0., 3., 36., 1), (60., 0., 0., 1)])
    );
}

#[test]
fn a_whole_child_and_its_end_margin_can_fill_the_next_column() {
    let w = 150 * 64;
    for (lead, pad, cap, leaf, size, margin, height, start, row) in [
        (18., [6., 8.], 37., 18., 11., 2., 10, 0., 24),
        (6., [8., 2.], 12., 3., 8., -1., 3, 2., 11),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(4, None, ColumnFill::Balance));
        tree.insert(Some(root), contained(lead));
        let (_, _, whole) =
            capped_block_with_a_divisible_leaf(&mut tree, root, cap, pad, leaf, size);
        let mut child = contained(size);
        child.margin[2] = LengthValue::Px(margin);
        tree.set_style(whole, child);
        let mut sibling = contained(height as f32);
        sibling.margin[0] = LengthValue::Px(start);
        let next = tree.insert(Some(root), sibling);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(geometry(&job, id, root), [(0, 0, 0, 4 * w, row * 64)]);
        assert_eq!(geometry(&job, id, next), [(0, 3 * w, 0, w, height * 64)]);
    }
}

#[test]
fn a_collapsed_end_margin_counts_in_the_unbroken_share() {
    let mut wrapper = block(None);
    wrapper.min_size[1] = LengthValue::Px(0.);
    assert_eq!(
        balanced_pieces(2, wrapper, [0., 2., 0.], &[20., 7.], [10., 7.]),
        (23., vec![(0., 0., 23., 1), (60., 0., 7., 1)])
    );
}

#[test]
fn a_short_block_can_end_before_its_first_child() {
    for (count, edges, heights, margins, expected) in [
        (4, [15., 0., 1.], &[4., 13.][..], [0., 20.], 17.),
        (3, [15., 8., 5.], &[24., 9.], [0., 20.], 33.),
        (6, [19., 8., 9.], &[16., 13.], [7., 0.], 43.),
        (6, [21., 8., 9.], &[16., 13.], [7., 0.], 44.),
        (6, [7., 8., 1.], &[11.], [0., 1.], 19.),
        (3, [3., 8., 1.], &[12.], [10., 0.], 33.),
    ] {
        let (height, _) = balanced_pieces(count, block(Some(0.)), edges, heights, margins);
        assert_eq!(height, expected, "{edges:?} {heights:?}");
    }
}

#[test]
fn a_minimum_keeps_the_last_child_with_its_trailing_margin() {
    let mut wrapper = block(None);
    wrapper.min_size[1] = LengthValue::Px(0.);
    assert_eq!(
        balanced_pieces(6, wrapper, [0., 8., 1.], &[4., 7.], [3., 20.]),
        (28., vec![(0., 0., 28., 1), (20., 0., 28., 1)])
    );
}

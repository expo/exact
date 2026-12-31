use super::*;

#[test]
fn an_oversized_child_can_share_its_column_with_a_lifted_sibling() {
    for (margin, x, y) in [(-110, 0, -10), (-25, 300, 0)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, Some(50.), ColumnFill::Auto));
        let parent = tree.insert(Some(root), block(None));
        let mut child = block(Some(100.));
        child.size_containment_mut();
        let whole = tree.insert(Some(parent), child);
        let mut lifted = block(Some(45.));
        lifted.margin[0] = LengthValue::Px(margin as f32);
        let sibling = tree.insert(Some(root), lifted);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(geometry(&job, id, whole), [(0, 0, 0, 300 * 64, 100 * 64)]);
        assert_eq!(
            geometry(&job, id, sibling),
            [(0, x * 64, y * 64, 300 * 64, 45 * 64)]
        );
    }
}

#[test]
fn lifted_siblings_wait_for_the_last_piece_of_an_avoided_block() {
    for contained in [false, true] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, Some(50.), ColumnFill::Auto));
        let mut first = block((!contained).then_some(100.));
        first.padding[2] = LengthValue::Px(10.);
        first.column_style_mut().avoid_inside = true;
        first.column_style_mut().breaks[1] = ColumnBreak::Avoid;
        let parent = tree.insert(Some(root), first);
        if contained {
            let mut child = block(Some(100.));
            child.size_containment_mut();
            tree.insert(Some(parent), child);
        }
        let mut lifted = block(Some(45.));
        lifted.margin[0] = LengthValue::Px(-110.);
        let a = tree.insert(Some(root), lifted);
        let b = tree.insert(Some(root), block(Some(45.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let row = job.arena().get(id);
        let pieces: Vec<_> = row
            .children
            .iter()
            .filter_map(|c| {
                let f = job.arena().get(c.fragment);
                (f.node == parent).then_some((f.size.height.to_f64(), f.padding.bottom.to_f64()))
            })
            .collect();
        if contained {
            assert_eq!(pieces, [(100., 0.), (10., 10.)]);
        } else {
            assert_eq!(pieces, [(50., 0.), (50., 0.), (10., 10.)]);
        }
        let x = if contained { 300 } else { 600 };
        assert_eq!(
            geometry(&job, id, a),
            [(0, x * 64, -100 * 64, 300 * 64, 45 * 64)]
        );
        assert_eq!(
            geometry(&job, id, b),
            [(0, x * 64, -55 * 64, 300 * 64, 45 * 64)]
        );
    }
}

#[test]
fn a_float_that_fits_stays_whole_beside_a_sibling_break() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, Some(100.), ColumnFill::Auto));
    let mut float = block(None);
    float.float = FloatSide::Left;
    float.size[0] = LengthValue::Px(40.);
    let parent = tree.insert(Some(root), float);
    tree.insert(Some(parent), block(Some(30.)));
    let mut last = block(Some(20.));
    last.size_containment_mut();
    last.margin[0] = LengthValue::Px(30.);
    let child = tree.insert(Some(parent), last);
    let mut before = block(Some(45.));
    before.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(root), before);
    let mut after = block(Some(100.));
    after.size_containment_mut();
    tree.insert(Some(root), after);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    assert_eq!(
        geometry(&job, id, child),
        [(0, 0, 60 * 64, 40 * 64, 20 * 64)]
    );
    assert_eq!(geometry(&job, id, parent), [(0, 0, 0, 40 * 64, 80 * 64)]);
}

#[test]
fn a_finished_float_cannot_push_siblings_past_a_forced_break() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, Some(100.), ColumnFill::Auto));
    let mut float = block(Some(80.));
    float.float = FloatSide::Left;
    float.size[0] = LengthValue::Px(40.);
    let floated = tree.insert(Some(root), float);
    let mut first = block(Some(45.));
    first.margin[2] = LengthValue::Px(-70.);
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(root), first);
    let second = tree.insert(Some(root), block(Some(10.)));
    let last = tree.insert(Some(root), block(Some(10.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    assert_eq!(geometry(&job, id, floated), [(0, 0, 0, 40 * 64, 80 * 64)]);
    assert_eq!(
        geometry(&job, id, second),
        [(0, 200 * 64, 0, 200 * 64, 10 * 64)]
    );
    assert_eq!(
        geometry(&job, id, last),
        [(0, 200 * 64, 10 * 64, 200 * 64, 10 * 64)]
    );
}

#[test]
fn a_lifted_float_follows_its_sibling_across_a_forced_break() {
    for (height, margin, row) in [(15, 0, 20), (15, 12, 20), (50, 0, 30), (50, 12, 42)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, None, ColumnFill::Balance));
        let mut wrapper = block(None);
        wrapper.padding[2] = LengthValue::Px(10.);
        let parent = tree.insert(Some(root), wrapper);
        let mut first = block(Some(20.));
        first.size_containment_mut();
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), first);
        let mut last = block(Some(15.));
        last.size_containment_mut();
        last.margin[2] = LengthValue::Px(-35.);
        tree.insert(Some(parent), last);
        let mut float = block(Some(height as f32));
        float.margin[0] = LengthValue::Px(margin as f32);
        float.float = FloatSide::Left;
        float.size[0] = LengthValue::Px(40.);
        let child = tree.insert(Some(parent), float);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            geometry(&job, id, child),
            [(0, 300 * 64, (margin - 20) * 64, 40 * 64, height * 64)]
        );
        assert_eq!(job.arena().get(id).size.height.raw(), row * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, 0, 300 * 64, row * 64),
                (1, 300 * 64, 0, 300 * 64, 10 * 64)
            ]
        );
    }
}

#[test]
fn a_forced_break_in_a_wrapper_survives_boxless_ancestors() {
    for depth in [0, 1, 2] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, Some(100.), ColumnFill::Auto));
        let mut parent = root;
        for _ in 0..depth {
            let mut contents = block(None);
            contents.display = Display::Contents;
            parent = tree.insert(Some(parent), contents);
        }
        let wrapper = tree.insert(Some(parent), block(None));
        let mut first = block(Some(10.));
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        let before = tree.insert(Some(wrapper), first);
        let after = tree.insert(Some(wrapper), block(Some(10.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(geometry(&job, id, before), [(0, 0, 0, 300 * 64, 10 * 64)]);
        assert_eq!(
            geometry(&job, id, after),
            [(0, 300 * 64, 0, 300 * 64, 10 * 64)]
        );
    }
}

#[test]
fn static_positions_follow_the_sibling_that_forced_the_break() {
    for relative in [false, true] {
        let mut tree = SimpleTree::default();
        let mut outer = container(3, Some(30.), ColumnFill::Auto);
        outer.position = Position::Relative;
        let root = tree.insert(None, outer);
        let parent = if relative {
            let mut inner = block(None);
            inner.position = Position::Relative;
            tree.insert(Some(root), inner)
        } else {
            root
        };
        let mut absolute = block(Some(10.));
        absolute.position = Position::Absolute;
        absolute.size[0] = LengthValue::Px(10.);
        tree.insert(Some(parent), block(Some(5.)));
        let before = tree.insert(Some(parent), absolute.clone());
        let mut forced = block(Some(5.));
        forced.margin[2] = LengthValue::Px(-40.);
        forced.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), forced);
        let after = tree.insert(Some(parent), absolute);
        tree.insert(Some(parent), block(Some(10.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            geometry(&job, id, before),
            [(0, 0, 5 * 64, 10 * 64, 10 * 64)]
        );
        assert_eq!(
            geometry(&job, id, after),
            [(0, 200 * 64, 0, 10 * 64, 10 * 64)]
        );
    }
}

#[test]
fn an_inline_placeholder_in_an_empty_block_keeps_its_static_position() {
    for lead in [0, 5] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(60.), ColumnFill::Auto));
        if lead > 0 {
            tree.insert(Some(root), block(Some(lead as f32)));
        }
        let mut relative = block(None);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        let mut inline = block(None);
        inline.display = Display::Inline;
        let span = tree.insert(Some(parent), inline);
        let mut absolute = block(Some(10.));
        absolute.position = Position::Absolute;
        absolute.size[0] = LengthValue::Px(10.);
        let child = tree.insert(Some(span), absolute);
        let mut before = block(Some(20.));
        before.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(root), before);
        let last = tree.insert(Some(root), block(Some(10.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run_with_shaping(&mut job, root).unwrap();
        assert_eq!(geometry(&job, id, parent), [(0, 0, lead * 64, 200 * 64, 0)]);
        assert_eq!(
            geometry(&job, id, child),
            [(0, 0, lead * 64, 10 * 64, 10 * 64)]
        );
        assert_eq!(
            geometry(&job, id, last),
            [(0, 200 * 64, 0, 200 * 64, 10 * 64)]
        );
    }
}

#[test]
fn a_break_inside_a_monolithic_box_cannot_move_a_static_position() {
    for (contained, local) in [(true, true), (true, false), (false, true), (false, false)] {
        let mut tree = SimpleTree::default();
        let mut outer = container(3, Some(30.), ColumnFill::Auto);
        outer.position = Position::Relative;
        let root = tree.insert(None, outer);
        let parent = if local {
            let mut relative = block(None);
            relative.position = Position::Relative;
            tree.insert(Some(root), relative)
        } else {
            root
        };
        let mut whole = block(Some(20.));
        if contained {
            whole.size_containment_mut();
        } else {
            whole.overflow = [Overflow::Hidden; 2];
        }
        let owner = tree.insert(Some(parent), whole);
        let inner = tree.insert(Some(owner), block(None));
        let mut first = block(Some(5.));
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), first);
        let mut absolute = block(Some(5.));
        absolute.position = Position::Absolute;
        absolute.size[0] = LengthValue::Px(10.);
        let child = tree.insert(Some(inner), absolute);
        tree.insert(Some(inner), block(Some(5.)));
        let mut later = block(Some(10.));
        later.column_style_mut().breaks[0] = ColumnBreak::Force;
        let next = tree.insert(Some(root), later);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(geometry(&job, id, child), [(0, 0, 5 * 64, 10 * 64, 5 * 64)]);
        assert_eq!(
            geometry(&job, id, next),
            [(0, 200 * 64, 0, 200 * 64, 10 * 64)]
        );
    }
}

#[test]
fn a_static_position_in_a_nested_block_follows_its_preceding_sibling() {
    for (depth, before, after, x, y) in [
        (1, false, false, 0, 20),
        (2, false, false, 0, 20),
        (1, true, false, 0, 20),
        (2, true, false, 0, 20),
        (1, false, true, 200, 0),
        (2, false, true, 200, 0),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(40.), ColumnFill::Auto));
        tree.insert(Some(root), block(Some(10.)));
        let mut parent = root;
        for _ in 0..depth {
            parent = tree.insert(Some(parent), block(None));
        }
        let mut first = block(Some(10.));
        if after {
            first.column_style_mut().breaks[1] = ColumnBreak::Force;
        }
        tree.insert(Some(parent), first);
        let mut child = block(Some(5.));
        child.size[0] = LengthValue::Px(10.);
        child.position = Position::Absolute;
        let node = tree.insert(Some(parent), child);
        let mut second = block(Some(10.));
        if before {
            second.column_style_mut().breaks[0] = ColumnBreak::Force;
        }
        tree.insert(Some(parent), second);
        let mut following = block(Some(10.));
        following.column_style_mut().breaks[0] = ColumnBreak::Force;
        tree.insert(Some(root), following);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            geometry(&job, id, node),
            [(0, x * 64, y * 64, 10 * 64, 5 * 64)]
        );
    }
}

#[test]
fn a_nested_static_position_follows_its_own_siblings() {
    for (forced, contained) in [(false, false), (false, true), (true, false)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(30.), ColumnFill::Auto));
        let mut relative = block(None);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        let inner = tree.insert(Some(parent), block(None));
        if forced {
            let mut first = block(Some(10.));
            first.column_style_mut().breaks[1] = ColumnBreak::Force;
            tree.insert(Some(inner), first);
        } else {
            tree.insert(Some(inner), block(Some(20.)));
            let mut whole = block(Some(20.));
            if contained {
                whole.size_containment_mut();
            } else {
                whole.overflow = [Overflow::Hidden; 2];
            }
            tree.insert(Some(inner), whole);
        }
        let mut child = block(Some(5.));
        child.position = Position::Absolute;
        child.size[0] = LengthValue::Px(10.);
        let node = tree.insert(Some(inner), child);
        tree.insert(Some(inner), block(Some(8.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let y = if forced { 0 } else { 20 };
        assert_eq!(
            geometry(&job, id, node),
            [(0, 200 * 64, y * 64, 10 * 64, 5 * 64)]
        );
    }
}

#[test]
fn a_later_column_break_keeps_the_static_position_in_its_parent() {
    for (display, y) in [(Display::Flex, 0), (Display::FlowRoot, 5)] {
        let mut tree = SimpleTree::default();
        let mut outer = container(2, None, ColumnFill::Balance);
        outer.position = Position::Relative;
        let root = tree.insert(None, outer);
        let mut parent = block(None);
        parent.display = display;
        let parent = tree.insert(Some(root), parent);
        let mut first = block(Some(5.));
        first.size[0] = LengthValue::Px(11.);
        if display == Display::Flex {
            first.column_style_mut().breaks[1] = ColumnBreak::Force;
        }
        tree.insert(Some(parent), first);
        let mut child = block(Some(5.));
        child.position = Position::Absolute;
        child.size[0] = LengthValue::Px(5.);
        let node = tree.insert(Some(parent), child);
        let mut last = block(Some(5.));
        last.size[0] = LengthValue::Px(9.);
        tree.insert(Some(parent), last);
        let mut following = block(Some(10.));
        following.column_style_mut().breaks[0] = ColumnBreak::Force;
        let next = tree.insert(Some(root), following);
        let mut solvers = registry();
        exact_layout_flex::register_flex(&mut solvers);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, solvers);
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(geometry(&job, id, node), [(0, 0, y * 64, 5 * 64, 5 * 64)]);
        assert_eq!(
            geometry(&job, id, next),
            [(0, 300 * 64, 0, 300 * 64, 10 * 64)]
        );
    }
}

#[test]
fn an_automatic_inset_follows_flow_past_an_early_column_break() {
    for (top, y, contents) in [
        (LengthValue::Auto, 25, false),
        (LengthValue::Auto, 25, true),
        (LengthValue::Px(45.), 15, false),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(30.), ColumnFill::Auto));
        let mut relative = block(None);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        let parent = if contents {
            let mut ancestor = block(None);
            ancestor.display = Display::Contents;
            tree.insert(Some(parent), ancestor)
        } else {
            parent
        };
        tree.insert(Some(parent), block(Some(20.)));
        let mut child = block(Some(5.));
        child.position = Position::Absolute;
        child.size[0] = LengthValue::Px(10.);
        let before = tree.insert(Some(parent), child.clone());
        let mut middle = block(Some(20.));
        middle.overflow = [Overflow::Hidden; 2];
        tree.insert(Some(parent), middle);
        tree.insert(Some(parent), block(Some(5.)));
        child.inset[0] = top;
        let node = tree.insert(Some(parent), child);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            geometry(&job, id, before),
            [(0, 0, 20 * 64, 10 * 64, 5 * 64)]
        );
        assert_eq!(
            geometry(&job, id, node),
            [(0, 200 * 64, y * 64, 10 * 64, 5 * 64)]
        );
    }
}

#[test]
fn a_definite_inset_uses_the_column_height_across_forced_breaks() {
    for margin in [-40., 0., 15.] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(30.), ColumnFill::Auto));
        let mut relative = block(None);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        for i in 0..3 {
            let mut child = block(Some(10.));
            if i < 2 {
                child.column_style_mut().breaks[1] = ColumnBreak::Force;
            }
            if i == 1 {
                child.margin[2] = LengthValue::Px(margin);
            }
            tree.insert(Some(parent), child);
        }
        let mut abs = block(Some(20.));
        abs.position = Position::Absolute;
        abs.inset[0] = LengthValue::Px(15.);
        abs.inset[3] = LengthValue::Px(0.);
        abs.size[0] = LengthValue::Px(10.);
        let node = tree.insert(Some(parent), abs);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            geometry(&job, id, node),
            [
                (0, 0, 15 * 64, 10 * 64, 15 * 64),
                (1, 200 * 64, 0, 10 * 64, 5 * 64),
            ],
            "{margin}"
        );
    }
}

#[test]
fn a_forced_break_between_empty_blocks_keeps_the_row_empty() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(2, None, ColumnFill::Balance));
    let mut first = block(Some(0.));
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(root), first);
    tree.insert(Some(root), block(Some(0.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let row = job.arena().get(id);
    assert_eq!(row.size.height, LayoutUnit::ZERO);
    assert_eq!(row.children.len(), 2);
    assert_eq!(row.children.get(1).unwrap().offset.x.to_f64(), 300.);
}

#[test]
fn a_split_containing_block_counts_each_positioned_box_in_its_run() {
    for (count, auto, height) in [(2, false, 70), (2, true, 80), (5, true, 20)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        let mut relative = block(None);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        let mut before = block(Some(10.));
        before.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), before);
        tree.insert(Some(parent), block(Some(10.)));
        let mut absolute = block(Some(70.));
        absolute.position = Position::Absolute;
        absolute.size[0] = LengthValue::Px(20.);
        absolute.inset[3] = LengthValue::Px(0.);
        if !auto {
            absolute.inset[0] = LengthValue::Px(0.);
        }
        let child = tree.insert(Some(parent), absolute);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let width = 600 * 64 / i32::from(count);
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 0, width, height * 64), (1, width, 0, width, 10 * 64)]
        );
        let pieces = geometry(&job, id, child);
        if count == 5 {
            assert_eq!(
                pieces,
                [
                    (0, width, 10 * 64, 20 * 64, 10 * 64),
                    (1, 2 * width, 0, 20 * 64, 20 * 64),
                    (2, 3 * width, 0, 20 * 64, 20 * 64),
                    (3, 4 * width, 0, 20 * 64, 20 * 64),
                ]
            );
        } else {
            let (x, y) = if auto { (width, 10 * 64) } else { (0, 0) };
            assert_eq!(pieces, [(0, x, y, 20 * 64, 70 * 64)]);
        }
    }
}

#[test]
fn each_positioned_piece_after_a_forced_break_uses_a_step() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(257, None, ColumnFill::Balance));
    let mut relative = block(None);
    relative.position = Position::Relative;
    let parent = tree.insert(Some(root), relative);
    let mut first = block(Some(1.));
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(parent), first);
    let mut absolute = block(Some(256.));
    absolute.position = Position::Absolute;
    absolute.size[0] = LengthValue::Px(1.);
    let child = tree.insert(Some(parent), absolute);
    tree.insert(Some(root), block(Some(1.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let space = ConstraintSpace::root(
        [
            Available::Definite(LayoutUnit::from_raw(600 * 64)),
            Available::MaxContent,
        ],
        EnvRevision(0),
    );
    #[cfg(debug_assertions)]
    {
        let mut retained = Vec::new();
        for partial in [4, 129] {
            job.start(root, space.clone(), Solver::Block).unwrap();
            let mut count = 0;
            while count < partial {
                let mut unit = Budget::new(1);
                assert!(matches!(job.step(&mut unit), Poll::Yielded));
                count += unit.layout_work.column_position_pieces;
            }
            assert_eq!(count, partial);
            job.cancel();
            while job.drain_releases(256) != 0 {}
            assert!(job.accepted_root().is_none());
            retained.push(job.arena().fragment_count());
        }
        assert_eq!(retained[0], retained[1]);
    }
    job.start(root, space, Solver::Block).unwrap();
    let id = loop {
        let mut unit = Budget::new(1);
        let poll = job.step(&mut unit);
        #[cfg(debug_assertions)]
        assert!(
            unit.layout_work.column_position_pieces <= unit.spent,
            "{unit:?}"
        );
        match poll {
            Poll::Done(a) => break a.root,
            Poll::Yielded => (),
            other => panic!("{other:?}"),
        }
    };
    let pieces = geometry(&job, id, child);
    assert_eq!(pieces.len(), 256);
    assert!(pieces.iter().all(|&(_, _, y, _, h)| y == 0 && h == 64));
}

#[test]
fn a_positioned_child_alone_can_follow_a_forced_break() {
    for (following, boxless) in [(true, false), (false, false), (false, true)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut relative = block(None);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        let mut first = block(Some(10.));
        first.size_containment_mut();
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), first);
        let owner = if boxless {
            let mut contents = block(None);
            contents.display = Display::Contents;
            tree.insert(Some(parent), contents)
        } else {
            parent
        };
        let mut absolute = block(Some(50.));
        absolute.position = Position::Absolute;
        absolute.size[0] = LengthValue::Px(20.);
        let child = tree.insert(Some(owner), absolute);
        let sibling = following.then(|| tree.insert(Some(root), block(Some(8.))));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.to_f64(), 25.);
        let w = 200 * 64;
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 0, w, 10 * 64), (1, w, 0, w, 0)]
        );
        assert_eq!(
            geometry(&job, id, child),
            [(0, w, 0, 20 * 64, 25 * 64), (1, 2 * w, 0, 20 * 64, 25 * 64)]
        );
        if let Some(sibling) = sibling {
            assert_eq!(geometry(&job, id, sibling), [(0, w, 0, w, 8 * 64)]);
        }
    }
}

#[test]
fn a_trailing_position_and_the_next_sibling_share_one_break() {
    for (after, before, margin, nested) in [
        (false, true, 0, false),
        (true, false, 10, false),
        (false, false, 30, false),
        (true, true, 10, true),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut relative = block(None);
        relative.position = Position::Relative;
        if after {
            relative.column_style_mut().breaks[1] = ColumnBreak::Force;
        }
        let parent = tree.insert(Some(root), relative);
        let mut first = block(Some(20.));
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        let owner = if nested {
            first.margin[2] = LengthValue::Px(20.);
            tree.insert(Some(parent), block(None))
        } else {
            parent
        };
        tree.insert(Some(owner), first);
        let mut absolute = block(Some(10.));
        absolute.position = Position::Absolute;
        absolute.size[0] = LengthValue::Px(10.);
        let child = tree.insert(Some(parent), absolute);
        let mut next = block(Some(20.));
        if before {
            next.column_style_mut().breaks[0] = ColumnBreak::Force;
        }
        if margin > 0 {
            next.size_containment_mut();
            next.margin[0] = LengthValue::Px(margin as f32);
        }
        let sibling = tree.insert(Some(root), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), (20 + margin) * 64);
        assert_eq!(geometry(&job, id, child), [(0, w, 0, 10 * 64, 10 * 64)]);
        assert_eq!(
            geometry(&job, id, sibling),
            [(0, w, margin * 64, w, 20 * 64)]
        );
    }
}

#[test]
fn the_last_static_position_can_start_its_own_run() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut relative = block(Some(30.));
    relative.position = Position::Relative;
    relative.padding[2] = LengthValue::Px(6.);
    let parent = tree.insert(Some(root), relative);
    let mut first = block(Some(5.));
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(parent), first);
    let mut absolute = block(Some(6.));
    absolute.position = Position::Absolute;
    absolute.size[0] = LengthValue::Px(20.);
    absolute.inset[0] = LengthValue::Px(14.);
    absolute.inset[3] = LengthValue::Px(0.);
    let child = tree.insert(Some(parent), absolute);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 20 * 64);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 0, w, 20 * 64), (1, w, 0, w, 16 * 64)]
    );
    assert_eq!(
        geometry(&job, id, child),
        [(0, 0, 14 * 64, 20 * 64, 6 * 64)]
    );
}

#[test]
fn a_padded_ancestor_does_not_separate_adjoining_forced_breaks() {
    for (nested, limit, margin, height, row) in [
        (false, None, 0, 10, 16),
        (true, None, 0, 10, 16),
        (false, None, 5, 4, 15),
        (false, Some(10.), 0, 10, 10),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, limit, ColumnFill::Balance));
        let mut relative = block(None);
        relative.position = Position::Relative;
        relative.padding[2] = LengthValue::Px(6.);
        let parent = tree.insert(Some(root), relative);
        let owner = if nested {
            tree.insert(Some(parent), block(None))
        } else {
            parent
        };
        let inner = tree.insert(Some(owner), block(None));
        let mut first = block(Some(10.));
        if nested || margin > 0 {
            first.size_containment_mut();
        }
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), first);
        let mut absolute = block(Some(5.));
        absolute.position = Position::Absolute;
        absolute.size[0] = LengthValue::Px(20.);
        let child = tree.insert(Some(inner), absolute);
        let mut next = block(Some(height as f32));
        next.margin[0] = LengthValue::Px(margin as f32);
        next.column_style_mut().breaks[0] = ColumnBreak::Force;
        let sibling = tree.insert(Some(owner), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), row * 64);
        assert_eq!(geometry(&job, id, child), [(0, w, 0, 20 * 64, 5 * 64)]);
        assert_eq!(
            geometry(&job, id, sibling),
            [(0, w, margin * 64, w, height * 64)]
        );
        let mut pieces = vec![(0, 0, 0, w, row * 64), (1, w, 0, w, row * 64)];
        if limit.is_some() {
            pieces.push((2, 2 * w, 0, w, 6 * 64));
        }
        assert_eq!(geometry(&job, id, parent), pieces);
    }
}

#[test]
fn start_padding_and_the_run_after_a_forced_break_share_the_columns() {
    for (padding, size, margin, height, before, after) in [
        (8, 5, 5, 13, &[5][..], &[8, 3][..]),
        (8, 5, 0, 11, &[3, 2], &[11]),
        (8, 5, -5, 13, &[5], &[11]),
        (8, 10, 5, 10, &[2, 8], &[5, 6]),
        (8, 16, -5, 16, &[8, 8], &[11]),
        (3, 7, -5, 4, &[1, 4, 2], &[9, 2]),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(6, None, ColumnFill::Balance));
        let mut wrapper = block(None);
        wrapper.position = Position::Relative;
        wrapper.padding[0] = LengthValue::Px(padding as f32);
        let parent = tree.insert(Some(root), wrapper);
        let mut first = block(Some(size as f32));
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        let first = tree.insert(Some(parent), first);
        let mut next = block(Some(11.));
        next.margin[0] = LengthValue::Px(margin as f32);
        let sibling = tree.insert(Some(root), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(
            job.arena().get(id).size.height.raw(),
            height * 64,
            "{size} {margin}"
        );
        let w = 100 * 64;
        let mut x = 0;
        for (node, start, pieces) in [(first, padding, before), (sibling, margin, after)] {
            let mut y = start * 64;
            let expected: Vec<_> = pieces
                .iter()
                .enumerate()
                .map(|(i, h)| {
                    let piece = (i as u32, x, y, w, h * 64);
                    x += w;
                    y = 0;
                    piece
                })
                .collect();
            assert_eq!(geometry(&job, id, node), expected);
        }
    }
}

#[test]
fn a_forced_break_keeps_start_padding_with_an_overflowing_whole_child() {
    for (count, forced, height) in [(3, true, 15), (3, false, 11), (4, true, 10)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        let mut relative = block(Some(5.));
        relative.position = Position::Relative;
        relative.padding[0] = LengthValue::Px(5.);
        let parent = tree.insert(Some(root), relative);
        let mut first = block(Some(10.));
        first.size_containment_mut();
        if forced {
            first.column_style_mut().breaks[1] = ColumnBreak::Force;
        }
        let first = tree.insert(Some(parent), first);
        let mut absolute = block(Some(18.));
        absolute.position = Position::Absolute;
        absolute.size[0] = LengthValue::Px(20.);
        absolute.inset[3] = LengthValue::Px(0.);
        let child = tree.insert(Some(parent), absolute);
        let sibling = tree.insert(Some(root), block(Some(11.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(geometry(&job, id, first), [(0, 0, 5 * 64, w, 10 * 64)]);
        if forced {
            assert_eq!(
                geometry(&job, id, parent),
                [(0, 0, 0, w, 10 * 64), (1, w, 0, w, 0)]
            );
            if count == 3 {
                assert_eq!(geometry(&job, id, sibling), [(0, w, 0, w, 11 * 64)]);
            } else {
                assert_eq!(
                    geometry(&job, id, sibling),
                    [(0, w, 0, w, 10 * 64), (1, 2 * w, 0, w, 64)]
                );
            }
            assert_eq!(
                geometry(&job, id, child),
                [
                    (0, w, 0, 20 * 64, height * 64),
                    (1, 2 * w, 0, 20 * 64, (18 - height) * 64)
                ]
            );
        }
    }
}

#[test]
fn a_forced_break_follows_the_overflowing_childs_last_piece() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(4, None, ColumnFill::Balance));
    tree.insert(Some(root), block(Some(5.)));
    let mut relative = block(Some(5.));
    relative.position = Position::Relative;
    relative.padding[0] = LengthValue::Px(5.);
    let parent = tree.insert(Some(root), relative);
    let mut first = block(Some(10.));
    first.margin[2] = LengthValue::Px(-5.);
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    let first = tree.insert(Some(parent), first);
    let mut absolute = block(Some(18.));
    absolute.position = Position::Absolute;
    absolute.size[0] = LengthValue::Px(20.);
    absolute.inset[3] = LengthValue::Px(0.);
    let child = tree.insert(Some(parent), absolute);
    let sibling = tree.insert(Some(root), block(Some(11.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 150 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 11 * 64);
    assert_eq!(
        geometry(&job, id, parent),
        [
            (0, 0, 5 * 64, w, 6 * 64),
            (1, w, 0, w, 4 * 64),
            (2, 2 * w, 0, w, 0)
        ]
    );
    assert_eq!(
        geometry(&job, id, first),
        [(0, 0, 10 * 64, w, 64), (1, w, 0, w, 9 * 64)]
    );
    assert_eq!(
        geometry(&job, id, child),
        [
            (0, 2 * w, 0, 20 * 64, 11 * 64),
            (1, 3 * w, 0, 20 * 64, 7 * 64)
        ]
    );
    assert_eq!(geometry(&job, id, sibling), [(0, 2 * w, 0, w, 11 * 64)]);
}

#[test]
fn a_break_inside_an_earlier_piece_cannot_move_a_later_static_position() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(3, None, ColumnFill::Balance));
    let mut relative = block(Some(20.));
    relative.position = Position::Relative;
    let parent = tree.insert(Some(root), relative);
    let inner = tree.insert(Some(parent), block(Some(15.)));
    let mut first = block(Some(10.));
    first.size_containment_mut();
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(inner), first);
    let mut absolute = block(Some(6.));
    absolute.position = Position::Absolute;
    absolute.size[0] = LengthValue::Px(20.);
    absolute.inset[3] = LengthValue::Px(0.);
    let child = tree.insert(Some(parent), absolute);
    let sibling = tree.insert(Some(root), block(Some(4.)));
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 200 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 10 * 64);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 0, w, 10 * 64), (1, w, 0, w, 10 * 64)]
    );
    assert_eq!(
        geometry(&job, id, inner),
        [(0, 0, 0, w, 10 * 64), (1, w, 0, w, 5 * 64)]
    );
    assert_eq!(
        geometry(&job, id, child),
        [(0, w, 5 * 64, 20 * 64, 5 * 64), (1, 2 * w, 0, 20 * 64, 64)]
    );
    assert_eq!(geometry(&job, id, sibling), [(0, 2 * w, 0, w, 4 * 64)]);
}

#[test]
fn a_break_in_an_earlier_piece_does_not_preserve_the_next_siblings_margin() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(6, None, ColumnFill::Balance));
    let mut relative = block(Some(8.));
    relative.position = Position::Relative;
    let parent = tree.insert(Some(root), relative);
    let mut first = block(Some(5.));
    first.size_containment_mut();
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    tree.insert(Some(parent), first);
    let mut absolute = block(Some(5.));
    absolute.position = Position::Absolute;
    absolute.size[0] = LengthValue::Px(20.);
    absolute.inset[3] = LengthValue::Px(0.);
    let child = tree.insert(Some(parent), absolute);
    let mut next = block(Some(11.));
    next.margin[0] = LengthValue::Px(10.);
    let sibling = tree.insert(Some(root), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 100 * 64;
    let row = 5 * 64 + 16;
    assert_eq!(job.arena().get(id).size.height.raw(), row);
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 0, w, row), (1, w, 0, w, 8 * 64 - row)]
    );
    assert_eq!(geometry(&job, id, child), [(0, w, 0, 20 * 64, 5 * 64)]);
    assert_eq!(
        geometry(&job, id, sibling),
        [
            (0, 2 * w, 0, w, row),
            (1, 3 * w, 0, w, row),
            (2, 4 * w, 0, w, 11 * 64 - 2 * row),
        ]
    );
}

#[test]
fn the_end_padding_can_follow_a_forced_child_to_the_next_column() {
    let layout = |outer, margin, contained, after| {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, outer);
        let mut relative = block(None);
        relative.padding[2] = LengthValue::Px(6.);
        relative.margin[2] = LengthValue::Px(after);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        let mut first = block(Some(10.));
        if contained {
            first.size_containment_mut();
        }
        first.margin[2] = LengthValue::Px(margin);
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), first);
        let mut absolute = block(Some(6.));
        absolute.position = Position::Absolute;
        absolute.size[0] = LengthValue::Px(20.);
        absolute.inset[3] = LengthValue::Px(0.);
        let child = tree.insert(Some(parent), absolute);
        let sibling = tree.insert(Some(root), block(Some(4.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        (job, id, parent, child, sibling)
    };
    let balanced = |count| container(count, None, ColumnFill::Balance);
    let (job, id, parent, child, sibling) = layout(balanced(4), -5., false, 0.);
    let w = 150 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 6 * 64);
    assert_eq!(
        geometry(&job, id, parent),
        [
            (0, 0, 0, w, 6 * 64),
            (1, w, 0, w, 6 * 64),
            (2, 2 * w, 0, w, 0)
        ]
    );
    assert_eq!(geometry(&job, id, child), [(0, 2 * w, 0, 20 * 64, 6 * 64)]);
    assert_eq!(geometry(&job, id, sibling), [(0, 2 * w, 0, w, 4 * 64)]);

    for (margin, height, used) in [(0., 10., 10), (8., 12., 12), (-5., 10., 5)] {
        let (job, id, parent, child, sibling) = layout(balanced(3), margin, true, 0.);
        let w = 200 * 64;
        assert_eq!(job.arena().get(id).size.height.to_f64(), height);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 0, w, used * 64), (1, w, 0, w, 6 * 64)]
        );
        assert_eq!(geometry(&job, id, child), [(0, w, 0, 20 * 64, 6 * 64)]);
        assert_eq!(geometry(&job, id, sibling), [(0, w, 6 * 64, w, 4 * 64)]);
    }

    // The negative margin puts the next origin at the same offset as
    // the start of the padding, but the first piece already holds it.
    let outer = container(3, Some(20.), ColumnFill::Auto);
    let (job, id, parent, _, sibling) = layout(outer, 0., true, -6.);
    let w = 200 * 64;
    assert_eq!(
        geometry(&job, id, parent),
        [(0, 0, 0, w, 16 * 64), (1, w, 0, w, 0)]
    );
    assert_eq!(geometry(&job, id, sibling), [(0, w, 0, w, 4 * 64)]);
}

#[test]
fn a_definite_height_filled_by_the_last_child_can_defer_padding() {
    for nested in [false, true] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut relative = block(Some(10.));
        relative.position = Position::Relative;
        relative.padding[2] = LengthValue::Px(6.);
        let parent = tree.insert(Some(root), relative);
        let inner = if nested {
            tree.insert(Some(parent), block(None))
        } else {
            parent
        };
        let mut first = block(Some(10.));
        first.size_containment_mut();
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), first);
        let mut absolute = block(Some(6.));
        absolute.position = Position::Absolute;
        absolute.size[0] = LengthValue::Px(20.);
        absolute.inset[3] = LengthValue::Px(0.);
        let child = tree.insert(Some(inner), absolute);
        let mut next = block(Some(4.));
        next.margin[0] = LengthValue::Px(6.);
        let sibling = tree.insert(Some(root), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), 10 * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 0, w, 10 * 64), (1, w, 0, w, 6 * 64)]
        );
        if nested {
            assert_eq!(
                geometry(&job, id, inner),
                [(0, 0, 0, w, 10 * 64), (1, w, 0, w, 0)]
            );
        }
        assert_eq!(geometry(&job, id, child), [(0, w, 0, 20 * 64, 6 * 64)]);
        assert_eq!(geometry(&job, id, sibling), [(0, 2 * w, 0, w, 4 * 64)]);
    }
}

#[test]
fn deferring_an_outer_edge_keeps_the_inner_blocks_height() {
    for (height, lead, last, total) in [(None, 0., 16., 16), (Some(11.), 7., 10., 17)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
        let mut relative = block(height);
        relative.position = Position::Relative;
        relative.padding[2] = LengthValue::Px(12.);
        let parent = tree.insert(Some(root), relative);
        let inner = tree.insert(Some(parent), block(None));
        if lead > 0. {
            tree.insert(Some(inner), block(Some(lead)));
        }
        let mut first = block(Some(last));
        first.margin[2] = LengthValue::Px(-5.);
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), first);
        let mut absolute = block(Some(6.));
        absolute.position = Position::Absolute;
        absolute.size[0] = LengthValue::Px(20.);
        absolute.inset[3] = LengthValue::Px(0.);
        let child = tree.insert(Some(inner), absolute);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 0, w, 11 * 64), (1, w, 0, w, 12 * 64)]
        );
        assert_eq!(
            geometry(&job, id, inner),
            [(0, 0, 0, w, total * 64), (1, w, 0, w, 0)]
        );
        assert_eq!(geometry(&job, id, child), [(0, w, 0, 20 * 64, 6 * 64)]);
    }
}

#[test]
fn a_definite_height_can_consume_part_of_the_end_padding() {
    for (height, tail) in [(11., 3), (16., 8)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, Some(20.), ColumnFill::Auto));
        let mut relative = block(Some(height));
        relative.padding[2] = LengthValue::Px(12.);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        let mut first = block(Some(23.));
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), first);
        let mut absolute = block(Some(6.));
        absolute.position = Position::Absolute;
        absolute.size[0] = LengthValue::Px(20.);
        absolute.inset[3] = LengthValue::Px(0.);
        let child = tree.insert(Some(parent), absolute);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(
            geometry(&job, id, parent),
            [
                (0, 0, 0, w, 20 * 64),
                (1, w, 0, w, tail * 64),
                (2, 2 * w, 0, w, 0)
            ]
        );
        assert_eq!(geometry(&job, id, child), [(0, 2 * w, 0, 20 * 64, 6 * 64)]);
    }
}

#[test]
fn positioned_overflow_after_a_break_belongs_to_the_following_run() {
    for (fixed, padding, count, height) in [(true, 0., 3, 15), (false, 6., 2, 21)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        tree.insert(Some(root), block(Some(5.)));
        let mut relative = block(fixed.then_some(10.));
        relative.padding[2] = LengthValue::Px(padding);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        let mut first = block(Some(10.));
        first.size_containment_mut();
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), first);
        let mut absolute = block(Some(20.));
        absolute.position = Position::Absolute;
        absolute.size[0] = LengthValue::Px(20.);
        absolute.inset[3] = LengthValue::Px(0.);
        let child = tree.insert(Some(parent), absolute);
        let sibling = tree.insert(Some(root), block(Some(4.)));
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        let mut pieces = vec![(0, w, 0, 20 * 64, height.min(20) * 64)];
        if height < 20 {
            pieces.push((1, 2 * w, 0, 20 * 64, (20 - height) * 64));
        }
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(geometry(&job, id, child), pieces);
        assert_eq!(geometry(&job, id, sibling), [(0, w, 0, w, 4 * 64)]);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 5 * 64, w, (height - 5) * 64), (1, w, 0, w, 0)]
        );
        let ends: Vec<_> = job
            .arena()
            .get(id)
            .children
            .iter()
            .filter_map(|c| {
                let f = job.arena().get(c.fragment);
                (f.node == parent).then_some(f.padding.bottom.to_f64())
            })
            .collect();
        assert_eq!(ends, [f64::from(padding), 0.]);
    }
}

#[test]
fn a_forced_break_cannot_hide_a_block_that_never_started() {
    let mut tree = SimpleTree::default();
    let root = tree.insert(None, container(6, None, ColumnFill::Balance));
    tree.insert(Some(root), block(Some(5.)));
    let mut relative = block(None);
    relative.position = Position::Relative;
    relative.padding[0] = LengthValue::Px(5.);
    let parent = tree.insert(Some(root), relative);
    let inner = tree.insert(Some(parent), block(None));
    let mut first = block(Some(10.));
    first.column_style_mut().breaks[1] = ColumnBreak::Force;
    let first = tree.insert(Some(inner), first);
    let mut absolute = block(Some(5.));
    absolute.position = Position::Absolute;
    absolute.size[0] = LengthValue::Px(20.);
    absolute.inset[3] = LengthValue::Px(0.);
    let child = tree.insert(Some(inner), absolute);
    let mut next = block(Some(11.));
    next.margin[0] = LengthValue::Px(-5.);
    next.column_style_mut().breaks[0] = ColumnBreak::Force;
    let sibling = tree.insert(Some(root), next);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
    let id = run(&mut job, root).0.unwrap();
    let w = 100 * 64;
    assert_eq!(job.arena().get(id).size.height.raw(), 6 * 64);
    assert_eq!(
        geometry(&job, id, first),
        [
            (0, w, 5 * 64, w, 64),
            (1, 2 * w, 0, w, 6 * 64),
            (2, 3 * w, 0, w, 3 * 64)
        ]
    );
    assert_eq!(geometry(&job, id, child), [(0, 4 * w, 0, 20 * 64, 5 * 64)]);
    assert_eq!(
        geometry(&job, id, sibling),
        [(0, 4 * w, -5 * 64, w, 11 * 64)]
    );
}

#[test]
fn a_preserved_margin_can_fill_the_first_column_after_a_break() {
    for (positioned, before, size, margin, height, first_slice) in [
        (true, 20., 20, 30, 45., 15.),
        (false, 20., 0, 30, 30., 0.),
        (false, 20., 10, 30, 40., 10.),
        (false, 5., 5, 10, 12.5, 2.5),
    ] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let owner = if positioned {
            let mut relative = block(None);
            relative.position = Position::Relative;
            tree.insert(Some(root), relative)
        } else {
            root
        };
        let mut first = block(Some(before));
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(owner), first);
        if positioned {
            let mut absolute = block(Some(10.));
            absolute.position = Position::Absolute;
            absolute.size[0] = LengthValue::Px(10.);
            tree.insert(Some(owner), absolute);
        }
        let mut next = block(Some(size as f32));
        next.margin[0] = LengthValue::Px(margin as f32);
        let sibling = tree.insert(Some(root), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        let first_height = (first_slice * 64.) as i32;
        let mut expected = vec![(0, w, margin * 64, w, first_height)];
        if first_height < size * 64 {
            expected.push((1, 2 * w, 0, w, size * 64 - first_height));
        }
        assert_eq!(job.arena().get(id).size.height.to_f64(), height);
        assert_eq!(geometry(&job, id, sibling), expected);
    }
}

#[test]
fn a_collapsed_end_margin_belongs_to_the_run_with_the_last_child() {
    for (after, expected) in [(0., 20), (40., 25)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(3, None, ColumnFill::Balance));
        let mut relative = block(None);
        relative.position = Position::Relative;
        relative.margin[2] = LengthValue::Px(30.);
        let parent = tree.insert(Some(root), relative);
        let inner = tree.insert(Some(parent), block(None));
        let mut first = block(Some(10.));
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(inner), first);
        let mut absolute = block(Some(6.));
        absolute.position = Position::Absolute;
        absolute.size[0] = LengthValue::Px(20.);
        absolute.inset[3] = LengthValue::Px(0.);
        let child = tree.insert(Some(inner), absolute);
        let mut next = block(Some(10.));
        next.margin[2] = LengthValue::Px(after);
        let sibling = tree.insert(Some(parent), next);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 200 * 64;
        assert_eq!(job.arena().get(id).size.height.raw(), expected * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 0, w, expected * 64), (1, w, 0, w, 10 * 64)]
        );
        assert_eq!(geometry(&job, id, child), [(0, w, 0, 20 * 64, 6 * 64)]);
        assert_eq!(geometry(&job, id, sibling), [(0, w, 0, w, 10 * 64)]);
    }
}

#[test]
fn a_collapsed_margin_precedes_the_trailing_static_position() {
    for (count, before, after, row, slice) in
        [(4, 8, 0, 20, 20), (4, -5, 4, 20, 20), (2, 8, 4, 18, 6)]
    {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(count, None, ColumnFill::Balance));
        let mut relative = block(None);
        relative.position = Position::Relative;
        let split = count == 4;
        if split {
            relative.padding[0] = LengthValue::Px(5.);
        }
        let parent = tree.insert(Some(root), relative);
        let mut first = block(Some(if split { 5. } else { 10. }));
        if split {
            first.size_containment_mut();
        }
        first.margin[2] = LengthValue::Px(before as f32);
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(parent), first);
        let mut absolute = block(Some(if split { 60. } else { 6. }));
        absolute.position = Position::Absolute;
        absolute.size[0] = LengthValue::Px(20.);
        absolute.inset[3] = LengthValue::Px(0.);
        let child = tree.insert(Some(parent), absolute);
        let mut following = block(Some(4.));
        following.margin[0] = LengthValue::Px(after as f32);
        let sibling = tree.insert(Some(root), following);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let w = 600 * 64 / i32::from(count);
        assert_eq!(job.arena().get(id).size.height.raw(), row * 64);
        assert_eq!(
            geometry(&job, id, parent),
            [(0, 0, 0, w, 10 * 64), (1, w, 0, w, 0)]
        );
        let placed = geometry(&job, id, child);
        assert_eq!(placed.len(), usize::from(count - 1));
        for (i, part) in placed.iter().enumerate() {
            assert_eq!(
                *part,
                (i as u32, (i as i32 + 1) * w, 0, 20 * 64, slice * 64)
            );
        }
        assert_eq!(geometry(&job, id, sibling), [(0, w, after * 64, w, 4 * 64)]);
    }
}

#[test]
fn the_sibling_forcing_a_break_selects_the_run_for_positioned_overflow() {
    for (after, height, x, y) in [(true, 70, 300, 0), (false, 85, 0, 15)] {
        let mut tree = SimpleTree::default();
        let root = tree.insert(None, container(2, None, ColumnFill::Balance));
        tree.insert(Some(root), block(Some(5.)));
        let mut relative = block(None);
        relative.position = Position::Relative;
        let parent = tree.insert(Some(root), relative);
        let inner = tree.insert(Some(parent), block(None));
        let mut first = block(Some(10.));
        let mut last = block(Some(10.));
        if after {
            first.column_style_mut().breaks[1] = ColumnBreak::Force;
        } else {
            last.column_style_mut().breaks[0] = ColumnBreak::Force;
        }
        tree.insert(Some(inner), first);
        let mut absolute = block(Some(70.));
        absolute.position = Position::Absolute;
        absolute.size[0] = LengthValue::Px(20.);
        absolute.inset[3] = LengthValue::Px(0.);
        let child = tree.insert(Some(inner), absolute);
        tree.insert(Some(inner), last);
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        assert_eq!(job.arena().get(id).size.height.raw(), height * 64);
        assert_eq!(
            geometry(&job, id, child),
            [(0, x * 64, y * 64, 20 * 64, 70 * 64)]
        );
    }
}

#[test]
fn a_forced_break_keeps_the_overflow_of_each_run() {
    for positioned in [false, true] {
        let mut tree = SimpleTree::default();
        let fill = if positioned {
            ColumnFill::Balance
        } else {
            ColumnFill::Auto
        };
        let root = tree.insert(None, container(2, None, fill));
        let mut first = block(Some(20.));
        first.column_style_mut().breaks[1] = ColumnBreak::Force;
        tree.insert(Some(root), first);
        let mut wrapper = block(Some(10.));
        let mut child = block(Some(70.));
        if positioned {
            wrapper.position = Position::Relative;
            child.position = Position::Absolute;
            child.size[0] = LengthValue::Px(20.);
            child.inset[0] = LengthValue::Px(0.);
            child.inset[3] = LengthValue::Px(0.);
        }
        let parent = tree.insert(Some(root), wrapper);
        tree.insert(Some(parent), child);
        if !positioned {
            let mut spanner = block(Some(10.));
            spanner.column_style_mut().spans_all = true;
            tree.insert(Some(root), spanner);
        }
        let mut job = LayoutReleases::default().into_job(1, 1, tree, registry());
        let id = run(&mut job, root).0.unwrap();
        let row = job.arena().get(id);
        let expected = if positioned { 70. } else { 80. };
        assert_eq!(row.size.height.to_f64(), expected);
        let second = row.children.get(1).unwrap();
        assert_eq!(second.offset.x.to_f64(), 300.);
        let second = job.arena().get(second.fragment);
        let placed = second.children.get(0).unwrap();
        assert_eq!(job.arena().get(placed.fragment).size.height.to_f64(), 70.);
    }
}

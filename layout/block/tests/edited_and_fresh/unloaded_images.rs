//! Images that an edit gives a ratio, or takes it from, before they load. Such an image has no
//! content width, but with a ratio it fills the width it is given.
use super::images::{drawing, loaded, video, UNLOADED};
use super::*;

const AUTO: LengthValue = LengthValue::Auto;

fn image(style: BoxStyle, ratio: Option<AspectRatio>) -> BoxStyle {
    BoxStyle {
        aspect_ratio: ratio,
        leaf_sizing: LeafSizing::Replaced {
            ratio_from_host: ratio.is_none(),
        },
        ..style
    }
}

fn open(ratio: Option<AspectRatio>) -> BoxStyle {
    image(sized(AUTO, AUTO), ratio)
}

fn wide() -> Option<AspectRatio> {
    Some(AspectRatio::new(2., 1.))
}

fn start(direction: FlexDirection) -> BoxStyle {
    BoxStyle {
        align_items: AlignItems::FlexStart,
        ..flex(direction)
    }
}

/// `inside` in each of these boxes. The second item is the index of the innermost one.
fn around(inside: impl Fn() -> Vec<Node>) -> Vec<(Node, usize)> {
    let row = || start(FlexDirection::Row);
    let outer = [
        flex(FlexDirection::Row),
        column(),
        style(Display::Block),
        grid(Display::Grid, 1),
    ];
    let inner = [row(), column(), start(FlexDirection::Column), {
        grid(Display::Grid, 2)
    }];
    let mut trees = vec![(node(row(), inside()), 0), (block(inside()), 0)];
    for outer in outer {
        for inner in &inner {
            let inner = node(inner.clone(), inside());
            trees.push((block(vec![node(outer.clone(), vec![inner])]), 2));
        }
        for middle in [row(), start(FlexDirection::Column)] {
            let middle = node(middle, vec![node(row(), inside())]);
            trees.push((block(vec![node(outer.clone(), vec![middle])]), 3));
        }
    }
    trees
}

/// Every size, limit and alignment, with a ratio and without, given and taken back.
#[test]
fn an_edited_image_is_as_large_before_and_after_it_loads_as_in_a_fresh_layout() {
    let auto = [AUTO; 2];
    let limits = |min_size, max_size| BoxStyle {
        min_size,
        max_size,
        ..sized(AUTO, AUTO)
    };
    let aligned = |align_self| BoxStyle {
        align_self,
        ..sized(AUTO, AUTO)
    };
    let styles = [
        sized(AUTO, AUTO),
        sized(px(50.), AUTO),
        sized(LengthValue::Percent(0.5), AUTO),
        sized(AUTO, px(50.)),
        sized(px(50.), px(30.)),
        limits([px(30.), AUTO], auto),
        limits([AUTO, px(30.)], auto),
        limits(auto, [px(30.), AUTO]),
        limits(auto, [LengthValue::Percent(0.5), AUTO]),
        limits(auto, [AUTO, px(30.)]),
        aligned(AlignSelf::Stretch),
        aligned(AlignSelf::FlexStart),
        padded(4.),
    ];
    for style in &styles {
        for (tree, inner) in around(|| vec![Node(open(None), UNLOADED, vec![]), words(3)]) {
            let of = |ratio| Edit::Style(inner + 1, image(style.clone(), ratio));
            let taken = || Edit::Style(inner + 1, open(None));
            let edits = [
                of(wide()),
                taken(),
                of(None),
                Edit::Text(inner + 1, loaded(5, 4)),
                of(wide()),
                Edit::Text(inner + 1, UNLOADED),
            ];
            assert_fresh(tree, &edits);
        }
    }
}

fn words(n: i32) -> Node {
    text(style(Display::Block), n)
}

/// What else lets an image begin to fill its width.
#[test]
fn an_image_that_appears_with_a_ratio_or_gets_one_from_its_source_fills_its_width() {
    let given = image(sized(px(50.), px(30.)), wide());
    let firsts = [open(None), open(wide()), given.clone()];
    let beside = [words(3), node(sized(px(30.), AUTO), vec![])];
    for (first, beside) in firsts
        .iter()
        .flat_map(|s| beside.each_ref().map(|b| (s, b)))
    {
        for (tree, inner) in around(|| vec![Node(first.clone(), UNLOADED, vec![]), beside.clone()])
        {
            let (i, last) = (inner + 1, inner + 3);
            let to = |style: &BoxStyle| Edit::Style(i, style.clone());
            let added = [Edit::Add(inner, open(wide())), Edit::Text(last, UNLOADED)];
            let histories = [
                vec![
                    Edit::Text(i, drawing(4, 3)),
                    Edit::Text(i, UNLOADED),
                    Edit::Text(i, loaded(4, 3)),
                    Edit::Text(i, drawing(4, 3)),
                ],
                vec![to(&open(wide())), to(&given), to(&open(wide()))],
                vec![Edit::AtOnce(added.into()), Edit::Remove(last)],
                vec![Edit::Undone(vec![to(&open(wide()))]), to(&open(wide()))],
            ];
            for edits in histories {
                assert_fresh(tree.clone(), &edits);
            }
        }
    }
}

/// It can begin to fill its width, and stop again, while its content width stays as it is.
#[test]
fn an_image_that_is_shown_or_gets_another_source_changes_the_boxes_around_it() {
    let least = |ratio| {
        let mut image = open(ratio);
        image.min_size[0] = px(40.);
        image
    };
    let hidden = |style: &BoxStyle| BoxStyle {
        display: Display::None,
        ..style.clone()
    };
    let sources = [UNLOADED, loaded(5, 4), drawing(4, 3), video(4, 2)];
    let styles = [open(None), open(wide()), least(None), least(wide())];
    let beside = [words(3), node(sized(px(30.), AUTO), vec![])];
    for style in &styles {
        for (source, beside) in sources
            .iter()
            .flat_map(|&s| beside.each_ref().map(|b| (s, b)))
        {
            for (tree, inner) in
                around(|| vec![Node(hidden(style), source, vec![]), beside.clone()])
            {
                let i = inner + 1;
                let edits = [
                    Edit::Style(i, style.clone()),
                    Edit::Style(i, hidden(style)),
                    Edit::Style(i, style.clone()),
                    Edit::Text(i, drawing(4, 3)),
                    Edit::Text(i, loaded(4, 3)),
                    Edit::Text(i, video(4, 2)),
                    Edit::Text(i, drawing(4, 3)),
                    Edit::Text(i, drawing(2, 3)),
                    Edit::Text(i, UNLOADED),
                ];
                assert_fresh(tree, &edits);
            }
        }
    }
}

/// A picture of given width, or one that filled its width before and fills it again, changes nothing
/// outside its card, whatever stands beside that.
#[test]
fn an_image_that_gets_another_source_stays_in_the_box_around_it() {
    for size in [
        sized(px(50.), AUTO),
        sized(AUTO, AUTO),
        sized(AUTO, px(20.)),
    ] {
        let charges = [2, 40].map(|beside| {
            let card = BoxStyle {
                size: [px(100.), px(200.)],
                ..style(Display::Block)
            };
            let image = image(size.clone(), None);
            let card = node(card, vec![Node(image, drawing(4, 3), vec![]), words(4)]);
            let mut items = vec![node(flex(FlexDirection::Row), vec![card])];
            items.extend((0..beside).map(|_| words(3)));
            let edits = [
                Edit::Text(3, drawing(5, 3)),
                Edit::Text(3, drawing(4, 3)),
                Edit::Text(3, drawing(5, 3)),
            ];
            assert_fresh(node(column(), items), &edits)
        });
        let [short, long] = charges.map(|ways| ways.map(|edits| edits[1..].to_vec()));
        assert_eq!(short, long);
    }
}

/// The rows of a grid at its maximum height follow a picture that loads, changes its size, gets or
/// loses a width of its own, or comes and goes, also where every width in the item stays.
#[test]
fn rows_at_a_maximum_follow_a_picture_in_them() {
    let whole = LengthValue::Percent(1.);
    let mut limited = image(sized(px(160.), AUTO), None);
    limited.max_size[1] = whole;
    let mut open = limited.clone();
    open.size[0] = AUTO;
    let mut at_least = open.clone();
    at_least.min_size[0] = px(160.);
    let mut away = limited.clone();
    away.position = Position::Absolute;
    let plain = image(sized(px(160.), AUTO), None);
    let pictures = [limited, open, at_least, away, plain];
    let sources = [UNLOADED, loaded(2, 6), loaded(8, 1)];
    let item = |display| BoxStyle {
        min_size: [AUTO, px(20.)],
        ..style(display)
    };
    let given = BoxStyle {
        size: [px(200.), AUTO],
        ..item(Display::Block)
    };
    let items = [
        item(Display::Block),
        item(Display::Flex),
        item(Display::Grid),
        given,
    ];
    let mut limit = style(Display::Grid);
    limit.max_size[1] = px(40.);
    for around in &items {
        for inner in [None, Some(sized(AUTO, whole))] {
            for (p, picture) in pictures.iter().enumerate() {
                let page = |source| {
                    let mut content = Node(picture.clone(), source, vec![]);
                    if let Some(inner) = &inner {
                        content = node(inner.clone(), vec![content]);
                    }
                    let item = node(around.clone(), vec![content]);
                    node(column(), vec![node(limit.clone(), vec![item])])
                };
                let at = 3 + usize::from(inner.is_some());
                for source in sources {
                    for next in sources {
                        let edits = [Edit::Text(at, next), Edit::Text(at, source)];
                        assert_fresh(page(source), &edits);
                    }
                    for next in pictures.iter().skip(p + 1) {
                        let styles = [next, picture, next].map(|s| Edit::Style(at, s.clone()));
                        assert_fresh(page(source), &styles);
                    }
                    for next in &items {
                        let styles = [next, around].map(|s| Edit::Style(2, s.clone()));
                        assert_fresh(page(source), &styles);
                    }
                    assert_fresh(page(source), &[Edit::Move(at, 0, 0), Edit::Move(at, 2, 0)]);
                    assert_fresh(page(source), &[Edit::Remove(at)]);
                }
            }
        }
    }
}

/// They also follow a box that gets or loses a ratio, or a width beside it.
#[test]
fn rows_at_a_maximum_follow_a_box_with_a_ratio_in_them() {
    let whole = LengthValue::Percent(1.);
    let ratio = |size: [LengthValue; 2], max_size| BoxStyle {
        aspect_ratio: wide(),
        max_size,
        ..sized(size[0], size[1])
    };
    let mut at_least = ratio([AUTO; 2], [AUTO; 2]);
    at_least.min_size[0] = px(160.);
    let styles = [
        ratio([AUTO; 2], [AUTO, whole]),
        at_least,
        ratio([px(160.), AUTO], [AUTO; 2]),
        ratio([AUTO; 2], [px(160.), whole]),
        ratio([px(160.), AUTO], [AUTO, whole]),
        ratio([AUTO; 2], [AUTO; 2]),
        sized(px(160.), px(80.)),
        style(Display::Block),
    ];
    let mut limit = style(Display::Grid);
    limit.max_size[1] = px(40.);
    let mut open = limit.clone();
    open.max_size[1] = AUTO;
    let low = |display| BoxStyle {
        min_size: [AUTO, px(20.)],
        ..style(display)
    };
    // Its box is as wide as its content.
    let mut fitted = low(Display::Grid);
    fitted.justify_content = JustifyContent::FlexStart;
    let [block_item, row, grid] = [Display::Block, Display::Flex, Display::Grid].map(low);
    for around in [block_item, row, grid, fitted] {
        for deep in [false, true] {
            let at = 3 + usize::from(deep);
            for (i, one) in styles.iter().enumerate() {
                let mut content = node(one.clone(), vec![]);
                if deep {
                    content = block(vec![content]);
                }
                let item = node(around.clone(), vec![content]);
                let page = node(column(), vec![node(limit.clone(), vec![item])]);
                for next in styles.iter().skip(i + 1) {
                    let turns = [next, one, next].map(|s| Edit::Style(at, s.clone()));
                    assert_fresh(page.clone(), &turns);
                }
                let limits = [&open, &limit].map(|s| Edit::Style(1, s.clone()));
                assert_fresh(page.clone(), &limits);
                assert_fresh(page.clone(), &[Edit::Move(at, 0, 0), Edit::Move(at, 2, 0)]);
                assert_fresh(page, &[Edit::Remove(at)]);
            }
        }
    }
}

/// They follow it too if it had a height of its own when it came into the tree.
#[test]
fn rows_at_a_maximum_follow_a_picture_that_loses_its_height() {
    let page = |picture: &BoxStyle| {
        let picture = Node(picture.clone(), loaded(2, 6), vec![]);
        let mut item = style(Display::Flex);
        item.min_size[1] = px(20.);
        let mut limit = style(Display::Grid);
        limit.max_size[1] = px(40.);
        let limit = node(limit, vec![node(item, vec![picture])]);
        node(column(), vec![limit])
    };
    let fixed = image(sized(px(160.), px(80.)), None);
    let open = image(sized(px(160.), AUTO), None);
    let last = |page, edits: &[Edit], how| turns(&in_width(320), &page, edits, how).0.pop();
    let edit = [Edit::Style(3, open.clone())];
    let fresh = last(page(&open), &[], Lay::Fresh);
    for how in [Lay::Edited, Lay::EditedInSteps] {
        assert_eq!(last(page(&fixed), &edit, how), fresh);
    }
}

/// They also follow a box around a picture that gets or loses a width, a height or its display.
#[test]
fn rows_at_a_maximum_follow_a_box_around_a_picture_in_them() {
    let whole = LengthValue::Percent(1.);
    let mut limited = image(sized(px(160.), AUTO), None);
    limited.max_size[1] = whole;
    let mut at_least = style(Display::Block);
    at_least.min_size[0] = px(160.);
    let mut row = at_least.clone();
    row.display = Display::Flex;
    let mut narrow = style(Display::Grid);
    narrow.grid.columns = vec![GridTrackSize::Length(px(160.))].into();
    let styles = [
        sized(px(160.), AUTO),
        at_least,
        sized(px(160.), whole),
        sized(AUTO, whole),
        row,
        narrow,
        style(Display::Grid),
    ];
    let mut limit = style(Display::Grid);
    limit.max_size[1] = px(40.);
    for display in [Display::Block, Display::Flex, Display::Grid] {
        let mut item = style(display);
        item.min_size[1] = px(20.);
        for (i, one) in styles.iter().enumerate() {
            let picture = Node(limited.clone(), loaded(2, 6), vec![]);
            let item = node(item.clone(), vec![node(one.clone(), vec![picture])]);
            let page = node(column(), vec![node(limit.clone(), vec![item])]);
            for next in styles.iter().skip(i + 1) {
                let turns = [next, one, next].map(|s| Edit::Style(3, s.clone()));
                assert_fresh(page.clone(), &turns);
            }
        }
    }
}

/// They also follow a picture that leaves, where the box beside it holds the size of the item.
#[test]
fn rows_at_a_maximum_follow_a_picture_that_leaves_them() {
    let whole = LengthValue::Percent(1.);
    let limited = |mut s: BoxStyle| {
        s.max_size[1] = whole;
        s
    };
    let mut item = style(Display::Block);
    item.min_size[1] = px(20.);
    let mut limit = style(Display::Grid);
    limit.max_size[1] = px(40.);
    let picture = limited(image(sized(px(160.), AUTO), None));
    let beside = node(limited(sized(px(200.), px(80.))), vec![]);
    let item = node(item, vec![Node(picture, UNLOADED, vec![]), beside]);
    let page = node(column(), vec![node(limit, vec![item])]);
    assert_fresh(page.clone(), &[Edit::Move(3, 0, 0), Edit::Move(3, 2, 1)]);
    assert_fresh(page, &[Edit::Remove(3)]);
}

/// An image whose box is removed stays in the tree, outside the page. A turn may then change its
/// source and remove it.
#[test]
fn an_image_outside_the_page_changes_and_goes_in_one_turn() {
    let image = Node(open(None), UNLOADED, vec![]);
    let page = block(vec![block(vec![image])]);
    let leaves = Edit::AtOnce(vec![Edit::Text(2, loaded(8, 1)), Edit::Remove(2)]);
    let edits = [Edit::Remove(1), leaves];
    let last = |page, edits: &[Edit], how| turns(&in_width(320), &page, edits, how).0.pop();
    let empty = last(block(vec![]), &[], Lay::Fresh);
    for how in [Lay::Edited, Lay::EditedInSteps] {
        assert_eq!(last(page.clone(), &edits, how), empty);
    }
}

/// The last text had a percentage height for a turn, and got longer after it. The column asks it at
/// both widths in one run, and the edit beside it goes on from there.
#[test]
fn an_edit_after_two_resizes_places_the_text_beside_it_at_the_width_now() {
    let words = |n| text(style(Display::Block), n);
    let image = BoxStyle {
        leaf_sizing: LeafSizing::Replaced {
            ratio_from_host: true,
        },
        ..style(Display::Block)
    };
    let page = |last| {
        let image = Node(image.clone(), loaded(12, 4), vec![]);
        let list = node(column(), vec![image, words(-1), words(last)]);
        node(column(), vec![block(vec![list])])
    };
    let high = BoxStyle {
        flex_basis: px(40.),
        ..sized(AUTO, LengthValue::Percent(1.))
    };
    let mut registry = SolverRegistry::new(exact_layout_block::block_factory_with_measured_leaves);
    registry.flex = exact_layout_flex::flex_factory;
    registry.register_measured_leaves();
    let (mut tree, mut all) = (SimpleTree::default(), vec![]);
    insert(&mut tree, None, &page(-1), &mut all);
    let mut job = LayoutReleases::default().into_job(1, 1, tree, registry);
    let mut now = vec![];
    for (edit, width) in [
        (None, 260),
        (Some(Edit::Style(5, text(high, 0).0)), 260),
        (Some(Edit::Style(5, words(0).0)), 260),
        (Some(Edit::Text(5, -4)), 260),
        (None, 30),
        (None, 260),
        (Some(Edit::Text(4, -1)), 260),
    ] {
        job.begin_txn();
        match edit {
            Some(Edit::Style(i, s)) => job.txn_set_style(all[i], s),
            Some(Edit::Text(i, n)) => job.txn_set_leaf(all[i], images::source(n)),
            _ => {}
        }
        let roots = [(all[0], in_width(width), Solver::Flex)];
        let slices = LayoutCheckpoints::default();
        let mut task = job.txn_revalidate_roots(&roots, &slices);
        let done = slices.run_to_completion(task.as_mut(), &mut Budget::new(u32::MAX));
        drop(task);
        done.unwrap();
        while !job.commit_txn(&mut Budget::new(u32::MAX)) {}
        let (accepted, mut placed) = (job.accepted_fragment(all[0]).unwrap(), vec![]);
        now.clear();
        boxes(
            &job,
            accepted,
            LayoutPoint::default(),
            &mut now,
            &mut placed,
        );
    }
    let fresh = turns(&in_width(260), &page(-4), &[], Lay::Fresh)
        .0
        .remove(0);
    let sizes = |boxes: &Boxes| boxes.iter().map(|b| (b.1, b.2)).collect::<Vec<_>>();
    assert_eq!(sizes(&now), sizes(&fresh));
}

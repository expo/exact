use super::*;

const AUTO: LengthValue = LengthValue::Auto;

fn placed(position: Position, inset: [LengthValue; 4]) -> BoxStyle {
    let mut s = style(Display::Block);
    (s.position, s.inset) = (position, inset);
    s
}

/// A scroll container with each kind of layout inside, 24 rows long. The box at index
/// [`HEADING`] is the first in it.
fn pages() -> Vec<Node> {
    let mut lines = style(Display::Flex);
    lines.flex_wrap = FlexWrap::Wrap;
    [
        style(Display::Block),
        column(),
        flex(FlexDirection::Row),
        lines,
        grid(Display::Grid, 2),
        grid(Display::Grid, 1),
    ]
    .into_iter()
    .flat_map(|list| {
        [false, true].map(|scrolls| {
            let mut port = sized(AUTO, px(100.));
            let mut list = list.clone();
            let around = if scrolls { &mut list } else { &mut port };
            around.overflow = [Overflow::Auto; 2];
            if scrolls {
                list.size[1] = px(90.);
            }
            let mut items = rows(24);
            let badge = placed(Position::Absolute, [px(0.), px(2.), AUTO, AUTO]);
            items[0].2.push(node(badge, vec![]));
            node(port, vec![node(list, items)])
        })
    })
    .collect()
}

const HEADING: usize = 2;

/// Every way that the first item becomes sticky, moves or stops being so.
fn edits() -> Vec<Edit> {
    let percent = LengthValue::Percent;
    let mut wide = placed(Position::Sticky, [px(6.), AUTO, AUTO, AUTO]);
    wide.margin[2] = percent(0.05);
    [
        placed(Position::Sticky, [px(0.), AUTO, AUTO, AUTO]),
        placed(Position::Sticky, [px(6.), AUTO, AUTO, AUTO]),
        placed(Position::Sticky, [percent(0.1), AUTO, percent(0.2), AUTO]),
        placed(Position::Relative, [percent(0.1), AUTO, AUTO, px(3.)]),
        placed(Position::Relative, [px(6.), AUTO, AUTO, AUTO]),
        placed(Position::Sticky, [px(6.), AUTO, AUTO, AUTO]),
        wide,
        style(Display::Block),
        placed(Position::Sticky, [AUTO, AUTO, px(4.), AUTO]),
        placed(Position::Static, [AUTO, AUTO, px(4.), AUTO]),
    ]
    .map(|s| Edit::Style(HEADING, s))
    .into()
}

#[test]
fn a_box_that_becomes_sticky_or_stops_has_a_fresh_layout() {
    let grow = Edit::Style(HEADING + 1, sized(AUTO, px(25.)));
    for page in pages() {
        let mut all = edits();
        assert_kept(&page, &all);
        assert_fresh(page.clone(), &all);
        // The content of the box changes while it is sticky.
        all.insert(2, grow.clone());
        all.push(Edit::Undone(all[..5].to_vec()));
        assert_fresh(page.clone(), &all);
        // It is sticky from the start.
        let mut page = page;
        page.2[0].2[0].0 = placed(Position::Sticky, [px(8.), AUTO, AUTO, AUTO]);
        assert_fresh(page, &all);
    }
}

/// What a scroll container needs to hold its sticky boxes is the same after an edit, and whether
/// the cold paths or the general solvers laid it out.
#[test]
fn an_edited_sticky_box_is_held_as_in_a_fresh_layout() {
    let space = in_width(320);
    let viewport = LayoutSize {
        width: units(320),
        height: units(480),
    };
    let edits = edits();
    let mut held = 0;
    for page in pages() {
        for n in 0..=edits.len() {
            let [edited, steps, fresh, general] = [
                Lay::Edited,
                Lay::EditedInSteps,
                Lay::Fresh,
                Lay::FreshInSteps,
            ]
            .map(|how| {
                let (job, all, ..) = job_after(&space, &page, &edits[..n], how);
                let records = job.sticky_constraints(viewport, LayoutPoint::default());
                let mut records = records.unwrap();
                records.remove(&all[HEADING]).map(|at| {
                    assert!(at.scroller == Some(all[0]) || at.scroller == Some(all[1]));
                    (at.natural, at.limits, at.port, at.insets)
                })
            });
            held += usize::from(general.is_some());
            for other in [edited, steps, fresh] {
                assert_eq!(other, general, "after {n} edits");
            }
        }
    }
    assert!(held > 60, "{held}");
}

/// The first layout and each move of a sticky box take the way of a relative one, in the list and in
/// an item of it. They do no more work, and less where the relative box moves.
#[test]
fn a_sticky_box_costs_no_more_than_a_relative_one() {
    let space = in_width(320);
    for page in pages() {
        for at in [HEADING, HEADING + 1] {
            let [relative, sticky] = [Position::Relative, Position::Sticky].map(|position| {
                let mut page = page.clone();
                let item = &mut page.2[0].2[0];
                item.2.truncate(1);
                let moved = if at == HEADING { item } else { &mut item.2[0] };
                let from = |top: f32| BoxStyle {
                    position,
                    inset: [px(top), AUTO, AUTO, AUTO],
                    ..moved.0.clone()
                };
                let edits = [5., 9.].map(|top| Edit::Style(at, from(top)));
                moved.0 = from(1.);
                turns(&space, &page, &edits, Lay::Edited).1
            });
            let mut turns = core::iter::zip(&sticky, &relative);
            assert!(turns.all(|(a, b)| a <= b), "{at}: {sticky:?} {relative:?}");
        }
    }
}

/// A sticky row around a wrapping column, or an empty sticky box beside it, has the edit of an
/// image in the column ask the boxes above.
#[test]
fn an_image_in_a_wrapping_column_follows_its_height_beside_a_sticky_box() {
    let mut lines = column();
    lines.flex_wrap = FlexWrap::Wrap;
    lines.size[1] = px(60.);
    let picture = |width| {
        let mut s = sized(width, px(40.));
        s.flex_grow = 1.;
        s.align_self = AlignSelf::FlexStart;
        s.leaf_sizing = LeafSizing::Replaced {
            ratio_from_host: true,
        };
        s
    };
    for (around, beside) in [
        (Position::Sticky, None),
        (Position::Relative, Some(Position::Sticky)),
        (Position::Relative, None),
    ] {
        let mut row = flex(FlexDirection::Row);
        row.position = around;
        let image = Node(picture(AUTO), images::loaded(40, 60), vec![]);
        let column = node(
            lines.clone(),
            vec![image, node(sized(px(90.), px(10.)), vec![])],
        );
        let empty = beside.map(|position| {
            let mut s = style(Display::Block);
            s.position = position;
            node(s, vec![])
        });
        let inside = core::iter::once(column).chain(empty).collect();
        let page = node(flex(FlexDirection::Row), vec![node(row, inside)]);
        let edits = [px(40.), AUTO, px(40.), AUTO].map(|w| Edit::Style(3, picture(w)));
        assert_fresh(page, &edits);
    }
}

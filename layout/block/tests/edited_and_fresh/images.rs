//! Images that load, or change, after a layout.
use super::wrapping_columns::Uneven;
use super::*;

/// The source of an image that has not loaded.
const UNLOADED: i32 = 1000;

/// The source of an image of tens of these sizes.
pub const fn loaded(width: i32, height: i32) -> i32 {
    UNLOADED + 100 * width + height
}

/// The source of an image whose natural size is no whole number of layout units, so that its
/// ratio is not that of its rounded size.
const fn uneven(width: i32, height: i32) -> i32 {
    UNEVEN + loaded(width, height)
}
const UNEVEN: i32 = 100_000;

/// The source of an image that is higher by a hundredth of a pixel, which its rounded size loses.
const fn higher(width: i32, height: i32) -> i32 {
    2 * UNEVEN + loaded(width, height)
}

/// [`Words`], [`Uneven`] ones, or an image from [`UNLOADED`] on.
pub fn source(n: i32) -> Option<Rc<dyn MeasureLeaf>> {
    if let Some(uneven) = Uneven::of(n) {
        return Some(Rc::new(uneven));
    }
    if n < UNLOADED {
        return Some(Rc::new(Words(n)));
    }
    let (kind, n) = (n / UNEVEN, n % UNEVEN);
    let size = [(n - UNLOADED) / 100, n % 100].map(|v| 10 * v);
    let mut image = LeafMetrics::fixed(size.map(units));
    image.has_natural_size = n != UNLOADED;
    let ratio = || match (kind, size.map(f64::from)) {
        (0, [w, h]) => w / h,
        (1, [w, h]) => w / h * (1. + 1e-7),
        (_, [w, h]) => w / (h + 0.01),
    };
    image.ratio = (n != UNLOADED).then(ratio);
    Some(Rc::new(image))
}

/// Every size, limit and flex property that can let an image keep its box or follow its source.
#[test]
fn a_box_follows_an_image_that_loads_and_is_replaced_by_one_of_another_ratio() {
    let auto = LengthValue::Auto;
    let sizes = [auto, px(30.), LengthValue::Percent(0.5)];
    let places: [fn(&mut BoxStyle); 6] = [
        |_| {},
        |s| s.max_size[0] = LengthValue::Percent(1.),
        |s| s.flex_grow = 1.,
        |s| s.flex_basis = px(25.),
        |s| s.aspect_ratio = Some(AspectRatio::new(3., 1.)),
        |s| (s.position, s.inset[1]) = (Position::Absolute, px(4.)),
    ];
    let mut around = vec![style(Display::Block), grid(Display::Grid, 2)];
    for direction in [FlexDirection::Row, FlexDirection::Column] {
        for align in [AlignItems::Stretch, AlignItems::Center] {
            let mut container = flex(direction);
            container.align_items = align;
            around.push(container);
        }
    }
    for container in around {
        for width in sizes {
            for height in [auto, px(16.), LengthValue::Percent(0.5)] {
                for (which, place) in places.iter().enumerate() {
                    let mut s = sized(width, height);
                    place(&mut s);
                    let ratio_from_host = s.aspect_ratio.is_none();
                    s.leaf_sizing = LeafSizing::Replaced { ratio_from_host };
                    let image = Node(s, UNLOADED, vec![]);
                    // As an item, and in one that its column grows or shrinks.
                    for (inside, room) in [(false, auto), (true, auto), (true, px(40.))] {
                        let mut inner = container.clone();
                        inner.position = Position::Relative;
                        inner.size[1] = room;
                        let mut item = image.clone();
                        if inside {
                            let mut grown = style(Display::Block);
                            grown.flex_grow = 1.;
                            item = node(grown, vec![text(style(Display::Block), 4), item]);
                        }
                        let at = if inside { 4 } else { 2 };
                        let inner = node(inner, vec![item, text(style(Display::Block), 3)]);
                        let root = node(column(), vec![inner, text(style(Display::Block), 2)]);
                        let edits = [
                            Edit::Text(at, loaded(6, 3)),
                            Edit::Text(at + 1, 5),
                            Edit::Text(at, loaded(3, 6)),
                            Edit::Text(at, loaded(90, 2)),
                            Edit::Undone(vec![Edit::Text(at, UNLOADED)]),
                            Edit::Text(at, UNLOADED),
                        ];
                        let result = std::panic::catch_unwind(|| assert_fresh(root, &edits));
                        let display = (container.display, container.align_items);
                        assert!(
                            result.is_ok(),
                            "{display:?} {width:?} {height:?} {which} {inside} {room:?}"
                        );
                    }
                }
            }
        }
    }
}

/// The automatic minimum of an image with both sizes is the width its height gives it, up to its
/// own width, whether it has loaded or not (CSS Flexbox 1 §4.5). Chromium's sizes.
#[test]
fn an_image_shrinks_to_the_width_that_its_height_gives_it() {
    let images = [UNLOADED, loaded(4, 2), loaded(6, 6), loaded(3, 9)];
    for (source, natural) in images
        .into_iter()
        .zip([None, Some(2.), Some(1.), Some(1. / 3.)])
    {
        for own in [None, Some(2.)] {
            let Some(ratio) = own.or(natural) else {
                continue;
            };
            for [width, height] in [[120., 71.], [60., 10.], [60., 40.]] {
                for basis in [width, 59., 5.] {
                    for room in [320., 20.] {
                        let mut s = sized(px(width), px(height));
                        s.aspect_ratio = own.map(|r| AspectRatio::new(r, 1.));
                        s.flex_basis = px(basis);
                        s.leaf_sizing = LeafSizing::Replaced {
                            ratio_from_host: own.is_none(),
                        };
                        let mut row = flex(FlexDirection::Row);
                        row.size[0] = px(room);
                        let tree = block(vec![node(row, vec![Node(s, source, vec![])])]);
                        let least = width.min(height * ratio);
                        let expected = basis.min(room).max(least);
                        for lay in [Lay::Fresh, Lay::FreshInSteps] {
                            let boxes = turns(&ConstraintSpace::default(), &tree, &[], lay).0;
                            let used = boxes[0][2].2.width.to_f64();
                            assert!(
                                (used - f64::from(expected)).abs() < 0.02,
                                "{source} {own:?} {width} by {height}, {basis} in {room}: {used}"
                            );
                        }
                    }
                }
            }
        }
    }
}

/// The layout of a grid item at its content height stands in its row with an image of a given
/// size in it, as with an empty box, so an edit of a text goes no further than there.
#[test]
fn an_edit_stays_in_a_grid_item_with_an_image() {
    let charges = |beside: Vec<Node>| {
        let words = (0..12).map(|_| text(style(Display::Block), 2)).collect();
        let first = block(vec![text(style(Display::Block), 5)]);
        let mut inside = vec![first, node(style(Display::Block), words)];
        inside.extend(beside);
        let tree = block(vec![node(grid(Display::Grid, 1), vec![block(inside)])]);
        assert_fresh(tree, &[6, 12, 11, 10].map(|words| Edit::Text(4, words)))[0].clone()
    };
    let mut image = sized(px(24.), px(24.));
    let empty = charges(vec![node(image.clone(), vec![])]);
    image.leaf_sizing = LeafSizing::Replaced {
        ratio_from_host: true,
    };
    let image = Node(image, loaded(4, 4), vec![]);
    assert_eq!(charges(vec![image.clone()]), empty);
    // A percentage height gives the item another layout in its row. The height that the edit
    // to 12 words changes takes it to the grid, whose records hold the two after it back.
    let half = node(sized(LengthValue::Auto, LengthValue::Percent(0.5)), vec![]);
    let after = &charges(vec![image, half])[3..];
    assert!(after.iter().all(|&charge| charge < 10), "{after:?}");
}

/// The maximum width of an image is what it adds to its container. Its height, rounded, would
/// give back less, and the row would break its line. The numbers are Chromium's and Firefox's.
#[test]
fn an_image_of_a_percentage_width_adds_its_whole_maximum_to_a_wrapping_row() {
    let mut narrow = sized(LengthValue::Percent(0.5), LengthValue::Auto);
    (narrow.min_size[0], narrow.max_size[0]) = (px(0.), px(30.));
    narrow.flex_shrink = 0.;
    narrow.leaf_sizing = LeafSizing::Replaced {
        ratio_from_host: true,
    };
    let image = |source| Node(narrow.clone(), source, vec![]);
    let mut wrapping = flex(FlexDirection::Row);
    wrapping.flex_wrap = FlexWrap::Wrap;
    let beside = node(sized(px(40.), px(50.)), vec![]);
    let row = node(wrapping, vec![image(loaded(90, 2)), beside]);
    let root = node(flex(FlexDirection::Row), vec![row]);
    assert_fresh(
        root.clone(),
        &[Edit::Text(2, UNLOADED), Edit::Text(2, loaded(90, 2))],
    );
    let space = ConstraintSpace {
        available: [Available::Definite(units(320)), Available::MaxContent],
        percent_basis: [Some(units(320)), None],
        ..Default::default()
    };
    let (boxes, _) = turns(&space, &root, &[], Lay::Fresh);
    let widths: Vec<_> = boxes[0].iter().map(|b| (b.1.x, b.2.width)).collect();
    let expected = [(0, 320), (0, 70), (0, 30), (30, 40)];
    assert_eq!(widths, expected.map(|(x, w)| (units(x), units(w))));
}

/// A row that shrinks an image holds it to the width that its ratio gives a definite height (CSS
/// Flexbox 1 §4.5). Stretching the row, or a column around a row of a maximum height, makes its
/// height definite and changes nothing else. The widths are Chromium's.
#[test]
fn a_stretched_row_shrinks_an_image_to_another_width() {
    for (natural, width, in_column, [content, stretched]) in [
        (loaded(1, 4), 100., false, [12.5, 16.]),
        (loaded(1, 4), 60., false, [10., 28.]),
        (loaded(2, 2), 100., false, [20., 40.]),
        (loaded(4, 2), 60., false, [40., 40.]),
        (loaded(1, 4), 60., true, [10., 7.5]),
        (loaded(4, 2), 100., true, [40., 20.]),
    ] {
        let mut picture = sized(px(40.), LengthValue::Auto);
        picture.leaf_sizing = LeafSizing::Replaced {
            ratio_from_host: true,
        };
        let picture = Node(picture, natural, vec![]);
        let mut row = flex(FlexDirection::Row);
        let mut around = column();
        let sized = if in_column { &mut around } else { &mut row };
        sized.size[0] = px(width);
        let words = text(style(Display::Block), 7);
        let item = if in_column {
            row.max_size[1] = px(10.);
            node(around, vec![node(row, vec![picture, words])])
        } else {
            node(row, vec![picture, words])
        };
        let [start, stretch] =
            [AlignItems::FlexStart, AlignItems::Stretch].map(|align_items| BoxStyle {
                align_items,
                ..flex(FlexDirection::Row)
            });
        let edits = [stretch, start.clone()].map(|s| Edit::Style(0, s));
        let root = node(start, vec![item]);
        assert_fresh(root.clone(), &edits);
        let space = ConstraintSpace::root(
            [Available::Definite(units(320)), Available::MaxContent],
            EnvRevision(0),
        );
        let widths: Vec<_> = (turns(&space, &root, &edits, Lay::Edited).0.iter())
            .map(|boxes| boxes[2 + usize::from(in_column)].2.width.raw() as f32 / 64.)
            .collect();
        assert_eq!(
            widths,
            [content, stretched, content],
            "{natural} {width} {in_column}"
        );
    }
}

/// The fast path leaves a row of such an image to the general solver after it has begun it.
#[test]
fn an_image_of_an_uneven_ratio_is_as_wide_after_an_edit_as_in_a_fresh_layout() {
    for align in [AlignSelf::Center, AlignSelf::Stretch] {
        let mut s = style(Display::Block);
        s.align_self = align;
        s.leaf_sizing = LeafSizing::Replaced {
            ratio_from_host: true,
        };
        let mut outer = flex(FlexDirection::Row);
        outer.size[1] = px(150.);
        let row = node(
            flex(FlexDirection::Row),
            vec![Node(s, loaded(6, 3), vec![])],
        );
        let edits =
            [uneven(4, 3), loaded(6, 3), higher(4, 3), uneven(5, 7)].map(|n| Edit::Text(3, n));
        assert_fresh(block(vec![node(outer, vec![row])]), &edits);
    }
}

/// Chromium takes a width back from the rounded height, which can be a unit less.
#[test]
fn an_image_of_an_uneven_ratio_is_as_wide_as_in_chromium_but_for_a_unit() {
    let row = |align| BoxStyle {
        align_items: align,
        ..flex(FlexDirection::Row)
    };
    let mut fitted = style(Display::Block);
    fitted.size[0] = LengthValue::Keyword(SizeKeyword::FitContent);
    let mut column = flex(FlexDirection::Column);
    column.align_items = AlignItems::Center;
    let mut start = grid(Display::Grid, 1);
    start.grid_container.justify_items = GridAlignment::Standard(AlignSelf::Start);
    let block = style(Display::Block);
    for container in [
        block.clone(),
        fitted,
        row(AlignItems::Stretch),
        row(AlignItems::Center),
        column,
        start,
    ] {
        for (source, limit, widths) in [
            (uneven(4, 3), LengthValue::Auto, 40 * 64..=40 * 64),
            (higher(4, 3), LengthValue::Auto, 40 * 64 - 1..=40 * 64),
            (uneven(4, 3), px(30.), 30 * 64 - 2..=30 * 64),
        ] {
            let mut s = block.clone();
            s.max_size[0] = limit;
            s.leaf_sizing = LeafSizing::Replaced {
                ratio_from_host: true,
            };
            let image = Node(s, source, vec![]);
            let root = node(block.clone(), vec![node(container.clone(), vec![image])]);
            let space = ConstraintSpace {
                available: [Available::Definite(units(320)), Available::MaxContent],
                percent_basis: [Some(units(320)), None],
                new_formatting_context: true,
                ..Default::default()
            };
            for how in [Lay::Fresh, Lay::FreshInSteps] {
                let (boxes, _) = turns(&space, &root, &[], how);
                let width = boxes[0].last().unwrap().2.width.raw();
                assert!(
                    widths.contains(&width),
                    "{source} {limit:?} {:?} {:?}: {width}",
                    container.flex_direction,
                    container.align_items
                );
            }
        }
    }
}

/// An image that has not loaded takes its width from the 30px of the row it is in, and its height from
/// its ratio, as in Firefox. While the column around the row is measured the row has no width of its
/// own, and the image has none either: the column is laid out again once its width is given.
#[test]
fn an_image_in_a_row_that_is_shown_follows_the_width_of_the_row() {
    let image = BoxStyle {
        aspect_ratio: Some(AspectRatio::new(2., 1.)),
        leaf_sizing: LeafSizing::Replaced {
            ratio_from_host: false,
        },
        ..style(Display::Block)
    };
    let around = |display| BoxStyle {
        align_items: AlignItems::FlexStart,
        size: [LengthValue::Auto, px(80.)],
        ..style(display)
    };
    let fitted = BoxStyle {
        align_items: AlignItems::FlexEnd,
        ..column()
    };
    let tree = |display| {
        let shown = node(around(display), vec![Node(image.clone(), UNLOADED, vec![])]);
        let below = node(sized(px(30.), px(70.)), vec![]);
        let inner = node(column(), vec![shown, below]);
        node(
            fitted.clone(),
            vec![node(flex(FlexDirection::Row), vec![inner])],
        )
    };
    for before in [Display::None, Display::Block] {
        let edits = [Display::Flex, before, Display::Flex].map(|d| Edit::Style(3, around(d)));
        assert_fresh(tree(before), &edits);
        let space = ConstraintSpace::root(
            [Available::Definite(units(320)), Available::MaxContent],
            EnvRevision(0),
        );
        let boxes = turns(&space, &tree(before), &edits, Lay::Edited).0;
        for turn in [1, 3] {
            assert_eq!(
                boxes[turn][4].2,
                LayoutSize {
                    width: units(30),
                    height: units(15)
                }
            );
        }
    }
}

/// Before it loads, an image with a ratio of its own and a percentage width gives way to the text
/// beside it, as its automatic minimum is zero. The boxes are Chromium's and Firefox's.
#[test]
fn an_image_that_has_not_loaded_shrinks_where_its_width_is_a_percentage() {
    let auto = LengthValue::Auto;
    let row = |width| BoxStyle {
        align_self: AlignSelf::FlexStart,
        flex_shrink: 0.,
        size: [width, auto],
        ..flex(FlexDirection::Row)
    };
    let column = BoxStyle {
        flex_direction: FlexDirection::Column,
        ..row(px(60.))
    };
    for (width, around, expected) in [
        (1., row(auto), [0, 16]),
        (0.5, row(auto), [0, 16]),
        (1., row(px(60.)), [20, 40]),
        (0.5, row(px(60.)), [20, 40]),
        (1., row(px(600.)), [560, 1120]),
        (0.5, row(px(600.)), [300, 600]),
        (1., column.clone(), [60, 120]),
        (0.5, column, [30, 60]),
    ] {
        let mut image = BoxStyle {
            aspect_ratio: Some(AspectRatio::new(1., 2.)),
            leaf_sizing: LeafSizing::Replaced {
                ratio_from_host: false,
            },
            ..sized(LengthValue::Percent(width), auto)
        };
        let text = node(sized(px(40.), px(16.)), vec![]);
        let text = node(style(Display::Block), vec![text]);
        let outer = BoxStyle {
            size: [px(120.), px(150.)],
            ..flex(FlexDirection::Row)
        };
        for least in [auto, LengthValue::Keyword(SizeKeyword::MinContent)] {
            image.min_size[1] = least;
            let leaf = Node(image.clone(), UNLOADED, vec![]);
            let tree = node(
                outer.clone(),
                vec![node(around.clone(), vec![leaf, text.clone()])],
            );
            let edits = [Edit::Text(2, loaded(12, 6)), Edit::Text(2, UNLOADED)];
            assert_fresh(tree.clone(), &edits);
            let after = turns(&ConstraintSpace::default(), &tree, &edits, Lay::Edited).0;
            for turn in [0, 2] {
                let size = after[turn][2].2;
                assert_eq!([size.width, size.height], expected.map(units));
            }
        }
    }
}

/// A flex basis bounds the width that an image gives a row around it, also with a keyword as a
/// limit of its height (CSS Flexbox 1 §9.9.3). The widths are those of Chromium.
#[test]
fn a_flex_basis_bounds_the_width_of_an_image_with_a_height_limit() {
    let hidden = |s: &mut BoxStyle| s.overflow = [Overflow::Hidden; 2];
    let rigid = |s: &mut BoxStyle| s.flex_shrink = 0.;
    let limits = [
        SizeKeyword::MinContent,
        SizeKeyword::MaxContent,
        SizeKeyword::FitContent,
        SizeKeyword::Stretch,
    ];
    for keyword in limits.map(LengthValue::Keyword) {
        for limit in [[keyword, px(1000.)], [LengthValue::Auto, keyword]] {
            for (basis, width, change) in [
                (47., px(81.), &hidden as &dyn Fn(&mut BoxStyle)),
                (100., LengthValue::Auto, &rigid),
            ] {
                let mut s = sized(width, LengthValue::Auto);
                (s.min_size[1], s.max_size[1]) = (limit[0], limit[1]);
                s.flex_basis = px(basis);
                s.leaf_sizing = LeafSizing::Replaced {
                    ratio_from_host: true,
                };
                change(&mut s);
                let mut row = flex(FlexDirection::Row);
                row.position = Position::Absolute;
                let row = node(row, vec![Node(s, loaded(8, 4), vec![])]);
                let below = text(style(Display::Block), 1);
                let tree = node(style(Display::Block), vec![row, below]);
                assert_fresh(tree.clone(), &[Edit::Text(3, 2)]);
                for how in [Lay::Fresh, Lay::FreshInSteps] {
                    let boxes = turns(&ConstraintSpace::default(), &tree, &[], how).0;
                    // The absolute row comes after the text.
                    let widths = [2, 3].map(|i| boxes[0][i].2.width);
                    assert_eq!(widths, [units(basis as i32); 2], "{limit:?}");
                }
            }
        }
    }
}

/// A resized column hands the inner column over at its content height, which is then definite.
/// A stretched image takes its automatic minimum from that height, so the row is laid out again.
#[test]
fn a_resize_gives_an_image_the_minimum_of_a_height_that_becomes_definite() {
    let image = |size, source| {
        let mut s = style(Display::Block);
        s.size = size;
        s.leaf_sizing = LeafSizing::Replaced {
            ratio_from_host: true,
        };
        Node(s, source, vec![])
    };
    let page = |width| BoxStyle {
        size: [px(width), px(400.)],
        ..flex(FlexDirection::Column)
    };
    let half = image([LengthValue::Percent(0.5), px(75.)], UNLOADED);
    let wide = image([px(130.), LengthValue::Auto], loaded(6, 3));
    let row = node(flex(FlexDirection::Row), vec![half, wide]);
    let mut inner = flex(FlexDirection::Column);
    inner.align_items = AlignItems::FlexStart;
    let root = node(page(220.), vec![node(inner, vec![row])]);
    let edits = [500., 300.].map(|width| Edit::Style(0, page(width)));
    assert_fresh(root, &edits);
}

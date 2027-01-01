use super::*;

/// A stretched row has a definite height, and so has an item of a column that has one. A box
/// stretched in it is as wide as its ratio makes it, and so is a row or grid around that box. The
/// boxes are Chromium's: in most of these trees Firefox gives the box inside no width.
#[test]
fn a_stretched_row_is_measured_with_the_width_of_the_ratio_inside_it() {
    let row = |children| node(style(Display::Flex), children);
    let square = || node(ratio(Display::Block, 1., 1.), vec![]);
    let sized = |width, height| {
        let mut s = style(Display::Block);
        s.size = [px(width), px(height)];
        node(s, vec![])
    };

    assert_boxes(
        row(vec![row(vec![sized(80., 16.), square()])]),
        &[
            [0., 0., 320., 16.],
            [0., 0., 80., 16.],
            [0., 0., 64., 16.],
            [64., 0., 16., 16.],
        ],
    );

    // The container; the row in it and whether that grows; and there the first box and a row.
    let check = |edit: fn(&mut BoxStyle), high, grow, middle: [f32; 2], first, inner| {
        let mut root = style(Display::Flex);
        edit(&mut root);
        let mut line = style(Display::Flex);
        line.flex_grow = grow;
        let line = node(line, vec![sized(80., 16.), row(vec![square()])]);
        let height = middle[1];
        assert_boxes(
            node(root, vec![line]),
            &[
                [0., 0., 320., high],
                [0., 0., middle[0], height],
                [0., 0., first, 16.],
                [first, 0., inner, height],
                [0., 0., height, height],
            ],
        );
    };
    let column = |s: &mut BoxStyle| {
        s.flex_direction = FlexDirection::Column;
        s.align_items = AlignItems::Start;
        s.size[1] = px(40.);
    };
    check(|_| (), 16., 0., [80., 16.], 64., 16.);
    check(
        |s| s.flex_wrap = FlexWrap::Wrap,
        16.,
        0.,
        [80., 16.],
        64.,
        16.,
    );
    check(
        |s| s.align_items = AlignItems::Start,
        16.,
        0.,
        [80., 16.],
        80.,
        0.,
    );
    check(|s| s.size[1] = px(40.), 40., 0., [120., 40.], 80., 40.);
    check(column, 40., 0., [96., 16.], 80., 16.);
    check(column, 40., 1., [120., 40.], 80., 40.);

    let image = image(style(Display::Block));
    assert_boxes(
        row(vec![row(vec![sized(80., 40.), row(vec![image])])]),
        &[
            [0., 0., 320., 40.],
            [0., 0., 120., 40.],
            [0., 0., 40., 40.],
            [40., 0., 80., 40.],
            [0., 0., 80., 40.],
        ],
    );

    // A percentage of that height gives a width as well. A column that grows an item to its own
    // height does not.
    let full = |mut s: BoxStyle, children| {
        s.size[1] = LengthValue::Percent(1.);
        node(s, children)
    };
    let of_full = row(vec![full(ratio(Display::Block, 1., 1.), vec![])]);
    assert_boxes(
        row(vec![row(vec![sized(80., 40.), of_full])]),
        &[
            [0., 0., 320., 40.],
            [0., 0., 80., 40.],
            [0., 0., 40., 40.],
            [40., 0., 40., 40.],
            [0., 0., 40., 40.],
        ],
    );
    let in_full = row(vec![full(style(Display::Flex), vec![square()])]);
    assert_boxes(
        row(vec![row(vec![sized(80., 40.), in_full])]),
        &[
            [0., 0., 320., 40.],
            [0., 0., 80., 40.],
            [0., 0., 40., 40.],
            [40., 0., 40., 40.],
            [0., 0., 40., 40.],
            [0., 0., 40., 40.],
        ],
    );
    let mut column = style(Display::Flex);
    column.flex_direction = FlexDirection::Column;
    let mut grown = style(Display::Flex);
    grown.flex_grow = 1.;
    let column = node(column, vec![node(grown, vec![square()])]);
    assert_boxes(
        row(vec![row(vec![sized(80., 40.), column])]),
        &[
            [0., 0., 320., 40.],
            [0., 0., 80., 40.],
            [0., 0., 80., 40.],
            [80., 0., 0., 40.],
            [0., 0., 0., 40.],
            [0., 0., 40., 40.],
        ],
    );

    let mut grid = style(Display::Grid);
    grid.grid.columns = vec![GridTrackSize::Auto; 2];
    let wide = node(ratio(Display::Block, 3., 1.), vec![]);
    assert_boxes(
        row(vec![node(grid, vec![wide, sized(66., 16.)])]),
        &[
            [0., 0., 320., 16.],
            [0., 0., 114., 16.],
            [0., 0., 48., 16.],
            [48., 0., 66., 16.],
        ],
    );

    // A track takes that width, and the item in it keeps the height of its row.
    let length = GridTrackSize::Length(px(90.));
    let tracks = [
        (GridTrackSize::Fr(1.), 120., 80.),
        (GridTrackSize::Auto, 120., 80.),
        (length, 90., 50.),
    ];
    for (track, width, first) in tracks {
        let mut grid = style(Display::Grid);
        grid.size[0] = px(100.);
        grid.grid.columns = vec![track];
        let item = row(vec![sized(80., 40.), row(vec![square()])]);
        assert_boxes(
            node(grid, vec![item]),
            &[
                [0., 0., 100., 40.],
                [0., 0., width, 40.],
                [0., 0., first, 40.],
                [first, 0., 40., 40.],
                [0., 0., 40., 40.],
            ],
        );
    }
}

/// The height of an item gives the box in it 261px by its ratio, and a percentage width counts
/// as automatic in the width that the item adds to its column (CSS Sizing 3 §5.2.1). The boxes
/// are Chromium's and Firefox's.
#[test]
fn a_stretched_ratio_with_a_percentage_width_widens_its_column() {
    let mut grid = style(Display::Grid);
    grid.grid.columns = vec![GridTrackSize::Fr(1.); 2];
    let mut item = style(Display::Flex);
    item.size[1] = px(87.);
    let mut ratio = style(Display::Block);
    ratio.aspect_ratio = Some(AspectRatio::new(3., 1.));
    ratio.size[0] = LengthValue::Percent(0.5);
    let first = node(style(Display::Block), vec![]);
    assert_boxes(
        node(grid, vec![first, node(item, vec![node(ratio, vec![])])]),
        &[
            [0., 0., 320., 87.],
            [0., 0., 59., 87.],
            [59., 0., 261., 87.],
            [0., 0., 130.5, 87.],
        ],
    );
}

/// A block of 240 px that stretches a button, a table and an image, and the width and the height
/// that each has by its content.
fn stretching(change: impl Fn(&mut BoxStyle)) -> [(Node, [f32; 2]); 3] {
    let sized = || {
        let mut s = style(Display::Block);
        s.size = [px(12.), px(5.)];
        node(s, vec![])
    };
    let changed = |mut s: BoxStyle| {
        change(&mut s);
        s
    };
    let mut button = style(Display::Block);
    exact_layout_block::configure_button_content(&mut button).unwrap();
    let mut table = style(Display::Table);
    exact_layout_grid::set_table_tracks(1, [2.; 2], &mut table);
    let mut cell = style(Display::Block);
    exact_layout_grid::set_part_sizes(BoxPart::TableCell, &CalcTable::default(), &mut cell);
    let picture = image(style(Display::Block));
    [
        (node(changed(button), vec![sized()]), [12., 5.]),
        (
            node(changed(table), vec![node(cell, vec![sized()])]),
            [16., 9.],
        ),
        (Node(changed(picture.0), picture.1, vec![]), [40., 20.]),
    ]
    .map(|(inside, size)| {
        let mut block = style(Display::Block);
        block.size[0] = px(240.);
        block.grid_container.justify_items = GridAlignment::Standard(AlignSelf::Stretch);
        (node(block, vec![inside]), size)
    })
}

/// A change of a style, and with it the left edge of a box so many pixels wide. `None`: it fills
/// the block.
type Margin = (fn(&mut BoxStyle), Option<fn(f32) -> f32>);

const MARGINS: [Margin; 9] = {
    use LengthValue::Auto;
    [
        (|_| (), None),
        (|s| s.margin[0] = Auto, None),
        (|s| s.margin[3] = Auto, Some(|width| 240. - width)),
        (|s| s.margin[1] = Auto, Some(|_| 0.)),
        (
            |s| (s.margin[1], s.margin[3]) = (Auto, Auto),
            Some(|width| (240. - width) / 2.),
        ),
        (
            |s| (s.margin[1], s.margin[3]) = (px(10.), Auto),
            Some(|width| 230. - width),
        ),
        (
            |s| (s.margin[3], s.max_size[0]) = (Auto, LengthValue::Percent(0.5)),
            Some(|width| 240. - width),
        ),
        (
            |s| {
                let own = GridAlignment::Standard(AlignSelf::Stretch);
                (s.margin[3], s.grid_item.justify_self) = (Auto, own);
            },
            Some(|width| 240. - width),
        ),
        (
            |s| {
                let least = LengthValue::Keyword(SizeKeyword::MaxContent);
                (s.margin[3], s.min_size[0]) = (Auto, least);
            },
            Some(|width| 240. - width),
        ),
    ]
};

/// An automatic margin takes the room that stretching would (CSS Box Alignment 3 §6.1), so such a
/// box is as wide as its content. The boxes are Firefox's, which stretches none, and Chromium's
/// where no margin at the sides is automatic. Chromium stretches the others too.
#[test]
fn an_automatic_margin_takes_the_room_of_a_stretched_box() {
    for (change, x) in MARGINS {
        for (page, [width, height]) in stretching(change) {
            let expected = match x {
                Some(x) => [x(width), 0., width, height],
                // The image keeps its ratio.
                None if width == 40. => [0., 0., 240., 120.],
                None => [0., 0., 240., height],
            };
            for tree in [
                solve(&page, u32::MAX),
                solve(&page, 1),
                solve_in_turn(&page),
            ] {
                assert_eq!(boxes(&tree)[1], expected);
            }
        }
    }
}

#[test]
fn a_stretched_box_gets_an_automatic_margin_and_loses_it() {
    for (from, _) in MARGINS {
        for (to, _) in MARGINS {
            for ((page, _), (edited, _)) in stretching(from).into_iter().zip(stretching(to)) {
                assert_edit(page, &[0], edited.2[0].0.clone());
            }
        }
    }
}

/// Without stretching, a ratio gives a box of a given height its width. The box fills its block
/// where the ratio or the height is automatic. The boxes are as those of the test above.
#[test]
fn an_automatic_margin_leaves_the_width_to_a_ratio() {
    let check = |margin, height, least, ratio: Option<AspectRatio>, expected: [f32; 4]| {
        let mut block = style(Display::Block);
        block.size[0] = px(240.);
        block.grid_container.justify_items = GridAlignment::Standard(AlignSelf::Stretch);
        let mut inside = style(Display::Block);
        (inside.margin[3], inside.aspect_ratio) = (margin, ratio);
        (inside.size[1], inside.min_size[1]) = (height, least);
        let page = node(block, vec![node(inside, vec![])]);
        for tree in [
            solve(&page, u32::MAX),
            solve(&page, 1),
            solve_in_turn(&page),
        ] {
            assert_eq!(boxes(&tree)[1], expected);
        }
    };
    let (auto, twice) = (LengthValue::Auto, Some(AspectRatio::new(2., 1.)));
    check(auto, px(50.), auto, twice, [140., 0., 100., 50.]);
    check(px(0.), px(50.), auto, twice, [0., 0., 240., 50.]);
    check(auto, auto, auto, twice, [0., 0., 240., 120.]);
    check(auto, auto, px(50.), twice, [0., 0., 240., 120.]);
    check(auto, px(50.), auto, None, [0., 0., 240., 50.]);
}

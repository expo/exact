//! Buttons (HTML §15.5.3). Each row is a page: its shape, the button's `display`, and the boxes of
//! Chromium and Firefox in the page's coordinates.
use super::*;
use exact_layout_block::configure_button_content;

/// A button in a page of a shape, with what stands beside it.
fn page(shape: &str, display: Display, make: impl Fn(&mut BoxStyle)) -> Node {
    let sized = |width: Option<f32>, height: f32| {
        let mut s = style(Display::Block);
        s.size = [width.map_or(LengthValue::Auto, px), px(height)];
        node(s, vec![])
    };
    let two = || vec![sized(Some(60.), 20.), sized(Some(30.), 10.)];
    let wrap = || {
        let mut s = style(Display::Flex);
        s.flex_wrap = FlexWrap::Wrap;
        let items = [0; 3].map(|_| {
            let mut item = sized(Some(40.), 10.);
            item.0.flex_shrink = 0.;
            item
        });
        node(s, items.into())
    };
    let button = |change: &dyn Fn(&mut BoxStyle), content| {
        let mut s = style(display);
        s.padding = [4., 10., 4., 10.].map(px);
        make(&mut s);
        change(&mut s);
        node(s, content)
    };
    let plain = || button(&|_| (), two());
    let low = || sized(None, 10.);
    let float = |width| {
        let mut float = sized(Some(width), 30.);
        float.0.float = FloatSide::Left;
        float
    };
    let mut s = style(Display::Block);
    s.position = Position::Relative;
    let children = match shape {
        "flow" => vec![plain(), low()],
        "auto" => {
            let centre = |s: &mut BoxStyle| {
                s.margin = [px(0.), LengthValue::Auto, px(3.), LengthValue::Auto];
            };
            vec![button(&centre, two()), low()]
        }
        "high" => vec![button(&|s| s.size[1] = px(50.), two()), low()],
        "narrow" => {
            s.size[0] = px(100.);
            vec![button(&|_| (), vec![wrap()]), low()]
        }
        "limits" => vec![
            button(&|s| s.min_size[0] = px(90.), two()),
            button(
                &|s| s.max_size[0] = LengthValue::Percent(0.5),
                vec![wrap(), wrap()],
            ),
            low(),
        ],
        "row" => {
            (s.display, s.align_items) = (Display::Flex, AlignItems::Center);
            vec![plain(), sized(Some(10.), 60.)]
        }
        "column" => {
            (s.display, s.flex_direction) = (Display::Flex, FlexDirection::Column);
            vec![plain(), low()]
        }
        "grid" => {
            s = columns(Display::Grid, &[100., 100.]);
            vec![plain(), sized(None, 60.)]
        }
        "abs" => {
            s.size[1] = px(100.);
            let out = |s: &mut BoxStyle| {
                s.position = Position::Absolute;
                (s.inset[0], s.inset[3]) = (px(5.), px(7.));
            };
            vec![button(&out, two())]
        }
        "float" => vec![button(&|s| s.float = FloatSide::Left, two()), low()],
        "beside" => vec![float(100.), plain(), low()],
        "below" => vec![float(250.), plain(), low()],
        "empty" => vec![button(&|_| (), vec![]), low()],
        "last baseline" | "last baseline in a grid" => {
            if shape == "last baseline" {
                s.display = Display::Flex;
            } else {
                s = columns(Display::Grid, &[100., 100.]);
            }
            s.align_items = AlignItems::LastBaseline;
            vec![sized(Some(9.), 33.), button(&|_| (), vec![])]
        }
        "ratio" | "wide ratio" | "floating ratio" => {
            let tall = shape == "floating ratio";
            let ratio = |s: &mut BoxStyle| {
                s.padding = [px(0.); 4];
                s.size[1] = px(if tall { 40. } else { 20. });
                let wide = if shape == "wide ratio" { 4. } else { 1. };
                s.aspect_ratio = Some(AspectRatio::new(wide, 2.));
                if display == Display::Grid {
                    s.grid.columns = [GridTrackSize::Length(px(24.))].into_iter().collect();
                }
                if tall {
                    s.float = FloatSide::Left;
                }
            };
            let inside = tall.then(|| sized(Some(30.), 15.));
            vec![button(&ratio, inside.into_iter().collect()), low()]
        }
        "stretch" | "stretch from the parent" => {
            let stretch = GridAlignment::Standard(AlignSelf::Stretch);
            let mut own = GridAlignment::default();
            if shape == "stretch" {
                own = stretch;
            } else {
                s.grid_container.justify_items = stretch;
            }
            let fills = |s: &mut BoxStyle| s.grid_item.justify_self = own;
            let wide = |s: &mut BoxStyle| {
                fills(s);
                s.max_size[0] = px(100.);
                s.margin[3] = px(5.);
            };
            vec![button(&fills, two()), button(&wide, two()), low()]
        }
        "whole" => {
            s.size[1] = px(80.);
            let mut whole = style(Display::Block);
            whole.size[1] = LengthValue::Percent(1.);
            vec![node(whole, vec![plain()])]
        }
        "border" => {
            let small = |s: &mut BoxStyle| {
                (s.box_sizing, s.size[1]) = (BoxSizing::BorderBox, px(12.));
            };
            vec![button(&small, two()), low()]
        }
        _ => unreachable!(),
    };
    node(s, children)
}

/// The boxes as the pages of [`PAGES`] name them.
fn placed(tree: &CanonicalTree) -> String {
    fn walk(tree: &CanonicalTree, id: FragmentId, at: LayoutPoint, out: &mut Vec<String>) {
        let f = &tree.fragments[id.0 as usize];
        let value = |v: LayoutUnit| (f64::from(v.raw()) / 0.064).round() / 1000.;
        let sides = [at.x, at.y, f.size.width, f.size.height];
        out.push(sides.map(|v| value(v).to_string()).join(" "));
        for child in f.children.iter() {
            let at = LayoutPoint {
                x: at.x + child.offset.x,
                y: at.y + child.offset.y,
            };
            walk(tree, child.fragment, at, out);
        }
    }
    let mut out = vec![];
    walk(tree, tree.root, LayoutPoint::default(), &mut out);
    out.join(" | ")
}

#[test]
fn a_button_fits_its_content_only_in_block_flow() {
    let button = |s: &mut BoxStyle| configure_button_content(s).unwrap();
    for (shape, displays) in PAGES {
        for (display, expected) in [Display::Block, Display::Flex, Display::Grid]
            .into_iter()
            .zip(displays)
        {
            for layout in LAYOUTS {
                let tree = layout(&page(shape, display, button));
                assert_eq!(placed(&tree), expected, "{shape} {display:?}");
            }
        }
    }
}

#[test]
fn a_button_that_is_measured_fits_its_text() {
    let mut words = style(Display::Block);
    configure_button_content(&mut words).unwrap();
    let page = node(
        style(Display::Block),
        vec![Node(words, Source::Loaded, vec![])],
    );
    for layout in LAYOUTS {
        assert_eq!(placed(&layout(&page)), "0 0 320 16 | 0 0 200 16");
    }
}

/// It takes no more work than a box whose style says what a button's does by itself.
#[test]
fn a_page_with_a_button_takes_the_work_of_one_without() {
    let button = |s: &mut BoxStyle| configure_button_content(s).unwrap();
    let link = |s: &mut BoxStyle| {
        if s.display == Display::Block {
            s.align_content = AlignContent::Center;
        }
        s.size[0] = LengthValue::Keyword(SizeKeyword::FitContent);
    };
    for display in [Display::Block, Display::Flex, Display::Grid] {
        for shape in [
            "flow", "auto", "high", "narrow", "limits", "whole", "border",
        ] {
            let work = [
                solve_and_charge(&page(shape, display, button), u32::MAX).1,
                solve_and_charge(&page(shape, display, link), u32::MAX).1,
            ];
            assert!(work[0] <= work[1], "{shape} {display:?}: {work:?}");
        }
    }
}

#[rustfmt::skip]
const STRETCHED: [&str; 3] = [
    "0 0 320 86 | 0 0 320 38 | 10 4 60 20 | 10 24 30 10 | 5 38 120 38 | 15 42 60 20 | 15 62 30 10 | 0 76 320 10",
    "0 0 320 66 | 0 0 320 28 | 10 4 60 20 | 70 4 30 10 | 5 28 120 28 | 15 32 60 20 | 75 32 30 10 | 0 56 320 10",
    "0 0 320 86 | 0 0 320 38 | 10 4 60 20 | 10 24 30 10 | 5 38 120 38 | 15 42 60 20 | 15 62 30 10 | 0 76 320 10",
];
#[rustfmt::skip]
const PAGES: [(&str, [&str; 3]); 22] = [
    // Chromium's. Firefox does not align blocks.
    ("stretch", STRETCHED),
    ("stretch from the parent", STRETCHED),
    // The content is the least width that a ratio gives, and an empty grid's columns are content.
    ("ratio", [
        "0 0 320 30 | 0 0 10 20 | 0 20 320 10",
        "0 0 320 30 | 0 0 10 20 | 0 20 320 10",
        "0 0 320 30 | 0 0 24 20 | 0 20 320 10",
    ]),
    ("wide ratio", ["0 0 320 30 | 0 0 40 20 | 0 20 320 10"; 3]),
    ("floating ratio", [
        "0 0 320 40 | 0 0 30 40 | 0 12.5 30 15 | 0 0 320 10",
        "0 0 320 40 | 0 0 30 40 | 0 0 30 15 | 0 0 320 10",
        "0 0 320 40 | 0 0 24 40 | 0 0 30 15 | 0 0 320 10",
    ]),
    ("last baseline", ["0 0 320 33 | 0 0 9 33 | 9 25 20 8"; 3]),
    ("last baseline in a grid", ["0 0 320 33 | 0 0 9 33 | 100 25 100 8"; 3]),
    ("flow", [
        "0 0 320 48 | 0 0 80 38 | 10 4 60 20 | 10 24 30 10 | 0 38 320 10",
        "0 0 320 38 | 0 0 110 28 | 10 4 60 20 | 70 4 30 10 | 0 28 320 10",
        "0 0 320 48 | 0 0 80 38 | 10 4 60 20 | 10 24 30 10 | 0 38 320 10",
    ]),
    ("auto", [
        "0 0 320 51 | 120 0 80 38 | 130 4 60 20 | 130 24 30 10 | 0 41 320 10",
        "0 0 320 41 | 105 0 110 28 | 115 4 60 20 | 175 4 30 10 | 0 31 320 10",
        "0 0 320 51 | 120 0 80 38 | 130 4 60 20 | 130 24 30 10 | 0 41 320 10",
    ]),
    ("high", [
        "0 0 320 68 | 0 0 80 58 | 10 14 60 20 | 10 34 30 10 | 0 58 320 10",
        "0 0 320 68 | 0 0 110 58 | 10 4 60 20 | 70 4 30 10 | 0 58 320 10",
        "0 0 320 68 | 0 0 80 58 | 10 4 60 20 | 10 34 30 10 | 0 58 320 10",
    ]),
    ("narrow", [
        "0 0 100 38 | 0 0 100 28 | 10 4 80 20 | 10 4 40 10 | 50 4 40 10 | 10 14 40 10 | 0 28 100 10",
        "0 0 100 38 | 0 0 100 28 | 10 4 80 20 | 10 4 40 10 | 50 4 40 10 | 10 14 40 10 | 0 28 100 10",
        "0 0 100 38 | 0 0 100 28 | 10 4 80 20 | 10 4 40 10 | 50 4 40 10 | 10 14 40 10 | 0 28 100 10",
    ]),
    ("limits", [
        "0 0 320 76 | 0 0 110 38 | 10 4 60 20 | 10 24 30 10 | 0 38 140 28 | 10 42 120 10 | 10 42 40 10 | 50 42 40 10 | 90 42 40 10 | 10 52 120 10 | 10 52 40 10 | 50 52 40 10 | 90 52 40 10 | 0 66 320 10",
        "0 0 320 66 | 0 0 110 28 | 10 4 60 20 | 70 4 30 10 | 0 28 180 28 | 10 32 80 20 | 10 32 40 10 | 50 32 40 10 | 10 42 40 10 | 90 32 80 20 | 90 32 40 10 | 130 32 40 10 | 90 42 40 10 | 0 56 320 10",
        "0 0 320 76 | 0 0 110 38 | 10 4 60 20 | 10 24 30 10 | 0 38 140 28 | 10 42 120 10 | 10 42 40 10 | 50 42 40 10 | 90 42 40 10 | 10 52 120 10 | 10 52 40 10 | 50 52 40 10 | 90 52 40 10 | 0 66 320 10",
    ]),
    ("row", [
        "0 0 320 60 | 0 11 80 38 | 10 15 60 20 | 10 35 30 10 | 80 0 10 60",
        "0 0 320 60 | 0 16 110 28 | 10 20 60 20 | 70 20 30 10 | 110 0 10 60",
        "0 0 320 60 | 0 11 80 38 | 10 15 60 20 | 10 35 30 10 | 80 0 10 60",
    ]),
    ("column", [
        "0 0 320 48 | 0 0 320 38 | 10 4 60 20 | 10 24 30 10 | 0 38 320 10",
        "0 0 320 38 | 0 0 320 28 | 10 4 60 20 | 70 4 30 10 | 0 28 320 10",
        "0 0 320 48 | 0 0 320 38 | 10 4 60 20 | 10 24 30 10 | 0 38 320 10",
    ]),
    ("grid", [
        "0 0 320 60 | 0 0 100 60 | 10 15 60 20 | 10 35 30 10 | 100 0 100 60",
        "0 0 320 60 | 0 0 100 60 | 10 4 53.328 20 | 63.328 4 26.672 10 | 100 0 100 60",
        "0 0 320 60 | 0 0 100 60 | 10 4 60 20 | 10 35 30 10 | 100 0 100 60",
    ]),
    ("abs", [
        "0 0 320 100 | 7 5 80 38 | 17 9 60 20 | 17 29 30 10",
        "0 0 320 100 | 7 5 110 28 | 17 9 60 20 | 77 9 30 10",
        "0 0 320 100 | 7 5 80 38 | 17 9 60 20 | 17 29 30 10",
    ]),
    ("float", [
        "0 0 320 38 | 0 0 80 38 | 10 4 60 20 | 10 24 30 10 | 0 0 320 10",
        "0 0 320 28 | 0 0 110 28 | 10 4 60 20 | 70 4 30 10 | 0 0 320 10",
        "0 0 320 38 | 0 0 80 38 | 10 4 60 20 | 10 24 30 10 | 0 0 320 10",
    ]),
    ("beside", [
        "0 0 320 48 | 0 0 100 30 | 100 0 80 38 | 110 4 60 20 | 110 24 30 10 | 0 38 320 10",
        "0 0 320 38 | 0 0 100 30 | 100 0 110 28 | 110 4 60 20 | 170 4 30 10 | 0 28 320 10",
        "0 0 320 48 | 0 0 100 30 | 100 0 80 38 | 110 4 60 20 | 110 24 30 10 | 0 38 320 10",
    ]),
    ("below", [
        "0 0 320 78 | 0 0 250 30 | 0 30 80 38 | 10 34 60 20 | 10 54 30 10 | 0 68 320 10",
        "0 0 320 68 | 0 0 250 30 | 0 30 110 28 | 10 34 60 20 | 70 34 30 10 | 0 58 320 10",
        "0 0 320 78 | 0 0 250 30 | 0 30 80 38 | 10 34 60 20 | 10 54 30 10 | 0 68 320 10",
    ]),
    ("empty", [
        "0 0 320 18 | 0 0 20 8 | 0 8 320 10",
        "0 0 320 18 | 0 0 20 8 | 0 8 320 10",
        "0 0 320 18 | 0 0 20 8 | 0 8 320 10",
    ]),
    ("whole", [
        "0 0 320 80 | 0 0 320 80 | 0 0 80 38 | 10 4 60 20 | 10 24 30 10",
        "0 0 320 80 | 0 0 320 80 | 0 0 110 28 | 10 4 60 20 | 70 4 30 10",
        "0 0 320 80 | 0 0 320 80 | 0 0 80 38 | 10 4 60 20 | 10 24 30 10",
    ]),
    ("border", [
        "0 0 320 22 | 0 0 80 12 | 10 4 60 20 | 10 24 30 10 | 0 12 320 10",
        "0 0 320 22 | 0 0 110 12 | 10 4 60 20 | 70 4 30 10 | 0 12 320 10",
        "0 0 320 22 | 0 0 80 12 | 10 4 60 20 | 10 24 30 10 | 0 12 320 10",
    ]),
];

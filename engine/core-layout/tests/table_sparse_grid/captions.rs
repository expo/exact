//! The caption of a table whose height a flex container or a grid gives (LLP 1186.000 S12.3).
use super::{boxes, mounted, px, rects, rule, site};
use exact_core::{
    layout_seam::LayoutKind::{
        self, Container, Table, TableBody, TableCaption, TableCell, TableRow,
    },
    style_ir::{Align, Display, FlexDirection, StylePropId as P, StyleRule, StyleValue},
};

type Part<'a> = (Option<usize>, LayoutKind, &'a [StyleRule], u32);

/// A `display` container `height` px high around a table with `limits` and a caption 24 px high.
fn page<'a>(
    around: &'a [StyleRule],
    table: &'a [StyleRule],
    sizes: &'a [[StyleRule; 2]; 2],
) -> [Part<'a>; 8] {
    [
        (None, Container, around, 1),
        (Some(0), Table, table, 1),
        (Some(1), TableCaption, &[], 1),
        (Some(2), Container, &sizes[0], 1),
        (Some(1), TableBody, &[], 1),
        (Some(4), TableRow, &[], 1),
        (Some(5), TableCell, &[], 1),
        (Some(6), Container, &sizes[1], 1),
    ]
}

fn around(display: Display, height: i32) -> Vec<StyleRule> {
    vec![
        rule(P::DISPLAY, StyleValue::Display(display)),
        px(P::HEIGHT, height),
    ]
}

/// `min-height` and `max-height` hold for the table without its caption (CSS 2 §17.4), which
/// comes on top as far as the container's height goes. The heights are those of Chromium and
/// Firefox.
#[test]
fn a_caption_comes_on_top_of_the_height_limits_of_a_stretched_table() {
    let sizes = [24, 10].map(|height| [px(P::WIDTH, 20), px(P::HEIGHT, height)]);
    let (min, max) = (|v| px(P::MIN_HEIGHT, v), |v| px(P::MAX_HEIGHT, v));
    let cases = [
        (100, vec![], 100),
        (100, vec![max(40)], 64),
        (45, vec![max(40)], 45),
        (100, vec![min(30), max(5)], 54),
        (45, vec![min(30)], 54),
    ];
    for display in [Display::Flex, Display::Grid] {
        for (height, limits, expected) in &cases {
            let around = around(display, *height);
            let page = page(&around, limits, &sizes);
            let found = boxes(&page);
            let row = expected - 24 - 4;
            assert_eq!(
                [found[1].height, found[5].height],
                [expected * 64, row * 64],
                "{display:?} {height} {limits:?}"
            );
            // The limits come and go in a page that is laid out.
            let (mut session, slots) = mounted(&self::page(&around, &[], &sizes));
            for limits in [&limits[..], &[], &limits[..]] {
                session
                    .turn(|t| t.set_layout_style(slots[1], site(limits)))
                    .unwrap();
                let fresh = boxes(&self::page(&around, limits, &sizes));
                assert_eq!(
                    rects(&session, &slots),
                    fresh,
                    "{display:?} {height} {limits:?}"
                );
            }
            // The caption grows.
            session
                .turn(|t| t.set_layout_style(slots[3], site(&sizes[1])))
                .unwrap();
            let lower = [sizes[1].clone(), sizes[1].clone()];
            let fresh = boxes(&self::page(&around, limits, &lower));
            assert_eq!(
                rects(&session, &slots),
                fresh,
                "{display:?} {height} {limits:?}"
            );
        }
    }
}

/// In a column the limits hold for the table with its caption, as in Chromium.
#[test]
fn a_column_holds_a_table_with_its_caption_to_its_maximum_height() {
    let sizes = [24, 10].map(|height| [px(P::WIDTH, 20), px(P::HEIGHT, height)]);
    let mut around = around(Display::Flex, 100);
    around.push(rule(
        P::FLEX_DIRECTION,
        StyleValue::FlexDirection(FlexDirection::Column),
    ));
    let table = [
        rule(P::FLEX_GROW, StyleValue::Factor(1_f32.to_bits())),
        px(P::MAX_HEIGHT, 40),
    ];
    assert_eq!(boxes(&page(&around, &table, &sizes))[1].height, 40 * 64);
}

/// A sizing keyword as the maximum counts the height that the table has for itself, in both
/// browsers.
#[test]
fn a_maximum_that_is_a_keyword_does_not_cut_the_own_height_of_a_table() {
    let sizes = [24, 10].map(|height| [px(P::WIDTH, 20), px(P::HEIGHT, height)]);
    for display in [Display::Flex, Display::Grid] {
        for keyword in 0..3 {
            let table = [
                px(P::HEIGHT, 20),
                rule(P::MAX_HEIGHT, StyleValue::Keyword(keyword)),
            ];
            let found = boxes(&page(&around(display, 60), &table, &sizes));
            assert_eq!(found[1].height, 44 * 64, "{display:?} {keyword}");
        }
    }
}

/// Beside a minimum height such a keyword leaves a table the height of its rows, as in Chromium.
#[test]
fn a_maximum_that_is_a_keyword_cuts_the_height_of_a_table_with_a_minimum() {
    let sizes = [24, 10].map(|height| [px(P::WIDTH, 20), px(P::HEIGHT, height)]);
    let keyword = rule(P::MAX_HEIGHT, StyleValue::Keyword(1));
    let height = px(P::HEIGHT, 40);
    let absolute = [
        rule(P::POSITION, StyleValue::Keyword(2)),
        rule(P::ALIGN_SELF, StyleValue::Keyword(7)),
        px(P::TOP, 0),
        px(P::BOTTOM, 0),
    ];
    let cases = [
        (Display::Block, vec![height.clone()]),
        (Display::Flex, vec![height.clone()]),
        (Display::Flex, vec![]),
        (Display::Grid, vec![height]),
        (Display::Grid, vec![]),
        (Display::Block, absolute.to_vec()),
    ];
    for (display, own) in &cases {
        let mut around = around(*display, 100);
        around.push(rule(P::POSITION, StyleValue::Keyword(1)));
        let table = |min| [&own[..], &[keyword.clone(), px(P::MIN_HEIGHT, min)]].concat();
        let (mut session, slots) = mounted(&page(&around, own, &sizes));
        for (min, rows) in [(5, 16), (30, 30)] {
            let fresh = boxes(&page(&around, &table(min), &sizes));
            assert_eq!(
                fresh[1].height,
                (24 + rows) * 64,
                "{display:?} {own:?} {min}"
            );
            session
                .turn(|t| t.set_layout_style(slots[1], site(&table(min))))
                .unwrap();
            assert_eq!(rects(&session, &slots), fresh, "{display:?} {own:?} {min}");
        }
    }
    // A keyword as the minimum is no height to cut to, in both browsers.
    let table = [keyword, rule(P::MIN_HEIGHT, StyleValue::Keyword(1))];
    let found = boxes(&page(&around(Display::Flex, 100), &table, &sizes));
    assert_eq!(found[1].height, 100 * 64);
}

/// The ratio of a table that its container makes higher than its maximum gives the width for the
/// maximum, as in both browsers.
#[test]
fn a_ratio_gives_a_table_the_width_for_its_maximum_height() {
    let ratio = StyleValue::Ratio([2.0_f32.to_bits(), 1.0_f32.to_bits()]);
    let align = |align| rule(P::ALIGN, StyleValue::Align(align));
    let column = rule(
        P::FLEX_DIRECTION,
        StyleValue::FlexDirection(FlexDirection::Column),
    );
    for (container, content, height) in [
        (
            [around(Display::Grid, 100), vec![align(Align::Stretch)]].concat(),
            10,
            40,
        ),
        // The rows make the table 100 px higher than its maximum.
        (
            [
                around(Display::Flex, 50),
                vec![column, align(Align::Center)],
            ]
            .concat(),
            134,
            140,
        ),
    ] {
        let own = (height == 140).then(|| px(P::HEIGHT, 30));
        let limits = [px(P::MAX_HEIGHT, 40), rule(P::ASPECT_RATIO, ratio.clone())];
        let table: Vec<_> = own.into_iter().chain(limits).collect();
        let cell = [px(P::WIDTH, 20), px(P::HEIGHT, content)];
        let parts = [
            (None, Container, &container[..], 1),
            (Some(0), Table, &table, 1),
            (Some(1), TableBody, &[], 1),
            (Some(2), TableRow, &[], 1),
            (Some(3), TableCell, &[], 1),
            (Some(4), Container, &cell, 1),
        ];
        let found = boxes(&parts)[1];
        assert_eq!([found.width, found.height], [80 * 64, height * 64]);
    }
}

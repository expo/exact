//! The width that a table fits itself to.
use super::{boxes, px, rule};
use exact_core::{
    layout_seam::LayoutKind::{Container, Table, TableBody, TableCell, TableRow},
    style_ir::{Display, StylePropId as P, StyleRule, StyleValue},
};

/// The width of a table in a box in `root`, with one cell around a box of 12x5 px.
fn width(root: &[StyleRule], around: &[StyleRule], table: &[StyleRule], cell: &[StyleRule]) -> i32 {
    let content = [px(P::WIDTH, 12), px(P::HEIGHT, 5)];
    let parts = [
        (None, Container, root, 1),
        (Some(0), Container, around, 1),
        (Some(1), Table, table, 1),
        (Some(2), TableBody, &[], 1),
        (Some(3), TableRow, &[], 1),
        (Some(4), TableCell, cell, 1),
        (Some(5), Container, &content, 1),
    ];
    boxes(&parts)[2].width
}

/// The ratio of a table turns its minimum height into a least width, and not the spacing that it
/// needs. The numbers are those of both browsers compared.
#[test]
fn the_spacing_of_a_table_asks_for_no_width_through_its_ratio() {
    let ratio = StyleValue::Ratio([6.0_f32.to_bits(), 1.0_f32.to_bits()]);
    let ratio = rule(P::ASPECT_RATIO, ratio);
    let flex = rule(P::DISPLAY, StyleValue::Display(Display::Flex));
    for around in [&[][..], &[flex]] {
        for (rules, expected) in [
            (vec![], 18),
            // The padding counts as in Chromium. Firefox makes this 24 px wide.
            (vec![px(P::PADDING, 3)], 36),
            (vec![px(P::MIN_HEIGHT, 8)], 48),
        ] {
            let table = [&rules[..], &[ratio.clone()]].concat();
            assert_eq!(width(&[], around, &table, &[]), expected * 64, "{rules:?}");
        }
    }
}

/// An absolute table in a flex container leaves out the percentages of its columns also where a
/// sizing keyword is its width or minimum, as in Chromium. Firefox does where they do not fit.
#[test]
fn an_absolute_table_in_a_flex_container_leaves_out_its_column_percentages() {
    let root = [rule(P::DISPLAY, StyleValue::Display(Display::Flex))];
    let share = [rule(P::WIDTH, StyleValue::Percent(3000))];
    let around = [rule(P::POSITION, StyleValue::Keyword(1)), px(P::WIDTH, 200)];
    for (property, keyword) in [(P::MIN_WIDTH, 1), (P::WIDTH, 2), (P::MAX_WIDTH, 1)] {
        let table = [
            rule(P::POSITION, StyleValue::Keyword(2)),
            rule(property, StyleValue::Keyword(keyword)),
        ];
        assert_eq!(
            width(&root, &around, &table, &share),
            18 * 64,
            "{property:?}"
        );
    }
}

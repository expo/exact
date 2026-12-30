//! Positioned rows, row groups and cells, and the absolute boxes in them. The numbers are those
//! of both browsers compared, except where a test says otherwise.
use super::{boxes, mounted, px, rects, rule};
use exact_core::{
    layout_seam::{Constraints, LayoutKind, Rect},
    style_ir::*,
    CoreSession, SlotId,
};
use LayoutKind::{Container, Table, TableBody, TableCaption, TableCell, TableRow};
use StylePropId as P;

type Part<'a> = (Option<usize>, LayoutKind, &'a [StyleRule], u32);

const BODY: usize = 1;
const ROW: usize = 5;
const CELL: usize = 6;
const LAST: usize = 8;
const ABSOLUTE: usize = 10;

fn position(keyword: u16) -> StyleRule {
    rule(P::POSITION, StyleValue::Keyword(keyword))
}

fn percent(property: P, percent: i32) -> StyleRule {
    rule(property, StyleValue::Percent(percent * 100))
}

/// A corner of its containing block: the top left one or the bottom right one.
fn corner(far: bool) -> Vec<StyleRule> {
    let sides = [[P::TOP, P::LEFT], [P::BOTTOM, P::RIGHT]][usize::from(far)];
    let size = [px(P::WIDTH, 4), px(P::HEIGHT, 4)];
    let insets = sides.map(|side| px(side, 0));
    [&[position(2)], &size[..], &insets].concat()
}

/// A table of two rows of 56x12 px and two columns, with an absolute box in its last cell. The
/// second row is 14 px below the first, and the last cell starts 24 px into it.
fn page<'a>(rules: &'a [Vec<StyleRule>; 11]) -> [Part<'a>; 11] {
    let part = |at: usize, parent, kind| (parent, kind, &rules[at][..], 1);
    [
        part(0, None, Table),
        part(BODY, Some(0), TableBody),
        part(2, Some(BODY), TableRow),
        part(3, Some(2), TableCell),
        part(4, Some(3), Container),
        part(ROW, Some(BODY), TableRow),
        part(CELL, Some(ROW), TableCell),
        part(7, Some(CELL), Container),
        part(LAST, Some(ROW), TableCell),
        part(9, Some(LAST), Container),
        part(ABSOLUTE, Some(LAST), Container),
    ]
}

fn plain() -> [Vec<StyleRule>; 11] {
    let content = |width| vec![px(P::WIDTH, width), px(P::HEIGHT, 10)];
    let mut rules: [Vec<StyleRule>; 11] = Default::default();
    (rules[4], rules[7], rules[9]) = (content(20), content(20), content(30));
    rules[ABSOLUTE] = corner(false);
    rules
}

fn at(found: Rect) -> [f32; 2] {
    [found.x, found.y].map(|value| (value as f32 / 6.4).round() / 10.)
}

/// CSS Position 3 §2.1.
#[test]
fn a_row_or_its_group_contains_the_absolute_boxes_of_its_cells() {
    for (positioned, near, far) in [
        (&[ROW][..], [-24., 0.], [28., 8.]),
        (&[BODY], [-24., -14.], [28., 8.]),
        (&[0, BODY], [-24., -14.], [28., 8.]),
        (&[0, BODY, ROW], [-24., 0.], [28., 8.]),
        (&[0, ROW, LAST], [0., 0.], [28., 8.]),
        (&[0], [-26., -16.], [30., 10.]),
    ] {
        for (is_far, expected) in [(false, near), (true, far)] {
            let mut rules = plain();
            for &part in positioned {
                rules[part].push(position(1));
            }
            // `order` applies to flex and grid items only.
            rules[2].push(rule(P::ORDER, StyleValue::Integer(2)));
            rules[ABSOLUTE] = corner(is_far);
            let found = boxes(&page(&rules))[ABSOLUTE];
            assert_eq!(at(found), expected, "{positioned:?}, far: {is_far}");
        }
    }
}

/// An absolute cell, row or row group is a block (CSS 2 §9.7) in an anonymous cell where it would
/// be. It counts from the row or group around it and takes its cells out of the table.
#[test]
fn an_absolute_part_leaves_its_table_and_counts_from_the_parts_around_it() {
    // The part, the one around it that is positioned, its place, and the table's size.
    let cases = [
        // The cell beside its anonymous cell keeps its baseline to itself.
        (CELL, None, [0., 0.], [60., 30.]),
        (LAST, None, [24., 0.], [28., 30.]),
        (LAST, Some(ROW), [0., 0.], [28., 30.]),
        (LAST, Some(BODY), [0., -14.], [28., 30.]),
        (ROW, None, [0., 14.], [26., 18.]),
        (ROW, Some(BODY), [0., 0.], [26., 18.]),
        (BODY, None, [2., 2.], [4., 4.]),
        (BODY, Some(0), [0., 0.], [4., 4.]),
    ];
    let build = |part: usize, around: Option<usize>, keyword| {
        let mut rules = plain();
        rules[part].push(position(keyword));
        if let Some(around) = around {
            rules[part].extend([px(P::TOP, 0), px(P::LEFT, 0)]);
            rules[around].push(position(1));
        }
        rules
    };
    for (part, around, place, size) in cases {
        let absolute = build(part, around, 2);
        let found = boxes(&page(&absolute));
        assert_eq!(at(found[part]), place, "{part} in {around:?}");
        let table = [found[0].width, found[0].height].map(|v| v as f32 / 64.);
        assert_eq!(table, size, "{part} in {around:?}");
        // The part leaves the table and comes back, and is fixed in between.
        let (mut session, slots) = mounted(&page(&build(part, around, 0)));
        for keyword in [2, 4, 2, 0, 4, 1] {
            let rules = build(part, around, keyword);
            session
                .turn(|t| t.set_layout_style(slots[part], super::site(&rules[part])))
                .unwrap();
            let fresh = boxes(&page(&rules));
            assert_eq!(rects(&session, &slots), fresh, "{part}, position {keyword}");
        }
    }
}

/// Absolute rows next to each other share an anonymous row, also around a hidden one.
#[test]
fn a_hidden_row_does_not_part_absolute_rows() {
    let absolute = [position(2)];
    let hidden = [rule(P::DISPLAY, StyleValue::Display(Display::None))];
    let row = |rules| (Some(0), TableRow, rules, 1);
    let parts = [
        (None, Table, &[][..], 1),
        row(&absolute[..]),
        row(&hidden),
        row(&absolute),
    ];
    let table = boxes(&parts)[0];
    assert_eq!([table.width, table.height], [4 * 64, 4 * 64]);
}

/// CSS Position 3 §3.3. A row and a cell take percentages of the row's width, and of the height
/// that the box around them sets for itself. Rows are as wide as their group.
#[test]
fn a_row_or_its_group_moves_its_cells_and_a_percentage_reads_the_box_around_it() {
    let move_by = |rules: &mut Vec<StyleRule>| {
        rules.extend([position(1), percent(P::TOP, 10), percent(P::LEFT, 10)]);
    };
    // The table is 60 px wide with its spacing.
    for (moved, sized, expected) in [
        (BODY, None, [8., 2.]),
        (BODY, Some((0, 150)), [8., 17.]),
        (ROW, None, [5.6, 14.]),
        (ROW, Some((BODY, 90)), [5.6, 55.]),
        (ROW, Some((0, 150)), [5.6, 74.]),
        (CELL, None, [5.6, 0.]),
        (CELL, Some((0, 150)), [5.6, 0.]),
        (CELL, Some((LAST, 70)), [5.6, 0.]),
        // Firefox has no height for the cell's percentage.
        (CELL, Some((ROW, 60)), [5.6, 6.]),
    ] {
        let mut rules = plain();
        move_by(&mut rules[moved]);
        if let Some((part, height)) = sized {
            rules[part].push(px(P::HEIGHT, height));
        }
        let found = boxes(&page(&rules));
        assert_eq!(at(found[moved]), expected, "{moved} in {sized:?}");
        // Where the browsers place it in the row, though our tree holds it next to the row.
        assert_eq!(at(found[LAST]), [24., 0.], "{moved} in {sized:?}");
    }
}

/// The box around a table and its caption has a height only where its container gives it one
/// (CSS 2 §17.4). Chromium takes the table's own height for the caption too.
#[test]
fn a_percentage_of_the_table_wrapper_or_of_the_height_by_a_ratio() {
    let flex = rule(P::DISPLAY, StyleValue::Display(Display::Flex));
    let stretched = [flex, px(P::HEIGHT, 200)];
    let ratio = StyleValue::Ratio([1.0_f32.to_bits(), 2.0_f32.to_bits()]);
    let ratio = [px(P::WIDTH, 100), rule(P::ASPECT_RATIO, ratio)];
    let own = [px(P::HEIGHT, 200)];
    let down = [position(1), percent(P::TOP, 10)];
    let line = [px(P::HEIGHT, 10)];
    for (around, table, caption, group) in [
        (&[][..], &[][..], 0., 12.),
        (&[], &own, 0., 32.),
        (&[], &ratio, 0., 32.),
        (&stretched, &[], 20., 32.),
    ] {
        let parts = [
            (None, Container, around, 1),
            (Some(0), Table, table, 1),
            (Some(1), TableCaption, &down, 1),
            (Some(2), Container, &line, 1),
            (Some(1), TableBody, &down, 1),
            (Some(4), TableRow, &[], 1),
            (Some(5), TableCell, &[], 1),
            (Some(6), Container, &line, 1),
        ];
        let found = boxes(&parts);
        assert_eq!([at(found[2])[1], at(found[4])[1]], [caption, group]);
    }
}

/// `grid-row` and `grid-column` place an absolute box only in a grid container
/// (CSS Position 3 §2.1.1).
#[test]
fn a_table_ignores_the_grid_lines_of_an_absolute_box() {
    let mut rules = plain();
    rules[0].push(position(1));
    for line in [P::GRID_ROW, P::GRID_COLUMN] {
        rules[ABSOLUTE].push(rule(
            line,
            StyleValue::GridPlacement([1 << 30 | 2, 1 << 30 | 3]),
        ));
    }
    assert_eq!(at(boxes(&page(&rules))[ABSOLUTE]), [-26., -16.]);
}

/// A table without rows is as high as its captions and its own height together
/// (CSS Tables 3 §3.2). Firefox gives such a table no height unless it has a width.
#[test]
fn a_caption_alone_leaves_the_height_of_its_table_below_it() {
    let line = [px(P::HEIGHT, 10)];
    for property in [P::HEIGHT, P::MIN_HEIGHT] {
        for (content, captions, expected) in [
            (&[][..], 1, [60, 0]),
            (&line, 1, [70, 10]),
            (&line, 2, [80, 10]),
        ] {
            let table = [px(property, 60), px(P::WIDTH, 50)];
            let mut parts: Vec<Part> = vec![(None, Table, &table, 1)];
            for _ in 0..captions {
                parts.push((Some(0), TableCaption, &[], 1));
                parts.push((Some(parts.len() - 1), Container, content, 1));
            }
            let found = boxes(&parts);
            let heights = [found[0].height, found[1].height].map(|height| height / 64);
            assert_eq!(heights, expected, "{property:?}, {captions} captions");
        }
    }
}

fn set(session: &mut CoreSession, slot: SlotId, property: P, value: Option<StyleValue>) {
    let value = value.map(StyleOperand::Value);
    session
        .turn(|t| t.set_style_value(slot, property, value))
        .unwrap();
}

/// Each edit is the first one after a layout, and one of a sequence.
#[test]
fn an_edit_of_a_positioned_row_lays_out_as_a_fresh_page() {
    let hidden = || rule(P::DISPLAY, StyleValue::Display(Display::None));
    let edits: Vec<(usize, StyleRule, Option<StyleRule>)> = vec![
        (ROW, position(1), None),
        (ROW, position(1), Some(px(P::TOP, 5))),
        (ROW, position(1), Some(percent(P::LEFT, 10))),
        (BODY, position(1), None),
        (BODY, position(1), Some(px(P::LEFT, 7))),
        (ROW, position(3), None),
        (0, position(1), None),
        (2, hidden(), None),
        (ROW, hidden(), None),
        (LAST, hidden(), None),
        (ABSOLUTE, position(0), None),
    ];
    let fresh = |rules: &[Vec<StyleRule>; 11]| boxes(&page(rules));
    for far in [false, true] {
        for positioned in [None, Some(ROW), Some(BODY)] {
            let mut start = plain();
            start[ABSOLUTE] = corner(far);
            if let Some(part) = positioned {
                start[part].push(position(1));
            }
            let mut sequence = mounted(&page(&start));
            for (part, first, second) in &edits {
                let mut single = mounted(&page(&start));
                for (session, slots) in [&mut single, &mut sequence] {
                    let old = |property| {
                        let rule = start[*part].iter().find(|rule| rule.property == property);
                        rule.map(|rule| rule.operand)
                    };
                    let mut now = start.clone();
                    let steps = [Some(first), second.as_ref()];
                    for rule in steps.into_iter().flatten() {
                        now[*part].retain(|old| old.property != rule.property);
                        now[*part].push(rule.clone());
                        let StyleOperand::Value(value) = rule.operand else {
                            unreachable!()
                        };
                        set(session, slots[*part], rule.property, Some(value));
                        let name = format!("{part} {:?} from {positioned:?}", rule.property);
                        assert_eq!(rects(session, slots), fresh(&now), "{name}");
                    }
                    for rule in steps.into_iter().flatten() {
                        let value = old(rule.property).map(|operand| match operand {
                            StyleOperand::Value(value) => value,
                            _ => unreachable!(),
                        });
                        set(session, slots[*part], rule.property, value);
                    }
                    let name = format!("{part} back to {positioned:?}");
                    assert_eq!(rects(session, slots), fresh(&start), "{name}");
                }
            }
        }
    }
}

/// An absolute box, or the cell around it, that comes into a row of a page that is laid out.
/// Its row or row group does not place an absolute cell or row, so the table is not the box that
/// asks for it.
#[test]
fn an_edit_in_an_absolute_part_of_a_table_shows() {
    let (relative, absolute) = ([position(1)], [position(2)]);
    let hidden = [rule(P::DISPLAY, StyleValue::Display(Display::None))];
    for part in [2, 3] {
        let page = |outer, inner| {
            let around = |at| match at {
                at if at + 1 == part => &relative[..],
                at if at == part => outer,
                _ => &[],
            };
            [
                (None, Table, &[][..], 1),
                (Some(0), TableBody, around(1), 1),
                (Some(1), TableRow, around(2), 1),
                (Some(2), TableCell, around(3), 1),
                (Some(3), Table, &[], 1),
                (Some(4), TableBody, &[], 1),
                (Some(5), TableRow, &[], 1),
                (Some(6), TableCell, inner, 1),
            ]
        };
        let (mut session, slots) = mounted(&page(&[], &[]));
        for (at, rule) in [(part, &absolute[0]), (7, &hidden[0])] {
            session
                .turn(|t| t.set_style_value(slots[at], rule.property, Some(rule.operand)))
                .unwrap();
        }
        assert_eq!(rects(&session, &slots), boxes(&page(&absolute, &hidden)));
    }
}

/// A row group with `will-change: transform` contains the fixed box in an absolute one, also
/// where a positioned row contains the absolute one.
#[test]
fn a_row_group_contains_a_fixed_box_in_an_absolute_one() {
    let transform = [rule(P::FIXED_CONTAINER, StyleValue::Keyword(1))];
    let (relative, absolute) = ([position(1)], corner(false));
    let fixed = [position(4), px(P::TOP, 1), px(P::LEFT, 1)];
    let tall = [px(P::HEIGHT, 30)];
    for row in [&[][..], &relative] {
        let parts = [
            (None, Table, &[][..], 1),
            (Some(0), TableRow, &tall, 1),
            (Some(0), TableBody, &transform, 1),
            (Some(2), TableRow, row, 1),
            (Some(3), TableCell, &[], 1),
            (Some(4), Container, &absolute, 1),
            (Some(5), Container, &fixed, 1),
        ];
        assert_eq!(at(boxes(&parts)[6]), [1., 1.]);
    }
}

#[test]
fn a_box_added_to_a_positioned_row_lays_out_as_in_a_fresh_page() {
    for positioned in [ROW, BODY] {
        for from in [ABSOLUTE, LAST] {
            let mut rules = plain();
            rules[positioned].push(position(1));
            let parts = page(&rules);
            let (mut session, mut slots) = mounted(&parts[..from]);
            for &(parent, kind, rules, _) in &parts[from..] {
                let parent = parent.map(|parent| slots[parent]);
                let none = Constraints::default();
                let style = super::site(rules);
                let slot = session.turn(|t| t.layout_node("", parent, kind, none, style));
                slots.push(slot.unwrap());
            }
            let name = format!("{from} in {positioned}");
            assert_eq!(rects(&session, &slots), boxes(&parts), "{name}");
            session.turn(|t| t.remove(slots[from])).unwrap();
            let found = rects(&session, &slots[..from]);
            assert_eq!(found, boxes(&parts[..from]), "{name}, away again");
        }
    }
}

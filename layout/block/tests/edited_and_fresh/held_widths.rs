//! Boxes at their greatest width in px. Resizes around them move them and do not change them.
use super::*;

const AROUND: usize = 1;
const HELD: usize = 2;
const TEXT: usize = 3;
const BESIDE: usize = 6;

/// `held` with a text, a box that takes half of its width and one at its far edge, and a text
/// after it.
fn page(around: &BoxStyle, held: &BoxStyle) -> Node {
    let mut half = sized(LengthValue::Percent(0.5), px(5.));
    half.margin[3] = LengthValue::Percent(0.1);
    let mut far = sized(px(20.), px(5.));
    far.position = Position::Absolute;
    far.inset[1] = px(0.);
    let content = vec![
        text(style(Display::Block), 7),
        node(half, vec![]),
        node(far, vec![]),
    ];
    let mut last = style(Display::Block);
    last.flex_shrink = 0.;
    let around = node(
        around.clone(),
        vec![node(held.clone(), content), text(last, 2)],
    );
    node(sized(px(300.), LengthValue::Auto), vec![around])
}

fn at_most(width: f32) -> BoxStyle {
    let mut held = style(Display::Block);
    held.max_size[0] = px(width);
    held.position = Position::Relative;
    held
}

fn arounds() -> Vec<BoxStyle> {
    let start = |s| BoxStyle {
        align_items: AlignItems::Start,
        ..s
    };
    let mut centering = grid(Display::Grid, 1);
    centering.grid_container.justify_items = GridAlignment::Standard(AlignSelf::Center);
    vec![
        style(Display::Block),
        column(),
        start(column()),
        flex(FlexDirection::Row),
        grid(Display::Grid, 1),
        centering,
    ]
}

/// Each differs from the first in one property that could make a wider page count.
fn helds() -> Vec<BoxStyle> {
    let with = |edit: fn(&mut BoxStyle)| {
        let mut held = at_most(200.);
        edit(&mut held);
        held
    };
    vec![
        with(|_| ()),
        with(|s| s.size[0] = LengthValue::Percent(1.)),
        with(|s| s.size[0] = LengthValue::Percent(0.8)),
        with(|s| s.size[0] = LengthValue::Keyword(SizeKeyword::FitContent)),
        with(|s| [s.margin[1], s.margin[3]] = [LengthValue::Auto; 2]),
        with(|s| s.margin[3] = LengthValue::Percent(0.1)),
        with(|s| s.margin[3] = px(-30.)),
        with(|s| s.padding[3] = LengthValue::Percent(0.1)),
        with(|s| s.padding[1] = px(24.)),
        with(|s| (s.padding[1], s.box_sizing) = (px(24.), BoxSizing::BorderBox)),
        with(|s| {
            s.padding[1] = px(24.);
            s.size[0] = LengthValue::Percent(1.);
        }),
        with(|s| s.max_size[0] = LengthValue::Percent(0.7)),
        with(|s| s.min_size[0] = px(230.)),
        with(|s| s.min_size[0] = LengthValue::Percent(0.8)),
        with(|s| s.min_size[0] = LengthValue::Keyword(SizeKeyword::FitContent)),
        with(|s| s.min_size[0] = LengthValue::Keyword(SizeKeyword::Stretch)),
        with(|s| (s.size[1], s.aspect_ratio) = (px(40.), Some(AspectRatio::new(6., 1.)))),
        with(|s| (s.overflow, s.size[1]) = ([Overflow::Auto; 2], px(30.))),
        with(|s| s.position = Position::Static),
        with(|s| s.flex_grow = 1.),
        with(|s| s.display = Display::Flex),
        with(|s| s.display = Display::Grid),
    ]
}

/// A maximum in percent holds no width, so that it shows what one in px of the same length must
/// give.
#[test]
fn a_greatest_width_in_px_gives_the_boxes_of_the_same_in_percent() {
    let space = ConstraintSpace::default();
    for around in &arounds() {
        for (i, held) in helds().iter().enumerate() {
            if held.max_size[0] != px(200.) {
                continue;
            }
            for offer in [800., 400., 320., 250.] {
                for how in [Lay::Fresh, Lay::FreshInSteps] {
                    let lay = |max| {
                        let mut held = held.clone();
                        held.max_size[0] = max;
                        let mut page = page(around, &held);
                        page.0.size[0] = px(offer);
                        turns(&space, &page, &[], how).0
                    };
                    let percent = lay(LengthValue::Percent(200. / offer));
                    assert_eq!(lay(px(200.)), percent, "{i} of {offer} in {around:?}");
                }
            }
        }
    }
}

/// `margin: auto` beside a width that comes from the height and the ratio asks for the width of the
/// content without the greatest width.
#[test]
fn a_box_at_its_greatest_width_is_measured_without_it() {
    let mut around = style(Display::Block);
    around.size[1] = px(100.);
    let held = |max| BoxStyle {
        size: [
            LengthValue::Auto,
            LengthValue::Keyword(SizeKeyword::Stretch),
        ],
        max_size: [max, LengthValue::Auto],
        aspect_ratio: Some(AspectRatio::new(1., 1.)),
        margin: [px(10.), LengthValue::Auto, px(0.), LengthValue::Auto],
        ..style(Display::Block)
    };
    for offer in [300., 250., 150.] {
        for how in [Lay::Fresh, Lay::FreshInSteps] {
            let lay = |max| {
                let mut page = page(&around, &held(max));
                page.0.size[0] = px(offer);
                turns(&ConstraintSpace::default(), &page, &[], how).0
            };
            assert_eq!(
                lay(px(200.)),
                lay(LengthValue::Percent(200. / offer)),
                "{offer}"
            );
        }
    }
    let edits = [width(500.), Edit::Text(TEXT, 3), width(150.), width(260.)];
    assert_fresh(page(&around, &held(px(200.))), &edits);
}

/// The wide item in the held boxes' column becomes narrow. The column was wider than they are and
/// is then as wide, and the other columns begin further left.
#[test]
fn a_column_that_shrinks_to_a_held_box_moves_what_is_beside_it() {
    let at = |mut s: BoxStyle, line, span| {
        s.grid_item.placement[0] = [GridLine::Line(line), GridLine::Span(span)];
        s
    };
    for (align, most) in [
        (AlignSelf::Normal, px(200.)),
        (AlignSelf::Start, px(200.)),
        (AlignSelf::Start, LengthValue::Auto),
    ] {
        let mut page = grid(Display::Grid, 3);
        page.size[0] = px(600.);
        page.grid.columns = vec![GridTrackSize::Fr(1.); 3];
        page.grid_container.auto_tracks[1] = vec![GridTrackSize::Length(px(20.))];
        let mut held = at_most(200.);
        held.max_size[0] = most;
        held.grid_item.justify_self = GridAlignment::Standard(align);
        let fixed = |width: f32| sized(px(width), LengthValue::Percent(0.5));
        let mut items = vec![node(at(fixed(300.), 1, 1), vec![])];
        for _ in 0..3 {
            items.push(node(
                at(held.clone(), 1, 1),
                vec![node(fixed(200.), vec![])],
            ));
            items.push(node(at(style(Display::Block), 2, 2), vec![]));
        }
        let edits = [50., 280., 20.].map(|width| Edit::Style(1, at(fixed(width), 1, 1)));
        assert_fresh(node(page, items), &edits);
    }
}

fn width(width: f32) -> Edit {
    Edit::Style(0, sized(px(width), LengthValue::Auto))
}

#[test]
fn a_box_at_its_greatest_width_follows_resizes_and_edits() {
    for around in &arounds() {
        for held in &helds() {
            let narrower = BoxStyle {
                max_size: [px(150.), LengthValue::Auto],
                ..held.clone()
            };
            let edits = [
                width(280.),
                width(190.),
                width(260.),
                width(210.),
                Edit::Text(TEXT, 3),
                width(320.),
                Edit::Style(HELD, narrower),
                width(240.),
                Edit::Style(HELD, held.clone()),
                Edit::Text(BESIDE, 5),
                width(300.),
                Edit::Text(TEXT, 9),
                Edit::Style(AROUND, style(Display::Block)),
                width(225.),
            ];
            assert_fresh(page(around, held), &edits);
        }
    }
}

/// Beside a box that fills the page.
#[test]
fn a_resize_beside_a_box_at_its_greatest_width_does_not_reach_into_it() {
    let edits = [280., 260., 300.].map(width);
    for fills in [LengthValue::Auto, LengthValue::Percent(1.)] {
        let [held, filling] = [200., 400.].map(|most| {
            let mut held = at_most(most);
            held.size[0] = fills;
            assert_fresh(page(&style(Display::Block), &held), &edits)
        });
        for (held, filling) in held.iter().zip(&filling) {
            assert!(held < filling, "{held:?} {filling:?}");
        }
    }
}

/// Edits of the held box itself, in pages wider than it. Some end or change the held width while
/// the record of the box still names the old one.
#[test]
fn an_edit_of_a_box_at_its_greatest_width_equals_a_fresh_layout() {
    let edits: [fn(&mut BoxStyle); 9] = [
        |s| s.gap[0] = LengthValue::Percent(0.2),
        |s| s.gap[0] = px(7.),
        |s| (s.padding[1], s.padding[3]) = (px(30.), px(11.)),
        |s| s.padding[1] = LengthValue::Percent(0.1),
        |s| s.padding = [px(120.); 4],
        |s| s.border.left = LayoutUnit::from_raw(64 * 9),
        |s| s.grid.columns = vec![GridTrackSize::Length(LengthValue::Percent(0.5))],
        |s| s.max_size[0] = px(260.),
        |s| s.max_size[0] = LengthValue::Auto,
    ];
    let mut start = column();
    start.align_items = AlignItems::Start;
    for around in [style(Display::Block), start, grid(Display::Grid, 1)] {
        for (size, display, sizing) in [
            (LengthValue::Auto, Display::Block, BoxSizing::BorderBox),
            (
                LengthValue::Percent(1.),
                Display::Flex,
                BoxSizing::BorderBox,
            ),
            (LengthValue::Auto, Display::Grid, BoxSizing::ContentBox),
        ] {
            let mut held = at_most(200.);
            (held.size[0], held.display, held.box_sizing) = (size, display, sizing);
            let mut turns = vec![width(800.), width(500.)];
            for edit in edits {
                let mut edited = held.clone();
                edit(&mut edited);
                turns.push(Edit::Style(HELD, edited));
                turns.push(width(400.));
                turns.push(Edit::Style(HELD, held.clone()));
                turns.push(width(500.));
            }
            assert_fresh(page(&around, &held), &turns);
        }
    }
}

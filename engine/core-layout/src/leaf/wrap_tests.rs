use super::*;
use exact_core::{
    layout_seam::{Constraints, SessionInputs, TextRequest},
    style_ir::{
        Align, Display, FlexDirection, StyleOperand, StylePropId as P, StyleSite, StyleValue as V,
    },
};

const LINE: i32 = 20 * 64;

/// Ten points a letter and twenty a line, broken between words.
fn measure(r: &TextRequest<'_>) -> [f32; 3] {
    let (mut lines, mut line, mut widest) = (1, 0., 0_f32);
    for word in r.text.split(' ') {
        let word = word.len() as f32 * 10.;
        let joined = if line > 0. { line + 10. + word } else { word };
        if line > 0. && joined > r.width {
            (lines, line) = (lines + 1, word);
        } else {
            line = joined;
        }
        widest = widest.max(line);
    }
    [widest, lines as f32 * 20., 16.]
}

/// The size of a button in a row whose items keep their own height.
fn button(own: &[(P, V)], caption: &[(P, V)], faces: &[(LayoutKind, &str)]) -> [i32; 2] {
    let mut inputs = SessionInputs::from(1);
    inputs.native_button_sizing = true;
    inputs.measure = Some(Rc::new(measure));
    let mut s = inputs.session();
    s.set_layout_driver(Some(crate::driver_all_without_inline()));
    let button = s
        .turn(|t| {
            let mut node = |parent, kind, text| {
                let space = Constraints::new(6400 * 64, 6400 * 64);
                t.layout_node(text, parent, kind, space, StyleSite::default())
            };
            let root = node(None, LayoutKind::Container, "")?;
            let button = node(Some(root), LayoutKind::Button, "")?;
            let mut first = None;
            for &(kind, text) in faces {
                let child = node(Some(button), kind, text)?;
                if kind == LayoutKind::Text {
                    first.get_or_insert(child);
                }
            }
            let row = [
                (P::DISPLAY, V::Display(Display::Flex)),
                (P::ALIGN, V::Align(Align::FlexStart)),
            ];
            let parts = [(root, &row[..]), (button, own), (first.unwrap(), caption)];
            for (id, styles) in parts {
                for &(property, value) in styles {
                    t.set_style_value(id, property, Some(StyleOperand::Value(value)))?;
                }
            }
            Ok(button)
        })
        .unwrap();
    let rect = s.layout_output(button).unwrap().rect;
    [rect.width, rect.height]
}

fn points(property: P, points: i32) -> (P, V) {
    (property, V::Length(points * 64))
}

const TITLE: [(LayoutKind, &str); 1] = [(LayoutKind::Text, "Go on without an account")];

#[test]
fn a_button_grows_to_the_lines_of_a_title_that_its_width_breaks() {
    let [natural, one] = button(&[], &[], &TITLE);
    assert_eq!(natural, (240 + 24) * 64);
    // The title has the width without the 12 points on both sides.
    for (width, lines) in [(400, 1), (264, 1), (263, 2), (164, 2), (124, 3), (20, 1)] {
        let size = button(&[points(P::WIDTH, width)], &[], &TITLE);
        assert_eq!(size, [width * 64, one + (lines - 1) * LINE], "{width}");
    }
}

#[test]
fn a_button_that_asks_for_one_line_or_a_height_keeps_it() {
    let one = button(&[], &[], &TITLE)[1];
    let width = points(P::WIDTH, 164);
    let grown = one + LINE;
    let nowrap = (P::WHITE_SPACE, V::Keyword(2));
    let normal = (P::WHITE_SPACE, V::Keyword(0));
    let clamp = (P::LINE_CLAMP, V::Integer(1));
    for (own, caption, height) in [
        (vec![width, nowrap], vec![], one),
        (vec![width, clamp], vec![], one),
        (vec![width], vec![nowrap], one),
        (vec![width], vec![clamp], one),
        (vec![width, points(P::HEIGHT, 34)], vec![], 34 * 64),
        (vec![width, points(P::MAX_HEIGHT, 40)], vec![], 40 * 64),
        (vec![width, normal], vec![nowrap], one),
        (vec![width, nowrap], vec![normal], grown),
        (vec![width], vec![normal], grown),
    ] {
        let size = button(&own, &caption, &TITLE);
        assert_eq!(size, [164 * 64, height], "{own:?} {caption:?}");
    }
}

#[test]
fn a_title_leaves_room_for_its_symbol_and_wraps_above_its_subtitle() {
    let symbol = (LayoutKind::Image, "symbol:star");
    let with_symbol = [symbol, TITLE[0]];
    let [natural, one] = button(&[], &[], &with_symbol);
    let beside = natural - 240 * 64;
    assert!(beside > 24 * 64, "{beside}");
    let width = |units: i32| [(P::WIDTH, V::Length(units))];
    let size = |room| button(&width(beside + room * 64), &[], &with_symbol)[1];
    assert_eq!(
        [size(240), size(140), size(129)],
        [0, 1, 2].map(|n| one + n * LINE)
    );

    let column = (P::FLEX_DIRECTION, V::FlexDirection(FlexDirection::Column));
    let stacked = [TITLE[0], (LayoutKind::Text, "It takes a minute or two")];
    let one = button(&[column], &[], &stacked)[1];
    let wrapped = button(&[column, points(P::WIDTH, 164)], &[], &stacked)[1];
    assert_eq!(wrapped, one + 2 * LINE);
}

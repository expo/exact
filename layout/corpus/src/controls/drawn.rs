//! Drawn paragraph inputs and their published geometry. The same node writes
//! the page and the solver tree, including anonymous text after an inline.
use super::inline::{harness, span};
use crate::{
    document::Node,
    engine::{face_metrics, read_seeded_for, Reading, Seeds},
    property::{Border, Extent, Length, Property as P, Size},
};
use exact_layout::{ClearSide, Direction, Display, FloatSide, Position, WhiteSpace};
use serde_json::{json, Value};
use std::io::BufRead;

fn node(kind: char) -> Node {
    match kind {
        '[' => span(""),
        '{' => span("")
            .with(P::BorderLeft(Border(1)))
            .with(P::BorderRight(Border(1)))
            .with(P::BorderTop(Border(1)))
            .with(P::BorderBottom(Border(1))),
        '(' => span("")
            .with(P::PaddingLeft(Extent::Px(5)))
            .with(P::PaddingRight(Extent::Px(3))),
        '@' => span("")
            .with(P::Position(Position::Absolute))
            .with(P::Width(Size::Px(7)))
            .with(P::Height(Size::Px(5))),
        '%' => span("")
            .with(P::Float(FloatSide::Left))
            .with(P::Width(Size::Px(19)))
            .with(P::Height(Size::Px(16))),
        '!' => span("\n")
            .with(P::Display(Display::Contents))
            .with(P::WhiteSpace(WhiteSpace::Pre)),
        _ => unreachable!(),
    }
}

fn document(code: &str, width: u16, mode: usize, rtl: bool) -> Node {
    let mut stack = vec![Node::default()];
    for c in code.chars() {
        let parent = stack.last_mut().unwrap();
        match c {
            '[' | '{' | '(' => stack.push(node(c)),
            ']' | '}' | ')' => {
                let child = stack.pop().unwrap();
                stack.last_mut().unwrap().children.push(child);
            }
            '@' | '%' | '!' => parent.children.push(node(c)),
            _ => {
                let c = if c == '~' { '\u{ad}' } else { c };
                if parent.children.is_empty() {
                    parent.text.push(c);
                } else {
                    if parent.children.last().unwrap().display() != Display::Contents
                        || parent.children.last().unwrap().properties.len() != 1
                    {
                        parent
                            .children
                            .push(span("").with(P::Display(Display::Contents)));
                    }
                    parent.children.last_mut().unwrap().text.push(c);
                }
            }
        }
    }
    assert_eq!(stack.len(), 1);
    stack
        .pop()
        .unwrap()
        .with(P::Position(Position::Relative))
        .with(P::Width(Size::Px(width)))
        .with(P::FontSize(16))
        .with(P::LineHeight(16))
        .with(P::Direction(if rtl {
            Direction::Rtl
        } else {
            Direction::Ltr
        }))
        .with(P::WhiteSpace(
            [
                WhiteSpace::Normal,
                WhiteSpace::PreWrap,
                WhiteSpace::PreLine,
                WhiteSpace::Pre,
                WhiteSpace::BreakSpaces,
                WhiteSpace::Nowrap,
            ][mode],
        ))
}

fn observe(node: &Node) -> Result<Value, String> {
    let ink = std::rc::Rc::default();
    let source_lines = std::rc::Rc::default();
    let result = read_seeded_for(
        harness(),
        node,
        Seeds {
            glyphs: Some((0x2010, std::rc::Rc::clone(&ink))),
            source_lines: Some(std::rc::Rc::clone(&source_lines)),
            ..Seeds::default()
        },
    )?;
    let Reading::Frames(frames) = result else {
        return Err(format!("{result:?}"));
    };
    let mut boxes = Vec::new();
    for (frame, text) in frames.iter().zip(source_lines.borrow().iter()) {
        let mut reading = json!({});
        if let Some(f) = frame {
            if let Some(pieces) = &f.pieces {
                reading["pieces"] = json!(pieces);
            } else {
                reading["frame"] = json!(f.rect);
                reading["scroll"] = json!(f.scroll);
            }
        }
        if let Some(lines) = frame
            .as_ref()
            .and_then(|f| f.text.as_ref())
            .or(text.as_ref())
        {
            reading["lines"] = json!(lines);
        }
        boxes.push(reading);
    }
    let ascent = (face_metrics(16.).ascent * 64.) as i32;
    let mut glyphs: Vec<_> = ink
        .borrow()
        .iter()
        .map(|g| {
            [
                g.position.x.raw(),
                g.position.y.raw() - ascent,
                (g.glyph.advance * 64.).round() as i32,
                1024,
            ]
        })
        .collect();
    glyphs.sort_by_key(|r| (r[1], r[0]));
    Ok(json!({"boxes":boxes, "ink":glyphs}))
}

#[test]
#[ignore = "reads the paragraphs supplied by the draw"]
fn drawn_records() {
    for line in std::io::stdin().lock().lines() {
        let (code, width, mode, rtl): (String, u16, usize, bool) =
            serde_json::from_str(&line.unwrap()).unwrap();
        let node = document(&code, width, mode, rtl);
        let result = observe(&node).unwrap_or_else(|e| json!({"error":e}));
        println!("DRAW {}", json!([node.browser_html(), result]));
    }
}

/// Reads `code` from left to right, then from right to left. Chromium gives each box its
/// rectangles and the lines of its own text, in pixels.
fn assert_drawn(code: &str, width: u16, mode: usize, expected: [Value; 2]) {
    for (rtl, expected) in [false, true].into_iter().zip(expected) {
        let reading = observe(&document(code, width, mode, rtl)).unwrap();
        let pixels = |rects: &Value| -> Vec<Vec<f64>> {
            let rects = rects.as_array().into_iter().flatten();
            rects
                .map(|r| {
                    r.as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_f64().unwrap() / 64.)
                        .collect()
                })
                .collect()
        };
        let boxes = reading["boxes"].as_array().unwrap().iter().map(|b| {
            let mut rects = pixels(&b["pieces"]);
            if let Some(frame) = b.get("frame") {
                rects = pixels(&json!([frame]));
            }
            (rects, pixels(&b["lines"]))
        });
        let expected: Vec<(Vec<Vec<f64>>, Vec<Vec<f64>>)> =
            serde_json::from_value(expected).unwrap();
        assert_eq!(
            boxes.collect::<Vec<_>>(),
            expected,
            "{code:?}, right to left: {rtl}"
        );
    }
}

#[test]
fn a_place_after_a_space_that_does_not_fit_stays_before_the_break() {
    assert_drawn(
        "i @!",
        16,
        0,
        [
            json!([
                [[[0, 0, 16, 16]], [[0, 0, 16, 16]]],
                [[[16, 0, 7, 5]], []],
                [[], [[16, 0, 0, 16]]]
            ]),
            json!([
                [[[0, 0, 16, 16]], [[0, 0, 16, 16]]],
                [[[-7, 0, 7, 5]], []],
                [[], [[0, 0, 0, 16]]]
            ]),
        ],
    );
    assert_drawn(
        "xx中 @!",
        48,
        0,
        [
            json!([
                [[[0, 0, 48, 16]], [[0, 0, 48, 16]]],
                [[[48, 0, 7, 5]], []],
                [[], [[48, 0, 0, 16]]]
            ]),
            json!([
                [[[0, 0, 48, 16]], [[0, 0, 48, 16]]],
                [[[-7, 0, 7, 5]], []],
                [[], [[0, 0, 0, 16]]]
            ]),
        ],
    );
    assert_drawn(
        "( @!)",
        90,
        0,
        [
            json!([
                [[[0, 0, 90, 16]], []],
                [[[0, 0, 8, 16]], []],
                [[[5, 0, 7, 5]], []],
                [[], [[5, 0, 0, 16]]]
            ]),
            json!([
                [[[0, 0, 90, 16]], []],
                [[[82, 0, 8, 16]], []],
                [[[80, 0, 7, 5]], []],
                [[], [[87, 0, 0, 16]]]
            ]),
        ],
    );
    assert_drawn(
        "%中 @!",
        48,
        0,
        [
            json!([
                [[[0, 0, 48, 16]], []],
                [[[0, 0, 19, 16]], []],
                [[], [[19, 0, 16, 16]]],
                [[[35, 0, 7, 5]], []],
                [[], [[35, 0, 0, 16]]]
            ]),
            json!([
                [[[0, 0, 48, 16]], []],
                [[[0, 0, 19, 16]], []],
                [[], [[32, 0, 16, 16]]],
                [[[25, 0, 7, 5]], []],
                [[], [[32, 0, 0, 16]]]
            ]),
        ],
    );
}

#[test]
fn the_rectangle_of_a_break_follows_that_of_its_text_from_right_to_left() {
    assert_drawn(
        "[ab!]",
        64,
        3,
        [
            json!([
                [[[0, 0, 64, 16]], []],
                [[[0, 0, 32, 16], [32, 0, 0, 16]], [[0, 0, 32, 16]]],
                [[], [[32, 0, 0, 16]]]
            ]),
            json!([
                [[[0, 0, 64, 16]], []],
                [[[32, 0, 32, 16], [32, 0, 0, 16]], [[32, 0, 32, 16]]],
                [[], [[32, 0, 0, 16]]]
            ]),
        ],
    );
}

/// The edge of `{ }` leaves a space that fills the line only if that space is in the first
/// text item after the start or a forced break.
#[test]
fn a_closing_edge_wraps_only_after_the_first_text_of_a_line() {
    assert_drawn(
        " { }",
        16,
        4,
        [
            json!([
                [[[0, 0, 16, 32]], [[0, 0, 16, 16]]],
                [[[0, 15, 18, 18]], [[1, 16, 16, 16]]]
            ]),
            json!([
                [[[0, 0, 16, 32]], [[0, 0, 16, 16]]],
                [[[-2, 15, 18, 18]], [[-1, 16, 16, 16]]]
            ]),
        ],
    );
    assert_drawn(
        "{@ }",
        17,
        4,
        [
            json!([
                [[[0, 0, 17, 32]], []],
                [[[0, -1, 17, 18], [0, 15, 1, 18]], []],
                [[[1, 0, 7, 5]], []],
                [[], [[1, 0, 16, 16]]]
            ]),
            json!([
                [[[0, 0, 17, 32]], []],
                [[[0, -1, 17, 18], [16, 15, 1, 18]], []],
                [[[9, 0, 7, 5]], []],
                [[], [[0, 0, 16, 16]]]
            ]),
        ],
    );
    assert_drawn(
        "{ }x",
        17,
        4,
        [
            json!([
                [[[0, 0, 17, 32]], []],
                [[[0, -1, 17, 18], [0, 15, 1, 18]], [[1, 0, 16, 16]]],
                [[], [[1, 16, 16, 16]]]
            ]),
            json!([
                [[[0, 0, 17, 32]], []],
                [[[0, -1, 17, 18], [0, 15, 1, 18]], [[0, 0, 16, 16]]],
                [[], [[1, 16, 16, 16]]]
            ]),
        ],
    );
    assert_drawn(
        "{ }{ []}",
        17,
        4,
        [
            json!([
                [[[0, 0, 17, 48]], []],
                [[[0, -1, 17, 18], [0, 15, 1, 18]], [[1, 0, 16, 16]]],
                [[[0, 31, 18, 18]], [[1, 32, 16, 16]]],
                [[[17, 32, 0, 16]], []]
            ]),
            json!([
                [[[0, 0, 17, 48]], []],
                [[[0, -1, 17, 18], [16, 15, 1, 18]], [[0, 0, 16, 16]]],
                [[[-1, 31, 18, 18]], [[0, 32, 16, 16]]],
                [[[0, 32, 0, 16]], []]
            ]),
        ],
    );
}

#[test]
fn a_place_between_kept_spaces_stays_beside_the_first() {
    assert_drawn(
        "( ) []@ ",
        24,
        4,
        [
            json!([
                [[[0, 0, 24, 48]], []],
                [[[0, 0, 24, 16]], [[5, 0, 16, 16]]],
                [[], [[0, 16, 16, 16]]],
                [[[16, 16, 0, 16]], []],
                [[[16, 16, 7, 5]], []],
                [[], [[0, 32, 16, 16]]]
            ]),
            json!([
                [[[0, 0, 24, 48]], []],
                [[[0, 0, 24, 16]], [[5, 0, 16, 16]]],
                [[], [[8, 16, 16, 16]]],
                [[[8, 16, 0, 16]], []],
                [[[1, 16, 7, 5]], []],
                [[], [[8, 32, 16, 16]]]
            ]),
        ],
    );
    assert_drawn(
        "%W [@()]\t",
        98,
        4,
        [
            json!([
                [[[0, 0, 98, 32]], []],
                [[[0, 0, 19, 16]], []],
                [[], [[19, 0, 32, 16]]],
                [[[51, 0, 8, 16]], []],
                [[[51, 0, 7, 5]], []],
                [[[51, 0, 8, 16]], []],
                [[], [[0, 16, 128, 16]]]
            ]),
            json!([
                [[[0, 0, 98, 32]], []],
                [[[0, 0, 19, 16]], []],
                [[], [[66, 0, 32, 16]]],
                [[[58, 0, 8, 16]], []],
                [[[59, 0, 7, 5]], []],
                [[[58, 0, 8, 16]], []],
                [[], [[-30, 16, 128, 16]]]
            ]),
        ],
    );
}

/// The word is not broken at the float, and overflows beside it.
#[test]
fn a_line_stays_beside_a_float_that_stands_after_its_first_text() {
    assert_drawn(
        "[a%b]",
        64,
        0,
        [
            json!([
                [[[0, 0, 64, 16]], []],
                [[[19, 0, 16, 16], [35, 0, 16, 16]], [[19, 0, 16, 16]]],
                [[[0, 0, 19, 16]], []],
                [[], [[35, 0, 16, 16]]]
            ]),
            json!([
                [[[0, 0, 64, 16]], []],
                [[[32, 0, 16, 16], [48, 0, 16, 16]], [[32, 0, 16, 16]]],
                [[[0, 0, 19, 16]], []],
                [[], [[48, 0, 16, 16]]]
            ]),
        ],
    );
    assert_drawn(
        "[a%bb]",
        48,
        0,
        [
            json!([
                [[[0, 0, 48, 16]], []],
                [[[19, 0, 16, 16], [35, 0, 32, 16]], [[19, 0, 16, 16]]],
                [[[0, 0, 19, 16]], []],
                [[], [[35, 0, 32, 16]]]
            ]),
            json!([
                [[[0, 0, 48, 16]], []],
                [[[0, 0, 16, 16], [16, 0, 32, 16]], [[0, 0, 16, 16]]],
                [[[0, 0, 19, 16]], []],
                [[], [[16, 0, 32, 16]]]
            ]),
        ],
    );
    assert_drawn(
        "{a%bb}",
        48,
        0,
        [
            json!([
                [[[0, 0, 48, 16]], []],
                [[[19, -1, 50, 18]], [[20, 0, 16, 16]]],
                [[[0, 0, 19, 16]], []],
                [[], [[36, 0, 32, 16]]]
            ]),
            json!([
                [[[0, 0, 48, 16]], []],
                [[[-2, -1, 50, 18]], [[-1, 0, 16, 16]]],
                [[[0, 0, 19, 16]], []],
                [[], [[15, 0, 32, 16]]]
            ]),
        ],
    );
}

/// Removed white space before the float is no content, so the word moves below the float.
#[test]
fn a_word_moves_below_a_float_that_only_removed_space_precedes() {
    for code in ["[ %ab]", "[\t%ab]"] {
        assert_drawn(
            code,
            48,
            0,
            [
                json!([
                    [[[0, 0, 48, 32]], []],
                    [[[0, 16, 32, 16]], []],
                    [[[0, 0, 19, 16]], []],
                    [[], [[0, 16, 32, 16]]]
                ]),
                json!([
                    [[[0, 0, 48, 32]], []],
                    [[[16, 16, 32, 16]], []],
                    [[[0, 0, 19, 16]], []],
                    [[], [[16, 16, 32, 16]]]
                ]),
            ],
        );
    }
}

#[test]
fn an_empty_inline_after_a_last_space_stands_before_the_closing_edge() {
    assert_drawn(
        "{x []}",
        64,
        3,
        [
            json!([
                [[[0, 0, 64, 16]], []],
                [[[0, -1, 34, 18]], [[1, 0, 32, 16]]],
                [[[33, 0, 0, 16]], []]
            ]),
            json!([
                [[[0, 0, 64, 16]], []],
                [[[30, -1, 34, 18]], [[31, 0, 32, 16]]],
                [[[31, 0, 0, 16]], []]
            ]),
        ],
    );
}

/// Its room is what the line has left after the text and the edges before it.
#[test]
fn a_float_that_does_not_fit_beside_the_text_before_it_stands_below_the_line() {
    assert_drawn(
        "[a%bb]",
        30,
        0,
        [
            json!([
                [[[0, 0, 30, 16]], []],
                [[[0, 0, 16, 16], [16, 0, 32, 16]], [[0, 0, 16, 16]]],
                [[[0, 16, 19, 16]], []],
                [[], [[16, 0, 32, 16]]]
            ]),
            json!([
                [[[0, 0, 30, 16]], []],
                [[[-18, 0, 16, 16], [-2, 0, 32, 16]], [[-18, 0, 16, 16]]],
                [[[0, 16, 19, 16]], []],
                [[], [[-2, 0, 32, 16]]]
            ]),
        ],
    );
    assert_drawn(
        "ab(%)",
        48,
        0,
        [
            json!([
                [[[0, 0, 48, 16]], [[0, 0, 32, 16]]],
                [[[32, 0, 8, 16]], []],
                [[[0, 16, 19, 16]], []]
            ]),
            json!([
                [[[0, 0, 48, 16]], [[16, 0, 32, 16]]],
                [[[8, 0, 8, 16]], []],
                [[[0, 16, 19, 16]], []]
            ]),
        ],
    );
    assert_drawn(
        "xx%a b",
        40,
        0,
        [
            json!([
                [[[0, 0, 40, 32]], [[0, 0, 32, 16]]],
                [[[0, 16, 19, 16]], []],
                [[], [[32, 0, 16, 16], [19, 16, 16, 16]]]
            ]),
            json!([
                [[[0, 0, 40, 32]], [[-8, 0, 32, 16]]],
                [[[0, 16, 19, 16]], []],
                [[], [[24, 0, 16, 16], [24, 16, 16, 16]]]
            ]),
        ],
    );
}

#[test]
fn a_float_outside_inline_boxes_parts_no_line() {
    assert_drawn(
        "xa%bx",
        64,
        0,
        [
            json!([
                [[[0, 0, 64, 16]], [[19, 0, 32, 16]]],
                [[[0, 0, 19, 16]], []],
                [[], [[51, 0, 32, 16]]]
            ]),
            json!([
                [[[0, 0, 64, 16]], [[0, 0, 32, 16]]],
                [[[0, 0, 19, 16]], []],
                [[], [[32, 0, 32, 16]]]
            ]),
        ],
    );
    assert_drawn(
        "a%b%x",
        60,
        0,
        [
            json!([
                [[[0, 0, 60, 16]], [[19, 0, 16, 16]]],
                [[[0, 0, 19, 16]], []],
                [[], [[35, 0, 16, 16]]],
                [[[0, 16, 19, 16]], []],
                [[], [[51, 0, 16, 16]]]
            ]),
            json!([
                [[[0, 0, 60, 16]], [[12, 0, 16, 16]]],
                [[[0, 0, 19, 16]], []],
                [[], [[28, 0, 16, 16]]],
                [[[0, 16, 19, 16]], []],
                [[], [[44, 0, 16, 16]]]
            ]),
        ],
    );
}

#[test]
fn a_line_that_cannot_wrap_overflows_beside_a_float() {
    assert_drawn(
        "%xx",
        30,
        3,
        [
            json!([
                [[[0, 0, 30, 16]], []],
                [[[0, 0, 19, 16]], []],
                [[], [[19, 0, 32, 16]]]
            ]),
            json!([
                [[[0, 0, 30, 16]], []],
                [[[0, 0, 19, 16]], []],
                [[], [[-2, 0, 32, 16]]]
            ]),
        ],
    );
    assert_drawn(
        "%xx",
        30,
        5,
        [
            json!([
                [[[0, 0, 30, 16]], []],
                [[[0, 0, 19, 16]], []],
                [[], [[19, 0, 32, 16]]]
            ]),
            json!([
                [[[0, 0, 30, 16]], []],
                [[[0, 0, 19, 16]], []],
                [[], [[-2, 0, 32, 16]]]
            ]),
        ],
    );
}

/// A line can end at the float, and the box after it belongs to the next one.
#[test]
fn a_place_beside_a_float_follows_the_float_or_the_word_after_it() {
    assert_drawn(
        "中%@W",
        40,
        0,
        [
            json!([
                [[[0, 0, 40, 32]], [[19, 0, 16, 16]]],
                [[[0, 0, 19, 16]], []],
                [[[0, 16, 7, 5]], []],
                [[], [[0, 16, 16, 16]]]
            ]),
            json!([
                [[[0, 0, 40, 32]], [[24, 0, 16, 16]]],
                [[[0, 0, 19, 16]], []],
                [[[24, 16, 7, 5]], []],
                [[], [[24, 16, 16, 16]]]
            ]),
        ],
    );
    assert_drawn(
        "[]@%x",
        9,
        0,
        [
            json!([
                [[[0, 0, 9, 32]], []],
                [[[19, 0, 0, 0]], []],
                [[[19, 0, 7, 5]], []],
                [[[0, 0, 19, 16]], []],
                [[], [[0, 16, 16, 16]]]
            ]),
            json!([
                [[[0, 0, 9, 32]], []],
                [[[9, 0, 0, 0]], []],
                [[[2, 0, 7, 5]], []],
                [[[0, 0, 19, 16]], []],
                [[], [[-7, 16, 16, 16]]]
            ]),
        ],
    );
}

#[test]
fn a_last_place_moves_below_a_word_that_overflows() {
    assert_drawn(
        "x@ ",
        12,
        0,
        [
            json!([
                [[[0, 0, 12, 16]], [[0, 0, 16, 16]]],
                [[[0, 16, 7, 5]], []],
                [[], []]
            ]),
            json!([
                [[[0, 0, 12, 16]], [[-4, 0, 16, 16]]],
                [[[5, 16, 7, 5]], []],
                [[], []]
            ]),
        ],
    );
    assert_drawn(
        "[x@]",
        12,
        0,
        [
            json!([
                [[[0, 0, 12, 16]], []],
                [[[0, 0, 16, 16]], [[0, 0, 16, 16]]],
                [[[0, 16, 7, 5]], []]
            ]),
            json!([
                [[[0, 0, 12, 16]], []],
                [[[-4, 0, 16, 16]], [[-4, 0, 16, 16]]],
                [[[5, 16, 7, 5]], []]
            ]),
        ],
    );
}

#[test]
fn a_line_with_a_kept_tab_and_a_place_has_height() {
    assert_drawn(
        "xx {}@\t",
        40,
        4,
        [
            json!([
                [[[0, 0, 40, 32]], [[0, 0, 48, 16]]],
                [[[48, -1, 2, 18]], []],
                [[[0, 16, 7, 5]], []],
                [[], [[0, 16, 128, 16]]]
            ]),
            json!([
                [[[0, 0, 40, 32]], [[-8, 0, 48, 16]]],
                [[[-10, -1, 2, 18]], []],
                [[[33, 16, 7, 5]], []],
                [[], [[-88, 16, 128, 16]]]
            ]),
        ],
    );
}

#[test]
fn white_space_between_inline_boxes_parts_them() {
    assert_drawn(
        "{x} {y}",
        96,
        0,
        [
            json!([
                [[[0, 0, 96, 16]], []],
                [[[0, -1, 18, 18]], [[1, 0, 16, 16]]],
                [[], [[18, 0, 16, 16]]],
                [[[34, -1, 18, 18]], [[35, 0, 16, 16]]]
            ]),
            json!([
                [[[0, 0, 96, 16]], []],
                [[[44, -1, 18, 18]], [[45, 0, 16, 16]]],
                [[], [[62, 0, 16, 16]]],
                [[[78, -1, 18, 18]], [[79, 0, 16, 16]]]
            ]),
        ],
    );
}

/// The empty box stands where the text after it puts it, as if the space were not there.
#[test]
fn a_space_that_leads_a_line_is_removed_after_an_empty_box() {
    assert_drawn(
        "() x",
        96,
        0,
        [
            json!([
                [[[0, 0, 96, 16]], []],
                [[[0, 0, 8, 16]], []],
                [[], [[8, 0, 16, 16]]]
            ]),
            json!([
                [[[0, 0, 96, 16]], []],
                [[[72, 0, 8, 16]], []],
                [[], [[80, 0, 16, 16]]]
            ]),
        ],
    );
    assert_drawn(
        "[x! ]",
        96,
        0,
        [
            json!([
                [[[0, 0, 96, 16]], []],
                [[[0, 0, 16, 16], [16, 0, 0, 16]], [[0, 0, 16, 16]]],
                [[], [[16, 0, 0, 16]]],
                [[], []]
            ]),
            json!([
                [[[0, 0, 96, 16]], []],
                [[[80, 0, 16, 16], [80, 0, 0, 16]], [[80, 0, 16, 16]]],
                [[], [[80, 0, 0, 16]]],
                [[], []]
            ]),
        ],
    );
}

#[test]
fn a_nested_box_has_a_rectangle_for_its_closing_edge_beside_a_break() {
    assert_drawn(
        "({y!})",
        96,
        0,
        [
            json!([
                [[[0, 0, 96, 16]], []],
                [[[0, 0, 26, 16]], []],
                [[[5, -1, 18, 18]], [[6, 0, 16, 16]]],
                [[], [[22, 0, 0, 16]]]
            ]),
            json!([
                [[[0, 0, 96, 16]], []],
                [[[70, 0, 26, 16]], []],
                [[[75, -1, 1, 18], [76, -1, 17, 18]], [[76, 0, 16, 16]]],
                [[], [[76, 0, 0, 16]]]
            ]),
        ],
    );
    assert_drawn(
        "({xא!})",
        96,
        0,
        [
            json!([
                [[[0, 0, 96, 16]], []],
                [[[0, 0, 42, 16]], []],
                [[[5, -1, 34, 18]], [[6, 0, 32, 16]]],
                [[], [[38, 0, 0, 16]]]
            ]),
            json!([
                [[[0, 0, 96, 16]], []],
                [[[54, 0, 42, 16]], []],
                [[[59, -1, 17, 18], [76, -1, 17, 18]], [[60, 0, 32, 16]]],
                [[], [[60, 0, 0, 16]]]
            ]),
        ],
    );
}

/// The line cannot end before the box that follows the first float. Its breaking must still end.
#[test]
fn a_line_with_places_on_both_sides_of_its_floats_is_finished() {
    observe(&document("x@%(%)@", 13, 0, false)).unwrap();
}

/// The line ends at its last positioned box and has read no break.
#[test]
fn a_line_of_places_around_a_float_is_finished() {
    observe(&document("%@{@@[]}%@", 16, 1, false)).unwrap();
}

/// The line starts with the removed space, which carries the opening edge.
#[test]
fn an_opening_edge_before_a_float_counts_once() {
    let mut boxed = span("").with(P::PaddingLeft(Extent::Px(10)));
    let space = span(" a").with(P::Display(Display::Contents));
    boxed.children = vec![node('%').with(P::Width(Size::Px(20))), space];
    let mut paragraph = document("aa", 36, 0, false);
    paragraph.children = vec![boxed];
    let reading = observe(&paragraph).unwrap();
    assert_eq!(
        reading["boxes"][2]["frame"],
        json!([0, 16 * 64, 20 * 64, 16 * 64])
    );
}

#[test]
fn a_line_of_directional_marks_has_height() {
    for (code, height) in [("\u{200e}", 16), ("a!\u{200f}", 32), ("@\u{200e}", 16)] {
        let reading = observe(&document(code, 96, 0, false)).unwrap();
        assert_eq!(
            reading["boxes"][0]["frame"][3],
            json!(height * 64),
            "{code:?}"
        );
    }
}

#[test]
fn a_space_after_a_directional_mark_stays() {
    let reading = observe(&document("\u{200e} x", 96, 0, false)).unwrap();
    assert_eq!(
        reading["boxes"][0]["lines"],
        json!([[0, 0, 32 * 64, 16 * 64]])
    );
}

#[test]
fn a_collapsible_space_after_a_preserved_one_stays() {
    for mode in [
        WhiteSpace::Pre,
        WhiteSpace::PreWrap,
        WhiteSpace::BreakSpaces,
    ] {
        let mut paragraph = document("", 96, 0, false);
        paragraph.children = vec![
            span(" ").with(P::WhiteSpace(mode)),
            span(" a").with(P::Display(Display::Contents)),
        ];
        let reading = observe(&paragraph).unwrap();
        assert_eq!(
            reading["boxes"][2]["lines"],
            json!([[16 * 64, 0, 32 * 64, 16 * 64]]),
            "{mode:?}"
        );
    }
}

/// Each row has the text and the floats of a paragraph 100 px wide, with the rectangles that
/// Chromium gives them: x, y and width.
#[test]
fn floats_on_either_side_of_their_text_stand_where_chromium_puts_them() {
    use FloatSide::{Left, Right};
    let text = |s: &str| span(s).with(P::Display(Display::Contents));
    let float = |side, width, height| {
        span("")
            .with(P::Float(side))
            .with(P::Width(Size::Px(width)))
            .with(P::Height(Size::Px(height)))
    };
    let cleared = || float(Left, 20, 10).with(P::Clear(ClearSide::Left));
    let margins = |left, right, children| {
        let mut node = span("")
            .with(P::MarginLeft(Length::Px(left)))
            .with(P::MarginRight(Length::Px(right)));
        node.children = children;
        node
    };
    for (children, expected) in [
        (
            vec![
                text("aa"),
                float(Right, 20, 40),
                text("a"),
                float(Left, 30, 10),
                text("a"),
                float(Left, 10, 10),
                text("a"),
            ],
            json!([
                [30, 0, 32],
                [80, 0, 20],
                [62, 0, 16],
                [0, 0, 30],
                [78, 0, 16],
                [0, 16, 10],
                [94, 0, 16]
            ]),
        ),
        (
            vec![
                float(Left, 40, 20),
                text("aa"),
                float(Left, 30, 10),
                text("aa"),
            ],
            json!([[0, 0, 40], [30, 20, 32], [0, 20, 30], [62, 20, 32]]),
        ),
        (
            vec![
                float(Right, 40, 20),
                text("aa"),
                float(Right, 30, 10),
                text("aa"),
            ],
            json!([[60, 0, 40], [0, 20, 32], [70, 20, 30], [32, 20, 32]]),
        ),
        (
            vec![float(Left, 40, 20), text("aa"), cleared(), text("a b")],
            json!([
                [0, 0, 40],
                [40, 0, 32],
                [0, 20, 20],
                [72, 0, 16],
                [40, 16, 16]
            ]),
        ),
        (
            vec![
                text("aa"),
                float(Left, 90, 10),
                text("a"),
                float(Left, 10, 10),
                text("a"),
            ],
            json!([
                [0, 0, 32],
                [0, 16, 90],
                [32, 0, 16],
                [90, 16, 10],
                [48, 0, 16]
            ]),
        ),
        (
            vec![text("aa"), float(Left, 30, 0), text("aaaa")],
            json!([[0, 0, 32], [0, 0, 30], [32, 0, 64]]),
        ),
        (
            vec![text("aa"), float(Left, 30, 0), cleared(), text("aa")],
            json!([[20, 0, 32], [0, 0, 30], [0, 0, 20], [52, 0, 32]]),
        ),
        (
            // The edges of the inline box add up to nothing.
            vec![
                margins(10, -10, vec![float(Left, 20, 10)]),
                float(Left, 30, 10),
                text("aa"),
            ],
            json!([[0, 0, 20], [20, 0, 30], [50, 0, 32]]),
        ),
        (
            // The space at the line's end takes no room from either float.
            vec![
                text("aa "),
                float(Left, 55, 10),
                float(Left, 10, 10),
                text("bb"),
            ],
            json!([[65, 0, 32], [0, 0, 55], [55, 0, 10], [0, 16, 32]]),
        ),
        (
            vec![
                text("aa "),
                float(Left, 55, 10),
                float(Right, 5, 10),
                margins(2, 0, vec![float(Left, 5, 10)]),
            ],
            json!([[60, 0, 32], [0, 0, 55], [95, 0, 5], [55, 0, 5]]),
        ),
        (
            vec![
                text("aa "),
                float(Left, 55, 10),
                float(Left, 20, 10),
                text("bb"),
            ],
            json!([[55, 0, 32], [0, 0, 55], [0, 16, 20], [20, 16, 32]]),
        ),
        (
            // A positioned box on a later line goes below the float with its word.
            vec![float(Left, 79, 40), text("a "), node('@'), text("aaa")],
            json!([[0, 0, 79], [79, 0, 16], [0, 40, 7], [0, 40, 48]]),
        ),
    ] {
        let mut node = document("", 100, 0, false);
        node.children = children;
        let reading = observe(&node).unwrap();
        let boxes = &reading["boxes"].as_array().unwrap()[1..];
        let rects: Vec<Vec<f64>> = boxes
            .iter()
            .flat_map(|b| match b.get("frame") {
                Some(frame) => vec![frame],
                None => b["lines"].as_array().into_iter().flatten().collect(),
            })
            .map(|r| [0, 1, 2].map(|i| r[i].as_f64().unwrap() / 64.).to_vec())
            .collect();
        let expected: Vec<Vec<f64>> = serde_json::from_value(expected).unwrap();
        assert_eq!(rects, expected);
    }
}

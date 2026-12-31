//! The room that the padding of an element inside a paragraph takes on the lines (CSS 2.2 §8.6).
use super::*;
use exact_core::{
    style_ir::{Direction, StylePropId as P, StyleValue as V},
    CoreSession,
};

const LEFT: P = P::PAD_LEFT;
const RIGHT: P = P::PAD_RIGHT;

fn px(n: i32) -> V {
    V::Length(n * 64)
}

/// The visible letters of each line with their left edges. Every character is 16px wide, and the
/// paragraph's box is 165px.
fn lines(session: &CoreSession, text: SlotId) -> Vec<Vec<(char, f32)>> {
    let doc = exact_scene::exgl::decode_base64(&session.glyph_lines(text).unwrap()).unwrap();
    let letter = |at: u32| doc.source_text[at as usize..].chars().next().unwrap();
    let line = |line: &exact_scene::exgl::ExglLine| {
        let glyphs = line.runs.iter().flat_map(|run| &run.glyphs);
        let letters = glyphs.map(|g| (letter(g.source_start), g.x));
        letters.filter(|(c, _)| *c != ' ').collect()
    };
    doc.lines.iter().map(line).collect()
}

#[test]
fn padding_moves_the_text_in_and_after_its_element() {
    let (mut session, root) = label_session();
    let text = label(&mut session, root, "", []);
    let run = label(&mut session, text, "ab", [(LEFT, px(8)), (RIGHT, px(4))]);
    label(&mut session, text, "c", []);
    assert_eq!(lines(&session, text), [[('a', 8.), ('b', 24.), ('c', 44.)]]);

    for (side, points, wanted) in [
        (LEFT, 20, [('a', 20.), ('b', 36.), ('c', 56.)]),
        (RIGHT, 0, [('a', 20.), ('b', 36.), ('c', 52.)]),
        (LEFT, 0, [('a', 0.), ('b', 16.), ('c', 32.)]),
        (LEFT, 8, [('a', 8.), ('b', 24.), ('c', 40.)]),
    ] {
        let value = Some(StyleOperand::Value(px(points)));
        session
            .turn(|t| t.set_style_value(run, side, value))
            .unwrap();
        assert_eq!(lines(&session, text), [wanted], "{points}");
    }
}

/// "ab cde fgh" is 160px wide and fits without its padding. The left padding stays on the first
/// line and the right padding on the last.
#[test]
fn padding_counts_when_a_line_is_broken() {
    let (mut session, root) = label_session();
    let text = label(&mut session, root, "", []);
    label(
        &mut session,
        text,
        "ab cde fgh",
        [(LEFT, px(8)), (RIGHT, px(4))],
    );
    label(&mut session, text, "i", []);
    let [first, second] = &lines(&session, text)[..] else {
        panic!("not two lines")
    };
    assert_eq!([first[0], first[4]], [('a', 8.), ('e', 88.)]);
    assert_eq!(second[..], [('f', 0.), ('g', 16.), ('h', 32.), ('i', 52.)]);
}

#[test]
fn nested_elements_add_their_padding() {
    let (mut session, root) = label_session();
    let text = label(&mut session, root, "", []);
    let outer = label(&mut session, text, "", [(LEFT, px(8)), (RIGHT, px(4))]);
    label(&mut session, outer, "a", [(LEFT, px(2)), (RIGHT, px(6))]);
    label(&mut session, outer, "b", []);
    label(&mut session, text, "c", []);
    assert_eq!(
        lines(&session, text),
        [[('a', 10.), ('b', 32.), ('c', 52.)]]
    );
}

#[test]
fn an_element_from_right_to_left_starts_with_its_right_padding() {
    let (mut session, root) = label_session();
    let rtl = (P::DIRECTION, V::Direction(Direction::Rtl));
    let text = label(&mut session, root, "", [rtl]);
    label(
        &mut session,
        text,
        "\u{5d0}",
        [(LEFT, px(8)), (RIGHT, px(4))],
    );
    label(&mut session, text, "\u{5d1}", []);
    let wanted = [('\u{5d1}', 121.), ('\u{5d0}', 145.)];
    assert_eq!(lines(&session, text), [wanted]);
}

/// An element without words still has its padding on the line, before the words, between them and
/// after them.
#[test]
fn an_empty_element_keeps_its_padding_beside_words() {
    for (at, wanted, used) in [
        (0, [('a', 12.), ('b', 28.)], 44.),
        (1, [('a', 0.), ('b', 28.)], 44.),
        (2, [('a', 0.), ('b', 16.)], 44.),
    ] {
        let (mut session, root) = label_session();
        let text = label(&mut session, root, "", []);
        for n in 0..3 {
            if n == at {
                label(&mut session, text, "", [(LEFT, px(8)), (RIGHT, px(4))]);
            } else {
                label(&mut session, text, ["a", "b"][n - usize::from(n > at)], []);
            }
        }
        assert_eq!(lines(&session, text), [wanted], "{at}");
        let line = session.glyph_lines(text).unwrap();
        let line = exact_scene::exgl::decode_base64(&line).unwrap();
        assert_eq!(line.lines[0].used, used, "{at}");
    }
}

/// An image is a word joiner with the width of the image before it.
#[test]
fn an_image_takes_its_width_on_the_line() {
    let image = |session: &mut CoreSession, text| {
        let site = StyleSite::new(StyleIr::compile(&[]).unwrap());
        let made = session.turn(|t| {
            let id = t.layout_node("", Some(text), LayoutKind::Image, Default::default(), site)?;
            for side in [P::WIDTH, P::HEIGHT] {
                t.set_style_value(id, side, Some(StyleOperand::Value(px(12))))?;
            }
            Ok(id)
        });
        made.unwrap();
    };
    for (before, after, wanted) in [
        ("a", "b", &[&[('a', 0.), ('b', 28.)][..]][..]),
        ("", "b", &[&[('b', 12.)]]),
        ("a", "", &[&[('a', 0.)]]),
        // The line breaks at the space before the image.
        (
            "abcdefgh ",
            "j",
            &[
                &[
                    ('a', 0.),
                    ('b', 16.),
                    ('c', 32.),
                    ('d', 48.),
                    ('e', 64.),
                    ('f', 80.),
                    ('g', 96.),
                    ('h', 112.),
                ],
                &[('j', 12.)],
            ],
        ),
        // The words alone fit on one line. A joiner stays with the word before it.
        (
            "abcdef ghi",
            "j",
            &[
                &[
                    ('a', 0.),
                    ('b', 16.),
                    ('c', 32.),
                    ('d', 48.),
                    ('e', 64.),
                    ('f', 80.),
                ],
                &[('g', 0.), ('h', 16.), ('i', 32.), ('j', 60.)],
            ],
        ),
    ] {
        let (mut session, root) = label_session();
        let text = label(&mut session, root, "", []);
        if !before.is_empty() {
            label(&mut session, text, before, []);
        }
        image(&mut session, text);
        if !after.is_empty() {
            label(&mut session, text, after, []);
        }
        let mut found = lines(&session, text);
        for line in &mut found {
            line.retain(|(letter, _)| *letter != '\u{2060}');
        }
        assert_eq!(found, wanted, "{before}|{after}");
    }
}

/// Lines that are trimmed or stand apart keep their places when an element on them has padding.
#[test]
fn padding_moves_no_trimmed_line() {
    let tall = (P::LINE_HEIGHT, px(30));
    let apart = (P::LINE_HEIGHT, V::Length(!(4 * 64)));
    let trim = (P::TEXT_BOX_TRIM, V::Keyword(3));
    let edge = (P::TEXT_BOX_EDGE, V::Keyword(1));
    for rules in [&[tall][..], &[tall, trim, edge], &[apart]] {
        let [plain, padded] = [0, 8].map(|left| {
            let (mut session, root) = label_session_with(fragments::Square(true));
            let text = label(&mut session, root, "", rules.iter().copied());
            label(&mut session, text, "ab ", []);
            let sides = [(LEFT, px(left)), (RIGHT, px(left / 2))];
            label(&mut session, text, "cde fgh", sides);
            label(&mut session, text, " ij", []);
            let doc = session.glyph_lines(text).unwrap();
            let doc = exact_scene::exgl::decode_base64(&doc).unwrap();
            let tops = doc.lines.iter().map(|l| [l.origin_y, l.baseline, l.height]);
            (lines(&session, text), tops.collect::<Vec<_>>())
        });
        assert_eq!([plain.0.len(), padded.0.len()], [2, 2], "{rules:?}");
        assert_eq!(padded.1, plain.1, "{rules:?}");
        assert_eq!([padded.0[0][2], padded.0[1][0]], [('c', 56.), ('f', 0.)]);
        assert_eq!(padded.0[1][3], ('i', 68.));
    }
}

/// Justified text elsewhere on the page changes nothing for a text with padding, and a justified
/// line shares out only the space that the padding leaves.
#[test]
fn padding_counts_beside_and_in_justified_text() {
    let sides = [(LEFT, px(8)), (RIGHT, px(4))];
    let page = |align: Option<bool>| {
        let (mut session, root) = label_session();
        let justify = (P::TEXT_ALIGN, V::Keyword(4));
        if align == Some(false) {
            label(&mut session, root, "ab cd ef gh ij", [justify]);
        }
        let own = (align == Some(true)).then_some(justify);
        let text = label(&mut session, root, "", own);
        label(&mut session, text, "ab ", []);
        label(&mut session, text, "cd", sides);
        label(&mut session, text, " ef ghi", []);
        lines(&session, text)
    };
    let plain = page(None);
    let second = [('g', 0.), ('h', 16.), ('i', 32.)];
    let first = [0., 16., 56., 72., 108., 124.];
    let letters = ['a', 'b', 'c', 'd', 'e', 'f'];
    assert_eq!(
        plain[0],
        core::array::from_fn::<_, 6, _>(|i| (letters[i], first[i]))
    );
    assert_eq!(plain[1], second);
    assert_eq!(page(Some(false)), plain);
    // 165px less the 140px of the line, over two spaces.
    let wide = [0., 16., 68.5, 84.5, 133., 149.];
    let justified = page(Some(true));
    assert_eq!(
        justified[0],
        core::array::from_fn::<_, 6, _>(|i| (letters[i], wide[i]))
    );
    assert_eq!(justified[1], second);
}

/// The word fits and the padding after it does not, so the line ends before the space, where no break
/// is listed.
#[test]
fn a_balanced_text_can_end_a_line_before_the_space_of_a_padded_element() {
    let balance = (P::TEXT_WRAP_STYLE, V::Keyword(1));
    let broken = |words: &str, rules: &[_]| {
        let (mut session, root) = label_session();
        let text = label(&mut session, root, "", rules.iter().copied());
        label(&mut session, text, words, []);
        label(&mut session, text, " b", [(LEFT, px(24))]);
        let lines = lines(&session, text).into_iter();
        let words = lines.map(|line| line.into_iter().map(|(letter, _)| letter).collect());
        words.collect::<Vec<String>>()
    };
    assert_eq!(broken("abcdefghi", &[balance]), ["abcdefghi", "b"]);
    assert_eq!(broken("z z abcdefghi", &[]), ["zz", "abcdefghi", "b"]);
    assert_eq!(
        broken("z z abcdefghi", &[balance]),
        ["zz", "abcdefghi", "b"]
    );
}

#[test]
fn padding_follows_a_new_direction_of_the_text() {
    let page = |first, turns: &[_]| {
        let (mut session, root) = label_session();
        let direction = |of| (P::DIRECTION, V::Direction(of));
        let text = label(&mut session, root, "", [direction(first)]);
        label(&mut session, text, "a", []);
        let edges = [direction(Direction::Rtl), (RIGHT, px(6))];
        label(&mut session, text, "b", edges);
        for &turn in turns {
            let value = Some(StyleOperand::Value(V::Direction(turn)));
            session
                .turn(|t| t.set_style_value(text, P::DIRECTION, value))
                .unwrap();
        }
        lines(&session, text)
    };
    let [ltr, rtl] = [Direction::Ltr, Direction::Rtl];
    let right = page(rtl, &[]);
    assert_eq!(right, [[('a', 127.), ('b', 143.)]]);
    assert_eq!(page(ltr, &[rtl]), right);
    assert_eq!(page(rtl, &[ltr]), page(ltr, &[]));
}

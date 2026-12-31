//! A shaper whose glyphs show every text leaves none to the host's paragraph.
use super::{ellipsis::ONE_LINE, *};
use exact_core::style_ir::{Direction, StylePropId as P, StyleValue as V};
use exact_scene::exgl::ExglDocument;

/// Each glyph advances 16 points.
struct Every(DeterministicShaper);

impl Shaper for Every {
    fn shape(&mut self, req: &ShapeRequest<'_>) -> ShapedRun {
        self.0.shape(req)
    }
    fn metrics(&mut self, font: FontId) -> FontMetrics {
        self.0.metrics(font)
    }
    fn fallback(
        &mut self,
        text: &str,
        style: &FontStyle,
        lang: Lang,
    ) -> Vec<(Range<usize>, FontId)> {
        self.0.fallback(text, style, lang)
    }
    fn word_boundaries(&mut self, _: &str, _: Lang) -> Option<Segmentation> {
        None
    }
    fn capabilities(&self) -> ShaperCapabilities {
        self.0.capabilities()
    }
    fn shows_every_text(&self) -> bool {
        true
    }
}

fn shown(text: &str, rules: &[(P, V)]) -> ExglDocument {
    let (mut session, root) = label_session_with(Every(DeterministicShaper::default()));
    let slot = label(&mut session, root, text, rules.iter().copied());
    lines(&session, slot)
}

fn lines(session: &exact_core::CoreSession, slot: SlotId) -> ExglDocument {
    let wire = session.glyph_lines(slot).expect("lines of glyphs");
    exact_scene::exgl::decode_base64(&wire).unwrap()
}

#[test]
fn lines_with_room_between_them_keep_their_height() {
    let text = "One two three four five";
    let plain = shown(text, &[]);
    let open = shown(text, &[(P::LINE_HEIGHT, V::Length(!(4 * 64)))]);
    assert_eq!((plain.lines.len(), open.lines.len()), (3, 3));
    for (at, (open, plain)) in open.lines.iter().zip(&plain.lines).enumerate() {
        assert_eq!(open.origin_y, plain.origin_y + at as f32 * 4.);
        assert_eq!((open.height, open.baseline), (plain.height, plain.baseline));
    }
}

#[test]
fn a_text_has_room_only_between_the_lines_that_it_shows() {
    let height = |text: &str, rules: &[(P, V)]| {
        let (mut session, root) = label_session_with(Every(DeterministicShaper::default()));
        let slot = label(&mut session, root, text, rules.iter().copied());
        session.layout_output(slot).unwrap().rect.height
    };
    let room = (P::LINE_HEIGHT, V::Length(!(4 * 64)));
    let clamp = (P::LINE_CLAMP, V::Integer(2));
    let balance = (P::TEXT_WRAP_STYLE, V::Keyword(1));
    let line = height("One", &[]);
    let three = "One two three four five";
    assert_eq!(height("One", &[room]), line);
    assert_eq!(height(three, &[room]), 3 * line + 2 * 4 * 64);
    assert_eq!(height(three, &[room, balance]), 3 * line + 2 * 4 * 64);
    assert_eq!(height(three, &[room, clamp]), 2 * line + 4 * 64);
}

#[test]
fn an_edited_text_with_room_has_the_lines_of_a_new_one() {
    let room = [(P::LINE_HEIGHT, V::Length(!(4 * 64)))];
    let (mut session, root) = label_session_with(Every(DeterministicShaper::default()));
    let slot = label(
        &mut session,
        root,
        "One two three four five six seven",
        room,
    );
    assert_eq!(lines(&session, slot).lines.len(), 4);
    for text in [
        "On two three four five six seven",
        "One and two three four five six seven",
        "Three four five six seven",
    ] {
        session.turn(|t| t.set_text(slot, text)).unwrap();
        assert_eq!(lines(&session, slot), shown(text, &room), "{text}");
    }
}

#[test]
fn a_line_is_cut_in_its_middle() {
    let check = |text: &str, extra: &[(P, V)], expected: &str| {
        let middle = (P::TEXT_OVERFLOW, V::Keyword(2));
        let rules = [&ONE_LINE[..2], &[middle], extra].concat();
        let document = shown(text, &rules);
        let line = &document.lines[0];
        let glyphs: Vec<_> = line.runs.iter().flat_map(|run| &run.glyphs).collect();
        let letters = glyphs
            .iter()
            .map(|it| char::from_u32(it.gid.into()).unwrap());
        assert_eq!(letters.collect::<String>(), expected);
        assert_eq!(document.source_text, text);
        assert_eq!(line.used, glyphs.len() as f32 * 16.);
        for (at, (glyph, letter)) in glyphs.iter().zip(expected.chars()).enumerate() {
            assert_eq!(glyph.x, line.origin_x + at as f32 * 16.);
            let source = &text[glyph.source_start as usize..glyph.source_end as usize];
            assert_eq!(source.chars().next(), Some(letter).filter(|it| *it != '…'));
        }
        line.origin_x
    };
    let width = |points| (P::WIDTH, V::Length(points * 64));
    let long = "abcdefghijklmnop";
    assert_eq!(check(long, &[], "abcd…lmnop"), 0.);
    assert_eq!(check("Coats", &[], "Coats"), 0.);
    assert_eq!(check(long, &[width(20)], "…"), 0.);
    assert_eq!(check(long, &[width(40)], "…p"), 0.);
    let rtl = (P::DIRECTION, V::Direction(Direction::Rtl));
    assert_eq!(check("אבגדהוזחטיכלמנסע", &[rtl], "עסנמ…הדגבא"), 5.);
}

#[test]
fn the_words_of_a_text_that_is_a_row_stand_as_its_item() {
    use exact_core::style_ir::{Align, Display, FlexDirection};
    let height = (P::MIN_HEIGHT, V::Length(44 * 64));
    let place = |rules: &[(P, V)]| {
        let document = shown("Item", rules);
        let [line] = &document.lines[..] else {
            panic!("{document:?}")
        };
        [line.origin_x, line.origin_y]
    };
    let flex = (P::DISPLAY, V::Display(Display::Flex));
    let middle = (P::ALIGN, V::Align(Align::Center));
    let line = shown("Item", &[]).lines[0].height;
    assert_eq!(place(&[flex, height]), [0., 0.]);
    // In the layout's units, which are 1/64 of a point.
    let half = ((44. - line) * 32.).floor() / 64.;
    assert_eq!(place(&[flex, height, middle]), [0., half]);
    let justified = |code| (P::JUSTIFY, V::Keyword(code));
    assert_eq!(place(&[flex, justified(3)]), [(165. - 64.) / 2., 0.]);
    assert_eq!(place(&[flex, justified(5)]), [165. - 64., 0.]);
    let column = (P::FLEX_DIRECTION, V::FlexDirection(FlexDirection::Column));
    let stands = place(&[flex, column, height, middle, justified(3)]);
    assert_eq!(stands, [(165. - 64.) / 2., half]);
}

#[test]
fn a_text_that_would_hyphenate_has_lines_of_glyphs() {
    let shaper = Rc::new(RefCell::new(Every(DeterministicShaper::default())));
    let driver = attach_shaper_with_label_breaks(driver_all_tier2(), shaper, Some(2)).unwrap();
    let mut session = exact_core::CoreSession::new(1);
    session.set_layout_driver(Some(driver));
    let space = Constraints::new(165 * 64, 600 * 64);
    let root = session
        .turn(|t| t.layout_node("", None, LayoutKind::Container, space, text_site([])))
        .unwrap();
    let slot = label(&mut session, root, "Item", [(P::HYPHENS, V::Keyword(2))]);
    assert!(session.glyph_lines(slot).is_some());
}

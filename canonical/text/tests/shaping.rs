//! The shaper against a browser that lays out the same font, and against itself where it says
//! that a text may be cut.
use exact_canonical_text::{Face, InterShaper};
use exact_layout::{
    BidiLevel, FeatureSetId, FontId, FontStyle, Lang, Script, ShapeRequest, ShapedRun, Shaper,
};
use exact_text_tables::script;
use std::ops::Range;

fn styled(weight: u16, size: f32) -> FontStyle {
    FontStyle {
        weight,
        size,
        ..FontStyle::default()
    }
}

fn shape(text: &str, style: &FontStyle, target: Range<usize>) -> ShapedRun {
    let mut shaper = InterShaper::default();
    let font = shaper.fallback(text, style, Lang(0))[0].1;
    let first = text.chars().find(|ch| ch.is_alphabetic()).unwrap_or(' ');
    let request = ShapeRequest {
        paragraph: text,
        shared: None,
        context: target.clone(),
        target,
        font,
        features: FeatureSetId(0),
        level: BidiLevel(0),
        script: Script(script(first) as u32),
        lang: Lang(0),
    };
    let run = shaper.shape(&request);
    assert!(request.accepts(&run), "{text}");
    run
}

fn width(run: &ShapedRun) -> f32 {
    run.glyphs.iter().map(|glyph| glyph.advance).sum()
}

/// Each row's text, our width of it and the browser's, for the weights `asked` gives.
fn rows(asked: impl Fn(u16) -> u16) -> Vec<(&'static str, f32, f32)> {
    let row = |row: &'static str| {
        let [weight, size, width_there, text] = row.splitn(4, '\t').collect::<Vec<_>>()[..] else {
            panic!("{row}")
        };
        let style = styled(asked(weight.parse().unwrap()), size.parse().unwrap());
        let run = shape(text, &style, 0..text.len());
        assert!(run.glyphs.iter().all(|glyph| glyph.id != 0), "{text}");
        (text, width(&run), width_there.parse().unwrap())
    };
    include_str!("widths.tsv")
        .lines()
        .skip(1)
        .map(row)
        .collect()
}

/// A browser rounds a width up to 1/64 of a pixel, and advances to a whole unit of the font.
const WITHIN: f32 = 0.05;

#[test]
fn texts_are_as_wide_as_in_a_browser() {
    let rows = rows(|weight| weight);
    assert_eq!(rows.len(), 90);
    for (text, here, there) in rows {
        assert!((here - there).abs() < WITHIN, "{text}: {here}, not {there}");
    }
}

#[test]
fn seeded_text_in_a_neighbouring_weight_is_refused() {
    let rows = rows(|weight| weight + 20);
    assert!(
        rows.iter()
            .any(|(_, here, there)| (here - there).abs() >= WITHIN)
    );
}

#[test]
fn a_text_cut_where_it_may_be_has_the_same_glyphs() {
    let text = "AVATAR Type -> f\u{301}e\u{301}, 10x20 office.";
    let style = styled(400, 17.);
    let whole = shape(text, &style, 0..text.len());
    let mut cuts = 0;
    let unsafe_at = whole.unsafe_to_break.as_ref().unwrap();
    for (at, glyph) in whole.glyphs.iter().enumerate().skip(1) {
        let cut = glyph.cluster as usize;
        if unsafe_at[at] || whole.glyphs[at - 1].cluster as usize == cut {
            continue;
        }
        cuts += 1;
        let before = shape(text, &style, 0..cut);
        let after = shape(text, &style, cut..text.len());
        let parts: Vec<_> = before.glyphs.iter().chain(&after.glyphs).collect();
        assert_eq!(
            parts,
            whole.glyphs.iter().collect::<Vec<_>>(),
            "cut at {cut}"
        );
    }
    assert!((10..text.len()).contains(&cuts), "{cuts} cuts");
}

#[test]
fn a_line_is_as_tall_as_in_a_browser() {
    let mut shaper = InterShaper::default();
    // Chrome 159 at one device pixel to a CSS pixel: a line-height of `normal`.
    for (size, tall) in [(12., 15.), (15., 19.), (17., 20.), (24., 29.), (34., 41.)] {
        let metrics = shaper.metrics(FontId(0).at_size(size));
        assert_eq!(metrics.ascent + metrics.descent + metrics.line_gap, tall);
    }
}

#[test]
fn an_index_holds_its_whole_face() {
    let mut shaper = InterShaper::default();
    let mut face = |font: FontId, weight: u16| {
        let style = FontStyle {
            font,
            ..styled(weight, 16.)
        };
        Face::of(shaper.fallback("a", &style, Lang(0))[0].1.0)
    };
    assert_eq!(face(FontId(0), 600).absent(), None);
    assert_ne!(face(FontId(0), 600), face(FontId(0), 700));
    let resolved = FontId(face(FontId(0), 600).index());
    assert_eq!(face(resolved, 400), face(FontId(0), 600));
    let absent = face(FontId::generic(2, true), 600).absent();
    assert_eq!(absent, Some("in a monospaced font"));
}

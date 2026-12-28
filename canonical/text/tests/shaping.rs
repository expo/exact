//! The shaper against a browser that lays out the same font, and against itself where it says
//! that a text may be cut.
use exact_canonical_text::{Face, InterShaper};
use exact_layout::{
    BidiLevel, DeterministicShaper, FeatureSetId, FontId, FontMetrics, FontStyle, Lang, Script,
    Segmentation, ShapeRequest, ShapedRun, Shaper, ShaperCapabilities,
};
use exact_text_tables::script;
use std::{cell::RefCell, ops::Range, rc::Rc};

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
fn digits_have_one_width_where_the_text_asks_for_it() {
    let mut shaper = InterShaper::default();
    let mut widths = |features| {
        let request = ShapeRequest {
            paragraph: "0123456789",
            shared: None,
            context: 0..10,
            target: 0..10,
            font: FontId(0),
            features,
            level: BidiLevel(0),
            script: Script(0),
            lang: Lang(0),
        };
        let mut widths = shaper
            .shape(&request)
            .glyphs
            .iter()
            .map(|digit| digit.advance)
            .collect::<Vec<_>>();
        widths.sort_by(f32::total_cmp);
        widths.dedup();
        widths.len()
    };
    assert_eq!(widths(FeatureSetId::TABULAR), 1);
    // A plan of the one is not the other's.
    assert!(widths(FeatureSetId(0)) > 1);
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

/// A platform's shaper, whose one fallback font is number 7 of its catalogue.
struct Platform(Vec<ShapeRequest<'static>>);

impl Shaper for Platform {
    fn shape(&mut self, req: &ShapeRequest<'_>) -> ShapedRun {
        self.0.push(ShapeRequest {
            paragraph: "",
            shared: None,
            ..req.clone()
        });
        DeterministicShaper::default().shape(req)
    }

    fn metrics(&mut self, font: FontId) -> FontMetrics {
        DeterministicShaper { em: font.size() }.metrics(font)
    }

    fn primary(&mut self, style: &FontStyle) -> FontId {
        FontId(3).at_size(style.size)
    }

    fn fallback(&mut self, text: &str, style: &FontStyle, _: Lang) -> Vec<(Range<usize>, FontId)> {
        vec![(0..text.len(), FontId(7).at_size(style.size))]
    }

    fn word_boundaries(&mut self, _: &str, _: Lang) -> Option<Segmentation> {
        None
    }

    fn language(&mut self, _: &str) -> Lang {
        Lang(40)
    }

    fn capabilities(&self) -> ShaperCapabilities {
        DeterministicShaper::default().capabilities()
    }
}

#[test]
fn the_platforms_fonts_stand_in_for_what_the_bundled_one_does_not_have() {
    let platform = Rc::new(RefCell::new(Platform(vec![])));
    let mut shaper = InterShaper::with_platform(platform.clone());
    let style = styled(700, 20.);
    let mut parts = |text: &str, style: &FontStyle| {
        let parts = shaper.fallback(text, style, Lang(0)).into_iter();
        let parts = parts.map(|(range, font)| (text[range].to_owned(), Face::of(font.0)));
        parts.collect::<Vec<_>>()
    };
    let (ours, theirs) = (Face::of(700), Face::lent(7));
    let row = |parts: &[(&str, Face)]| {
        let own = parts.iter().map(|(text, face)| (text.to_string(), *face));
        own.collect::<Vec<_>>()
    };
    assert_eq!(parts("all “plain”", &style), row(&[("all “plain”", ours)]));
    // Spaces and joiners stay with what is before them, and a character that is to look like an
    // emoji is not the bundled font's.
    assert_eq!(
        parts("a 日本 語, b ❤\u{fe0f}1\u{fe0f}\u{20e3}", &style),
        row(&[
            ("a ", ours),
            ("日本 語", theirs),
            (", b ", ours),
            ("❤\u{fe0f}1\u{fe0f}\u{20e3}", theirs)
        ])
    );
    let italic = FontStyle {
        font: FontId::generic(0, true),
        ..style.clone()
    };
    assert_eq!(parts("slanted", &italic), row(&[("slanted", theirs)]));
    assert_eq!(
        shaper.primary(&italic),
        FontId(Face::lent(3).index()).at_size(20.)
    );

    let font = shaper.fallback("日", &style, Lang(0))[0].1;
    let request = ShapeRequest {
        paragraph: "日",
        shared: None,
        context: 0..3,
        target: 0..3,
        font,
        features: FeatureSetId(0),
        level: BidiLevel(0),
        script: Script(0),
        lang: shaper.language("ja"),
    };
    assert_eq!(shaper.shape(&request).font, font);
    // The platform is asked by its own numbers.
    let asked = &platform.borrow().0[0];
    assert_eq!((asked.font, asked.lang), (FontId(7).at_size(20.), Lang(40)));
}

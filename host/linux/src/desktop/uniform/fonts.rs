//! The desktop's fonts, for what the renderer's own do not have (LLP 1172.023.007 D4). Pango chooses
//! them and shapes text in them, and Cairo gives the outlines of their letters.
use super::uniform::{Drawn, LetterKey, Picture};
use exact_layout::{
    FeatureSetId, FontId, FontMetrics, FontStyle, Glyph, Lang, Segmentation, ShapeRequest,
    ShapedRun, Shaper, ShaperCapabilities,
};
use exact_uniform_text::{BundledShaper, Face};
use exact_vector::record::Seg;
use pangocairo::{
    cairo,
    pango::{self, prelude::*},
    prelude::*,
};
use std::{cell::RefCell, collections::HashMap, ops::Range, rc::Rc};

/// How much larger than its text a letter with colours of its own is drawn, and the most pixels it has
/// across. The renderer makes it as small as the screen shows it.
const LARGER: f32 = 4.;
const LARGEST: f32 = 256.;
/// What a scene has for a glyph that draws nothing.
const EMPTY: u16 = u16::MAX;

thread_local! {
    /// Those of the thread that has the engine, which numbers them.
    static FONTS: Rc<RefCell<Fonts>> = Rc::new(RefCell::new(Fonts::new()));
}

/// Shapes in the renderer's fonts, and in the desktop's what those do not have.
pub fn shaper() -> BundledShaper {
    BundledShaper::with_platform(FONTS.with(Clone::clone))
}

/// Draws a letter of one of the desktop's fonts.
pub fn letter(key: LetterKey) -> Option<Drawn> {
    FONTS.with(|fonts| fonts.borrow_mut().draw(key))
}

struct Fonts {
    context: pango::Context,
    /// Each font by its number, as Pango describes it without a size, and those that were loaded by
    /// their numbers and the bits of their sizes.
    faces: Vec<pango::FontDescription>,
    numbers: HashMap<pango::FontDescription, u32>,
    loaded: HashMap<(u32, u32), pango::Font>,
    languages: Vec<pango::Language>,
}

fn px(units: i32) -> f32 {
    units as f32 / pango::SCALE as f32
}

fn sized(mut font: pango::FontDescription, size: f32) -> pango::FontDescription {
    font.set_absolute_size(f64::from(size) * f64::from(pango::SCALE));
    font
}

/// What Pango calls the font that a style asks for, but for its size.
fn asked(style: &FontStyle) -> pango::FontDescription {
    let mut font = pango::FontDescription::new();
    let (family, italic) = match (style.font.generic_spec(), style.font.custom_stack_spec()) {
        (_, Some((stack, italic))) => (crate::shaped::stack(stack), italic),
        (Some((1, italic)), _) => (Some("serif".into()), italic),
        (Some((2, italic)), _) => (Some("monospace".into()), italic),
        (Some((_, italic)), _) => (None, italic),
        _ => (None, false),
    };
    font.set_family(family.as_deref().unwrap_or("sans-serif"));
    font.set_weight(crate::shaped::weight(style.weight));
    if italic {
        font.set_style(pango::Style::Italic);
    }
    font
}

impl Fonts {
    fn new() -> Self {
        let context = pangocairo::FontMap::new().create_context();
        let mut options = cairo::FontOptions::new().expect("font options");
        // Text has the same places at each size, so that a page is as wide on every screen.
        options.set_hint_style(cairo::HintStyle::None);
        options.set_hint_metrics(cairo::HintMetrics::Off);
        pangocairo::functions::context_set_font_options(&context, Some(&options));
        context.set_round_glyph_positions(false);
        Self {
            context,
            faces: vec![],
            numbers: HashMap::new(),
            loaded: HashMap::new(),
            languages: vec![],
        }
    }

    /// The number of a font that Pango loaded at a size.
    fn number(&mut self, font: pango::Font, size: f32) -> u32 {
        let mut face = font.describe();
        face.unset_fields(pango::FontMask::SIZE);
        let next = self.faces.len() as u32;
        let number = *self.numbers.entry(face.clone()).or_insert(next);
        if number == next {
            self.faces.push(face);
        }
        self.loaded.entry((number, size.to_bits())).or_insert(font);
        number
    }

    fn font(&mut self, number: u32, size: f32) -> Option<pango::Font> {
        let key = (number, size.to_bits());
        if let Some(font) = self.loaded.get(&key) {
            return Some(font.clone());
        }
        let face = sized(self.faces.get(number as usize)?.clone(), size);
        let font = self.context.load_font(&face)?;
        self.loaded.insert(key, font.clone());
        Some(font)
    }

    /// The parts of `range` that one font has, in the order of the text. With `features`, all of it is
    /// in `font`, and without them each character is in a font that has it.
    fn items(
        &self,
        text: &str,
        range: Range<usize>,
        font: &pango::FontDescription,
        features: Option<FeatureSetId>,
        (lang, rtl): (Lang, bool),
    ) -> Vec<pango::Item> {
        let attributes = pango::AttrList::new();
        attributes.insert(pango::AttrFontDesc::new(font));
        attributes.insert(pango::AttrInt::new_fallback(features.is_none()));
        let named = [
            (FeatureSetId::SPACED, "liga=0,clig=0"),
            (FeatureSetId::TABULAR, "tnum=1"),
        ];
        let named = named.map(|(set, name)| features.filter(|all| all.has(set)).map(|_| name));
        let named: Vec<&str> = named.into_iter().flatten().collect();
        if !named.is_empty() {
            attributes.insert(pango::AttrFontFeatures::new(&named.join(",")));
        }
        let known = (lang.0 as usize).checked_sub(1);
        if let Some(language) = known.and_then(|at| self.languages.get(at)) {
            attributes.insert(pango::AttrLanguage::new(language));
        }
        let direction = match rtl {
            true => pango::Direction::Rtl,
            false => pango::Direction::Ltr,
        };
        let (start, length) = (range.start as i32, range.len() as i32);
        pango::itemize_with_base_dir(
            &self.context,
            direction,
            text,
            start,
            length,
            &attributes,
            None,
        )
    }

    fn draw(&mut self, key: LetterKey) -> Option<Drawn> {
        if key.glyph == EMPTY {
            return Some(Drawn::Form(vec![]));
        }
        let (number, size) = (Face::of(key.face).platform()?, f32::from_bits(key.size));
        let glyph = [cairo::Glyph::new(key.glyph.into(), 0., 0.)];
        let scaled =
            |font: pango::Font| font.dynamic_cast::<pangocairo::Font>().ok()?.scaled_font();
        let edge = (size * LARGER).min(LARGEST);
        let large = scaled(self.font(number, edge)?)?;
        let extents = large.glyph_extents(&glyph);
        let (left, top) = (extents.x_bearing().floor(), extents.y_bearing().floor());
        let far = |from: f64, bearing: f64, side: f64| (bearing + side).ceil() - from;
        let across = far(left, extents.x_bearing(), extents.width());
        let down = far(top, extents.y_bearing(), extents.height());
        if across < 1. || down < 1. {
            return Some(Drawn::Form(vec![]));
        }
        let (width, height) = (across as i32, down as i32);
        let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).ok()?;
        {
            let cairo = cairo::Context::new(&surface).ok()?;
            cairo.translate(-left, -top);
            cairo.set_scaled_font(&large);
            cairo.show_glyphs(&glyph).ok()?;
        }
        let stride = surface.stride() as usize;
        let data = surface.data().ok()?;
        let rows = data.chunks(stride).map(|row| &row[..width as usize * 4]);
        // The text's colour is black here, so a letter that is not has colours of its own.
        let coloured = rows.clone().any(|row| {
            let mut pixels = row.chunks_exact(4);
            pixels.any(|pixel| u32::from_ne_bytes(pixel.try_into().unwrap()) & 0x00ff_ffff != 0)
        });
        if coloured {
            let pixels = rows.flat_map(|row| row.chunks_exact(4)).flat_map(|pixel| {
                let [alpha, red, green, blue] =
                    u32::from_ne_bytes(pixel.try_into().unwrap()).to_be_bytes();
                [red, green, blue, alpha]
            });
            let pixels = pixels.collect::<Vec<u8>>().into();
            let picture = Picture::from_premultiplied([width as u32, height as u32], pixels);
            let edges = [left, top, left + across, top + down];
            let edges = edges.map(|side| side as f32 * size / edge);
            return Some(Drawn::Picture(picture, edges));
        }
        drop(data);
        let cairo = cairo::Context::new(&surface).ok()?;
        cairo.set_scaled_font(&scaled(self.font(number, size)?)?);
        cairo.glyph_path(&glyph);
        let path = cairo.copy_path().ok()?;
        let point = |(x, y): (f64, f64)| (x as f32, y as f32);
        let form = path.iter().map(|part| match part {
            cairo::PathSegment::MoveTo(to) => {
                let (x, y) = point(to);
                Seg::Move(x, y)
            }
            cairo::PathSegment::LineTo(to) => {
                let (x, y) = point(to);
                Seg::Line(x, y)
            }
            cairo::PathSegment::CurveTo(a, b, to) => {
                let ([a, b], (x, y)) = ([a, b].map(point), point(to));
                Seg::Cubic(a.0, a.1, b.0, b.1, x, y)
            }
            cairo::PathSegment::ClosePath => Seg::Close,
        });
        Some(Drawn::Form(form.collect()))
    }
}

impl Shaper for Fonts {
    fn shape(&mut self, req: &ShapeRequest<'_>) -> ShapedRun {
        let (number, size) = (req.font.0, req.font.size());
        let mut glyphs = vec![];
        let face = self.faces.get(number as usize).cloned();
        if let Some(face) = face.filter(|_| req.is_valid() && !req.target.is_empty()) {
            let start = req.context.start;
            let context = &req.paragraph[req.context.clone()];
            let target = req.target.start - start..req.target.end - start;
            let rtl = req.level.0 & 1 == 1;
            let face = sized(face, size);
            let mut items = self.items(context, target, &face, Some(req.features), (req.lang, rtl));
            if rtl {
                items.reverse();
            }
            for item in items {
                let from = item.offset() as usize;
                let text = &context[from..from + item.length() as usize];
                let mut shaped = pango::GlyphString::new();
                pango::shape_full(text, Some(context), item.analysis(), &mut shaped);
                let clusters = shaped.log_clusters().iter();
                glyphs.extend(shaped.glyph_info().iter().zip(clusters).map(|(info, at)| {
                    let geometry = info.geometry();
                    Glyph {
                        id: match info.glyph() {
                            id if id < u32::from(EMPTY) => id,
                            pango::GLYPH_EMPTY => EMPTY.into(),
                            // A letter that no font has.
                            _ => 0,
                        },
                        advance: px(geometry.width()),
                        x_offset: px(geometry.x_offset()),
                        y_offset: -px(geometry.y_offset()),
                        cluster: (start + from + *at as usize) as u32,
                    }
                }));
            }
        }
        ShapedRun {
            glyphs: glyphs.into(),
            font: req.font,
            unsafe_to_break: None,
            unsafe_to_concat: None,
        }
    }

    fn metrics(&mut self, font: FontId) -> FontMetrics {
        let metrics = self.font(font.0, font.size()).map(|it| it.metrics(None));
        // As the renderer's own fonts, in whole pixels.
        let whole = |units: i32| (px(units) + 0.5).floor();
        let (ascent, descent) = metrics.map_or((font.size().round(), 0.), |metrics| {
            (whole(metrics.ascent()), whole(metrics.descent()))
        });
        FontMetrics {
            ascent,
            descent,
            line_gap: 0.,
            x_height: ascent / 2.,
            alphabetic_baseline: 0.,
            ideographic_baseline: -descent,
            hanging_baseline: ascent,
        }
    }

    fn primary(&mut self, style: &FontStyle) -> FontId {
        let font = self.context.load_font(&sized(asked(style), style.size));
        let number = font.map_or(0, |font| self.number(font, style.size));
        FontId(number).at_size(style.size)
    }

    fn fallback(
        &mut self,
        text: &str,
        style: &FontStyle,
        lang: Lang,
    ) -> Vec<(Range<usize>, FontId)> {
        if text.is_empty() {
            return vec![];
        }
        let asked = sized(asked(style), style.size);
        let items = self.items(text, 0..text.len(), &asked, None, (lang, false));
        let mut parts: Vec<(Range<usize>, FontId)> = vec![];
        for item in items {
            let start = item.offset() as usize;
            let end = start + item.length() as usize;
            let number = self.number(item.analysis().font(), style.size);
            let font = FontId(number).at_size(style.size);
            match parts.last_mut().filter(|(_, last)| *last == font) {
                Some((part, _)) => part.end = end,
                None => parts.push((start..end, font)),
            }
        }
        parts
    }

    fn word_boundaries(&mut self, _: &str, _: Lang) -> Option<Segmentation> {
        None
    }

    fn language(&mut self, tag: &str) -> Lang {
        let language = pango::Language::from_string(tag);
        let known = self.languages.iter().position(|it| *it == language);
        let at = known.unwrap_or_else(|| {
            self.languages.push(language);
            self.languages.len() - 1
        });
        Lang(at as u32 + 1)
    }

    fn capabilities(&self) -> ShaperCapabilities {
        ShaperCapabilities {
            range_in_context: true,
            unsafe_to_break: false,
            unsafe_to_concat: false,
        }
    }
}

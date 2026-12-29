//! The system's fonts, for what the renderer's own do not have (LLP 1172.023.007 D4). DirectWrite chooses
//! them and gives their files, and the renderer's shaper reads those as it does its own. A safety comment
//! names what a block relies on: interface pointers are the `windows` crate's reference-counted wrappers,
//! so an object lives while a Rust value holds it.
#![allow(unsafe_code)]
use exact_layout::{
    FeatureSetId, FontId, FontMetrics, FontStyle, Glyph, Lang, Segmentation, ShapeRequest,
    ShapedRun, Shaper, ShaperCapabilities,
};
use exact_uniform::{Drawn, LetterKey, Picture};
use exact_uniform_text::{ANYWHERE, BundledShaper, Face as Named, Line, Mask, Rule, fill};
use exact_vector::record::Seg;
use harfrust::{
    Direction, Feature, Language, ShapeOptions, ShaperData, ShaperInstance, Tag, UnicodeBuffer,
};
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    color::{Brush, ColorGlyphFormat, ColorPainter, CompositeMode, Transform},
    instance::{Location, Size},
    outline::{DrawSettings, OutlinePen},
    raw::{TableProvider, types::BoundingBox},
};
use std::{cell::RefCell, collections::HashMap, ops::Range, rc::Rc};
use windows::{
    Win32::Graphics::DirectWrite::*,
    core::{BOOL, HSTRING, Interface, PCWSTR, Result, implement},
};

/// How much larger than its text a letter with colours of its own is drawn, and the most pixels it has
/// across. The renderer makes it as small as the screen shows it.
const LARGER: f32 = 4.;
const LARGEST: f32 = 256.;
/// How far a font that has no italic leans, as DirectWrite has it.
const LEAN: f32 = 20. * std::f32::consts::PI / 180.;

thread_local! {
    /// Those of the thread that has the engine, which numbers them.
    static FONTS: Rc<RefCell<Fonts>> = Rc::new(RefCell::new(Fonts::new()));
}

/// Shapes in the renderer's fonts, and in the system's what those do not have.
pub fn shaper() -> BundledShaper {
    BundledShaper::with_platform(FONTS.with(Clone::clone))
}

/// Draws a letter of one of the system's fonts.
pub fn letter(key: LetterKey) -> Option<Drawn> {
    FONTS.with(|fonts| fonts.borrow().draw(key))
}

/// The name of a font's file, which font in it, and what the system does to the letters.
type Key = (Vec<u8>, u32, i32, Vec<(u32, u32)>);

/// A font of the system, whose file stays mapped until the program ends.
struct Face {
    font: FontRef<'static>,
    data: ShaperData,
    axes: Vec<(Tag, f32)>,
    units: f32,
    leans: bool,
}

struct Fonts {
    /// None where the system has no DirectWrite of its own, which no Windows since 8.1 lacks.
    system: Option<(IDWriteFontCollection, IDWriteFontFallback)>,
    faces: Vec<Face>,
    numbers: HashMap<Key, Option<u32>>,
    languages: Vec<String>,
}

/// The family, weight and slant that a style asks for.
fn asked(style: &FontStyle) -> (PCWSTR, u16, bool) {
    use windows::core::w;
    let (family, italic) = match (style.font.generic_spec(), style.font.custom_stack_spec()) {
        (Some((1, italic)), _) => (w!("Georgia"), italic),
        (Some((2, italic)), _) => (w!("Consolas"), italic),
        (Some((_, italic)), _) | (_, Some((_, italic))) => (w!("Segoe UI"), italic),
        _ => (w!("Segoe UI"), false),
    };
    (family, style.weight, italic)
}

fn slant(italic: bool) -> DWRITE_FONT_STYLE {
    match italic {
        true => DWRITE_FONT_STYLE_ITALIC,
        false => DWRITE_FONT_STYLE_NORMAL,
    }
}

impl Fonts {
    fn new() -> Self {
        let open = || -> Result<_> {
            // SAFETY: Calls on live objects, whose results go to locals.
            unsafe {
                let factory: IDWriteFactory2 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
                let mut fonts = None;
                factory.GetSystemFontCollection(&mut fonts, false)?;
                Ok((fonts.unwrap(), factory.GetSystemFontFallback()?))
            }
        };
        let system = open();
        if let Err(why) = &system {
            eprintln!("Windows gives no fonts: {why}");
        }
        Self {
            system: system.ok(),
            faces: vec![],
            numbers: HashMap::new(),
            languages: vec![],
        }
    }

    /// The number of a font, or none if its file cannot be read.
    fn number(&mut self, font: &IDWriteFont) -> Option<u32> {
        // SAFETY: Calls on live objects.
        let face = unsafe { font.CreateFontFace() }.ok()?;
        let (key, file) = described(&face).ok()?;
        if let Some(known) = self.numbers.get(&key) {
            return *known;
        }
        let read = || {
            let data = mapped(&file).ok()?;
            let font = FontRef::from_index(data, key.1).ok()?;
            let units = font.head().ok()?.units_per_em();
            Some(Face {
                data: ShaperData::new(&font),
                font,
                axes: (key.3.iter())
                    .map(|&(tag, value)| (Tag::from_u32(tag), f32::from_bits(value)))
                    .collect(),
                units: units.into(),
                leans: key.2 & DWRITE_FONT_SIMULATIONS_OBLIQUE.0 != 0,
            })
        };
        let number = read().map(|face| {
            self.faces.push(face);
            self.faces.len() as u32 - 1
        });
        self.numbers.insert(key, number);
        number
    }

    fn named(&mut self, style: &FontStyle) -> Option<u32> {
        let (family, weight, italic) = asked(style);
        let (fonts, _) = self.system.as_ref()?;
        let find = || -> Result<Option<IDWriteFont>> {
            let (mut at, mut there) = (0, BOOL::default());
            // SAFETY: Calls on live objects, whose results go to locals, with names that end in a zero.
            unsafe {
                fonts.FindFamilyName(family, &mut at, &mut there)?;
                if !there.as_bool() {
                    return Ok(None);
                }
                let family = fonts.GetFontFamily(at)?;
                let weight = DWRITE_FONT_WEIGHT(weight.into());
                let stretch = DWRITE_FONT_STRETCH_NORMAL;
                let font = family.GetFirstMatchingFont(weight, stretch, slant(italic));
                font.map(Some)
            }
        };
        let font = find().ok()??;
        self.number(&font)
    }

    fn draw(&self, key: LetterKey) -> Option<Drawn> {
        let number = Named::of(key.face).platform()?;
        let face = self.faces.get(number as usize)?;
        let (glyph, size) = (GlyphId::from(key.glyph), f32::from_bits(key.size));
        coloured(face, glyph, size).or_else(|| face.form(glyph, size).map(Drawn::Form))
    }
}

/// The pen of an outline, which goes up where the page goes down.
struct Form {
    out: Vec<Seg>,
    at: [f32; 2],
    lean: f32,
}

impl Form {
    fn point(&self, x: f32, y: f32) -> [f32; 2] {
        [x + y * self.lean, -y]
    }
}

impl OutlinePen for Form {
    fn move_to(&mut self, x: f32, y: f32) {
        self.at = self.point(x, y);
        self.out.push(Seg::Move(self.at[0], self.at[1]));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.at = self.point(x, y);
        self.out.push(Seg::Line(self.at[0], self.at[1]));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (from, by, to) = (self.at, self.point(cx, cy), self.point(x, y));
        let near = |end: [f32; 2]| [0, 1].map(|at| end[at] + (by[at] - end[at]) * 2. / 3.);
        let ([ax, ay], [bx, by]) = (near(from), near(to));
        self.out.push(Seg::Cubic(ax, ay, bx, by, to[0], to[1]));
        self.at = to;
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let [a, b, to] = [(ax, ay), (bx, by), (x, y)].map(|(x, y)| self.point(x, y));
        self.out
            .push(Seg::Cubic(a[0], a[1], b[0], b[1], to[0], to[1]));
        self.at = to;
    }

    fn close(&mut self) {
        self.out.push(Seg::Close);
    }
}

/// The lines around a form, each curve in a few steps.
fn lines(form: &[Seg]) -> Vec<Line> {
    const STEPS: u32 = 8;
    let (mut start, mut at, mut out) = ([0f64; 2], [0f64; 2], vec![]);
    let mut line = |at: &mut [f64; 2], to: [f64; 2]| {
        out.extend(Line::between(std::mem::replace(at, to), to));
    };
    let point = |x: f32, y: f32| [f64::from(x), f64::from(y)];
    for part in form {
        match *part {
            Seg::Move(x, y) => (start, at) = (point(x, y), point(x, y)),
            Seg::Line(x, y) => line(&mut at, point(x, y)),
            Seg::Cubic(ax, ay, bx, by, x, y) => {
                let ends = [at, point(ax, ay), point(bx, by), point(x, y)];
                for step in 1..=STEPS {
                    let t = f64::from(step) / f64::from(STEPS);
                    let u = 1. - t;
                    let parts = [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t];
                    let mix = |at: usize| (0..4).map(|nth| parts[nth] * ends[nth][at]).sum();
                    line(&mut at, [mix(0), mix(1)]);
                }
            }
            Seg::Close => line(&mut at, start),
        }
    }
    out
}

/// The flat layers of a letter, the lowest first: each a glyph, and its colour's place in the palette.
#[derive(Default)]
struct Layers(Vec<(GlyphId, u16, f32)>);

impl ColorPainter for Layers {
    fn fill_glyph(&mut self, glyph: GlyphId, _: Option<Transform>, brush: Brush<'_>) {
        if let Brush::Solid {
            palette_index,
            alpha,
        } = brush
        {
            self.0.push((glyph, palette_index, alpha));
        }
    }

    // Layers of this kind have no more than that.
    fn push_transform(&mut self, _: Transform) {}
    fn pop_transform(&mut self) {}
    fn push_clip_glyph(&mut self, _: GlyphId) {}
    fn push_clip_box(&mut self, _: BoundingBox<f32>) {}
    fn pop_clip(&mut self) {}
    fn fill(&mut self, _: Brush<'_>) {}
    fn push_layer(&mut self, _: CompositeMode) {}
}

/// A letter that has colours of its own, in flat layers (<https://learn.microsoft.com/typography/opentype/spec/colr>).
fn coloured(face: &Face, glyph: GlyphId, size: f32) -> Option<Drawn> {
    let letters = face.font.color_glyphs();
    let letter = letters.get_with_format(glyph, ColorGlyphFormat::ColrV0)?;
    let mut layers = Layers::default();
    letter.paint(&Location::default(), &mut layers).ok()?;
    let palettes = face.font.color_palettes();
    let palette = palettes.get(0)?;
    let edge = (size * LARGER).min(LARGEST);
    let masks: Vec<(Mask, [f32; 4])> = (layers.0.iter())
        .filter_map(|&(glyph, colour, alpha)| {
            let form = face.form(glyph, edge)?;
            let mask = fill(&lines(&form), Rule::NonZero, ANYWHERE)?;
            // What is not in the palette has the colour of the text.
            let colour = palette.colors().get(usize::from(colour));
            let colour = colour.map_or([0, 0, 0, 255], |it| [it.red, it.green, it.blue, it.alpha]);
            let [red, green, blue, opaque] = colour.map(|part| f32::from(part) / 255.);
            Some((mask, [red, green, blue, opaque * alpha]))
        })
        .collect();
    let ends = |(mask, _): &(Mask, _)| {
        let (width, height) = (mask.width as i32, mask.height as i32);
        [mask.left, mask.top, mask.left + width, mask.top + height]
    };
    let around = |a: [i32; 4], b: [i32; 4]| {
        let (low, high) = (|at: usize| a[at].min(b[at]), |at: usize| a[at].max(b[at]));
        [low(0), low(1), high(2), high(3)]
    };
    let [left, top, right, bottom] = masks.iter().map(ends).reduce(around)?;
    let (width, height) = ((right - left) as usize, (bottom - top) as usize);
    let mut pixels = vec![[0f32; 4]; width * height];
    for (mask, [red, green, blue, opaque]) in &masks {
        let across = mask.width as usize;
        for (y, line) in mask.coverage.chunks(across).enumerate() {
            let row = (y + (mask.top - top) as usize) * width + (mask.left - left) as usize;
            for (pixel, cover) in pixels[row..row + across].iter_mut().zip(line) {
                let alpha = opaque * f32::from(*cover) / 255.;
                let over = [*red, *green, *blue, 1.];
                *pixel = std::array::from_fn(|at| over[at] * alpha + pixel[at] * (1. - alpha));
            }
        }
    }
    let bytes = pixels.iter().flatten();
    let bytes: Vec<u8> = bytes.map(|part| (part * 255.).round() as u8).collect();
    let picture = Picture::from_premultiplied([width as u32, height as u32], bytes.into());
    let edges = [left, top, right, bottom].map(|side| side as f32 * size / edge);
    Some(Drawn::Picture(picture, edges))
}

impl Face {
    fn place(&self) -> Location {
        self.font.axes().location(self.axes.iter().copied())
    }

    fn form(&self, glyph: GlyphId, size: f32) -> Option<Vec<Seg>> {
        let mut form = Form {
            out: vec![],
            at: [0.; 2],
            lean: if self.leans { LEAN.tan() } else { 0. },
        };
        // A space has no outline.
        if let Some(outline) = self.font.outline_glyphs().get(glyph) {
            let place = self.place();
            let settings = DrawSettings::unhinted(Size::new(size), &place);
            outline.draw(settings, &mut form).ok()?;
        }
        Some(form.out)
    }
}

/// What tells a font from others, and its file.
fn described(face: &IDWriteFontFace) -> Result<(Key, IDWriteFontFile)> {
    // SAFETY: Calls on live objects, whose results go to locals. The name of a file is as long as it says and
    // lives as long as the file.
    unsafe {
        let (mut count, mut files) = (1, [None]);
        face.GetFiles(&mut count, Some(files.as_mut_ptr()))?;
        let [file] = files;
        let file = file.ok_or(windows::core::Error::empty())?;
        let (mut name, mut length) = (std::ptr::null_mut(), 0);
        file.GetReferenceKey(&mut name, &mut length)?;
        let name = std::slice::from_raw_parts(name.cast::<u8>(), length as usize).to_vec();
        let mut axes = vec![];
        if let Ok(face) = face.cast::<IDWriteFontFace5>()
            && face.HasVariations().as_bool()
        {
            axes = vec![DWRITE_FONT_AXIS_VALUE::default(); face.GetFontAxisValueCount() as usize];
            face.GetFontAxisValues(&mut axes)?;
        }
        // DirectWrite has the letters of a tag in the other order.
        let axes = axes
            .iter()
            .map(|axis| (axis.axisTag.0.swap_bytes(), axis.value.to_bits()));
        let key = (
            name,
            face.GetIndex(),
            face.GetSimulations().0,
            axes.collect(),
        );
        Ok((key, file))
    }
}

/// The bytes of a font's file, which the system maps.
fn mapped(file: &IDWriteFontFile) -> Result<&'static [u8]> {
    // SAFETY: Calls on live objects, whose results go to locals. The system gives as many bytes as the file has,
    // and they stay while the stream does and nobody releases them, which nothing here ever does.
    unsafe {
        let (mut name, mut length) = (std::ptr::null_mut(), 0);
        file.GetReferenceKey(&mut name, &mut length)?;
        let stream = file.GetLoader()?.CreateStreamFromKey(name, length)?;
        let size = stream.GetFileSize()?;
        let (mut bytes, mut context) = (std::ptr::null_mut(), std::ptr::null_mut());
        stream.ReadFileFragment(&mut bytes, 0, size, &mut context)?;
        std::mem::forget(stream);
        Ok(std::slice::from_raw_parts(bytes.cast(), size as usize))
    }
}

/// A text whose characters DirectWrite finds fonts for.
#[implement(IDWriteTextAnalysisSource)]
struct Asking {
    text: Vec<u16>,
    language: HSTRING,
}

#[allow(non_snake_case)]
impl IDWriteTextAnalysisSource_Impl for Asking_Impl {
    fn GetTextAtPosition(&self, at: u32, text: *mut *mut u16, length: *mut u32) -> Result<()> {
        let rest = self.text.get(at as usize..).unwrap_or_default();
        // SAFETY: The caller gives places for both, and reads the text while this lives.
        unsafe {
            *text = rest.as_ptr().cast_mut();
            *length = rest.len() as u32;
        }
        Ok(())
    }

    fn GetTextBeforePosition(&self, at: u32, text: *mut *mut u16, length: *mut u32) -> Result<()> {
        let before = self.text.get(..at as usize).unwrap_or_default();
        // SAFETY: As above.
        unsafe {
            *text = before.as_ptr().cast_mut();
            *length = before.len() as u32;
        }
        Ok(())
    }

    fn GetParagraphReadingDirection(&self) -> DWRITE_READING_DIRECTION {
        DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
    }

    fn GetLocaleName(&self, at: u32, length: *mut u32, name: *mut *mut u16) -> Result<()> {
        // SAFETY: As above.
        unsafe {
            *length = self.text.len() as u32 - at;
            *name = self.language.as_ptr().cast_mut();
        }
        Ok(())
    }

    fn GetNumberSubstitution(
        &self,
        at: u32,
        length: *mut u32,
        substitution: windows::core::OutRef<IDWriteNumberSubstitution>,
    ) -> Result<()> {
        // SAFETY: As above.
        unsafe { *length = self.text.len() as u32 - at };
        substitution.write(None)
    }
}

impl Shaper for Fonts {
    fn shape(&mut self, req: &ShapeRequest<'_>) -> ShapedRun {
        let mut glyphs = vec![];
        let face = self.faces.get(req.font.0 as usize);
        if let Some(face) = face.filter(|_| req.is_valid() && !req.target.is_empty()) {
            let mut buffer = UnicodeBuffer::new();
            for (at, ch) in req.paragraph[req.target.clone()].char_indices() {
                buffer.add(ch, (req.target.start + at) as u32);
            }
            buffer.set_direction(match req.level.0 & 1 == 1 {
                true => Direction::RightToLeft,
                false => Direction::LeftToRight,
            });
            let known = (req.lang.0 as usize).checked_sub(1);
            let known = known.and_then(|at| Language::new(self.languages.get(at)?));
            if let Some(language) = known {
                buffer.set_language(language);
            }
            buffer.guess_segment_properties();
            let named = [
                (FeatureSetId::SPACED, b"liga", 0),
                (FeatureSetId::SPACED, b"clig", 0),
                (FeatureSetId::TABULAR, b"tnum", 1),
            ];
            let named = named.into_iter().filter(|(set, ..)| req.features.has(*set));
            let features: Vec<Feature> = named
                .map(|(_, tag, value)| Feature::new(Tag::new(tag), value, ..))
                .collect();
            let instance = ShaperInstance::from_variations(&face.font, face.axes.iter().copied());
            let shaper = face
                .data
                .shaper(&face.font)
                .instance(Some(&instance))
                .build();
            let shaped = shaper.shape(buffer, ShapeOptions::new().features(&features));
            let px = |units: i32| units as f32 * req.font.size() / face.units;
            let places = shaped.glyph_positions();
            glyphs.extend(
                shaped
                    .glyph_infos()
                    .iter()
                    .zip(places)
                    .map(|(info, at)| Glyph {
                        id: info.glyph_id,
                        advance: px(at.x_advance),
                        x_offset: px(at.x_offset),
                        y_offset: px(at.y_offset),
                        cluster: info.cluster,
                    }),
            );
        }
        ShapedRun {
            glyphs: glyphs.into(),
            font: req.font,
            unsafe_to_break: None,
            unsafe_to_concat: None,
        }
    }

    fn metrics(&mut self, font: FontId) -> FontMetrics {
        let face = self.faces.get(font.0 as usize);
        let metrics = face.map(|it| it.font.metrics(Size::new(font.size()), &it.place()));
        // As the renderer's own fonts, in whole pixels.
        let whole = |extent: f32| (extent + 0.5).floor();
        let (ascent, descent) = metrics.map_or((font.size().round(), 0.), |metrics| {
            (whole(metrics.ascent), whole(-metrics.descent))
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
        FontId(self.named(style).unwrap_or(0)).at_size(style.size)
    }

    fn fallback(
        &mut self,
        text: &str,
        style: &FontStyle,
        lang: Lang,
    ) -> Vec<(Range<usize>, FontId)> {
        let primary = self.primary(style);
        let known = (lang.0 as usize).checked_sub(1);
        let language = known.and_then(|at| self.languages.get(at));
        let wide: Vec<u16> = text.encode_utf16().collect();
        let source: IDWriteTextAnalysisSource = Asking {
            text: wide.clone(),
            language: language.map_or("", |tag| tag).into(),
        }
        .into();
        let (family, weight, italic) = asked(style);
        let mut parts: Vec<(Range<usize>, FontId)> = vec![];
        let (mut at, mut start) = (0, 0);
        while at < wide.len() {
            let (mut length, mut font, mut scale) = (0, None, 1.);
            if let Some((fonts, fallback)) = &self.system {
                // SAFETY: Calls on live objects, whose results go to locals, with a name that ends in a zero.
                let found = unsafe {
                    fallback.MapCharacters(
                        &source,
                        at as u32,
                        (wide.len() - at) as u32,
                        fonts,
                        family,
                        DWRITE_FONT_WEIGHT(weight.into()),
                        slant(italic),
                        DWRITE_FONT_STRETCH_NORMAL,
                        &mut length,
                        &mut font,
                        &mut scale,
                    )
                };
                if found.is_err() {
                    length = 0;
                }
            }
            // The rest is in one font if the system says no more.
            let length = match length as usize {
                0 => wide.len() - at,
                length => length,
            };
            let mut units = 0;
            let bytes = text[start..].chars().take_while(|ch| {
                units += ch.len_utf16();
                units <= length
            });
            let end = start + bytes.map(char::len_utf8).sum::<usize>();
            let font = font.and_then(|font| self.number(&font));
            let font = font.map_or(primary, |number| FontId(number).at_size(style.size));
            match parts.last_mut().filter(|(_, last)| *last == font) {
                Some((part, _)) => part.end = end,
                None => parts.push((start..end, font)),
            }
            (at, start) = (at + length, end);
        }
        parts
    }

    fn word_boundaries(&mut self, _: &str, _: Lang) -> Option<Segmentation> {
        None
    }

    fn language(&mut self, tag: &str) -> Lang {
        let known = self.languages.iter().position(|it| it == tag);
        let at = known.unwrap_or_else(|| {
            self.languages.push(tag.into());
            self.languages.len() - 1
        });
        Lang(at as u32 + 1)
    }

    fn capabilities(&self) -> ShaperCapabilities {
        ShaperCapabilities {
            range_in_context: false,
            unsafe_to_break: false,
            unsafe_to_concat: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(font: FontId, weight: u16) -> FontStyle {
        FontStyle {
            font: font.at_size(16.),
            size: 16.,
            weight,
            ..Default::default()
        }
    }

    fn glyphs(fonts: &mut Fonts, text: &str, target: Range<usize>, font: FontId) -> Vec<Glyph> {
        let run = fonts.shape(&ShapeRequest {
            paragraph: text,
            shared: None,
            context: 0..text.len(),
            target,
            font,
            features: Default::default(),
            level: Default::default(),
            script: Default::default(),
            lang: Default::default(),
        });
        run.glyphs.into_vec()
    }

    #[test]
    fn the_system_has_a_font_for_each_script() {
        let mut fonts = Fonts::new();
        let text = "Hi 你好 नमस्ते สวัสดี 👋🏽";
        let parts = fonts.fallback(text, &style(FontId::generic(0, false), 400), Lang(0));
        let mut end = 0;
        for (part, font) in parts {
            assert_eq!(part.start, end);
            end = part.end;
            let shown = &text[part.clone()];
            let letters = glyphs(&mut fonts, text, part, font);
            assert!(
                !letters.is_empty() && letters.iter().all(|it| it.id != 0),
                "{shown:?}"
            );
        }
        assert_eq!(end, text.len());
    }

    #[test]
    fn a_letter_has_a_form_or_colours_of_its_own() {
        let mut fonts = Fonts::new();
        for (text, coloured) in [("g", false), ("👋", true)] {
            let parts = fonts.fallback(text, &style(FontId::generic(1, false), 400), Lang(0));
            let font = parts[0].1;
            let glyph = glyphs(&mut fonts, text, 0..text.len(), font)[0].id as u16;
            let key = LetterKey {
                face: Named::lent(font.0).index(),
                size: 16f32.to_bits(),
                glyph,
            };
            match fonts.draw(key) {
                Some(Drawn::Form(form)) => assert!(!coloured && form.len() > 4, "{text}"),
                Some(Drawn::Picture(_, [left, top, right, bottom])) => {
                    assert!(coloured, "{text}");
                    assert!(left < right && top < 0. && bottom > top && right < 32.);
                }
                None => panic!("{text} is not drawn"),
            }
        }
    }

    /// A weight between those that a font has files for comes from its axis.
    #[test]
    fn a_heavier_style_has_a_wider_letter() {
        let mut fonts = Fonts::new();
        let mut wide = |weight| {
            let font = fonts.primary(&style(FontId::generic(0, false), weight));
            glyphs(&mut fonts, "m", 0..1, font)[0].advance
        };
        assert!(wide(700) > wide(400));
    }
}

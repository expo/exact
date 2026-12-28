use crate::{Face, inter};
use exact_layout::{
    FeatureSetId, FontId, FontMetrics, FontStyle, Glyph, Lang, Segmentation, ShapeRequest,
    ShapedRun, Shaper, ShaperCapabilities,
};
use harfrust::{
    BufferFlags, Direction, Feature, Language, ShapeOptions, ShapePlan, ShaperData, ShaperInstance,
    Tag, UnicodeBuffer, script,
};
use skrifa::{FontRef, MetadataProvider, instance::Size};
use std::{cell::RefCell, collections::HashMap, ops::Range, rc::Rc};

/// The letters of the default font (LLP 1172.023.007 D4): Inter's open digits, and its round
/// quotes and commas. The last is for text that asks for digits of one width.
const LETTERS: [Feature; 3] = [
    everywhere(b"ss01"),
    everywhere(b"ss03"),
    everywhere(b"tnum"),
];

const fn everywhere(tag: &[u8; 4]) -> Feature {
    Feature {
        tag: Tag::new(tag),
        value: 1,
        start: 0,
        end: u32::MAX,
    }
}

/// What a shaping plan depends on besides the face: right-to-left, Latin, digits of one width, and
/// the language.
type PlanKey = (bool, bool, bool, Lang);

/// One face at one size.
struct Instance {
    variation: ShaperInstance,
    metrics: FontMetrics,
    plans: HashMap<PlanKey, ShapePlan>,
}

impl Instance {
    fn new(font: &FontRef, face: Face, size: f32) -> Self {
        let location = face.location(font, size);
        let metrics = font.metrics(Size::new(size), &location);
        // Browsers round a line's extents to whole pixels, and they are layout's oracle.
        let whole = |extent: f32| (extent + 0.5).floor();
        let (ascent, descent) = (whole(metrics.ascent), whole(-metrics.descent));
        Self {
            variation: ShaperInstance::from_coords(font, location.coords().iter().copied()),
            metrics: FontMetrics {
                ascent,
                descent,
                line_gap: whole(metrics.leading),
                x_height: metrics.x_height.unwrap_or(ascent / 2.),
                alphabetic_baseline: 0.,
                ideographic_baseline: -descent,
                hanging_baseline: ascent,
            },
            plans: HashMap::new(),
        }
    }
}

/// Shapes text in the bundled font. A platform's shaper, if there is one, shapes what that font does
/// not have, in fonts that [`Face::platform`] tells apart. Without one, a character that the font does
/// not hold keeps its place as glyph 0, which the renderer refuses by name.
pub struct InterShaper {
    font: FontRef<'static>,
    data: ShaperData,
    units_per_em: f32,
    instances: HashMap<FontId, Instance>,
    /// Each language by its tag, for this font and for the platform's.
    languages: Vec<(String, Language, Lang)>,
    platform: Option<Rc<RefCell<dyn Shaper>>>,
    buffer: UnicodeBuffer,
}

impl Default for InterShaper {
    fn default() -> Self {
        let font = inter();
        Self {
            data: ShaperData::new(&font),
            units_per_em: font
                .metrics(Size::unscaled(), skrifa::instance::LocationRef::default())
                .units_per_em
                .into(),
            font,
            instances: HashMap::new(),
            languages: vec![],
            platform: None,
            buffer: UnicodeBuffer::new(),
        }
    }
}

impl InterShaper {
    /// Shapes in the platform's fonts what the bundled one does not have.
    pub fn with_platform(platform: Rc<RefCell<dyn Shaper>>) -> Self {
        Self {
            platform: Some(platform),
            ..Self::default()
        }
    }

    /// The platform's own number for a language.
    fn theirs(&self, lang: Lang) -> Lang {
        let known = (lang.0 as usize)
            .checked_sub(1)
            .and_then(|at| self.languages.get(at));
        known.map_or(Lang(0), |(.., theirs)| *theirs)
    }

    /// Whether the bundled font draws `ch` before `next`. A character without ink, or one that
    /// joins others, has no font of its own.
    fn holds(&self, ch: char, next: Option<char>) -> Option<bool> {
        match (ch, next) {
            // The next character asks for an emoji (UTS #51 §1.4.3) or makes a keycap.
            (_, Some('\u{fe0f}' | '\u{20e3}')) => Some(false),
            ('\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}', _)
            | ('\u{fe00}'..='\u{fe0f}' | '\u{e0000}'..='\u{e01ef}', _) => None,
            _ if ch.is_whitespace() || ch.is_control() => None,
            _ => Some(self.font.charmap().map(ch).is_some()),
        }
    }

    fn instance(&mut self, font: FontId) -> &mut Instance {
        self.instances
            .entry(font)
            .or_insert_with(|| Instance::new(&self.font, Face::of(font.0), font.size()))
    }
}

impl Shaper for InterShaper {
    fn shape(&mut self, req: &ShapeRequest<'_>) -> ShapedRun {
        if let (Some(platform), Some(index)) = (&self.platform, Face::of(req.font.0).platform()) {
            let mut run = platform.borrow_mut().shape(&ShapeRequest {
                font: FontId(index).at_size(req.font.size()),
                lang: self.theirs(req.lang),
                ..req.clone()
            });
            run.font = lent(run.font);
            return run;
        }
        let font = Face::requested(req.font, 400).at(req.font.size());
        if !req.is_valid() || req.target.is_empty() {
            return ShapedRun {
                glyphs: Box::default(),
                font,
                unsafe_to_break: None,
                unsafe_to_concat: None,
            };
        }
        let rtl = req.level.0 & 1 == 1;
        let latin = req.script.0 == exact_text_tables::Script::Latin as u32;
        let direction = if rtl {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        };
        // The font's tables have the Latin script and a default for every other.
        let script = if latin {
            script::LATIN
        } else {
            script::UNKNOWN
        };
        let language = (req.lang.0 as usize)
            .checked_sub(1)
            .and_then(|at| self.languages.get(at))
            .map(|(_, language, _)| language.clone());

        let mut buffer = std::mem::take(&mut self.buffer);
        for (at, ch) in req.paragraph[req.target.clone()].char_indices() {
            buffer.add(ch, (req.target.start + at) as u32);
        }
        buffer.set_direction(direction);
        buffer.set_script(script);
        if let Some(language) = language.clone() {
            buffer.set_language(language);
        }
        buffer.set_flags(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT);

        let tabular = req.features.has(FeatureSetId::TABULAR);
        let letters = &LETTERS[..LETTERS.len() - usize::from(!tabular)];
        self.instance(font);
        let instance = self.instances.get_mut(&font).unwrap();
        let shaper = self
            .data
            .shaper(&self.font)
            .instance(Some(&instance.variation))
            .build();
        let plan = instance
            .plans
            .entry((rtl, latin, tabular, req.lang))
            .or_insert_with(|| {
                ShapePlan::new(&shaper, direction, Some(script), language.as_ref(), letters)
            });
        let shaped = shaper.shape(
            buffer,
            ShapeOptions::new().features(letters).plan(Some(plan)),
        );

        let px = |units: i32| units as f32 * font.size() / self.units_per_em;
        let infos = shaped.glyph_infos();
        let glyphs = infos
            .iter()
            .zip(shaped.glyph_positions())
            .map(|(info, position)| Glyph {
                id: info.glyph_id,
                advance: px(position.x_advance),
                x_offset: px(position.x_offset),
                y_offset: px(position.y_offset),
                cluster: info.cluster,
            });
        let run = ShapedRun {
            glyphs: glyphs.collect(),
            font,
            unsafe_to_break: Some(infos.iter().map(|info| info.unsafe_to_break()).collect()),
            unsafe_to_concat: Some(infos.iter().map(|info| info.unsafe_to_concat()).collect()),
        };
        self.buffer = shaped.clear();
        run
    }

    fn metrics(&mut self, font: FontId) -> FontMetrics {
        if let (Some(platform), Some(index)) = (&self.platform, Face::of(font.0).platform()) {
            let font = FontId(index).at_size(font.size());
            return platform.borrow_mut().metrics(font);
        }
        let font = Face::requested(font, 400).at(font.size());
        self.instance(font).metrics
    }

    fn primary(&mut self, style: &FontStyle) -> FontId {
        let face = Face::requested(style.font, style.weight);
        match &self.platform {
            Some(platform) if face.absent().is_some() => lent(platform.borrow_mut().primary(style)),
            _ => face.at(style.size),
        }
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
        let face = Face::requested(style.font, style.weight);
        let font = face.at(style.size);
        let absent = face.absent().is_some();
        // The font holds all of ASCII.
        let asks = absent || !text.is_ascii();
        let Some(platform) = self.platform.as_ref().filter(|_| asks) else {
            return vec![(0..text.len(), font)];
        };
        // The parts of the text that are, by turns, in this font and in the platform's.
        let mut parts: Vec<(Range<usize>, bool)> = vec![];
        let mut chars = text.char_indices().peekable();
        while let Some((at, ch)) = chars.next() {
            let end = at + ch.len_utf8();
            let ours = match absent {
                true => Some(false),
                false => self.holds(ch, chars.peek().map(|(_, next)| *next)),
            };
            match parts.last_mut() {
                Some((part, last)) if ours.is_none_or(|ours| ours == *last) => part.end = end,
                _ => parts.push((at..end, ours.unwrap_or(true))),
            }
        }
        let (theirs, mut platform) = (self.theirs(lang), platform.borrow_mut());
        let mut out = vec![];
        for (part, ours) in parts {
            if ours {
                out.push((part, font));
                continue;
            }
            let found = platform.fallback(&text[part.clone()], style, theirs);
            out.extend(found.into_iter().map(|(range, font)| {
                let range = range.start + part.start..range.end + part.start;
                (range, lent(font))
            }));
        }
        out
    }

    fn fallback_is_edit_local(&self) -> bool {
        self.platform.is_none()
    }

    fn word_boundaries(&mut self, text: &str, lang: Lang) -> Option<Segmentation> {
        let lang = self.theirs(lang);
        self.platform
            .as_ref()?
            .borrow_mut()
            .word_boundaries(text, lang)
    }

    fn language(&mut self, tag: &str) -> Lang {
        let known = self.languages.iter().position(|(name, ..)| name == tag);
        let at = known.or_else(|| {
            let theirs = self.platform.as_ref();
            let theirs = theirs.map_or(Lang(0), |it| it.borrow_mut().language(tag));
            self.languages
                .push((tag.into(), Language::new(tag)?, theirs));
            Some(self.languages.len() - 1)
        });
        Lang(at.map_or(0, |at| at as u32 + 1))
    }

    fn capabilities(&self) -> ShaperCapabilities {
        ShaperCapabilities {
            // Kerning and alternates stop at the target's ends.
            range_in_context: false,
            unsafe_to_break: true,
            unsafe_to_concat: true,
        }
    }
}

/// A font of the platform's catalogue among this shaper's faces.
fn lent(font: FontId) -> FontId {
    Face::lent(font.0).at(font.size())
}

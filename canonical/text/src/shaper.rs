use crate::{Face, inter};
use exact_layout::{
    FontId, FontMetrics, FontStyle, Glyph, Lang, Segmentation, ShapeRequest, ShapedRun, Shaper,
    ShaperCapabilities,
};
use harfrust::{
    BufferFlags, Direction, Feature, Language, ShapeOptions, ShapePlan, ShaperData, ShaperInstance,
    Tag, UnicodeBuffer, script,
};
use skrifa::{FontRef, MetadataProvider, instance::Size};
use std::{collections::HashMap, ops::Range};

/// The letters of the default font (LLP 1172.023.007 D4): Inter's open digits, and its round
/// quotes and commas.
const LETTERS: [Feature; 2] = [everywhere(b"ss01"), everywhere(b"ss03")];

const fn everywhere(tag: &[u8; 4]) -> Feature {
    Feature {
        tag: Tag::new(tag),
        value: 1,
        start: 0,
        end: u32::MAX,
    }
}

/// What a shaping plan depends on besides the face: right-to-left, Latin, and the language.
type PlanKey = (bool, bool, Lang);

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

/// Shapes every text in the bundled font. A character the font does not hold keeps its place as
/// glyph 0, which the renderer refuses by name.
pub struct InterShaper {
    font: FontRef<'static>,
    data: ShaperData,
    units_per_em: f32,
    instances: HashMap<FontId, Instance>,
    languages: Vec<(String, Language)>,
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
            buffer: UnicodeBuffer::new(),
        }
    }
}

impl InterShaper {
    fn instance(&mut self, font: FontId) -> &mut Instance {
        self.instances
            .entry(font)
            .or_insert_with(|| Instance::new(&self.font, Face::of(font.0), font.size()))
    }
}

impl Shaper for InterShaper {
    fn shape(&mut self, req: &ShapeRequest<'_>) -> ShapedRun {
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
            .map(|(_, language)| language.clone());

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

        self.instance(font);
        let instance = self.instances.get_mut(&font).unwrap();
        let shaper = self
            .data
            .shaper(&self.font)
            .instance(Some(&instance.variation))
            .build();
        let plan = instance
            .plans
            .entry((rtl, latin, req.lang))
            .or_insert_with(|| {
                ShapePlan::new(
                    &shaper,
                    direction,
                    Some(script),
                    language.as_ref(),
                    &LETTERS,
                )
            });
        let shaped = shaper.shape(
            buffer,
            ShapeOptions::new().features(&LETTERS).plan(Some(plan)),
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
        let font = Face::requested(font, 400).at(font.size());
        self.instance(font).metrics
    }

    fn primary(&mut self, style: &FontStyle) -> FontId {
        Face::requested(style.font, style.weight).at(style.size)
    }

    fn fallback(&mut self, text: &str, style: &FontStyle, _: Lang) -> Vec<(Range<usize>, FontId)> {
        let font = self.primary(style);
        if text.is_empty() {
            vec![]
        } else {
            vec![(0..text.len(), font)]
        }
    }

    fn fallback_is_edit_local(&self) -> bool {
        true
    }

    fn word_boundaries(&mut self, _: &str, _: Lang) -> Option<Segmentation> {
        None
    }

    fn language(&mut self, tag: &str) -> Lang {
        let known = self.languages.iter().position(|(name, _)| name == tag);
        let at = known.or_else(|| {
            self.languages.push((tag.into(), Language::new(tag)?));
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

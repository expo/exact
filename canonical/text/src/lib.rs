//! The canonical renderer's text (LLP 1172.023.007 D4): one font, one shaper and one
//! rasterizer, so that every device breaks, places and shades text alike.
//!
//! Layout measures with [`InterShaper`]. The glyph lines it publishes name a [`Face`] by its
//! index, and [`rasterize`] gives the coverage of one glyph of that face.
#![forbid(unsafe_code)]
mod outline;
mod shaper;

pub use outline::{ANYWHERE, GlyphKey, Line, Mask, Point, Rule, crossing, fill, rasterize};
pub use shaper::InterShaper;

use exact_layout::FontId;
use skrifa::{
    FontRef, MetadataProvider,
    instance::{Location, Size},
};

/// Inter 4.1, upright, with axes for weight (100 to 900) and optical size (14 to 32).
static INTER: &[u8] = include_bytes!("../fonts/InterVariable.ttf");

fn inter() -> FontRef<'static> {
    FontRef::new(INTER).expect("the bundled font is well formed")
}

/// A weight of the font, or a request the font has no face for. Its index holds all of it, so
/// an index means the same in every session and on every machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Face(u32);

const ABSENT: [&str; 6] = [
    "",
    "in a serif font",
    "in a monospaced font",
    "in a rounded font",
    "in italics",
    "in the app's own font",
];

impl Face {
    /// The face a style asks for by its family and weight.
    pub fn requested(font: FontId, weight: u16) -> Self {
        let absent = match (font.generic_spec(), font.custom_stack_spec()) {
            (_, Some(_)) => 5,
            (Some((0, true)), _) => 4,
            (Some((family, _)), _) => u32::from(family.min(3)),
            // Already resolved, or the default family, whose index is zero.
            _ if font.0 != 0 => return Self(font.0),
            _ => 0,
        };
        Self(u32::from(weight.clamp(100, 900)) | absent << 16)
    }

    pub fn of(index: u32) -> Self {
        match index {
            0 => Self(400),
            _ => Self(index),
        }
    }

    pub fn index(self) -> u32 {
        self.0
    }

    fn at(self, size: f32) -> FontId {
        FontId(self.0).at_size(size)
    }

    /// What was asked for that the font does not have. Layout measures such text in the upright
    /// face, and the renderer refuses to draw it.
    pub fn absent(self) -> Option<&'static str> {
        match self.0 >> 16 {
            0 => None,
            kind => Some(
                ABSENT
                    .get(kind as usize)
                    .copied()
                    .unwrap_or("in an unknown font"),
            ),
        }
    }

    /// The point of the font's design space for text of `size` CSS pixels. The optical size is
    /// the font size, as `font-optical-sizing: auto` has it (CSS Fonts 4 §8.1).
    fn location(self, font: &FontRef, size: f32) -> Location {
        let weight = (self.0 & 0xffff) as f32;
        font.axes().location([("wght", weight), ("opsz", size)])
    }
}

/// How far the middle of a line through text of `size` stands above its baseline, and how
/// thick the line is. CSS leaves both open (CSS Text Decoration 4 §2.4), and these are the
/// thickness and, to half a pixel, the place that Chrome gives them.
pub fn line_through(size: f32) -> [f32; 2] {
    let metrics = inter().metrics(Size::new(size), &Location::default());
    [metrics.ascent / 3., size / 10.]
}

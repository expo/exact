use crate::Item;
use exact_canonical_text::{GlyphKey, Mask, rasterize};
use std::collections::HashMap;

/// Where the atlas holds a glyph's mask, and where the mask lies from the glyph's origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    pub at: [u32; 2],
    pub from: [i32; 2],
    pub size: [u32; 2],
}

struct Shelf {
    top: u32,
    height: u32,
    used: u32,
}

/// Glyphs drawn once and kept (LLP 1172.023.007 D5), on shelves of a square texture.
pub(crate) struct Atlas {
    pub side: u32,
    shelves: Vec<Shelf>,
    /// Every glyph drawn, and no place for one without an outline.
    pub places: HashMap<GlyphKey, Option<Place>>,
}

impl Atlas {
    pub fn new(side: u32) -> Self {
        Self {
            side,
            shelves: vec![],
            places: HashMap::new(),
        }
    }

    /// Draws the glyphs of `items` that are not here yet, or gives `None` when they do not fit.
    /// The atlas is then to be replaced.
    pub fn add(&mut self, items: &[Item]) -> Option<Vec<(Place, Mask)>> {
        let mut new = vec![];
        for item in items {
            let Item::Glyph(glyph) = item else { continue };
            if self.places.contains_key(&glyph.key) {
                continue;
            }
            let mask = rasterize(&glyph.key);
            let place = match &mask {
                Some(mask) => Some(self.shelve(mask)?),
                None => None,
            };
            self.places.insert(glyph.key, place);
            new.extend(place.zip(mask));
        }
        Some(new)
    }

    fn shelve(&mut self, mask: &Mask) -> Option<Place> {
        // Steps of height, so that a shelf takes glyphs of nearly one height.
        let height = mask
            .height
            .next_multiple_of(4.max(mask.height.next_power_of_two() / 8));
        let (side, width) = (self.side, mask.width);
        let fits = |shelf: &Shelf| shelf.height == height && shelf.used + width <= side;
        let at = self.shelves.iter().position(fits).or_else(|| {
            let top = self.shelves.last().map_or(0, |last| last.top + last.height);
            if top + height > side || width > side {
                return None;
            }
            self.shelves.push(Shelf {
                top,
                height,
                used: 0,
            });
            Some(self.shelves.len() - 1)
        })?;
        let shelf = &mut self.shelves[at];
        let place = Place {
            at: [shelf.used, shelf.top],
            from: [mask.left, mask.top],
            size: [width, mask.height],
        };
        shelf.used += width;
        Some(place)
    }
}

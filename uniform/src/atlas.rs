use crate::{Blurred, Item, Outline, QuickMap, Ramp, quick::Quick};
use exact_uniform_text::{GlyphKey, Mask, rasterize};
use std::{collections::hash_map::Entry, sync::Arc};

/// What is drawn once as a mask that its colour is shown through, or as four rows of colours.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum MaskKey {
    Glyph(GlyphKey),
    Outline(Arc<Outline>),
    Ramp(Arc<Ramp>),
    Blurred(Blurred),
}

impl MaskKey {
    pub fn of(item: &Item) -> Option<Self> {
        match item {
            Item::Glyph(glyph) => Some(Self::Glyph(glyph.key)),
            Item::Outlined(outlined) => Some(Self::Outline(outlined.outline.clone())),
            Item::Gradient(gradient) => Some(Self::Ramp(gradient.ramp.clone())),
            Item::Shadow(shadow) => Some(Self::Blurred(shadow.mask)),
            Item::Quad(_) | Item::Image(_) => None,
        }
    }

    fn rasterize(&self) -> Option<Mask> {
        match self {
            Self::Glyph(key) => rasterize(key),
            Self::Outline(outline) => outline.rasterize(),
            Self::Ramp(ramp) => Some(ramp.mask()),
            Self::Blurred(blurred) => Some(blurred.mask()),
        }
    }
}

/// Where the atlas holds a mask, and where the mask lies from its item's origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    pub at: [u32; 2],
    pub from: [i32; 2],
    pub size: [u32; 2],
}

/// A mask that was drawn.
#[derive(Clone, Copy)]
pub(crate) struct Held {
    /// None for one that covers nothing, as a space's.
    pub place: Option<Place>,
    /// The same for what is drawn alike.
    pub name: u64,
}

struct Shelf {
    top: u32,
    height: u32,
    used: u32,
}

/// Masks drawn once and kept (LLP 1172.023.007 D5), on shelves of a square texture.
pub(crate) struct Atlas {
    pub side: u32,
    shelves: Vec<Shelf>,
    /// Every mask drawn.
    pub masks: QuickMap<MaskKey, Held>,
}

impl Atlas {
    pub fn new(side: u32) -> Self {
        Self {
            side,
            shelves: vec![],
            masks: QuickMap::default(),
        }
    }

    /// Has a mask, and gives `new` one that was not here yet. None when it does not fit, and the atlas is
    /// then to be replaced.
    pub fn hold(&mut self, key: MaskKey, new: &mut Vec<(Place, Mask)>) -> Option<Held> {
        let entry = match self.masks.entry(key) {
            Entry::Occupied(held) => return Some(*held.get()),
            Entry::Vacant(entry) => entry,
        };
        let mask = entry.key().rasterize();
        let place = match &mask {
            Some(mask) => Some(shelve(self.side, &mut self.shelves, mask)?),
            None => None,
        };
        new.extend(place.zip(mask));
        let name = Quick::of(entry.key());
        Some(*entry.insert(Held { place, name }))
    }
}

/// Finds a mask a place on the shelves of an atlas with this side.
fn shelve(side: u32, shelves: &mut Vec<Shelf>, mask: &Mask) -> Option<Place> {
    // Steps of height, so that a shelf takes masks of nearly one height.
    let height = mask
        .height
        .next_multiple_of(4.max(mask.height.next_power_of_two() / 8));
    let width = mask.width;
    let fits = |shelf: &Shelf| shelf.height == height && shelf.used + width <= side;
    let at = shelves.iter().position(fits).or_else(|| {
        let top = shelves.last().map_or(0, |last| last.top + last.height);
        if top + height > side || width > side {
            return None;
        }
        shelves.push(Shelf {
            top,
            height,
            used: 0,
        });
        Some(shelves.len() - 1)
    })?;
    let shelf = &mut shelves[at];
    let place = Place {
        at: [shelf.used, shelf.top],
        from: [mask.left, mask.top],
        size: [width, mask.height],
    };
    shelf.used += width;
    Some(place)
}

//! The canonical renderer (LLP 1172.023.007): the scene's display list as GPU frames that
//! give the same picture on every device.
//!
//! [`lower`] turns a display list into a [`Page`] in device pixels, on the CPU, so every
//! device is given the same numbers. [`Renderer`] keeps a page and turns it into `gpu/device`
//! frames.
#![forbid(unsafe_code)]
mod atlas;
mod lower;
mod picture;
mod render;
mod tiles;

pub use exact_canonical_text::{Face, GlyphKey};
pub use lower::{Corners, Glyph, Group, Image, Item, Page, Quad, Scheme, Shape, lower};
pub use picture::{Picture, Pictures, RasterKey};
pub use render::{CANONICAL_WGSL, Renderer, vertex_layout};
pub use tiles::{Layer, LayerKey, Plan, Shows, Tile, Tiles};

#[cfg(test)]
mod tests;

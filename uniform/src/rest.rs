//! A page without what the renderer does not draw.
use crate::{Look, Page, Pictures, Scheme, Vectors, lower::lower_some};
use exact_painted::{Clipper, Drawing};

/// How a page is lowered, whatever is on it.
#[derive(Clone, Copy)]
pub struct Manner<'a> {
    pub scheme: Scheme,
    /// How many device pixels a point has.
    pub scale: f32,
    /// How far everything is shifted right and down, in points.
    pub by: [f32; 2],
    /// What states change, in the order of the nodes.
    pub looks: &'a [Look],
    /// The light and the dark form of a colour of the platform's, by its number in the scene.
    pub role: &'a dyn Fn(u32) -> Option<[u32; 2]>,
}

/// Lowers a page as [`crate::lower`] does, without the drawings that it refuses, and gives why it
/// refused them. It gives no reason for what the host's own views show: controls, a video and the
/// like, and shadows.
pub fn lower_rest(
    display: &[Drawing],
    clippers: &[Clipper],
    pictures: &Pictures,
    vectors: &Vectors,
    manner: Manner,
) -> (Page, Vec<String>) {
    lower_some(display, clippers, pictures, vectors, manner, true)
}

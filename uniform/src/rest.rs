//! A page without what the renderer does not draw.
use crate::{Page, Pictures, Scheme, Vectors, lower::lower_some};
use exact_painted::{Clipper, Drawing};

/// Lowers a page as [`crate::lower`] does, shifted by `by` points, without the drawings that it
/// refuses, and gives why it refused them. It gives no reason for what the host's own views show:
/// controls, a video and the like, and shadows.
#[expect(clippy::too_many_arguments, reason = "each is one fact of the page")]
pub fn lower_rest(
    display: &[Drawing],
    clippers: &[Clipper],
    pictures: &Pictures,
    vectors: &Vectors,
    scheme: Scheme,
    scale: f32,
    by: [f32; 2],
) -> (Page, Vec<String>) {
    lower_some(
        display, clippers, pictures, vectors, scheme, scale, by, true,
    )
}

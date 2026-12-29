//! A page without what the renderer does not draw.
use crate::{Page, Pictures, Scheme, Vectors, lower::lower_some};
use exact_painted::{Clipper, Drawing, SHADOW, VIEWS};

/// Lowers a page as [`crate::lower`] does, without the drawings that it refuses, and gives why it
/// refused them. It gives no reason for what the host's own views show: controls, a video and the like,
/// and shadows.
pub fn lower_rest(
    mut display: Vec<Drawing>,
    clippers: &[Clipper],
    pictures: &Pictures,
    vectors: &Vectors,
    scheme: Scheme,
    scale: f32,
) -> (Page, Vec<String>) {
    display.retain_mut(|drawing| {
        drawing.unread.take_if(|what| *what == SHADOW);
        let own_view = drawing.unread.is_some_and(|what| VIEWS.contains(&what));
        drawing.drawn_by_role.is_none() && !own_view
    });
    lower_some(&display, clippers, pictures, vectors, scheme, scale)
}

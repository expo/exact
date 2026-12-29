use super::*;
use exact_scene::HoverFeedback;

/// # Safety
/// The caller holds the snapshot unchanged until it has copied the row.
#[no_mangle]
pub unsafe extern "C" fn exact_snapshot_hover_look(
    raw: *const c_void,
    node: u32,
) -> *const HoverFeedback {
    (*raw.cast::<snapshot::Held>())
        .scene
        .row::<HoverFeedback>(node)
        .map_or(core::ptr::null(), |(row, _)| row)
}

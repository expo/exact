use super::*;
use exact_scene::HoverFeedback;

/// # Safety
/// The caller holds the snapshot unchanged until it has copied the row.
#[cfg(exact_hover_look)]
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

/// Overlay only the properties the focus block sets, keeping the rest of the hover look.
///
/// # Safety
/// The caller holds the snapshot unchanged and lends its copy of the paint for this call.
#[cfg(exact_focus_look)]
#[no_mangle]
pub unsafe extern "C" fn exact_snapshot_focus_look(
    raw: *const c_void,
    node: u32,
    paint: &mut HoverFeedback,
) -> u32 {
    use exact_scene::{motion::hover_flag as flag, FocusFeedback};
    let scene = &(*raw.cast::<snapshot::Held>()).scene;
    let Some((row, _)) = scene.row::<FocusFeedback>(node) else {
        return 0;
    };
    paint.flags |= row.flags;
    if row.flags & flag::HAS_OPACITY != 0 {
        paint.opacity = row.opacity;
    }
    if row.flags & flag::HAS_SCALE != 0 {
        (paint.scale_x, paint.scale_y) = (row.scale_x, row.scale_y);
    }
    if row.flags & flag::HAS_BG != 0 {
        paint.roles &= !255;
        (paint.bg_light, paint.bg_dark) = (row.bg_light, row.bg_dark);
    }
    row.flags
}

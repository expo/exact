use super::*;
use exact_scene::HoverFeedback;

/// Overlay only the properties the focus block sets, keeping the rest of the hover look.
///
/// # Safety
/// The caller holds the snapshot unchanged and lends its copy of the paint for this call.
#[no_mangle]
pub unsafe extern "C" fn exact_snapshot_focus_look(
    raw: *const c_void,
    node: u32,
    paint: &mut HoverFeedback,
) -> u32 {
    exact_snapshot_focus_feedback(raw, node, Some(paint))
        .as_ref()
        .map_or(0, |row| row.flags)
}

/// # Safety
/// The caller holds the snapshot unchanged until it has copied the row. A non-null
/// paint pointer lends the caller's hover properties for the focus overlay.
#[no_mangle]
pub unsafe extern "C" fn exact_snapshot_focus_feedback(
    raw: *const c_void,
    node: u32,
    paint: Option<&mut HoverFeedback>,
) -> *const exact_scene::FocusFeedback {
    use exact_scene::{motion::hover_flag as flag, FocusFeedback};
    let scene = &(*raw.cast::<snapshot::Held>()).scene;
    let Some((row, _)) = scene.row::<FocusFeedback>(node) else {
        return core::ptr::null();
    };
    let Some(paint) = paint else { return row };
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
    row
}

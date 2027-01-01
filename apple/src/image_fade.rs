use super::*;
use exact_scene::ImageStandIn;

/// # Safety
/// The snapshot is live, both outputs are writable and the caller borrows the
/// source only until the snapshot changes.
#[no_mangle]
pub unsafe extern "C" fn exact_snapshot_image_stand_in(
    raw: *const c_void,
    node: u32,
    fade: *mut f32,
    count: *mut usize,
) -> *const u8 {
    let scene = &(*raw.cast::<snapshot::Held>()).scene;
    let Some((row, source)) = scene.row::<ImageStandIn>(node) else {
        *fade = 0.;
        *count = 0;
        return core::ptr::null();
    };
    *fade = row.fade;
    *count = source.len();
    source.as_ptr()
}

/// # Safety
/// The revision is live and count writable. The rows are borrowed until release.
#[no_mangle]
pub unsafe extern "C" fn exact_revision_image_stand_ins(
    raw: *const c_void,
    count: *mut usize,
) -> *const ImageStandIn {
    const _: () =
        assert!(size_of::<ImageStandIn>() == 16 && core::mem::offset_of!(ImageStandIn, node) == 0);
    let rows = &(*raw.cast::<Revision>()).image_stand_ins;
    *count = rows.len();
    rows.as_ptr()
}

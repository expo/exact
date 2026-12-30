use super::*;

/// # Safety
/// The host holds the revision until it finishes applying it.
#[no_mangle]
pub unsafe extern "C" fn exact_revision_route_motion_changed(raw: *const c_void) -> bool {
    let revision = &*raw.cast::<Revision>();
    !revision.route_motions.is_empty()
        || revision
            .removals
            .iter()
            .any(|r| r.table == exact_scene::Table::RouteMotion as u32)
}

/// # Safety
/// The snapshot and count are live. The wire is borrowed until the next apply.
#[no_mangle]
pub unsafe extern "C" fn exact_snapshot_route_motion(
    raw: *const c_void,
    node: u32,
    count: *mut usize,
) -> *const u8 {
    let scene = &(*raw.cast::<snapshot::Held>()).scene;
    let wire = scene
        .row::<exact_scene::RouteMotion>(node)
        .map_or("", |(_, wire)| wire.as_str());
    *count = wire.len();
    wire.as_ptr()
}

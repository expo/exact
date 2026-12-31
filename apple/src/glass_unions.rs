//! The glass union that a button belongs to.
use super::*;
use core::mem::{offset_of, size_of};
use exact_scene::GlassUnion;

/// # Safety
/// The snapshot and count are live. The name is borrowed until the next apply.
#[no_mangle]
pub unsafe extern "C" fn exact_snapshot_glass_union(
    raw: *const c_void,
    node: u32,
    count: *mut usize,
) -> *const u8 {
    let scene = &(*raw.cast::<snapshot::Held>()).scene;
    let name = scene
        .row::<GlassUnion>(node)
        .map_or("", |(_, name)| name.as_str());
    *count = name.len();
    name.as_ptr()
}

// `ExactGlassUnion` in the generated header.
const _: () = assert!(size_of::<GlassUnion>() == 12 && offset_of!(GlassUnion, node) == 0);

/// # Safety
/// Revision and count are live. The rows of the buttons whose name changed are borrowed until
/// release.
#[no_mangle]
pub unsafe extern "C" fn exact_revision_glass_unions(
    revision: *const c_void,
    count: *mut usize,
) -> *const GlassUnion {
    let rows = &(*revision.cast::<Revision>()).glass_unions;
    *count = rows.len();
    rows.as_ptr()
}

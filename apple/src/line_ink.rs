use super::*;
use core::mem::{offset_of, size_of};
use exact_scene::TextLineInk;

/// # Safety
/// The snapshot must remain live while the caller reads the returned row.
#[no_mangle]
pub unsafe extern "C" fn exact_snapshot_text_line_ink(
    raw: *const c_void,
    node: u32,
) -> *const TextLineInk {
    (*raw.cast::<snapshot::Held>())
        .scene
        .row::<TextLineInk>(node)
        .map_or(core::ptr::null(), |(row, _)| row)
}

const _: () = assert!(size_of::<TextLineInk>() == 28 && offset_of!(TextLineInk, node) == 0);

/// # Safety
/// Revision and count are live. The rows of the texts whose line colour changed are borrowed until
/// release.
#[no_mangle]
pub unsafe extern "C" fn exact_revision_text_line_inks(
    revision: *const c_void,
    count: *mut usize,
) -> *const TextLineInk {
    let rows = &(*revision.cast::<Revision>()).text_line_inks;
    *count = rows.len();
    rows.as_ptr()
}

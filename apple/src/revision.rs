use super::*;

/// # Safety
/// Revision must be live. The returned header is borrowed until release.
#[no_mangle]
pub unsafe extern "C" fn exact_revision_header(revision: *const c_void) -> *const Header {
    &(*revision.cast::<Revision>()).header
}

/// # Safety
/// Revision must be live and count writable. Read only `*count` elements of the array's
/// generated type, until release; an unknown array has none.
#[no_mangle]
pub unsafe extern "C" fn exact_revision_rows(
    revision: *const c_void,
    array: u32,
    count: *mut usize,
) -> *const c_void {
    let revision = &*revision.cast::<Revision>();
    let (rows, n) = Array::of(array).map_or((ptr::null(), 0), |a| revision.array(a));
    *count = n;
    rows.cast()
}

/// # Safety
/// Revision must be null or an unreleased pointer returned by take.
#[no_mangle]
pub unsafe extern "C" fn exact_revision_release(revision: *mut c_void) {
    if !revision.is_null() {
        drop(Box::from_raw(revision.cast::<Revision>()));
    }
}

/// # Safety
/// The revision is live and count writable. The rows are borrowed until release.
#[cfg(exact_scroll_zoom)]
#[no_mangle]
pub unsafe extern "C" fn exact_revision_scroll_zooms(
    raw: *const c_void,
    count: *mut usize,
) -> *const exact_scene::ScrollZoom {
    use exact_scene::ScrollZoom;
    const _: () =
        assert!(size_of::<ScrollZoom>() == 8 && core::mem::offset_of!(ScrollZoom, max) == 4);
    let rows = &(*raw.cast::<Revision>()).scroll_zooms;
    *count = rows.len();
    rows.as_ptr()
}

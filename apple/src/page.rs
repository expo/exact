//! The state of a UIKit scene in `exactPage()` (LLP 1212.003 D3).
use crate::Session;

/// Answers 1 when the session has something to take, 0 when nothing it reads changed or it is
/// not open yet, and -1 with the session's error when it refuses.
///
/// # Safety
/// The caller exclusively owns this live session for the turn.
#[no_mangle]
pub unsafe extern "C" fn exact_session_window_visibility(
    raw: *mut core::ffi::c_void,
    focused: bool,
    hidden: bool,
) -> i32 {
    let session = &mut *raw.cast::<Session>();
    let result = session.engine().and_then(|loaded| {
        (loaded.engine.set_window_visibility(focused, hidden))
            .map(|changed| changed && loaded.engine.is_open())
            .map_err(|_| "window visibility refused".into())
    });
    let changed = result == Ok(true);
    let kept = session.record(result.map(drop)) && (!changed || session.run());
    if kept {
        changed.into()
    } else {
        -1
    }
}

#[cfg(any(exact_frame_counts, all(test, not(exact_core_product))))]
mod frames {
    use super::*;
    use crate::FrameCounts;
    use alloc::boxed::Box;

    #[no_mangle]
    pub extern "C" fn exact_frame_counts_create() -> *mut FrameCounts {
        let mut counts = Box::<FrameCounts>::default();
        counts.open();
        Box::into_raw(counts)
    }

    /// The window owns the handle. Each mounted engine keeps its own share of the atomic pair.
    #[no_mangle]
    pub unsafe extern "C" fn exact_session_frame_counts(
        raw: *mut Session,
        counts: *const FrameCounts,
    ) -> bool {
        let session = &mut *raw;
        let result = session.engine().and_then(|loaded| {
            loaded
                .engine
                .attach_frame_counts((*counts).clone())
                .map_err(Into::into)
        });
        session.record(result)
    }

    #[no_mangle]
    pub unsafe extern "C" fn exact_frame_counts_set(
        counts: *const FrameCounts,
        updates: u32,
        late: u32,
    ) {
        (*counts).set(updates, late);
    }

    #[no_mangle]
    pub unsafe extern "C" fn exact_frame_counts_free(counts: *mut FrameCounts) {
        drop(Box::from_raw(counts));
    }
}

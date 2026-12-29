//! The state of a UIKit scene in `exactPage()` (LLP 1212.003 D3).
use crate::Session;
#[cfg(exact_core_no_std)]
use alloc::string::String;

/// Answers 1 when the session has something to take, 0 when nothing it reads changed or it is
/// not open yet, and -1 with the session's error when it refuses.
///
/// # Safety
/// The caller exclusively owns this live session for the turn.
#[cfg(any(exact_page, test))]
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
    finish(session, result)
}

/// # Safety
/// The caller exclusively owns this live session for the turn.
#[cfg(any(exact_scene_capture, test))]
#[no_mangle]
pub unsafe extern "C" fn exact_session_screen_captured(
    raw: *mut core::ffi::c_void,
    captured: bool,
) -> i32 {
    let session = &mut *raw.cast::<Session>();
    let result = session.engine().and_then(|loaded| {
        loaded
            .engine
            .try_update_host_facts(|facts| {
                facts.screen_captured = captured;
                Ok(())
            })
            .map_err(Into::into)
    });
    finish(session, result)
}

fn finish(session: &mut Session, result: Result<bool, String>) -> i32 {
    let changed = result == Ok(true);
    let kept = session.record(result.map(drop)) && (!changed || session.run());
    if kept {
        changed.into()
    } else {
        -1
    }
}

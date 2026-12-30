//! Committed screen requests for Apple windows (LLP 1172.008.001).

/// # Safety
/// The caller owns this session. A negative level releases the display.
#[cfg(all(any(exact_window_requests, test), not(exact_apple_canvas)))]
#[cfg_attr(not(feature = "captured-archive"), no_mangle)]
pub unsafe extern "C" fn exact_session_screen_brightness(raw: *const crate::Session) -> f64 {
    raw.as_ref()
        .and_then(|s| s.engine.as_ref()?.engine.screen_brightness())
        .unwrap_or(-1.0)
}

/// The session's committed wake result, which an Apple host reads after each take
/// (LLP 1172.008.001 D2). `incarnation` and `revision` order deliveries, so the host can
/// skip intermediate ones and drop stale or repeated ones.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WakeRecord {
    pub incarnation: u64,
    pub revision: u64,
    pub held: bool,
}

#[cfg(all(any(exact_wakelock, test), not(exact_apple_canvas)))]
impl WakeRecord {
    pub fn read(engine: &crate::CoreEngine) -> Self {
        let state = engine.wakelock();
        Self {
            incarnation: state.incarnation,
            revision: state.revision,
            held: state.held,
        }
    }
}

/// # Safety
/// The session is live and `out` is writable. Returns false, leaving `out` as it was,
/// where the session has no engine.
#[cfg(all(any(exact_wakelock, test), not(exact_apple_canvas)))]
#[cfg_attr(not(feature = "captured-archive"), no_mangle)]
pub unsafe extern "C" fn exact_session_wakelock(
    raw: *const crate::Session,
    out: *mut WakeRecord,
) -> bool {
    let (Some(loaded), Some(out)) = (raw.as_ref().and_then(|s| s.engine.as_ref()), out.as_mut())
    else {
        return false;
    };
    *out = WakeRecord::read(&loaded.engine);
    true
}

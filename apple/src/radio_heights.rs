use super::{c_void, slice, CoreEngine, SessionState, Verdict};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RadioHeight {
    pub node: u32,
    pub generation: u32,
    pub height: f32,
}

pub fn apply(engine: &mut CoreEngine, session: u64, rows: &[RadioHeight]) -> Verdict {
    engine.radio_heights(
        session,
        rows.iter().map(|r| (r.node, r.generation, r.height)),
    )
}

/// # Safety
/// Main owns the session and lends `count` contiguous rows until this call returns.
#[no_mangle]
pub unsafe extern "C" fn exact_session_radio_heights(
    raw: *mut c_void,
    session: u64,
    rows: *const RadioHeight,
    count: usize,
) -> bool {
    if raw.is_null() || rows.is_null() || count == 0 {
        return false;
    }
    let host = &mut *raw.cast::<SessionState<CoreEngine>>();
    let settle = host.settler();
    let Ok(loaded) = host.engine() else {
        return false;
    };
    match apply(
        &mut loaded.engine,
        session,
        slice::from_raw_parts(rows, count),
    ) {
        Verdict::Accepted => {
            settle(loaded);
            true
        }
        Verdict::Dropped => true,
        _ => false,
    }
}

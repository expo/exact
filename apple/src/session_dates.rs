use super::{c_void, CoreEngine, SessionState};

#[path = "date_languages.rs"]
mod dates;

/// # Safety
/// The caller holds the Core session exclusively and supplies a writable limit mask.
/// In a resident image session, raw points to a repr(C) ImageSession whose
/// first field is the Core session.
/// The callback copies each tag before returning and does not reenter the session.
#[no_mangle]
pub unsafe extern "C" fn exact_session_date_languages(
    raw: *mut c_void,
    limits: *mut u32,
    context: *mut c_void,
    emit: unsafe extern "C" fn(*mut c_void, *const u8, usize),
) -> bool {
    let session = &mut *raw.cast::<SessionState<CoreEngine>>();
    let Ok(loaded) = session.engine() else {
        return false;
    };
    let plan = loaded.engine.plan();
    let tags = dates::date_languages(plan);
    *limits = 0;
    if !tags.is_empty() {
        let mut cache = Default::default();
        let mounts = exact_core_plan::Mounts::new(plan, &mut cache);
        for limit in dates::control_limits(plan, &mounts, |_, node| dates::single_date(plan, node))
        {
            *limits |= 1 << limit;
        }
    }
    for tag in tags {
        emit(context, tag.as_ptr(), tag.len());
    }
    true
}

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
            include_limit(&mut *limits, limit);
        }
    }
    for tag in tags {
        emit(context, tag.as_ptr(), tag.len());
    }
    true
}

fn include_limit(mask: &mut u32, limit: u8) {
    if u32::from(limit) < u32::BITS {
        *mask |= 1 << limit;
    }
}

#[test]
fn resident_dates_mask_stops_at_the_word_boundary() {
    let mut mask = 0;
    include_limit(&mut mask, 31);
    include_limit(&mut mask, 32);
    assert_eq!(mask, 1 << 31);
}

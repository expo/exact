//! The module borrows the current worker on main. The worker consumes each retained
//! context once, or keeps it as the name's hold, and returns it to Swift for invalidation
//! on drop.
use super::Worker;
use exact_apple_keychain::{Protection, Unlock};
use std::ffi::c_void;

/// Which slot of the name a call addresses (LLP 1172.009.000 D4).
#[derive(Clone, Copy)]
enum Slot {
    /// The single unlock for the next operation.
    Single,
    /// The hold that serves reads until its deadline.
    Hold,
}

unsafe fn swap(
    raw: *const c_void,
    name: *const u8,
    len: usize,
    slot: Slot,
    mut next: Option<Unlock>,
    retired: &mut *const c_void,
) -> Option<Protection> {
    let policy = if raw.is_null() || name.is_null() || len == 0 {
        None
    } else {
        let worker = &*raw.cast::<Worker>();
        std::str::from_utf8(std::slice::from_raw_parts(name, len))
            .ok()
            .and_then(|name| match slot {
                Slot::Single => worker.unlocks.swap(name, &mut next),
                Slot::Hold => worker.unlocks.hold(name, &mut next),
            })
    };
    *retired = next.map_or(std::ptr::null(), Unlock::into_context);
    policy
}

/// Return the item's retained access control. For the single unlock, first revoke any
/// previous one. For a hold, return null unless the name's grant declares `hold=`, and
/// leave the current hold until a new one replaces it.
///
/// # Safety
/// A non-null worker is borrowed on main. A non-null name points to len readable bytes.
/// Swift must invalidate and release any returned `retired` context outside the carrier lock.
#[no_mangle]
pub unsafe extern "C" fn exact_secret_begin(
    raw: *const c_void,
    name: *const u8,
    len: usize,
    hold: bool,
    retired: &mut *const c_void,
) -> *const c_void {
    *retired = std::ptr::null();
    let policy = if !hold {
        swap(raw, name, len, Slot::Single, None, retired)
    } else if raw.is_null() || name.is_null() || len == 0 {
        None
    } else {
        let worker = &*raw.cast::<Worker>();
        std::str::from_utf8(std::slice::from_raw_parts(name, len))
            .ok()
            .and_then(|name| worker.unlocks.holds(name))
    };
    policy
        .and_then(|policy| policy.access_control().ok())
        .unwrap_or(std::ptr::null())
}

/// Install one evaluated context as the single unlock or the hold, or revoke that slot
/// on expiry, when the scene leaves the foreground, or on module destruction.
///
/// # Safety
/// As for `exact_secret_begin`. A non-null context is a retained, evaluated LAContext
/// with interaction disabled. The callback invalidates it and releases that reference.
#[no_mangle]
pub unsafe extern "C" fn exact_secret_set(
    raw: *const c_void,
    name: *const u8,
    len: usize,
    hold: bool,
    context: *const c_void,
    end: unsafe extern "C" fn(*const c_void),
    retired: &mut *const c_void,
) -> bool {
    let unlock = (!context.is_null()).then(|| Unlock::new(context, move |ctx| end(ctx)));
    let slot = if hold { Slot::Hold } else { Slot::Single };
    swap(raw, name, len, slot, unlock, retired).is_some()
}

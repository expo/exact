//! The optional Apple delivery link records failures before erasing their types at the C boundary.
use super::*;
use exact_delivery::{ActiveRelease, Refusal, RefusedReason};

impl Refusals {
    fn record(&mut self, session: &HostSession, last: Option<Refusal>) {
        // Keep the result for this launch even if the disk is full.
        self.unsaved = session.store().set_refused(last).err().map(|_| last);
    }

    pub(super) fn selected(
        &mut self,
        session: &HostSession,
        before: Option<ActiveRelease>,
        id: ReleaseId,
    ) {
        if before.is_some_and(|old| old != ActiveRelease::Staged(id)) {
            self.record(session, None);
        }
    }

    pub(super) fn failed(&mut self, session: &HostSession, refusal: Refusal) {
        self.record(session, Some(refusal));
    }
}

/// # Safety
/// The handle is live and exclusive. Both output pointers are writable. The returned
/// bytes are static and contain only a reason from the closed list.
#[no_mangle]
pub unsafe extern "C" fn exact_delivery_refused(
    raw: *mut c_void,
    sequence: *mut u64,
    len: *mut usize,
) -> *const u8 {
    *sequence = 0;
    *len = 0;
    let Some(host) = raw.cast::<AppleDeliveryHost>().as_ref() else {
        return std::ptr::null();
    };
    let last = host
        .refusals
        .unsaved
        .unwrap_or_else(|| host.session()?.store().refused().ok().flatten());
    let Some(last) = last else {
        return std::ptr::null();
    };
    let name = last.reason.as_str();
    *sequence = last.sequence;
    *len = name.len();
    name.as_ptr()
}

/// # Safety
/// The handle is live and exclusive. The host passes only a sequence from verified metadata.
#[no_mangle]
pub unsafe extern "C" fn exact_delivery_transfer_failed(
    raw: *mut c_void,
    sequence: u64,
    storage: bool,
    oversized: bool,
) {
    let Some(host) = raw.cast::<AppleDeliveryHost>().as_mut() else {
        return;
    };
    let Some(session) = &host.session else { return };
    let reason = match (storage, oversized, sequence) {
        (true, _, _) => RefusedReason::Storage,
        (_, true, 0) => RefusedReason::Signature,
        (_, true, _) => RefusedReason::Content,
        _ => RefusedReason::Network,
    };
    host.refusals.failed(session, Refusal { reason, sequence });
}

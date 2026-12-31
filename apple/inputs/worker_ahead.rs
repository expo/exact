//! A renderer that works on the engine's thread (LLP 1172.023.008).
use super::{WorkerCore, WorkerSession};
use exact_scene::Revision;
use std::{ffi::c_void, sync::Arc};

/// Takes a revision, which lasts for the call.
type See = unsafe extern "C" fn(*mut c_void, *const c_void);
type Drop = unsafe extern "C" fn(*mut c_void);

pub(super) struct Ahead {
    context: usize,
    see: See,
    drop: Drop,
}

impl std::ops::Drop for Ahead {
    fn drop(&mut self) {
        unsafe { (self.drop)(self.context as *mut c_void) };
    }
}

impl WorkerCore {
    /// Shows a revision to the renderer before the host's thread hears of it.
    pub(super) fn show_ahead(&self, revision: &Revision) {
        let ahead = self.meta.0.lock().unwrap().ahead.clone();
        if let Some(ahead) = ahead {
            let revision = std::ptr::from_ref(revision).cast();
            unsafe { (ahead.see)(ahead.context as *mut c_void, revision) };
        }
    }
}

/// Has the engine's thread give each revision to `see` from now on. `drop` ends the context, on any thread.
///
/// # Safety
/// `raw` is a live session. `see` and `drop` take `context` on any thread.
#[no_mangle]
pub unsafe extern "C" fn exact_worker_set_ahead(
    raw: *mut c_void,
    context: *mut c_void,
    see: See,
    drop: Drop,
) {
    let context = context as usize;
    let ahead = Arc::new(Ahead { context, see, drop });
    if let Some(session) = raw.cast::<WorkerSession>().as_ref() {
        // The one before ends after the lock does.
        let _before = session.meta.0.lock().unwrap().ahead.replace(ahead);
    }
}

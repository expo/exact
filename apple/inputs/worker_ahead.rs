//! A renderer that works on the engine's thread (LLP 1172.023.008).
use super::{WorkerCore, WorkerSession};
use exact_apple_session::ahead::Ahead as Copy;
use exact_scene::Revision;
use std::{ffi::c_void, sync::Arc};

/// Takes a revision, which lasts for the call.
type See = unsafe extern "C" fn(*mut c_void, *const c_void);
type Drop = unsafe extern "C" fn(*mut c_void);

pub(super) struct Ahead {
    context: usize,
    see: See,
    drop: Drop,
    /// The host's next copy of the scene.
    copy: Option<Copy>,
}

impl std::ops::Drop for Ahead {
    fn drop(&mut self) {
        unsafe { (self.drop)(self.context as *mut c_void) };
    }
}

impl WorkerCore {
    /// Shows a revision to the renderer, and to the host's next copy of the scene, before the host's
    /// thread hears of it.
    pub(super) fn show_ahead(&self, revision: &Revision) {
        let ahead = self.meta.0.lock().unwrap().ahead.clone();
        if let Some(ahead) = ahead {
            let seen = std::ptr::from_ref(revision).cast();
            unsafe { (ahead.see)(ahead.context as *mut c_void, seen) };
            if let Some(copy) = &ahead.copy {
                copy.prepare(revision);
            }
        }
    }
}

/// Has the engine's thread give each revision to `see` from now on, and bring a copy of `snapshot` to it.
/// `drop` ends the context, on any thread.
///
/// # Safety
/// `raw` is a live session, and `snapshot` the scene of its host. `see` and `drop` take `context` on any
/// thread.
#[no_mangle]
pub unsafe extern "C" fn exact_worker_set_ahead(
    raw: *mut c_void,
    snapshot: *mut c_void,
    context: *mut c_void,
    see: See,
    drop: Drop,
) {
    let context = context as usize;
    let ahead = Arc::new(Ahead {
        context,
        see,
        drop,
        copy: Copy::of(snapshot),
    });
    if let Some(session) = raw.cast::<WorkerSession>().as_ref() {
        // The one before ends after the lock does.
        let _before = session.meta.0.lock().unwrap().ahead.replace(ahead);
    }
}

//! The main actor supplies one weak destination per measuring session.
use alloc::boxed::Box;
use core::ffi::c_void;
use exact_core::layout_seam::NativeDestination;

#[repr(C)]
pub struct Host {
    owner: *mut c_void,
    fit: unsafe extern "C" fn(
        *mut c_void,
        u32,
        *const u8,
        usize,
        *const u8,
        usize,
        f32,
        &mut f32,
    ) -> f32,
    changed: unsafe extern "C" fn(*mut c_void, u32) -> bool,
    release: unsafe extern "C" fn(*mut c_void),
}

impl Drop for Host {
    fn drop(&mut self) {
        // SAFETY: update takes exactly one retain from the host.
        unsafe { (self.release)(self.owner) }
    }
}

impl NativeDestination for Host {
    fn measure(&self, slot: u32, tag: &str, props: &str, width: f32) -> Option<(f32, Option<f32>)> {
        let mut baseline = -1.;
        // SAFETY: The host and the slices live through this synchronous call.
        let height = unsafe {
            (self.fit)(
                self.owner,
                slot,
                tag.as_ptr(),
                tag.len(),
                props.as_ptr(),
                props.len(),
                width,
                &mut baseline,
            )
        };
        (height > 0.).then_some((height, (baseline >= 0.).then_some(baseline)))
    }

    fn changed(&self, slot: u32) -> bool {
        // SAFETY: Only direct sessions call back, on the same main actor.
        unsafe { (self.changed)(self.owner, slot) }
    }
}

/// # Safety
/// A non-null pointer transfers a retained owner and its callbacks. A null
/// pointer requests layout with the destination already installed.
pub unsafe fn update(engine: Option<&mut crate::CoreEngine>, host: *const Host) -> bool {
    let host = (!host.is_null()).then(|| host.read());
    let Some(engine) = engine else { return false };
    if let Some(host) = host {
        engine.bind_native_destination(Box::new(host));
    }
    engine.fonts_changed(exact_core_layout::refresh_native_views)
}

/// # Safety
/// The caller owns a live direct session and meets the contract of [update].
#[no_mangle]
pub unsafe extern "C" fn exact_session_native_destination(
    raw: *mut c_void,
    host: *const Host,
) -> bool {
    let session = &mut *raw.cast::<crate::Session>();
    update(session.engine().ok().map(|s| &mut s.engine), host)
}

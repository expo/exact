use exact_gpu_surface::Link;
use std::ffi::c_void;

/// # Safety
/// A successful call transfers one owned file. Off Windows the in-process test passes a boxed file.
pub(super) unsafe fn install(
    link: &Link,
    open: impl Fn(*const u8, usize) -> *mut c_void + Send + Sync + 'static,
) {
    link.set_file_opener(move |name| {
        let handle = open(name.as_ptr(), name.len());
        if handle.addr() == usize::MAX {
            return Err(format!("Add an fs.read grant covering {name:?} to app.json.").into());
        }
        if handle.is_null() {
            return Err(format!(
                "Cannot open {name:?}. Check the path and whether the file still exists."
            )
            .into());
        }
        // SAFETY: The caller transferred ownership to this call.
        #[cfg(windows)]
        let file = unsafe { std::os::windows::io::FromRawHandle::from_raw_handle(handle) };
        #[cfg(not(windows))]
        let file = *unsafe { Box::from_raw(handle.cast::<std::fs::File>()) };
        Ok(file)
    });
}

use super::*;

/// Called on the engine owner after each scene read. The bits are those of `WindowRequests.kt`.
#[no_mangle]
pub unsafe extern "C" fn Java_exact_android_power_WindowNative_capture(
    _env: JNIEnv,
    _class: JClass,
    handle: JLong,
) -> JInt {
    (handle as *mut Session).as_ref().map_or(0, |session| {
        let capture = session.engine.capture();
        JInt::from(capture.shown) | JInt::from(capture.mounted) << 1
    })
}

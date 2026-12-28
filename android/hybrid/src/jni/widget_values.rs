//! The values that the app saves for its placed widgets (LLP 1126.000 D16).
use super::*;

/// The dated props that the value in `names` gives. `long` says that they are too long, an empty
/// text that the list has no entry, and null that a resource which the value reads has no answer yet.
#[no_mangle]
pub unsafe extern "C" fn Java_exact_android_WidgetValuesNative_read(
    env: JNIEnv,
    _class: JClass,
    handle: JLong,
    names: JString,
) -> JString {
    let Some(session) = (handle as *mut Session).as_mut() else {
        return ptr::null_mut();
    };
    let engine = &session.engine;
    let Some((ty, value)) = engine.answered_value(&read_jstring(env, names)) else {
        return ptr::null_mut();
    };
    let saved = exact_plan_observe::save_entries(engine.plan(), ty, value);
    new_jstring(env, &saved.unwrap_or_else(|| "long".into()))
}

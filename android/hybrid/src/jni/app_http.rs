//! The app's HTTP client is Kotlin. The worker calls it, and the owner can close a request.
use super::raw::{exception_pending, read_byte_array, throw_refusal};
use super::window::{owner_wake, JniCallback};
use super::{
    clear_exception, delete_local_ref, env_fn, lend, JBoolean, JClass, JLong, JMethodId, JNIEnv,
    JObject, JValue, ScopedEnv,
};
use crate::app_http::{HttpClient, Step};
use crate::Session;
use std::ptr;
use std::sync::Arc;

const FN_CALL_OBJECT_METHOD_A: usize = 36;

/// Call `fun step(step: Int, id: Long, data: ByteBuffer): ByteArray?`. The buffer lends `data`, so
/// a large body leaves no array for each of its parts to the collector.
unsafe fn step(client: &JniCallback, step: Step, id: u64, data: &[u8]) -> Option<Vec<u8>> {
    let thread = ScopedEnv::attach(client.vm)?;
    let env = thread.raw();
    let call: extern "C" fn(JNIEnv, JObject, JMethodId, *const JValue) -> JObject =
        std::mem::transmute(env_fn(env, FN_CALL_OBJECT_METHOD_A));
    let data = lend(env, data);
    let mut result = ptr::null_mut();
    if !data.is_null() {
        let arguments = [
            JValue { i: step as i32 },
            JValue { j: id as i64 },
            JValue { l: data },
        ];
        result = call(env, client.global_ref, client.method, arguments.as_ptr());
    }
    let failed = exception_pending(env);
    if failed {
        clear_exception(env);
    }
    let bytes = (!failed && !result.is_null()).then(|| read_byte_array(env, result));
    delete_local_ref(env, result);
    delete_local_ref(env, data);
    bytes.flatten()
}

/// Throws when `client` is not one.
pub(super) unsafe fn http_client(env: JNIEnv, client: JObject) -> Option<HttpClient> {
    let Some(client) = JniCallback::new(env, client, b"step\0", b"(IJLjava/nio/ByteBuffer;)[B\0")
    else {
        throw_refusal(env, "provide an Android HTTP client");
        return None;
    };
    let client = move |kind: Step, id: u64, data: &[u8]| step(&client, kind, id, data);
    Some(Arc::new(client))
}

session_jni!(Java_exact_android_AppHttpNative_install(
    env, session: &mut Session, client: JObject, waker: JObject,
) -> (), fallback(()) {
    let Some(client) = http_client(env, client) else {
        return;
    };
    let Some(wake) = owner_wake(env, waker) else {
        return;
    };
    session.install_app_http(client, wake);
});

session_jni!(Java_exact_android_AppHttpNative_wake(
    _env, session: &mut Session, now_ms: JLong,
) -> JBoolean, fallback(0) {
    u8::from(session.wake_app_http(now_ms.max(0) as u64))
});

//! JNI bridge connecting compiled app libraries to Android's per-opening pooled HTTP client
//! (`LibraryHttpFactory` / `LibraryHttpPool`, LLP 1279 step 2).

use super::raw::{exception_pending, read_byte_array, throw_refusal};
use super::{
    clear_exception, delete_global_ref, delete_local_ref, env_fn, new_global_ref, JBoolean,
    JByteArray, JClass, JInt, JLong, JMethodId, JNIEnv, JObject, JValue, JavaVM, ScopedEnv,
    FN_CALL_VOID_METHOD_A, FN_GET_JAVA_VM, FN_GET_METHOD_ID, FN_GET_OBJECT_CLASS, JNI_OK,
};
use crate::library_http::{encode_head, PoolState};
use crate::Session;
use exact_service_http::{AsyncHttpClient, HopRequest, HopTimeout, OnHopDone};
use std::ptr;
use std::sync::Arc;

const FN_CALL_OBJECT_METHOD_A: usize = 36;
const FN_NEW_DIRECT_BYTE_BUFFER: usize = 229;

struct JniPoolFactory {
    vm: JavaVM,
    factory_ref: JObject,
    open_method: JMethodId,
}

unsafe impl Send for JniPoolFactory {}
unsafe impl Sync for JniPoolFactory {}

impl Drop for JniPoolFactory {
    fn drop(&mut self) {
        if let Some(guard) = unsafe { ScopedEnv::attach(self.vm) } {
            unsafe { delete_global_ref(guard.raw(), self.factory_ref) };
        }
    }
}

struct JniPooledClient {
    vm: JavaVM,
    pool_ref: JObject,
    start_method: JMethodId,
    cancel_method: JMethodId,
    close_method: JMethodId,
    state: Arc<PoolState>,
}

unsafe impl Send for JniPooledClient {}
unsafe impl Sync for JniPooledClient {}

unsafe fn get_method(env: JNIEnv, obj: JObject, name: &[u8], sig: &[u8]) -> Option<JMethodId> {
    let get_class: extern "C" fn(JNIEnv, JObject) -> JClass =
        std::mem::transmute(env_fn(env, FN_GET_OBJECT_CLASS));
    let get_method: extern "C" fn(JNIEnv, JClass, *const i8, *const i8) -> JMethodId =
        std::mem::transmute(env_fn(env, FN_GET_METHOD_ID));
    let cls = get_class(env, obj);
    if cls.is_null() {
        return None;
    }
    let id = get_method(env, cls, name.as_ptr().cast(), sig.as_ptr().cast());
    delete_local_ref(env, cls);
    if exception_pending(env) {
        clear_exception(env);
        return None;
    }
    (!id.is_null()).then_some(id)
}

impl JniPoolFactory {
    fn open_client(&self) -> Result<Arc<dyn AsyncHttpClient>, String> {
        let guard = unsafe { ScopedEnv::attach(self.vm) }
            .ok_or("could not attach JVM thread for HTTP pool")?;
        let env = guard.raw();
        let state = PoolState::new();
        let ctx_ptr = Arc::into_raw(state.clone());
        let ctx = ctx_ptr as usize as i64;
        unsafe {
            let call: extern "C" fn(JNIEnv, JObject, JMethodId, *const JValue) -> JObject =
                std::mem::transmute(env_fn(env, FN_CALL_OBJECT_METHOD_A));
            let arg = JValue { j: ctx };
            let local_pool = call(env, self.factory_ref, self.open_method, &arg);
            if exception_pending(env) || local_pool.is_null() {
                if exception_pending(env) {
                    clear_exception(env);
                }
                if !local_pool.is_null() {
                    delete_local_ref(env, local_pool);
                }
                drop(Arc::from_raw(ctx_ptr));
                return Err("Android HTTP pool failed to open".into());
            }
            let start_method = get_method(
                env,
                local_pool,
                b"start\0",
                b"(JLjava/nio/ByteBuffer;Ljava/nio/ByteBuffer;IJZ)V\0",
            );
            let cancel_method = get_method(env, local_pool, b"cancel\0", b"(J)V\0");
            let close_method = get_method(env, local_pool, b"close\0", b"()V\0");
            let global_pool = new_global_ref(env, local_pool);
            delete_local_ref(env, local_pool);
            let (Some(start_method), Some(cancel_method), Some(close_method)) =
                (start_method, cancel_method, close_method)
            else {
                if !global_pool.is_null() {
                    delete_global_ref(env, global_pool);
                }
                drop(Arc::from_raw(ctx_ptr));
                return Err("Android LibraryHttpPool is missing required methods".into());
            };
            if global_pool.is_null() {
                drop(Arc::from_raw(ctx_ptr));
                return Err("could not retain Android LibraryHttpPool".into());
            }
            Ok(Arc::new(JniPooledClient {
                vm: self.vm,
                pool_ref: global_pool,
                start_method,
                cancel_method,
                close_method,
                state,
            }))
        }
    }
}

impl AsyncHttpClient for JniPooledClient {
    fn start(&self, id: u64, req: HopRequest, done: OnHopDone) {
        self.state.insert(id, done);
        let head = encode_head(&req.url, req.method.as_str(), &req.headers);
        let (timeout_kind, timeout_ms) = match req.timeout {
            HopTimeout::Idle => (0i32, 0i64),
            HopTimeout::None => (1i32, 0i64),
            HopTimeout::LimitMs(ms) => (2i32, ms.min(i64::MAX as u64) as i64),
        };
        let Some(guard) = (unsafe { ScopedEnv::attach(self.vm) }) else {
            if let Some(done) = self.state.remove(id) {
                done(Err("could not attach JVM thread for HTTP request".into()));
            }
            return;
        };
        let env = guard.raw();
        unsafe {
            let lend: extern "C" fn(JNIEnv, *const u8, JLong) -> JObject =
                std::mem::transmute(env_fn(env, FN_NEW_DIRECT_BYTE_BUFFER));
            let call: extern "C" fn(JNIEnv, JObject, JMethodId, *const JValue) =
                std::mem::transmute(env_fn(env, FN_CALL_VOID_METHOD_A));
            let head_buf = lend(env, head.as_ptr(), head.len() as JLong);
            let body_buf = lend(env, req.body.as_ptr(), req.body.len() as JLong);
            let mut failed = head_buf.is_null() || body_buf.is_null();
            if !failed {
                let args = [
                    JValue { j: id as i64 },
                    JValue { l: head_buf },
                    JValue { l: body_buf },
                    JValue { i: timeout_kind },
                    JValue { j: timeout_ms },
                    JValue {
                        z: u8::from(req.writes),
                    },
                ];
                call(env, self.pool_ref, self.start_method, args.as_ptr());
                failed = exception_pending(env);
                if failed {
                    clear_exception(env);
                }
            }
            delete_local_ref(env, head_buf);
            delete_local_ref(env, body_buf);
            if failed {
                if let Some(done) = self.state.remove(id) {
                    done(Err("Android HTTP request failed to start".into()));
                }
            }
        }
    }

    fn cancel(&self, id: u64) {
        self.state.remove(id);
        let Some(guard) = (unsafe { ScopedEnv::attach(self.vm) }) else {
            return;
        };
        let env = guard.raw();
        unsafe {
            let call: extern "C" fn(JNIEnv, JObject, JMethodId, *const JValue) =
                std::mem::transmute(env_fn(env, FN_CALL_VOID_METHOD_A));
            let arg = JValue { j: id as i64 };
            call(env, self.pool_ref, self.cancel_method, &arg);
            if exception_pending(env) {
                clear_exception(env);
            }
        }
    }
}

impl Drop for JniPooledClient {
    fn drop(&mut self) {
        self.state.clear();
        if let Some(guard) = unsafe { ScopedEnv::attach(self.vm) } {
            let env = guard.raw();
            unsafe {
                let call: extern "C" fn(JNIEnv, JObject, JMethodId, *const JValue) =
                    std::mem::transmute(env_fn(env, FN_CALL_VOID_METHOD_A));
                call(env, self.pool_ref, self.close_method, ptr::null());
                if exception_pending(env) {
                    clear_exception(env);
                }
                delete_global_ref(env, self.pool_ref);
            }
        }
    }
}

/// Builds a per-opening [`exact_library_session::network::MakeClient`] from a Kotlin
/// `LibraryHttpFactory` object so foreground sessions and headless `LibraryBackgroundService`
/// wakes share one pooled HTTP transport implementation (`P11`).
pub(crate) unsafe fn factory_from_jni(
    env: JNIEnv,
    factory: JObject,
) -> Result<Arc<exact_library_session::network::MakeClient>, String> {
    if factory.is_null() {
        return Err("provide an Android LibraryHttpFactory".into());
    }
    let mut vm: JavaVM = ptr::null();
    let get_vm: extern "C" fn(JNIEnv, *mut JavaVM) -> JInt =
        std::mem::transmute(env_fn(env, FN_GET_JAVA_VM));
    if get_vm(env, &mut vm) != JNI_OK || vm.is_null() {
        return Err("could not read JavaVM for LibraryHttpFactory".into());
    }
    let Some(open_method) = get_method(
        env,
        factory,
        b"open\0",
        b"(J)Lexact/android/LibraryHttpPool;\0",
    ) else {
        return Err("LibraryHttpFactory is missing open(long)".into());
    };
    let factory_ref = new_global_ref(env, factory);
    if factory_ref.is_null() || exception_pending(env) {
        if exception_pending(env) {
            clear_exception(env);
        }
        return Err("could not retain LibraryHttpFactory".into());
    }
    let factory = Arc::new(JniPoolFactory {
        vm,
        factory_ref,
        open_method,
    });
    Ok(Arc::new(move || factory.open_client()))
}

session_jni!(Java_exact_android_LibraryHttpNative_install(
    env, session: &mut Session, factory: JObject,
) -> (), fallback(()) {
    match factory_from_jni(env, factory) {
        Ok(make_client) => session.install_library_http(make_client),
        Err(why) => throw_refusal(env, &why),
    }
});

#[no_mangle]
pub unsafe extern "C" fn Java_exact_android_LibraryHttpNative_complete(
    env: JNIEnv,
    _class: JClass,
    pool_ctx: JLong,
    id: JLong,
    ok: JBoolean,
    status: JInt,
    headers: JByteArray,
    body: JByteArray,
) {
    if pool_ctx == 0 {
        return;
    }
    // SAFETY: `pool_ctx` stays valid until `LibraryHttpNative.release` runs after all completions.
    let state = &*(pool_ctx as usize as *const PoolState);
    let headers_vec = if headers.is_null() {
        Vec::new()
    } else {
        read_byte_array(env, headers).unwrap_or_default()
    };
    let body_vec = if body.is_null() {
        Vec::new()
    } else {
        read_byte_array(env, body).unwrap_or_default()
    };
    state.finish(
        id as u64,
        ok != 0,
        status.clamp(0, u16::MAX as i32) as u16,
        &headers_vec,
        body_vec,
    );
}

#[no_mangle]
pub unsafe extern "C" fn Java_exact_android_LibraryHttpNative_release(
    _env: JNIEnv,
    _class: JClass,
    pool_ctx: JLong,
) {
    if pool_ctx != 0 {
        // SAFETY: Matches `Arc::into_raw` in `JniPoolFactory::open_client`; called once when closed.
        drop(Arc::from_raw(pool_ctx as usize as *const PoolState));
    }
}

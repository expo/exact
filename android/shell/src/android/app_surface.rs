//! JNI bridge for `dev/exact/shell/ExactAppSurface`, the view of a canvas that an app's own
//! `Surface` draws (LLP 1009). `ExactWorldSurface`, which it extends, has every other callback.
use super::Activity;
use crate::Drawn;
use jni::errors::{Result, ThrowRuntimeExAndDefault};
use jni::objects::{JByteArray, JClass, JObject, JString};
use jni::sys::jlong;
use jni::{jni_sig, jni_str, Env, EnvUnowned, JavaVM, NativeMethod};
use std::ffi::c_void;
use std::sync::Arc;

/// A link whose messages the host hears of on its main thread.
pub(super) fn drawn(env: &Env<'_>, host: &JObject<'_>) -> Result<Drawn> {
    let vm = env.get_java_vm()?;
    let host = env.new_weak_ref(host)?;
    Ok(Drawn::new(Arc::new(move || {
        let _ = vm.attach_current_thread_for_scope(|env| -> Result<()> {
            if let Some(host) = host.upgrade_local(env)? {
                env.call_method(&host, jni_str!("onNativeMessage"), jni_sig!("()V"), &[])?;
            }
            Ok(())
        });
    })))
}

entry!(set_args(env, activity, args: JByteArray<'local>) -> () {
    if let Some(drawn) = &activity.drawn {
        drawn.set_args(&env.convert_byte_array(&args)?);
    }
    Ok(())
});

entry!(take_message(env, activity) -> JString<'local> {
    let text = activity.drawn.as_ref().and_then(|drawn| drawn.link.take_message());
    text.map_or(Ok(JString::null()), |text| env.new_string(text))
});

pub(super) unsafe fn register(vm: &JavaVM) -> bool {
    let methods = unsafe {
        [
            NativeMethod::from_raw_parts(
                jni_str!("nativeSetArgs"),
                jni_str!("(J[B)V"),
                set_args as *mut c_void,
            ),
            NativeMethod::from_raw_parts(
                jni_str!("nativeTakeMessage"),
                jni_str!("(J)Ljava/lang/String;"),
                take_message as *mut c_void,
            ),
        ]
    };
    vm.attach_current_thread_for_scope(|env| -> Result<()> {
        let class = env.find_class(jni_str!("dev/exact/shell/ExactAppSurface"))?;
        unsafe { env.register_native_methods(&class, &methods) }
    })
    .is_ok()
}

//! What the shell tells the launch parts about crashes: an uncaught Kotlin
//! exception, and the exit reasons Android kept from earlier processes.

/// `Native.uncaught` and `Native.exits`, expanded inside `canvas_jni!`'s module, whose `string` they use.
#[macro_export]
#[doc(hidden)]
macro_rules! canvas_jni_crashes {
    () => {
        /// An uncaught Kotlin exception, which the launch parts record before it ends the process.
        #[no_mangle]
        pub unsafe extern "system" fn Java_dev_exact_canvas_Native_uncaught(
            env: *mut JNIEnv,
            _class: jclass,
            kind: jstring,
            message: jstring,
            stack: jstring,
        ) {
            let (kind, message) = (string(env, kind), string(env, message));
            $crate::journal::uncaught(&kind, &message, &string(env, stack));
        }

        /// `{"exits": [...]}`, the app's recent `ApplicationExitInfo`s, recorded as `android.exits`.
        #[no_mangle]
        pub unsafe extern "system" fn Java_dev_exact_canvas_Native_exits(
            env: *mut JNIEnv,
            _class: jclass,
            exits: jstring,
        ) {
            $crate::journal::record_json("android.exits", &string(env, exits));
        }
    };
}

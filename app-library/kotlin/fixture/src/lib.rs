//! The notes app library in Kotlin over JNI (LLP 1279, step 1).
//!
//! When `EXACT_JAVA_HOME` or `EXACT_KOTLIN_HOME` is unset, this crate compiles empty and its tests
//! are omitted.
#![cfg(exact_kotlin_jvm)]

use exact_library_abi as abi;
use std::{ffi::CString, sync::OnceLock};

/// Result layout shared with `exact_library_fixtures::Best` and `exact_kotlin_best`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Best {
    pub total: f64,
    pub active: u32,
    pub row: u32,
}

pub const CLASSPATH: &str = env!("EXACT_KOTLIN_CLASSPATH");
pub const SDK_JAR: &str = env!("EXACT_KOTLIN_SDK_JAR");
pub const NOTES_JAR: &str = env!("EXACT_KOTLIN_NOTES_JAR");

static JVM_STARTED: OnceLock<()> = OnceLock::new();

/// Starts the single HotSpot JVM allowed per process (idempotent across tests and threads).
/// Set `EXACT_JNI_CHECK=1` to enable `-Xcheck:jni`.
pub fn ensure_jvm() {
    JVM_STARTED.get_or_init(|| {
        let cp = CString::new(CLASSPATH).expect("classpath contains no NUL");
        let check_jni = i32::from(std::env::var("EXACT_JNI_CHECK").as_deref() == Ok("1"));
        // SAFETY: `cp` is NUL-terminated and valid for the duration of `kotlin_create_jvm`.
        let rc = unsafe { kotlin_create_jvm(cp.as_ptr(), check_jni) };
        assert_eq!(rc, 0, "JNI_CreateJavaVM failed with code {rc}");
    });
}

extern "C" {
    pub fn exact_library_notes_kotlin(platform: *const abi::Platform) -> *const abi::Library;
    pub fn exact_library_careless_kotlin(platform: *const abi::Platform) -> *const abi::Library;
    pub fn exact_library_waiting_kotlin(platform: *const abi::Platform) -> *const abi::Library;

    pub fn kotlin_create_jvm(classpath: *const std::ffi::c_char, check_jni: i32) -> i32;
    pub fn kotlin_best_direct(table: *const abi::View, out: *mut Best) -> i32;
    pub fn kotlin_best_reused(table: *const abi::View, out: *mut Best) -> i32;
    pub fn kotlin_best_primitive(table: *const abi::View, out: *mut Best) -> i32;
    pub fn kotlin_best_noop(a: u64, b: i32) -> f64;
    pub fn kotlin_best_in_jvm(table: *const abi::View, calls: i32) -> f64;

    pub fn kotlin_shim_open_global_refs() -> i64;
    pub fn kotlin_careless_take_read_at_close() -> i32;
    pub fn kotlin_careless_reset_bg_status();
    pub fn kotlin_careless_load_bg_status() -> i32;
    pub fn kotlin_value_roundtrip(
        input: *const u8,
        input_length: usize,
        out: *mut u8,
        out_capacity: usize,
    ) -> isize;
    pub fn kotlin_value_encode_sample(out: *mut u8, out_capacity: usize) -> isize;
    pub fn kotlin_recover_faults(warmup_iterations: i32) -> i32;
    pub fn kotlin_test_check_jni_bridge_private() -> i32;
    pub fn kotlin_test_get_java_vm() -> *mut std::ffi::c_void;
    pub fn kotlin_test_make_counting_loader() -> *mut std::ffi::c_void;
    pub fn kotlin_test_counting_loader_hits() -> i32;
    pub fn kotlin_test_open_mid_failure_closes(host: *const abi::Host) -> i32;
    pub fn kotlin_test_second_loader_registers_natives(
        jar_path: *const std::ffi::c_char,
        host: *const abi::Host,
    ) -> i32;
}

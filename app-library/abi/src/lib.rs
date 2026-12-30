//! `include/exact_library.h` in Rust (LLP 1279 D1). The carrier's tests compare the layouts.
#![no_std]
use core::ffi::c_void;

include!("constants.rs");

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Bytes {
    pub data: *const u8,
    pub length: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct View {
    pub handle: u64,
    pub bytes: Bytes,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Batch {
    pub records: Bytes,
    pub views: *const View,
    pub view_count: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Host {
    pub opening: u64,
    pub context: *mut c_void,
    pub wake: unsafe extern "C" fn(*mut c_void, u64),
}

#[repr(C)]
pub struct Library {
    pub version: u32,
    pub size: u32,
    pub exports: Bytes,
    pub functions: *const *const c_void,
    pub function_count: usize,
    pub open: unsafe extern "C" fn(*const Host) -> *mut c_void,
    pub turn: unsafe extern "C" fn(*mut c_void, *const Batch, *mut Batch) -> i32,
    pub release: unsafe extern "C" fn(*mut c_void),
    pub close: unsafe extern "C" fn(*mut c_void),
    pub drop_view: Option<unsafe extern "C" fn(u64)>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Platform {
    pub java_vm: *mut c_void,
    pub class_loader: *mut c_void,
}

impl Platform {
    /// Every system except Android.
    pub const NONE: Self = Self {
        java_vm: core::ptr::null_mut(),
        class_loader: core::ptr::null_mut(),
    };
}

pub type Entry = unsafe extern "C" fn(*const Platform) -> *const Library;

/// One argument slot passed by address to a direct function generated from Contract types
/// (LLP 1279 D1). `exact_library.functions` stores `DirectFn` pointers as opaque `const void *`.
#[repr(C)]
#[derive(Clone, Copy)]
pub union DirectArg {
    pub view: View,
    pub bytes: Bytes,
    pub number: f64,
    pub boolean: u8,
}

impl DirectArg {
    pub const ZERO: Self = Self {
        view: View {
            handle: 0,
            bytes: Bytes {
                data: core::ptr::null(),
                length: 0,
            },
        },
    };
}

/// Calling convention of build-generated direct functions (`0` = ok, non-zero = exception).
pub type DirectFn = unsafe extern "C" fn(*const DirectArg, *mut c_void) -> i32;

// SAFETY: a library's table is constant (LLP 1279 D1).
unsafe impl Sync for Library {}
unsafe impl Send for Library {}

/// Host imports of the plain WebAssembly interface (LLP 1279 D2).
#[cfg(target_arch = "wasm32")]
pub mod wasm {
    #[link(wasm_import_module = "exact")]
    extern "C" {
        pub fn wake(opening: u64);
        pub fn read(handle: u64, from: usize, length: usize, into: *mut u8) -> i32;
    }
}

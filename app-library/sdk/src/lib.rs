//! What an app's Rust code uses to answer its sources (LLP 1279.000 D2, D3, D5).
//!
//! Each call is a future on the library's one thread. A turn runs the futures that can go on, and
//! ends when none can.
pub mod http;
mod runtime;
mod table;
mod value;

pub use exact_library_abi as abi;
#[cfg(not(target_arch = "wasm32"))]
pub use runtime::thread;
#[cfg(target_arch = "wasm32")]
pub use runtime::wasm;
pub use runtime::{library, Function};
use std::{future::Future, pin::Pin, rc::Rc};
pub use table::{Kept, Table};
pub use value::Value;

/// Exports the WebAssembly entry points for `$app`, with `$library` returning its table.
#[doc(hidden)]
#[macro_export]
macro_rules! export_wasm {
    ($app:ty, $library:expr) => {
        #[no_mangle]
        pub extern "C" fn exact_library() -> *const $crate::abi::Library {
            $library()
        }

        #[no_mangle]
        pub extern "C" fn exact_reserve(length: usize) -> *mut u8 {
            $crate::wasm::reserve(length)
        }

        #[no_mangle]
        pub unsafe extern "C" fn exact_open(
            host: *const $crate::abi::Host,
        ) -> *mut ::core::ffi::c_void {
            unsafe { $crate::wasm::open::<$app>(host) }
        }

        #[no_mangle]
        pub unsafe extern "C" fn exact_turn(
            app: *mut ::core::ffi::c_void,
            events: *const $crate::abi::Batch,
            work: *mut $crate::abi::Batch,
        ) -> i32 {
            unsafe { $crate::wasm::turn::<$app>(app, events, work) }
        }

        #[no_mangle]
        pub unsafe extern "C" fn exact_release(app: *mut ::core::ffi::c_void) {
            unsafe { $crate::wasm::release::<$app>(app) }
        }

        #[no_mangle]
        pub unsafe extern "C" fn exact_close(app: *mut ::core::ffi::c_void) {
            unsafe { $crate::wasm::close::<$app>(app) }
        }
    };
}

pub type Answering = Pin<Box<dyn Future<Output = Result<Value, Error>>>>;

/// An app's sources. The build generates `call` from the app's Contract.
pub trait App: Sized + 'static {
    /// `after_failure` says that an earlier library of this session failed, so that its state is gone.
    fn open(after_failure: bool) -> Self;
    fn call(self: Rc<Self>, source: &str, args: Vec<Value>, tables: Vec<Table>) -> Answering;
}

/// Why a source has no value.
#[derive(Clone, Debug, PartialEq)]
pub struct Error {
    pub code: String,
    pub message: String,
}

impl Error {
    pub fn code(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

/// Closes this library after the turn. The next call opens a new one.
pub fn reopen() {
    runtime::current(|runtime| runtime.reopen());
}

/// Makes `app.rs` the library of its app: `exact_app::export!(Notes: notes, addNote);` names the
/// type that has the [`App`] trait, and each source that it answers.
#[macro_export]
macro_rules! export {
    ($app:ty: $($source:ident),+ $(,)?) => {
        fn exact_app_library() -> *const $crate::abi::Library {
            static LIBRARY: std::sync::OnceLock<$crate::abi::Library> = std::sync::OnceLock::new();
            LIBRARY.get_or_init(|| $crate::library::<$app>($crate::exports(&[$(stringify!($source)),+]), &[]))
        }

        #[cfg(not(target_arch = "wasm32"))]
        #[no_mangle]
        pub extern "C" fn exact_library_app(
            _: *const $crate::abi::Platform,
        ) -> *const $crate::abi::Library {
            exact_app_library()
        }

        #[cfg(target_arch = "wasm32")]
        $crate::export_wasm!($app, exact_app_library);
    };
}

#[doc(hidden)]
pub fn exports(sources: &[&str]) -> &'static [u8] {
    // No digest names the types yet. The app and its library come from one build.
    let source = |name: &&str| {
        Value::List(vec![
            Value::Number(f64::from(abi::export::SOURCE)),
            (*name).into(),
            "".into(),
        ])
    };
    let mut exports = Vec::new();
    Value::List(sources.iter().map(source).collect()).encode(&mut exports);
    exports.leak()
}

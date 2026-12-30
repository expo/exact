//! What an app's Rust code uses to answer its sources (LLP 1279.000 D2, D3, D5).
//!
//! Each call is a future on the library's one thread. A turn runs the futures that can go on, and
//! ends when none can.
pub mod http;
#[doc(hidden)]
pub mod join;
mod runtime;
pub mod slab;
mod spawn;
mod table;
mod timeout;
mod value;

pub use exact_library_abi as abi;
pub use join::join_all;
#[cfg(not(target_arch = "wasm32"))]
pub use runtime::thread;
#[cfg(target_arch = "wasm32")]
pub use runtime::wasm;
pub use runtime::{library, Function};
pub use slab::{Row, Rows};
pub use spawn::spawn;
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
        pub extern "C" fn exact_alloc(length: usize) -> *mut u8 {
            $crate::wasm::alloc(length)
        }

        #[no_mangle]
        pub unsafe extern "C" fn exact_free(ptr: *mut u8, length: usize) {
            unsafe { $crate::wasm::free(ptr, length) }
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

/// Makes `app.rs` the library of its app:
/// - `exact_app::export!(Notes: notes, addNote);` exports sources,
/// - `exact_app::export!(Notes: notes; best);` exports sources and direct functions,
/// - `exact_app::export!(direct: best);` exports only direct functions.
#[macro_export]
macro_rules! export {
    (direct: $($direct:ident),+ $(,)?) => {
        include!(env!("EXACT_APP_DIRECT"));
    };
    ($app:ty: $($source:ident),* ; $($direct:ident),+ $(,)?) => {
        include!(env!("EXACT_APP_DIRECT"));
    };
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

/// Empty `App` implementation used when `app.rs` exports only direct functions.
#[doc(hidden)]
pub struct DirectOnly;

impl App for DirectOnly {
    fn open(_: bool) -> Self {
        DirectOnly
    }

    fn call(self: Rc<Self>, source: &str, _: Vec<Value>, _: Vec<Table>) -> Answering {
        let source = source.to_owned();
        Box::pin(async move { Err(Error::code("E_UNKNOWN", source)) })
    }
}

#[doc(hidden)]
pub fn exports(sources: &[&str]) -> &'static [u8] {
    exports_with_functions(sources, &[])
}

#[doc(hidden)]
pub fn exports_with_functions(sources: &[&str], functions: &[(&str, &str)]) -> &'static [u8] {
    let entry = |kind: u8, name: &str, digest: &str| {
        Value::List(vec![
            Value::Number(f64::from(kind)),
            name.into(),
            digest.into(),
        ])
    };
    let mut items = Vec::with_capacity(sources.len() + functions.len());
    for &name in sources {
        items.push(entry(abi::export::SOURCE, name, ""));
    }
    for &(name, digest) in functions {
        items.push(entry(abi::export::FUNCTION, name, digest));
    }
    let mut exports = Vec::new();
    Value::List(items).encode(&mut exports);
    exports.leak()
}

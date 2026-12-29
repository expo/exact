//! What an app's Rust code uses to answer its sources (LLP 1279.000 D2, D3, D5).
//!
//! Each call is a future on the library's one thread. A turn runs the futures that can go on, and
//! ends when none can.
pub mod http;
mod runtime;
mod table;
mod value;

pub use exact_library_abi as abi;
pub use runtime::{library, thread, Function};
use std::{future::Future, pin::Pin, rc::Rc};
pub use table::{Kept, Table};
pub use value::Value;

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
    runtime::current(|runtime| runtime.work(abi::work::REOPEN, []));
}

//! The answer of a call that goes on after its function has returned (LLP 1172.008.003 D3). The
//! host on Linux and Windows compiles this file, and the build compiles it into an app's own
//! provider, so it uses only `std`. `super::Json` is what a call answers with.
use super::Json;
use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    thread,
};

/// The host's side of one call. A call whose reply is dropped has failed.
pub trait Reply: Send {
    fn cancelled(&self) -> bool;
    fn give(self: Box<Self>, result: Result<Json, String>);
}

/// Give `reply` what `work` returns on a thread of its own. The function of the call returns this
/// `Err`, which the host does not read.
pub fn answer<T: Into<Json>>(
    reply: Box<dyn Reply>,
    work: impl FnOnce(&dyn Fn() -> bool) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let run = move || {
        let work = AssertUnwindSafe(|| work(&|| reply.cancelled()).map(Into::into));
        let result = catch_unwind(work).unwrap_or_else(|_| Err("provider panicked".into()));
        reply.give(result);
    };
    let thread = thread::Builder::new().name("module call".into());
    thread.spawn(run).map_err(|e| e.to_string())?;
    Err("the answer comes later".into())
}

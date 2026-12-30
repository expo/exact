//! Session-owned background work on a library's single turn thread (LLP 1279.000 D3).

use crate::runtime;
use std::future::Future;

/// Runs `future` as work belonging to the open library rather than to the active call.
///
/// Spawned work outlives the call that started it, names the session (`EXACT_SESSION`) as the
/// cause of its requests, and ends when the library closes.
pub fn spawn(future: impl Future<Output = ()> + 'static) {
    runtime::current(|runtime| runtime.spawn(Box::pin(future)));
}

//! Headless screenless background task runner for compiled app libraries (LLP 1279 step 5,
//! LLP 1266.003).
//!
//! Opens a compiled library without any UI scene or JS engine, invokes one declared source with
//! empty arguments, supports external OS expiration cancellation (such as iOS `BGTask`'s
//! `expirationHandler` or Android WorkManager's coroutine cancellation), and closes the library
//! cleanly before returning.

use exact_library_carrier::{Answer, Carrier, Failure, Library, Replies, Services};
use exact_plan::Value;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::Duration;

/// Cancellation handle passed from OS background expiration hooks into [`run_background_task`].
#[derive(Clone, Default)]
pub struct BackgroundCancel(Arc<AtomicBool>);

impl BackgroundCancel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// Runs `source` headlessly inside a fresh [`Carrier`] with `services`, returning when the source
/// answers, `cancel` fires, or `timeout` elapses. Always joins and closes the carrier.
pub fn run_background_task<S: Services + 'static>(
    library: Library,
    services: impl FnOnce(Replies) -> S,
    source: &str,
    timeout: Duration,
    cancel: Option<BackgroundCancel>,
) -> Answer {
    if !library.sources().any(|name| name == source) {
        return Err(Failure::Unavailable(format!(
            "background handler `{source}` is not exported by the compiled library"
        )));
    }
    let carrier = Carrier::start(library, services);
    let (tx, rx) = mpsc::channel();
    let args = Value::list(Vec::new()).to_bytes();
    let call_id = carrier.ask(source, args, Vec::new(), move |answer| {
        let _ = tx.send(answer);
    });

    let deadline = std::time::Instant::now() + timeout;
    let poll_slice = Duration::from_millis(25);
    let outcome = loop {
        if cancel.as_ref().is_some_and(BackgroundCancel::is_cancelled) {
            carrier.drop_call(call_id);
            break Err(Failure::Unavailable(
                "background task expired before finishing".into(),
            ));
        }
        let now = std::time::Instant::now();
        if now >= deadline {
            carrier.drop_call(call_id);
            break Err(Failure::Unavailable(
                "background task exceeded its time budget".into(),
            ));
        }
        let wait = (deadline - now).min(poll_slice);
        match rx.recv_timeout(wait) {
            Ok(answer) => break answer,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                break Err(Failure::Unavailable(
                    "background library closed without answering".into(),
                ));
            }
        }
    };
    carrier.close();
    outcome
}

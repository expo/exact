//! Headless screenless background task runner for compiled app libraries (LLP 1279 step 5,
//! LLP 1266.003).
//!
//! Opens a compiled library without any UI scene or JS engine, invokes one declared source with
//! empty arguments, supports external OS expiration cancellation (such as iOS `BGTask`'s
//! `expirationHandler` or Android WorkManager's coroutine cancellation), and closes the library
//! cleanly before returning.

use exact_library_carrier::{Answer, Carrier, Failure, Library, Replies, Services};
use exact_plan::Value;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

enum BgSignal {
    Done(Answer),
    Cancelled,
}

#[derive(Default)]
struct CancelInner {
    cancelled: bool,
    waiters: Vec<mpsc::Sender<BgSignal>>,
}

/// Cancellation handle passed from OS background expiration hooks into [`run_background_task`].
#[derive(Clone, Default)]
pub struct BackgroundCancel(Arc<Mutex<CancelInner>>);

impl BackgroundCancel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        let waiters = {
            let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
            inner.cancelled = true;
            std::mem::take(&mut inner.waiters)
        };
        for tx in waiters {
            let _ = tx.send(BgSignal::Cancelled);
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).cancelled
    }

    fn subscribe(&self, tx: mpsc::Sender<BgSignal>) -> bool {
        let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if inner.cancelled {
            return true;
        }
        inner.waiters.push(tx);
        false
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
    if cancel.as_ref().is_some_and(BackgroundCancel::is_cancelled) {
        return Err(Failure::Unavailable(
            "background task expired before starting".into(),
        ));
    }
    let carrier = Carrier::start(library, services);
    let (tx, rx) = mpsc::channel();
    if let Some(cancel) = &cancel {
        if cancel.subscribe(tx.clone()) {
            carrier.close();
            return Err(Failure::Unavailable(
                "background task expired before starting".into(),
            ));
        }
    }
    let args = Value::list(Vec::new()).to_bytes();
    let call_id = carrier.ask(source, args, Vec::new(), move |answer| {
        let _ = tx.send(BgSignal::Done(answer));
    });

    let outcome = match rx.recv_timeout(timeout) {
        Ok(BgSignal::Done(answer)) => answer,
        Ok(BgSignal::Cancelled) => {
            carrier.drop_call(call_id);
            Err(Failure::Unavailable(
                "background task expired before finishing".into(),
            ))
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            carrier.drop_call(call_id);
            Err(Failure::Unavailable(
                "background task exceeded its time budget".into(),
            ))
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(Failure::Unavailable(
            "background library closed without answering".into(),
        )),
    };
    carrier.close();
    outcome
}

//! The calls that main makes for the engine.
use super::*;

impl WorkerCore {
    /// Tell main which calls the engine stopped waiting for. The loader reports only the
    /// requests of its own.
    #[cfg(any(exact_live_queries, exact_app_library))]
    pub(in super::super) fn retire_calls(&mut self) {
        let engine = &self.loaded.engine;
        let mut meta = self.meta.0.lock().unwrap();
        let app = &mut meta.appkit;
        app.calls.retain(|c| engine.accepts_reply(&c.capability));
        let ended = app.asked.extract_if(.., |cap| !engine.accepts_reply(cap));
        let ended: Vec<_> = ended.map(|cap| cap.ticket()).collect();
        return_if!(ended.is_empty() => ());
        app.retired.extend(ended);
        let wake = meta.wake.clone();
        drop(meta);
        if let Some(wake) = wake {
            wake.call();
        }
    }

    #[cfg(not(exact_mac_modules))]
    pub(in super::super) fn publish_calls(&mut self) {
        let calls = self.loaded.engine.take_calls();
        if calls.is_empty() {
            return;
        }
        // A request may have no accompanying visual revision.
        let wake = {
            let mut meta = self.meta.0.lock().unwrap();
            meta.appkit.calls.extend(calls);
            meta.wake.clone()
        };
        if let Some(wake) = wake {
            wake.call();
        }
    }
}

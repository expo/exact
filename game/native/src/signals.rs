//! A terminal's Ctrl-C (SIGINT) and a `kill` (SIGTERM) end a process at once
//! by default, before a world with a store writes it on its close. While such a
//! run is live, the first of these signals asks the world to close, waits for
//! its last note as long as an application quit does, and then ends the
//! process by the same signal. A second signal ends it at once, without the
//! wait. Neither signal is watched for a held run in a window, which writes
//! its store only at its end.
//!
//! The watch replaces whatever the process did with these signals before the
//! run, so a signal that was ignored then ends the process now, and after the
//! run each ends the process as by default. Only one run with a store watches
//! in a process: the first run's watch would end a later run at once.
use crate::world::Event;
use std::sync::mpsc::Sender;
use std::sync::Arc;

#[cfg(unix)]
pub(crate) use unix::{watch, Watch};

/// Where a world's thread tells whether it wrote its store (true) or stopped
/// (false), and the watch that reads it; or why no watch could start.
type Watching = Result<Option<(Sender<bool>, Watch)>, String>;

/// Nothing to watch where there are no such signals.
#[cfg(not(unix))]
pub(crate) type Watch = ();

#[cfg(not(unix))]
pub(crate) fn watch(_: bool, _: &Arc<Sender<Event>>, _: &str) -> Watching {
    Ok(None)
}

#[cfg(unix)]
mod unix {
    use super::*;
    use signal_hook::{consts::SIGINT, consts::SIGTERM, flag, iterator::Handle, iterator::Signals};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, Receiver};

    /// SIGTERM and SIGINT, watched while a run is live: whether a signal now
    /// ends the process at once, the watch's handle and its thread. Dropped,
    /// it leaves each signal to end the process as by default.
    pub(crate) struct Watch(Arc<AtomicBool>, Handle, Option<std::thread::JoinHandle<()>>);

    /// Watches for the signals that close the world `events` reaches, if it
    /// keeps saves. `fix` says how to end a run that waits for its save.
    pub(crate) fn watch(keeps: bool, events: &Arc<Sender<Event>>, fix: &'static str) -> Watching {
        if !keeps {
            return Ok(None);
        }
        let refused = |e: std::io::Error| {
            format!("cannot watch SIGTERM and SIGINT: {e}; fix: start the game when the system has threads and files to spare")
        };
        let default = Arc::new(AtomicBool::new(false));
        for signal in [SIGTERM, SIGINT] {
            // The default action must be registered before the flag that arms it.
            flag::register_conditional_default(signal, default.clone()).map_err(refused)?;
            flag::register(signal, default.clone()).map_err(refused)?;
        }
        let mut signals = Signals::new([SIGTERM, SIGINT]).map_err(refused)?;
        let (handle, (end, last), events) = (signals.handle(), mpsc::channel(), events.clone());
        let thread = std::thread::Builder::new().spawn(move || {
            if let Some(signal) = signals.forever().next() {
                closed_by(signal, &events, &last, fix);
            }
        });
        Ok(Some((
            end,
            Watch(default, handle, Some(thread.map_err(refused)?)),
        )))
    }

    /// Closes the world and ends the process: by `signal` once the store is
    /// written, or with status 1 and the reason.
    fn closed_by(signal: i32, events: &Sender<Event>, last: &Receiver<bool>, fix: &str) {
        let _ = events.send(Event::Close);
        let name = signal_hook::low_level::signal_name(signal).unwrap_or("a signal");
        match crate::window::last_note(last, crate::window::QUIT_WAIT, name, fix) {
            Ok(()) => drop(signal_hook::low_level::emulate_default_handler(signal)),
            Err(error) => drop(crate::ended(Err(error))),
        }
        std::process::exit(1);
    }

    impl Drop for Watch {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
            self.1.close();
            if let Some(thread) = self.2.take() {
                let _ = thread.join();
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests;

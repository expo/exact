//! A terminal's Ctrl-C (SIGINT) and a `kill` (SIGTERM) end a process at once
//! by default, before a world with a store writes it on its close.
//! `run_saving_on_signals` takes both signals for the rest of the process. The
//! first of them asks the live world to close, waits for its last note as long
//! as an application quit does, and then ends the process by the same signal.
//! A second signal, or one while no world is live, ends it at once.
//!
//! The other entries never touch these signals. A window or offscreen run
//! reaches the watch only through the `Watch` its `Start` carries, which only
//! that entry sets, so a game that does not use it links none of this.
use crate::world::Event;
use crate::Start;
use exact_game_core::Game;
use std::sync::mpsc::Sender;
use std::sync::Arc;

#[cfg(unix)]
pub(crate) use unix::own;

/// The entry's watch, as a host sees it.
pub(crate) trait Watch: Send + Sync {
    /// Makes the world `events` reaches the one a signal closes, until the
    /// run settles, and gives where the world's thread tells whether it wrote
    /// its store. `fix` says how to end a run that waits for its save.
    /// Refuses a second world while one is live.
    fn live(&'static self, events: &Arc<Sender<Event>>, fix: &'static str) -> Watching;
}

/// A world a signal closes until its run settles.
pub(crate) trait Live: Send {
    /// Call once the world has ended, before the run ends the process. If a
    /// signal closed the world, that signal's thread ends the process, and
    /// this never returns.
    fn settle(&self);
}

/// Where the world's thread tells whether it wrote its store, and its watch.
type Listener = (Sender<bool>, Box<dyn Live>);
type Watching = Result<Listener, String>;

/// The watch of a run of `start`, if the entry watches it, it keeps saves and
/// it is not held: a held run writes its store only at its end, and a close
/// fails it.
#[inline(never)]
pub(crate) fn live<G: Game>(
    start: &Start<G>,
    held: bool,
    events: &Arc<Sender<Event>>,
    fix: &'static str,
) -> Result<Option<Listener>, String> {
    match start.watch() {
        Some(watch) if start.keeps_saves() && !held => watch.live(events, fix).map(Some),
        _ => Ok(None),
    }
}

/// Nothing to watch where there are no such signals.
#[cfg(not(unix))]
pub(crate) fn own() -> Result<Option<&'static dyn Watch>, String> {
    Ok(None)
}

#[cfg(unix)]
mod unix {
    use super::*;
    use signal_hook::{consts::SIGINT, consts::SIGTERM, flag, iterator::Signals};
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
    use std::sync::{Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    /// The world a signal closes now.
    pub(super) enum Slot {
        Idle,
        /// Its events, where its thread tells how it ended, and the fix.
        Live(Arc<Sender<Event>>, Receiver<bool>, &'static str),
        /// A signal took it, and that signal's thread ends the process.
        Claimed,
    }

    pub(super) struct Watched(pub(super) Mutex<Slot>);

    impl Watched {
        fn slot(&self) -> MutexGuard<'_, Slot> {
            self.0.lock().unwrap_or_else(|e| e.into_inner())
        }

        /// What a signal finds: from now on, the signal owns the process's end.
        pub(super) fn claim(&self) -> Slot {
            std::mem::replace(&mut *self.slot(), Slot::Claimed)
        }
    }

    impl Watch for Watched {
        fn live(&'static self, events: &Arc<Sender<Event>>, fix: &'static str) -> Watching {
            let mut slot = self.slot();
            if !matches!(*slot, Slot::Idle) {
                return Err("only one world at a time saves on a signal; fix: start the next world after the last one has ended".into());
            }
            let (end, last) = mpsc::channel();
            *slot = Slot::Live(events.clone(), last, fix);
            Ok((end, Box::new(Guard(self, Default::default()))))
        }
    }

    /// The host's side of a live world, and whether its run has settled.
    struct Guard(&'static Watched, std::cell::Cell<bool>);

    impl Live for Guard {
        fn settle(&self) {
            if self.1.replace(true) {
                return;
            }
            let mut slot = self.0.slot();
            if !matches!(*slot, Slot::Claimed) {
                *slot = Slot::Idle;
                return;
            }
            drop(slot);
            loop {
                std::thread::park();
            }
        }
    }

    /// A run that ends before its world, by a refusal, reports its own end.
    impl Drop for Guard {
        fn drop(&mut self) {
            let mut slot = self.0.slot();
            if !self.1.get() && matches!(*slot, Slot::Live(..)) {
                *slot = Slot::Idle;
            }
        }
    }

    /// Takes SIGTERM and SIGINT for the rest of the process. Before either is
    /// taken, it makes the pipe and the thread that read them, so a refusal
    /// changes nothing.
    pub(crate) fn own() -> Result<Option<&'static dyn Watch>, String> {
        let refused = |e: std::io::Error| {
            format!("cannot watch SIGTERM and SIGINT: {e}; fix: raise the open-file limit, or start the game with exact_game_native::run, which does not save on a signal")
        };
        let mut signals = Signals::new(Vec::<i32>::new()).map_err(refused)?;
        let handle = signals.handle();
        // The entry never returns, so the watch lives as long as the process.
        let watched: &'static Watched = Box::leak(Box::new(Watched(Mutex::new(Slot::Idle))));
        std::thread::Builder::new()
            .spawn(move || {
                for signal in signals.forever() {
                    closed_by(signal, watched);
                }
            })
            .map_err(refused)?;
        // Until both signals are taken, either ends the process by default.
        let armed = Arc::new(AtomicBool::new(true));
        for signal in [SIGTERM, SIGINT] {
            // The default action must be registered before the flag that arms it.
            flag::register_conditional_default(signal, armed.clone()).map_err(refused)?;
            flag::register(signal, armed.clone()).map_err(refused)?;
            handle.add_signal(signal).map_err(refused)?;
        }
        armed.store(false, Ordering::SeqCst);
        Ok(Some(watched))
    }

    /// Closes the live world and ends the process: by `signal` once the store
    /// is written, or with status 1 and the reason.
    fn closed_by(signal: i32, watched: &Watched) {
        if let Slot::Live(events, last, fix) = watched.claim() {
            let _ = events.send(Event::Close);
            let name = signal_hook::low_level::signal_name(signal).unwrap_or("a signal");
            if let Err(error) = saved(&last, crate::window::QUIT_WAIT, name, fix) {
                // A closed standard error must not keep the process from ending.
                let _ = writeln!(std::io::stderr(), "{error}");
                std::process::exit(1);
            }
        }
        drop(signal_hook::low_level::emulate_default_handler(signal));
        std::process::exit(1);
    }

    /// Waits no longer than `wait` after the signal `name` for the world's
    /// thread to tell whether it wrote its store. A world that stopped has
    /// printed why. A run whose world never told may report its own end in the
    /// time left.
    pub(super) fn saved(
        last: &Receiver<bool>,
        wait: Duration,
        name: &str,
        fix: &str,
    ) -> Result<(), String> {
        let deadline = Instant::now() + wait;
        let what = match last.recv_timeout(wait) {
            Ok(saved) => return if saved { Ok(()) } else { Err(String::new()) },
            Err(RecvTimeoutError::Timeout) => format!("did not close within {wait:?} of"),
            Err(RecvTimeoutError::Disconnected) => {
                std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
                "ended without telling how it closed after".into()
            }
        };
        let unconfirmed = "The last save is unconfirmed.";
        Err(format!("the world {what} {name}. {unconfirmed} {fix}"))
    }
}

#[cfg(all(test, unix))]
mod tests;

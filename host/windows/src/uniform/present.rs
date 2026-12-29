//! The thread that has the GPU and shows each frame, in step with the system's compositor.
use super::File;
use exact_uniform_windows::{self as uniform, wait_for_refresh, View};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
        Arc, Mutex,
    },
    thread::JoinHandle,
    time::Duration,
};

/// How long nothing is drawn before the memory for the next scroll goes.
const REST: Duration = Duration::from_secs(1);
/// The longest wait for the compositor, which stops while the display is off.
const REFRESH: u32 = 100;
/// How often in a row a GPU can be lost before the window gives up.
const LOSSES: u32 = 3;

pub(super) struct Update {
    /// It has all of the page, for a window that shows nothing.
    pub fresh: bool,
    pub frame: uniform::Update<File>,
}

#[derive(Default)]
struct State {
    lost: AtomicBool,
    failure: Mutex<Option<String>>,
}

/// Shows frames in a window.
pub(crate) struct Presenter {
    updates: Option<SyncSender<Update>>,
    state: Arc<State>,
    thread: Option<JoinHandle<()>>,
}

impl Presenter {
    /// `window` is an `HWND`. `wake` asks the engine for a frame, after the GPU was lost.
    pub fn start(window: usize, wake: impl Fn() + Send + 'static) -> Result<Self, String> {
        // The engine gives its next frame once this thread can draw it, so none waits long.
        let (updates, incoming) = mpsc::sync_channel(0);
        let state = Arc::new(State::default());
        let shared = state.clone();
        let show = move || {
            let mut losses = 0;
            loop {
                let failed = match View::open(window, || ()) {
                    Ok(mut view) => {
                        let shown = show(&mut view, &incoming, &mut losses);
                        let Err(why) = shown else { return };
                        losses += 1;
                        eprintln!("The uniform renderer starts again: {why}");
                        (losses == LOSSES).then_some(why)
                    }
                    Err(why) => Some(why),
                };
                let stops = failed.is_some();
                *shared.failure.lock().unwrap() = failed;
                shared.lost.store(true, Ordering::Release);
                wake();
                if stops {
                    return;
                }
            }
        };
        let thread = std::thread::Builder::new().name("exact-uniform".into());
        Ok(Self {
            updates: Some(updates),
            state,
            thread: Some(thread.spawn(show).map_err(|e| e.to_string())?),
        })
    }

    pub fn is_lost(&self) -> bool {
        self.state.lost.load(Ordering::Acquire)
    }

    /// Give the window its next frame, once it shows the one before.
    pub(super) fn show(&self, update: Update) -> Result<(), String> {
        if let Some(why) = self.state.failure.lock().unwrap().take() {
            return Err(format!("This app cannot draw on this computer: {why}"));
        }
        if update.fresh {
            self.state.lost.store(false, Ordering::Release);
        }
        // A thread that stopped has said why, or says so to the frame that it wakes the engine for.
        let updates = self.updates.as_ref().expect("a presenter that runs");
        let _ = updates.send(update);
        Ok(())
    }
}

impl Drop for Presenter {
    fn drop(&mut self) {
        self.updates = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Shows frames until the engine gives no more.
fn show(view: &mut View<File>, updates: &Receiver<Update>, losses: &mut u32) -> Result<(), String> {
    // A frame that waited while the last GPU was lost has only a part of the page.
    let mut next = loop {
        match updates.recv() {
            Ok(update) if update.fresh => break Some(update),
            Ok(_) => (),
            Err(_) => return Ok(()),
        }
    };
    let (mut more, mut rested) = (false, true);
    loop {
        let update = match next.take() {
            Some(update) => Some(update),
            None if more => updates.try_recv().ok(),
            None if rested => match updates.recv() {
                Ok(update) => Some(update),
                Err(_) => return Ok(()),
            },
            None => match updates.recv_timeout(REST) {
                Ok(update) => Some(update),
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
                Err(RecvTimeoutError::Timeout) => {
                    view.rest()?;
                    rested = true;
                    continue;
                }
            },
        };
        if let Some(update) = update {
            view.update(update.frame)?;
        }
        more = view.refresh()?;
        (*losses, rested) = (0, false);
        wait_for_refresh(REFRESH);
    }
}

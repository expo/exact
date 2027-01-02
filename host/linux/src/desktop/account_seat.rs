//! How a window reaches the door of its account, and the engine that it shows.
use super::*;
use exact_auth_door::{AccountEngine, One, Outbound, Windows};
use exact_store_file_host::NativeDirectory;
use std::ops::{Deref, DerefMut};
use std::sync::mpsc::RecvTimeoutError;

pub(super) type Door<'a, B, W> = AccountDoor<'a, B, NativeDirectory, W>;

pub(super) trait Seat<'a, B: LeasedBackend + 'static>:
    DerefMut<Target = Door<'a, B, Self::Shows>>
{
    type Shows: Windows;

    fn engine(&mut self) -> Option<&mut AccountEngine>;
    fn engine_ref(&self) -> Option<&AccountEngine>;
    /// Whether the partition has answered the first read of this window.
    fn read_landed(&self) -> bool;
    /// What the door has for this window to send.
    fn take_outbound(&mut self) -> Outbound;
    /// The next input. `shown` is the login that the window shows, and another window can end it
    /// while this one waits. The input then stays for the next screen.
    fn next(
        &mut self,
        events: &Receiver<Action>,
        within: Option<Duration>,
        shown: Option<u64>,
    ) -> impl Future<Output = Result<Action, RecvTimeoutError>>;
    /// As [`AccountDoor::open_stream`], for the engine of this window.
    #[cfg(feature = "event-streams")]
    fn open_stream(
        &mut self,
        generation: u64,
        url: &str,
        headers: Vec<(String, String)>,
        open: impl FnOnce(Vec<(String, String)>),
    ) -> Result<(), exact_auth_door::Unopened>;
    /// The window has closed. Its edits are saved, and the requests in `lanes` still end.
    fn end(self, events: &Receiver<Action>, lanes: requests::Lanes) -> Result<(), String>;
    /// What the frame that empties this window carries.
    #[cfg(feature = "collection-windows")]
    fn left(&mut self) -> Option<Arc<Left>> {
        None
    }
}

/// The only window of an app. It has the door itself.
pub(super) struct Alone<'a, B: LeasedBackend + 'static>(pub Door<'a, B, One>);

impl<'a, B: LeasedBackend + 'static> Deref for Alone<'a, B> {
    type Target = Door<'a, B, One>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<B: LeasedBackend + 'static> DerefMut for Alone<'_, B> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<'a, B: LeasedBackend + 'static> Seat<'a, B> for Alone<'a, B> {
    type Shows = One;

    fn engine(&mut self) -> Option<&mut AccountEngine> {
        self.0.engine()
    }

    fn engine_ref(&self) -> Option<&AccountEngine> {
        self.0.engine_ref()
    }

    fn read_landed(&self) -> bool {
        self.0.read_landed()
    }

    fn take_outbound(&mut self) -> Outbound {
        self.0.take_outbound()
    }

    fn next(
        &mut self,
        events: &Receiver<Action>,
        within: Option<Duration>,
        _: Option<u64>,
    ) -> impl Future<Output = Result<Action, RecvTimeoutError>> {
        backend::receive(events, within)
    }

    #[cfg(feature = "event-streams")]
    fn open_stream(
        &mut self,
        generation: u64,
        url: &str,
        headers: Vec<(String, String)>,
        open: impl FnOnce(Vec<(String, String)>),
    ) -> Result<(), exact_auth_door::Unopened> {
        self.0.open_stream(generation, url, headers, open)
    }

    fn end(self, events: &Receiver<Action>, lanes: requests::Lanes) -> Result<(), String> {
        let closing = self.0.begin_close();
        let closed = closing.map_or(Ok(()), |closing| origin::drain(closing, events));
        lanes.finish();
        closed
    }
}

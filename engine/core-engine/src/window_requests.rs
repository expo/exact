//! What displayed elements ask of the window itself (LLP 1172.008.001 D4). The wake result's
//! holders decide it, so the same rules say when an element is displayed.
use crate::wake::{Requests, WakeChange};
use alloc::boxed::Box;
use exact_core_plan::vocab::PropId;

#[derive(Default)]
pub(crate) struct Window {
    capture: Requests<{ PropId::Screencapture as u16 }>,
}

/// The changes of one revision, read before the revision takes them.
pub(crate) struct WindowChange {
    capture: WakeChange,
}

impl Window {
    /// Nothing where no element of `plan` asks.
    pub fn of(plan: &exact_plan::Plan) -> Option<Box<Self>> {
        exact_core_plan::window_requests_required(plan).then(|| {
            Box::new(Self {
                capture: Requests::of(plan),
            })
        })
    }

    pub fn open(&mut self) {
        self.capture.open();
    }

    pub fn close(&mut self) {
        self.capture.close();
    }
}

/// `screencapture="none"` in the last revision.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capture {
    /// An element that asks is displayed.
    pub shown: bool,
    /// An element that asks is mounted. A page under another one is, and a back gesture shows it.
    pub mounted: bool,
}

impl<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>
    crate::CoreEngine<DATA, EDITS, ROUTES, SELECT>
{
    pub fn capture(&self) -> Capture {
        let held = self.window_requests.as_ref().map(|w| &w.capture);
        held.map_or_else(Capture::default, |held| Capture {
            shown: held.state().held,
            mounted: held.mounted(),
        })
    }

    pub(crate) fn window_change(&self) -> Option<WindowChange> {
        let window = self.window_requests.as_ref()?;
        Some(WindowChange {
            capture: self.request_change(&window.capture),
        })
    }

    pub(crate) fn refresh_window(&mut self, change: Option<WindowChange>) {
        let (Some(change), Some(mut window)) = (change, self.window_requests.take()) else {
            return;
        };
        self.revise_requests(&mut window.capture, change.capture);
        window.capture.commit();
        self.window_requests = Some(window);
    }
}

#[cfg(all(test, exact_engine_development))]
#[path = "window_requests_tests.rs"]
mod tests;

//! What the windows of one app share, and what each later one takes from the first
//! (LLP 1271.005 D17).
use crate::{saved, Kept, Standard};
#[cfg(feature = "picture-cache")]
use exact_windows::Reads;
use exact_windows::{Local, Service};
use std::sync::{Arc, Mutex};

/// Opened for the first window that needs it. One record of an unfinished write, one file of rows
/// and one folder of pictures then have one writer.
#[derive(Clone, Default)]
pub(crate) struct Carriers(Arc<Mutex<State>>);

type Rows = Arc<Mutex<Local>>;

#[derive(Default)]
struct State {
    windows: u64,
    service: Option<Service>,
    #[cfg(feature = "picture-cache")]
    reads: Option<Reads>,
    local: Option<Rows>,
}

fn opened<T>(slot: &mut Option<T>, open: impl FnOnce() -> Result<T, String>) -> Result<&T, String> {
    if slot.is_none() {
        *slot = Some(open()?);
    }
    Ok(slot.as_ref().unwrap())
}

impl Carriers {
    /// The sender of writes, and a number for the window that asks.
    pub fn service(
        &self,
        open: impl FnOnce() -> Result<Service, String>,
    ) -> Result<(Service, u64), String> {
        let mut state = self.0.lock().unwrap();
        state.windows += 1;
        let window = state.windows;
        Ok((opened(&mut state.service, open)?.clone(), window))
    }

    #[cfg(feature = "picture-cache")]
    pub fn reads(&self, open: impl FnOnce() -> Result<Reads, String>) -> Result<Reads, String> {
        Ok(opened(&mut self.0.lock().unwrap().reads, open)?.window())
    }

    pub fn local(&self, open: impl FnOnce() -> Result<Local, String>) -> Result<Rows, String> {
        let open = || Ok(Arc::new(Mutex::new(open()?)));
        Ok(opened(&mut self.0.lock().unwrap().local, open)?.clone())
    }
}

/// The parts of the first window's page that a later one takes over.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) struct Together {
    kept: Option<Kept>,
    carriers: Carriers,
    place: Option<exact_windows::place::Read>,
    /// The app holds its folder until its last window has closed.
    _instance: Option<saved::Folder>,
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
impl Together {
    pub fn of(first: &mut Standard) -> Self {
        Self {
            kept: first.kept.clone(),
            carriers: first.carriers.clone(),
            place: first.place.clone(),
            _instance: first._instance.take(),
        }
    }

    pub fn join(&self, page: &mut Standard) {
        page.kept = self.kept.clone();
        page.carriers = self.carriers.clone();
        page.place = self.place.clone();
    }
}

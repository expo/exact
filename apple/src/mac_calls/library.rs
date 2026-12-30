//! The app's compiled code (LLP 1279). A call whose source a library offers goes to that library's
//! thread. The other calls stay with the worker.
use super::{Answers, Batch, Ticket, Wake};
use crate::Interim;
use exact_engine_api::Engine;
pub use exact_library_session::AppLibraries;
#[cfg(not(exact_app_http))]
use exact_library_session::NoNetwork;
use exact_library_session::{abi, Libraries as SessionLibraries};
use std::sync::Arc;

pub(super) struct Libraries {
    inner: SessionLibraries<Ticket>,
    epoch: u64,
    account: Option<String>,
    /// The session's own, because the thread of the other calls can end earlier.
    _wake: Arc<Wake>,
    #[cfg(exact_app_http)]
    sender: Arc<std::sync::OnceLock<crate::url_session::Sender<()>>>,
}

impl Libraries {
    pub fn new(wake: &Arc<Wake>) -> Self {
        // A library's thread can outlive the session.
        let weak = Arc::downgrade(wake);
        Self {
            inner: SessionLibraries::new(move || {
                if let Some(wake) = weak.upgrade() {
                    wake.post(false);
                }
            }),
            epoch: 0,
            account: None,
            _wake: wake.clone(),
            #[cfg(exact_app_http)]
            sender: Arc::default(),
        }
    }

    /// An empty sibling sharing this instance's wake target and HTTP sender, used to stage
    /// installation and roll back automatically if open-time checks fail.
    pub fn sibling(&self) -> Self {
        Self {
            inner: SessionLibraries::new({
                let weak = Arc::downgrade(&self._wake);
                move || {
                    if let Some(wake) = weak.upgrade() {
                        wake.post(false);
                    }
                }
            }),
            epoch: self.epoch,
            account: self.account.clone(),
            _wake: self._wake.clone(),
            #[cfg(exact_app_http)]
            sender: self.sender.clone(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    #[cfg(exact_app_direct)]
    pub fn libraries(&self) -> Vec<exact_library_session::Library> {
        self.inner.libraries()
    }

    pub fn set_plan(&mut self, plan: &exact_plan::Plan) {
        self.inner.set_plan(plan);
    }

    pub fn has_plan(&self) -> bool {
        self.inner.has_plan()
    }

    /// # Safety
    /// `app` is what the build linked for this app.
    pub unsafe fn install(&mut self, app: &AppLibraries) -> Result<(), String> {
        #[cfg(exact_app_http)]
        {
            let sender = self.sender.clone();
            self.inner.install(app, &abi::Platform::NONE, |grants| {
                let sender = sender.clone();
                exact_library_session::network::Network::new(
                    grants,
                    Arc::new(move |call| {
                        let sender = sender.get().ok_or("the host installed no HTTP sender")?;
                        Ok(Arc::new(sender.owned_by(call)))
                    }),
                )
            })
        }
        #[cfg(not(exact_app_http))]
        {
            self.inner
                .install(app, &abi::Platform::NONE, |_| Ok((NoNetwork, ())))
        }
    }

    #[cfg(exact_app_http)]
    pub fn send_with(&self, sender: crate::url_session::Sender<()>) {
        let _ = self.sender.set(sender);
    }

    /// Asks the libraries for the calls that are theirs, and leaves the others in `calls`.
    pub fn take(&mut self, calls: &mut Batch) {
        self.inner.take(calls, |cap| Interim::info(cap).ticket);
    }

    /// The answers that came since the last time, without those that the session dropped.
    pub fn answers(&mut self) -> Answers {
        self.inner.answers()
    }

    /// Drops the calls that `live` refuses, which also stops their requests.
    pub fn retain(&mut self, live: impl Fn(&Ticket) -> bool) {
        self.inner.retain(live);
    }

    pub fn init_account(&mut self, epoch: u64, account: Option<&str>) {
        self.epoch = epoch;
        self.account = account.map(str::to_owned);
    }

    /// Closes open libraries (stopping their requests and failing waiting calls) whenever the
    /// session's auth fence or navigation epoch advances, or the signed-in account changes.
    pub fn sync_account(&mut self, epoch: u64, account: Option<&str>, fenced: bool) {
        let changed = fenced || epoch != self.epoch || self.account.as_deref() != account;
        self.epoch = epoch;
        self.account = account.map(str::to_owned);
        if changed {
            self.inner.reset("the account changed");
        }
    }

    pub fn idle(&self) -> bool {
        self.inner.idle()
    }
}

#[cfg(test)]
#[path = "library_tests.rs"]
mod tests;

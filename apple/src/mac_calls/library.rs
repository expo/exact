//! The app's compiled code (LLP 1279). A call whose source a library offers goes to that library's
//! thread. The other calls stay with the worker.
use super::{Answers, Batch, Ticket, Wake};
use crate::Interim;
use exact_engine_api::{CallFailure, CallFailureKind, Engine, Reply};
use exact_library_carrier::{abi, Answer, Carrier, Failure, Library};
#[cfg(not(exact_app_http))]
use exact_library_carrier::{Replies, Request, Services, Token};
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Weak,
    },
};

#[cfg(exact_app_http)]
mod network;

/// What the build links for an app: the entry of each library, and the lines of `grants` in `app.json`.
#[repr(C)]
pub struct AppLibraries {
    entries: *const unsafe extern "C" fn() -> *const abi::Library,
    count: usize,
    grants: abi::Bytes,
}

#[cfg(test)]
impl AppLibraries {
    pub(super) fn linked(
        entries: &'static [unsafe extern "C" fn() -> *const abi::Library],
        grants: &'static str,
    ) -> Self {
        Self {
            entries: entries.as_ptr(),
            count: entries.len(),
            grants: abi::Bytes {
                data: grants.as_ptr(),
                length: grants.len(),
            },
        }
    }
}

pub(super) struct Libraries {
    open: Vec<(Library, Carrier)>,
    /// The calls that a library has, by ticket: which library, its number there, and the capability.
    asked: BTreeMap<u64, (usize, u64, Ticket)>,
    answered: Arc<Answered>,
    answers: mpsc::Receiver<(u64, Reply)>,
    #[cfg(exact_app_http)]
    sender: Arc<std::sync::OnceLock<crate::url_session::Sender<()>>>,
}

struct Answered {
    answers: mpsc::Sender<(u64, Reply)>,
    /// Whether the session has a wake that it has not acted on.
    posted: AtomicBool,
    wake: Weak<Wake>,
}

impl Answered {
    fn give(&self, ticket: u64, answer: Answer) {
        let failure = |code: Option<&str>, message| {
            CallFailure::with_source_code(
                CallFailureKind::Unavailable,
                message,
                code.map(Into::into),
            )
        };
        let answer = answer.map_err(|why| match why {
            Failure::App { code, message } => failure(Some(&code), message),
            Failure::Unavailable(message) => failure(None, message),
            Failure::Unknown(message) => failure(Some("E_UNKNOWN"), message),
        });
        if self.answers.send((ticket, Reply::Called(answer))).is_err() {
            return;
        }
        if !self.posted.swap(true, Ordering::AcqRel) {
            if let Some(wake) = self.wake.upgrade() {
                wake.post(false);
            }
        }
    }
}

impl Libraries {
    pub fn new(wake: &Arc<Wake>) -> Self {
        let (send, answers) = mpsc::channel();
        Self {
            open: Vec::new(),
            asked: BTreeMap::new(),
            answered: Arc::new(Answered {
                answers: send,
                posted: AtomicBool::new(false),
                wake: Arc::downgrade(wake),
            }),
            answers,
            #[cfg(exact_app_http)]
            sender: Arc::default(),
        }
    }

    /// # Safety
    /// `app` is what the build linked for this app.
    pub unsafe fn install(&mut self, app: &AppLibraries) -> Result<(), String> {
        let grants = match app.grants.length {
            0 => &[][..],
            length => std::slice::from_raw_parts(app.grants.data, length),
        };
        let grants = std::str::from_utf8(grants).map_err(|e| e.to_string())?;
        for at in 0..app.count {
            let library = Library::new((*app.entries.add(at))())?;
            if let Some(name) = library.sources().find(|name| self.owner(name).is_some()) {
                return Err(format!("two libraries offer the source `{name}`"));
            }
            #[cfg(exact_app_http)]
            let services = network::Network::new(grants, self.sender.clone())?;
            #[cfg(not(exact_app_http))]
            let services = {
                let _ = grants;
                |replies| NoNetwork(replies)
            };
            let carrier = Carrier::start(library.clone(), services);
            self.open.push((library, carrier));
        }
        Ok(())
    }

    #[cfg(exact_app_http)]
    pub fn send_with(&self, sender: crate::url_session::Sender<()>) {
        let _ = self.sender.set(sender);
    }

    fn owner(&self, source: &str) -> Option<usize> {
        let offers = |(library, _): &(Library, _)| library.sources().any(|name| name == source);
        self.open.iter().position(offers)
    }

    /// Asks the libraries for the calls that are theirs, and leaves the others in `calls`.
    pub fn take(&mut self, calls: &mut Batch) {
        if self.open.is_empty() {
            return;
        }
        for call in std::mem::take(calls) {
            let Some(owner) = self.owner(&call.source) else {
                calls.push(call);
                continue;
            };
            let ticket = Interim::info(&call.capability).ticket;
            let answered = self.answered.clone();
            let id = self.open[owner]
                .1
                .ask(&call.source, call.args, Vec::new(), move |answer| {
                    answered.give(ticket, answer);
                });
            self.asked.insert(ticket, (owner, id, call.capability));
        }
    }

    /// The answers that came since the last time, without those that the session dropped.
    pub fn answers(&mut self) -> Answers {
        // An answer that arrives after this posts another wake.
        self.answered.posted.store(false, Ordering::Release);
        let asked = &mut self.asked;
        let of = |(ticket, reply)| asked.remove(&ticket).map(|(_, _, cap)| (cap, reply));
        self.answers.try_iter().filter_map(of).collect()
    }

    /// Drops the calls that `live` refuses, which also stops their requests.
    pub fn retain(&mut self, live: impl Fn(&Ticket) -> bool) {
        for (_, (owner, id, _)) in self.asked.extract_if(.., |_, (_, _, cap)| !live(cap)) {
            self.open[owner].1.drop_call(id);
        }
    }

    pub fn idle(&self) -> bool {
        self.asked.is_empty()
    }
}

/// An app without a `net.fetch` line links no way to send a request.
#[cfg(not(exact_app_http))]
struct NoNetwork(Replies);

#[cfg(not(exact_app_http))]
impl Services for NoNetwork {
    fn send(&mut self, token: Token, _: Request) {
        let why = "Add a net.fetch line for this address to grants in app.json";
        self.0.give(token, Err(why.into()));
    }

    fn stop(&mut self, _: Token) {}
}

#[cfg(test)]
#[path = "library_tests.rs"]
mod tests;

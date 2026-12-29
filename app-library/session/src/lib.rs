//! Per-session compiled app libraries (LLP 1279). Shared by every native host so each routes
//! sources, cancels dropped calls, maps failures and checks grants identically (P11).
use exact_engine_api::{Call, CallFailure, CallFailureKind, Reply as EngineReply};
pub use exact_library_carrier::{
    abi, Answer, Carrier, Failure, Library, Replies, Reply, Request, Services, Table, Token,
};
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
};

#[cfg(feature = "http")]
pub mod network;

/// What the build links or packs for an app: each library's entry and `grants` from `app.json`.
#[repr(C)]
pub struct AppLibraries {
    entries: *const abi::Entry,
    count: usize,
    grants: abi::Bytes,
}

impl AppLibraries {
    pub const fn linked(entries: &'static [abi::Entry], grants: &'static str) -> Self {
        Self {
            entries: entries.as_ptr(),
            count: entries.len(),
            grants: abi::Bytes {
                data: grants.as_ptr(),
                length: grants.len(),
            },
        }
    }

    /// # Safety
    /// `self` was created by the build's `entry.c` or [`Self::linked`].
    pub unsafe fn grants_str(&self) -> Result<&str, String> {
        let grants = match self.grants.length {
            0 => &[][..],
            length => std::slice::from_raw_parts(self.grants.data, length),
        };
        std::str::from_utf8(grants).map_err(|e| e.to_string())
    }
}

/// One session's open compiled libraries and in-flight calls.
pub struct Libraries<Cap> {
    open: Vec<(Library, Carrier)>,
    /// The calls that a library has, by ticket: which library, its number there, and the capability.
    asked: BTreeMap<u64, (usize, u64, Cap)>,
    answered: Arc<Answered>,
    answers: mpsc::Receiver<(u64, EngineReply)>,
}

struct Answered {
    answers: mpsc::Sender<(u64, EngineReply)>,
    /// Whether the session has a wake that it has not acted on.
    posted: AtomicBool,
    wake: Box<dyn Fn() + Send + Sync>,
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
        if self
            .answers
            .send((ticket, EngineReply::Called(answer)))
            .is_err()
        {
            return;
        }
        if !self.posted.swap(true, Ordering::AcqRel) {
            (self.wake)();
        }
    }
}

impl<Cap> Libraries<Cap> {
    /// `wake` runs on a library's thread after an answer is queued and must hold only a weak
    /// reference to the session's own wake target so closing a session releases it.
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        let (send, answers) = mpsc::channel();
        Self {
            open: Vec::new(),
            asked: BTreeMap::new(),
            answered: Arc::new(Answered {
                answers: send,
                posted: AtomicBool::new(false),
                wake: Box::new(wake),
            }),
            answers,
        }
    }

    /// Opens the libraries of `app` with `platform`, refusing duplicate source names.
    ///
    /// # Safety
    /// `app` is what the build linked or packed for this app, and `platform` remains valid until
    /// the process ends.
    pub unsafe fn install<S, F>(
        &mut self,
        app: &AppLibraries,
        platform: &abi::Platform,
        mut make_services: impl FnMut(&str) -> Result<F, String>,
    ) -> Result<(), String>
    where
        S: Services + 'static,
        F: FnOnce(Replies) -> S,
    {
        let grants = app.grants_str()?;
        for at in 0..app.count {
            let entry = *app.entries.add(at);
            let library = Library::new(entry(platform))?;
            if let Some(name) = library.sources().find(|name| self.owner(name).is_some()) {
                return Err(format!("two libraries offer the source `{name}`"));
            }
            let services = make_services(grants)?;
            let carrier = Carrier::start(library.clone(), services);
            self.open.push((library, carrier));
        }
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    pub fn owner(&self, source: &str) -> Option<usize> {
        let offers = |(library, _): &(Library, _)| library.sources().any(|name| name == source);
        self.open.iter().position(offers)
    }

    /// Asks the owning library for `source` and returns `true`, or leaves it untouched and returns
    /// `false` when no library offers it.
    pub fn ask(&mut self, ticket: u64, cap: Cap, source: &str, args: Vec<u8>) -> bool {
        let Some(owner) = self.owner(source) else {
            return false;
        };
        let answered = self.answered.clone();
        let id = self.open[owner]
            .1
            .ask(source, args, Vec::new(), move |answer| {
                answered.give(ticket, answer);
            });
        self.asked.insert(ticket, (owner, id, cap));
        true
    }

    /// Asks the libraries for the calls that are theirs, and leaves the others in `calls`.
    pub fn take(&mut self, calls: &mut Vec<Call<Cap>>, ticket_of: impl Fn(&Cap) -> u64) {
        if self.open.is_empty() {
            return;
        }
        for call in std::mem::take(calls) {
            let ticket = ticket_of(&call.capability);
            let Some(owner) = self.owner(&call.source) else {
                calls.push(call);
                continue;
            };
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
    pub fn answers(&mut self) -> Vec<(Cap, EngineReply)> {
        // An answer that arrives after this posts another wake.
        self.answered.posted.store(false, Ordering::Release);
        let asked = &mut self.asked;
        let of = |(ticket, reply)| asked.remove(&ticket).map(|(_, _, cap)| (cap, reply));
        self.answers.try_iter().filter_map(of).collect()
    }

    /// Drops the calls that `live` refuses, which also stops their requests.
    pub fn retain(&mut self, live: impl Fn(&Cap) -> bool) {
        for (_, (owner, id, _)) in self.asked.extract_if(.., |_, (_, _, cap)| !live(cap)) {
            self.open[owner].1.drop_call(id);
        }
    }

    pub fn idle(&self) -> bool {
        self.asked.is_empty()
    }
}

/// An app without a `net.fetch` line links no way to send a request.
pub struct NoNetwork(pub Replies);

impl Services for NoNetwork {
    fn send(&mut self, token: Token, _: Request) {
        let why = "Add a net.fetch line for this address to grants in app.json";
        self.0.give(token, Err(why.into()));
    }

    fn stop(&mut self, _: Token) {}
}

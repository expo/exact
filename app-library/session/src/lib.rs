//! Per-session compiled app libraries (LLP 1279). Shared by every native host so each routes
//! sources, cancels dropped calls, maps failures and checks grants identically (P11).
use exact_engine_api::{Call, CallFailure, CallFailureKind, Reply as EngineReply};
pub use exact_library_carrier::{
    abi, Answer, Carrier, Failure, Library, Replies, Reply, Request, Services, Table, Token,
};
use std::{
    any::Any,
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

#[cfg(feature = "http")]
pub mod network;
mod tables;

/// What the build links or packs for an app: each library's entry and `grants` from `app.json`.
#[repr(C)]
pub struct AppLibraries {
    entries: *const abi::Entry,
    count: usize,
    grants: abi::Bytes,
}

impl AppLibraries {
    pub const fn linked(entries: &'static [abi::Entry], grants: &str) -> Self {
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
    /// Precomputed flat-record list layouts for library-owned sources.
    layouts: BTreeMap<String, Vec<Option<exact_slab::RowLayout>>>,
    plan_set: bool,
    /// Immediate argument failures queued for delivery through the same `answers()` loop.
    failed: Vec<(Cap, EngineReply)>,
    /// The calls that a library has, by ticket: which library, its number there, and the capability.
    asked: BTreeMap<u64, (usize, u64, Cap)>,
    answered: Arc<Answered>,
    /// Ends the services of each library as the session closes, though a library's own thread can
    /// still be in a turn.
    _closes: Vec<Box<dyn Any + Send>>,
}

struct Answered {
    /// The session has a wake for the first answer, and takes all of them at once.
    answers: Mutex<Vec<(u64, EngineReply)>>,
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
        let mut answers = self.answers.lock().unwrap();
        answers.push((ticket, EngineReply::Called(answer)));
        let first = answers.len() == 1;
        drop(answers);
        if first {
            (self.wake)();
        }
    }
}

impl<Cap> Libraries<Cap> {
    /// `wake` runs on a library's thread after an answer is queued and must hold only a weak
    /// reference to the session's own wake target so closing a session releases it.
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            open: Vec::new(),
            layouts: BTreeMap::new(),
            plan_set: false,
            failed: Vec::new(),
            asked: BTreeMap::new(),
            answered: Arc::new(Answered {
                answers: Mutex::default(),
                wake: Box::new(wake),
            }),
            _closes: Vec::new(),
        }
    }

    /// Computes table layouts for installed library sources from `plan`.
    pub fn set_plan(&mut self, plan: &exact_plan::Plan) {
        self.layouts =
            tables::source_layouts(plan, self.open.iter().flat_map(|(lib, _)| lib.sources()));
        self.plan_set = true;
    }

    pub fn has_plan(&self) -> bool {
        self.plan_set
    }

    /// Opens the libraries of `app` with `platform`, refusing duplicate source names. `services`
    /// gives what a library asks for, and a value whose drop ends that.
    ///
    /// # Safety
    /// `app` is what the build linked or packed for this app, and `platform` remains valid until
    /// the process ends.
    pub unsafe fn install<S, F, C>(
        &mut self,
        app: &AppLibraries,
        platform: &abi::Platform,
        mut services: impl FnMut(&str) -> Result<(F, C), String>,
    ) -> Result<(), String>
    where
        S: Services + 'static,
        F: FnOnce(Replies) -> S,
        C: Any + Send,
    {
        let grants = app.grants_str()?;
        for at in 0..app.count {
            let entry = *app.entries.add(at);
            let library = Library::new(entry(platform))?;
            if let Some(name) = library.sources().find(|name| self.owner(name).is_some()) {
                return Err(format!("two libraries offer the source `{name}`"));
            }
            let (services, closes) = services(grants)?;
            self._closes.push(Box::new(closes));
            let carrier = Carrier::start(library.clone(), services);
            self.open.push((library, carrier));
        }
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    /// Clones of the currently open libraries (for sharing direct functions with `IbexAppCarrier`).
    pub fn libraries(&self) -> Vec<Library> {
        self.open.iter().map(|(lib, _)| lib.clone()).collect()
    }

    pub fn owner(&self, source: &str) -> Option<usize> {
        let offers = |(library, _): &(Library, _)| library.sources().any(|name| name == source);
        self.open.iter().position(offers)
    }

    /// Asks the owning library for `source` and returns `true`, or leaves it untouched and returns
    /// `false` when no library offers it.
    pub fn ask(&mut self, ticket: u64, cap: Cap, source: &str, args: Vec<u8>) -> bool {
        self.ask_tables(ticket, cap, source, args, Vec::new())
    }

    fn ask_tables(
        &mut self,
        ticket: u64,
        cap: Cap,
        source: &str,
        args: Vec<u8>,
        tables: Vec<Table>,
    ) -> bool {
        let Some(owner) = self.owner(source) else {
            return false;
        };
        let answered = self.answered.clone();
        let id = self.open[owner].1.ask(source, args, tables, move |answer| {
            answered.give(ticket, answer);
        });
        self.asked.insert(ticket, (owner, id, cap));
        true
    }

    /// Asks the libraries for the calls that are theirs, and leaves the others in `calls`.
    /// Flat-record list arguments for library sources are encoded in one pass from plan bytes
    /// straight into IBSL table memory; `app.ts` calls are left untouched.
    pub fn take(&mut self, calls: &mut Vec<Call<Cap>>, ticket_of: impl Fn(&Cap) -> u64) {
        if self.open.is_empty() {
            return;
        }
        let mut woke_failed = false;
        for call in std::mem::take(calls) {
            if self.owner(&call.source).is_none() {
                calls.push(call);
                continue;
            }
            let ticket = ticket_of(&call.capability);
            if let Some(layouts) = self.layouts.get(&call.source) {
                match tables::split_call_args(&call.source, layouts, &call.args) {
                    Ok((args, tables)) => {
                        self.ask_tables(ticket, call.capability, &call.source, args, tables);
                    }
                    Err(why) => {
                        let first = self.failed.is_empty();
                        self.failed.push((
                            call.capability,
                            EngineReply::Called(Err(CallFailure::new(
                                CallFailureKind::BadArguments,
                                why,
                            ))),
                        ));
                        if first {
                            woke_failed = true;
                        }
                    }
                }
            } else {
                self.ask(ticket, call.capability, &call.source, call.args);
            }
        }
        if woke_failed {
            (self.answered.wake)();
        }
    }

    /// The answers that came since the last time, without those that the session dropped.
    pub fn answers(&mut self) -> Vec<(Cap, EngineReply)> {
        let mut out = std::mem::take(&mut self.failed);
        let answers = std::mem::take(&mut *self.answered.answers.lock().unwrap());
        let asked = &mut self.asked;
        out.extend(
            answers.into_iter().filter_map(|(ticket, reply)| {
                asked.remove(&ticket).map(|(_, _, cap)| (cap, reply))
            }),
        );
        out
    }

    /// Drops the calls that `live` refuses, which also stops their requests.
    pub fn retain(&mut self, live: impl Fn(&Cap) -> bool) {
        self.failed.retain(|(cap, _)| live(cap));
        for (_, (owner, id, _)) in self.asked.extract_if(.., |_, (_, _, cap)| !live(cap)) {
            self.open[owner].1.drop_call(id);
        }
    }

    pub fn idle(&self) -> bool {
        self.asked.is_empty() && self.failed.is_empty()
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

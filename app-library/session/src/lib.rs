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
pub mod tables;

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
            asked: BTreeMap::new(),
            answered: Arc::new(Answered {
                answers: Mutex::default(),
                wake: Box::new(wake),
            }),
            _closes: Vec::new(),
        }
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
        self.ask_with_tables(ticket, cap, source, args, Vec::new())
    }

    /// As [`Self::ask`], also handing `tables` as `EXACT_CALL` views.
    pub fn ask_with_tables(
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

    /// Encodes `values` once — flat-record lists straight into IBSL v1 `Table` views and other
    /// arguments into plan bytes — and sends the call to the owning library.
    pub fn ask_values(
        &mut self,
        plan: &exact_plan::Plan,
        ticket: u64,
        cap: Cap,
        source: &str,
        values: &[exact_plan::Value],
    ) -> Result<bool, String> {
        if self.owner(source).is_none() {
            return Ok(false);
        }
        let (args, tables) = tables::encode_call_values(plan, source, values)?;
        Ok(self.ask_with_tables(ticket, cap, source, args, tables))
    }

    /// Asks the libraries for the calls that are theirs, and leaves the others in `calls`.
    pub fn take(&mut self, calls: &mut Vec<Call<Cap>>, ticket_of: impl Fn(&Cap) -> u64) {
        if self.open.is_empty() {
            return;
        }
        for call in std::mem::take(calls) {
            if self.owner(&call.source).is_none() {
                calls.push(call);
                continue;
            }
            let ticket = ticket_of(&call.capability);
            self.ask(ticket, call.capability, &call.source, call.args);
        }
    }

    /// Routes calls using `plan` so flat-record list arguments for `app.rs` sources cross memory
    /// once straight into `EXACT_CALL` table views, while `app.ts` sources receive plan bytes.
    #[cfg(exact_app_library)]
    pub fn take_with_plan(
        &mut self,
        plan: Option<&exact_plan::Plan>,
        calls: &mut Vec<Call<Cap>>,
        ticket_of: impl Fn(&Cap) -> u64,
    ) {
        for mut call in std::mem::take(calls) {
            if self.owner(&call.source).is_none() {
                if let Some(raw) = call.raw_args.take() {
                    call.args = exact_plan::Value::list(raw.0).to_bytes();
                }
                calls.push(call);
                continue;
            }
            let ticket = ticket_of(&call.capability);
            match (plan, call.raw_args.take()) {
                (Some(plan), Some(raw)) => {
                    match tables::encode_call_values(plan, &call.source, &raw.0) {
                        Ok((args, views)) => {
                            self.ask_with_tables(
                                ticket,
                                call.capability,
                                &call.source,
                                args,
                                views,
                            );
                        }
                        Err(why) => {
                            let owner = self.owner(&call.source).unwrap_or(0);
                            self.asked.insert(ticket, (owner, 0, call.capability));
                            self.answered.give(ticket, Err(Failure::Unavailable(why)));
                        }
                    }
                }
                (_, Some(raw)) => {
                    self.ask(
                        ticket,
                        call.capability,
                        &call.source,
                        exact_plan::Value::list(raw.0).to_bytes(),
                    );
                }
                (_, None) => {
                    self.ask(ticket, call.capability, &call.source, call.args);
                }
            }
        }
    }

    /// The answers that came since the last time, without those that the session dropped.
    pub fn answers(&mut self) -> Vec<(Cap, EngineReply)> {
        let answers = std::mem::take(&mut *self.answered.answers.lock().unwrap());
        let asked = &mut self.asked;
        let of = |(ticket, reply)| asked.remove(&ticket).map(|(_, _, cap)| (cap, reply));
        answers.into_iter().filter_map(of).collect()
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

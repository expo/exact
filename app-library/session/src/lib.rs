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

/// What the build links or packs for an app: each library's entry, `grants` from `app.json`, and
/// the newline-separated source names the build expects the libraries to export (empty when
/// unchecked).
#[repr(C)]
pub struct AppLibraries {
    entries: *const abi::Entry,
    count: usize,
    grants: abi::Bytes,
    sources: abi::Bytes,
}

impl AppLibraries {
    pub const fn linked(entries: &'static [abi::Entry], grants: &str) -> Self {
        Self::linked_with_sources(entries, grants, "")
    }

    pub const fn linked_with_sources(
        entries: &'static [abi::Entry],
        grants: &str,
        sources: &str,
    ) -> Self {
        Self {
            entries: entries.as_ptr(),
            count: entries.len(),
            grants: abi::Bytes {
                data: grants.as_ptr(),
                length: grants.len(),
            },
            sources: abi::Bytes {
                data: sources.as_ptr(),
                length: sources.len(),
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

    /// # Safety
    /// `self` was created by the build's `entry.c` or [`Self::linked`].
    pub unsafe fn sources_str(&self) -> Result<&str, String> {
        let sources = match self.sources.length {
            0 => &[][..],
            length => std::slice::from_raw_parts(self.sources.data, length),
        };
        std::str::from_utf8(sources).map_err(|e| e.to_string())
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
        let expected: Vec<&str> = app
            .sources_str()?
            .lines()
            .filter(|name| !name.is_empty())
            .collect();
        let mut loaded = Vec::with_capacity(app.count);
        for at in 0..app.count {
            let entry = *app.entries.add(at);
            let library = Library::new(entry(platform))?;
            if let Some(name) = library.sources().find(|name| {
                self.owner(name).is_some()
                    || loaded
                        .iter()
                        .any(|prev: &Library| prev.sources().any(|seen| seen == *name))
            }) {
                return Err(format!("two libraries offer the source `{name}`"));
            }
            loaded.push(library);
        }
        if !expected.is_empty() {
            for name in &expected {
                if !loaded
                    .iter()
                    .any(|library| library.sources().any(|offered| offered == *name))
                {
                    return Err(format!(
                        "the compiled library does not export expected source `{name}`"
                    ));
                }
            }
            for library in &loaded {
                for name in library.sources() {
                    if !expected.contains(&name) {
                        return Err(format!(
                            "the compiled library exports unexpected source `{name}`"
                        ));
                    }
                }
            }
        }
        for library in loaded {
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
            if self.owner(&call.source).is_none() {
                calls.push(call);
                continue;
            }
            let ticket = ticket_of(&call.capability);
            self.ask(ticket, call.capability, &call.source, call.args);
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::c_void;

    // Valid encoded export list containing one source: `notes` (`[[1, "notes", ""]]`).
    static EXPORTS: &[u8] = &[
        6, 1, 0, 0, 0, // List(1)
        6, 3, 0, 0, 0, // List(3)
        0, 0, 0, 0, 0, 0, 0, 240, 63, // Number(1.0) = source
        2, 5, 0, 0, 0, b'n', b'o', b't', b'e', b's', // Text("notes")
        2, 0, 0, 0, 0, // Text("")
    ];

    unsafe extern "C" fn stub_open(_: *const abi::Host) -> *mut c_void {
        1usize as *mut c_void
    }
    unsafe extern "C" fn stub_turn(
        _: *mut c_void,
        _: *const abi::Batch,
        work: *mut abi::Batch,
    ) -> i32 {
        (*work).records = abi::Bytes {
            data: std::ptr::null(),
            length: 0,
        };
        (*work).views = std::ptr::null();
        (*work).view_count = 0;
        0
    }
    unsafe extern "C" fn stub_noop(_: *mut c_void) {}

    static LIB: abi::Library = abi::Library {
        version: abi::VERSION,
        size: std::mem::size_of::<abi::Library>() as u32,
        exports: abi::Bytes {
            data: EXPORTS.as_ptr(),
            length: EXPORTS.len(),
        },
        functions: std::ptr::null(),
        function_count: 0,
        open: stub_open,
        turn: stub_turn,
        release: stub_noop,
        close: stub_noop,
    };

    unsafe extern "C" fn entry(_: *const abi::Platform) -> *const abi::Library {
        &LIB
    }

    static ENTRIES: [abi::Entry; 1] = [entry];

    #[test]
    fn install_refuses_when_compiled_exports_differ_from_expected_sources() {
        // Exact match succeeds.
        let ok = AppLibraries::linked_with_sources(&ENTRIES, "", "notes");
        let mut libs: Libraries<u64> = Libraries::new(|| {});
        unsafe { libs.install(&ok, &abi::Platform::NONE, |_| Ok((NoNetwork, ()))) }.unwrap();

        // Missing expected source is refused naming the source.
        let missing = AppLibraries::linked_with_sources(&ENTRIES, "", "notes\naddNote");
        let mut libs: Libraries<u64> = Libraries::new(|| {});
        let err = unsafe { libs.install(&missing, &abi::Platform::NONE, |_| Ok((NoNetwork, ()))) }
            .unwrap_err();
        assert!(err.contains("addNote"), "{err}");

        // Unexpected exported source is refused naming the source.
        let extra = AppLibraries::linked_with_sources(&ENTRIES, "", "other");
        let mut libs: Libraries<u64> = Libraries::new(|| {});
        let err = unsafe { libs.install(&extra, &abi::Platform::NONE, |_| Ok((NoNetwork, ()))) }
            .unwrap_err();
        assert!(err.contains("other") || err.contains("notes"), "{err}");

        // Expected subset that omits an exported source refuses the unexpected export.
        let mut libs: Libraries<u64> = Libraries::new(|| {});
        let err = unsafe {
            let only_other = AppLibraries::linked_with_sources(&ENTRIES, "", "other");
            libs.install(&only_other, &abi::Platform::NONE, |_| Ok((NoNetwork, ())))
        }
        .unwrap_err();
        assert!(err.contains("other"), "{err}");

        // Library exporting an extra source not in expected list is caught directly.
        static TWO_EXPORTS: &[u8] = &[
            6, 2, 0, 0, 0, // List(2)
            6, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 240, 63, 2, 5, 0, 0, 0, b'n', b'o', b't', b'e',
            b's', 2, 0, 0, 0, 0, // notes
            6, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 240, 63, 2, 5, 0, 0, 0, b'e', b'x', b't', b'r',
            b'a', 2, 0, 0, 0, 0, // extra
        ];
        static TWO_LIB: abi::Library = abi::Library {
            exports: abi::Bytes {
                data: TWO_EXPORTS.as_ptr(),
                length: TWO_EXPORTS.len(),
            },
            ..LIB
        };
        unsafe extern "C" fn two_entry(_: *const abi::Platform) -> *const abi::Library {
            &TWO_LIB
        }
        static TWO_ENTRIES: [abi::Entry; 1] = [two_entry];
        let subset = AppLibraries::linked_with_sources(&TWO_ENTRIES, "", "notes");
        let mut libs: Libraries<u64> = Libraries::new(|| {});
        let err = unsafe { libs.install(&subset, &abi::Platform::NONE, |_| Ok((NoNetwork, ()))) }
            .unwrap_err();
        assert!(err.contains("extra"), "{err}");
    }
}

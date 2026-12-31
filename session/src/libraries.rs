//! Runs compiled app code (`app.rs`, `app.c`, `app.swift`) in hostless `exact test` and `exact`
//! sessions through `exact_library_session::{Libraries, network::Network}` with an asynchronous
//! [`AsyncHttpClient`] backed by the test's world (LLP 1279.000 D6). Optionally runs `app.ts`
//! beside it, including direct functions (`exact:app` and `exact:table`).

use crate::carried::{Hostless, Issued, ModuleNotice};
use crate::libraries_services::TestServices;
use crate::scripts::{Door, Script, Scripts};
use crate::state::{Seen, State};
use crate::test_faults::Faults;
use exact_engine_api::{Call as EngineCall, CapabilityInfo, Kind, Reply, Ticket, Work};
use exact_engine_carrier::{Answered, Asked, Heard};
use exact_library_build::{build_host_libraries, Host, Language};
use exact_library_session::abi;
use exact_library_session::network::{MakeClient, Network};
use exact_library_session::{
    load_dynamic_entry_named, DynamicEntry, Libraries, StreamNotice, StreamSampleData,
};

pub(crate) enum StreamAction {
    Opened {
        lossless: bool,
    },
    Value {
        sequence: u64,
        bytes: Vec<u8>,
    },
    Table {
        sequence: u64,
        table: exact_engine_api::SharedBytes,
    },
    RawBytes {
        sequence: u64,
        bytes: exact_engine_api::SharedBytes,
    },
    Ended,
    Failed(exact_engine_api::CallFailure),
}
use exact_service_http::{AsyncHttpClient, HopReply, HopRequest, HopTimeout, OnHopDone};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

/// Built host libraries shared across tests in one `SuiteBuild`.
#[derive(Clone)]
pub(crate) struct BuiltLibrary {
    pub app_root: std::path::PathBuf,
    pub entries: Vec<DynamicEntry>,
    pub grants: String,
    pub sources: Vec<String>,
}

/// Builds (or reuses from the shared `exact check` work directory) the native shared libraries for
/// every compiled language in `app` on this machine and loads each language's entry point.
pub(crate) fn build_library(
    app: &Path,
    plan: &exact_plan::Plan,
    langs: &[Language],
    exported_sources: &[String],
) -> Result<BuiltLibrary, String> {
    for &lang in langs {
        lang.check_host(Host::Hostless)?;
    }
    let grants = if app.join("app.json").is_file() {
        let manifest = contract::Manifest::read(app)?;
        exact_library_build::grants(&manifest.json)?
    } else {
        String::new()
    };
    let plans = if langs.iter().any(|lang| lang.needs_plans()) {
        Some(contract::app_code_plans(app, Some(plan), None)?)
    } else {
        None
    };
    let sdk = contract::root::sdk_root();
    let root = if sdk.join("app-library/sdk/Cargo.toml").is_file() {
        sdk.canonicalize().unwrap_or_else(|_| sdk.to_path_buf())
    } else {
        contract::root::checkout()
    };
    let built = build_host_libraries(app, &root, plans.as_ref())?;
    let mut entries = Vec::with_capacity(built.len());
    for item in built {
        entries.push(load_dynamic_entry_named(
            &item.library,
            item.language.entry_symbol(),
        )?);
    }
    Ok(BuiltLibrary {
        app_root: app.to_path_buf(),
        entries,
        grants,
        sources: exported_sources.to_vec(),
    })
}

struct PendingHop {
    owner: usize,
    hop_id: u64,
    req: HopRequest,
}

/// Shared between every per-opening [`TestClient`] and the session thread (P12: per session).
#[derive(Default)]
struct ClientInbox {
    /// Hops started by `Network` that the session thread has not yet handed to `Door::request`.
    incoming: VecDeque<PendingHop>,
    /// Live completion callbacks indexed by `hop_id`, removed on cancel or completion.
    live: BTreeMap<u64, OnHopDone>,
}

/// Asynchronous test HTTP client: `start` parks the hop with its `done` callback and wakes the
/// session; `cancel` drops it. No thread waits on any request.
struct TestClient {
    owner: usize,
    inbox: Arc<Mutex<ClientInbox>>,
    owned: Mutex<BTreeSet<u64>>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl AsyncHttpClient for TestClient {
    fn start(&self, id: u64, req: HopRequest, done: OnHopDone) {
        {
            let mut inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
            inbox.live.insert(id, done);
            inbox.incoming.push_back(PendingHop {
                owner: self.owner,
                hop_id: id,
                req,
            });
        }
        self.owned
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id);
        (self.wake)();
    }

    fn cancel(&self, id: u64) {
        let removed = {
            let mut inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
            inbox.live.remove(&id)
        };
        self.owned
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&id);
        if removed.is_some() {
            drop(removed);
            (self.wake)();
        }
    }
}

impl Drop for TestClient {
    fn drop(&mut self) {
        let ids = std::mem::take(&mut *self.owned.lock().unwrap_or_else(|e| e.into_inner()));
        if ids.is_empty() {
            return;
        }
        let dropped: Vec<_> = {
            let mut inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
            ids.into_iter()
                .filter_map(|id| inbox.live.remove(&id))
                .collect()
        };
        drop(dropped);
    }
}

fn reply_to_hop(reply: Reply) -> Result<HopReply, String> {
    match reply {
        Reply::Response {
            status,
            headers,
            body,
        } => Ok(HopReply {
            status,
            headers,
            body,
        }),
        Reply::Failed { message, .. } => Err(message),
        _ => unreachable!("an HTTP request gets a response or a failure"),
    }
}

/// Synthetic capability for session-owned (`EXACT_SESSION`) requests, which belong to no call.
/// Engine tickets start at 1, so ticket 0 never collides with an engine capability.
fn session_capability() -> CapabilityInfo {
    CapabilityInfo {
        session: 0,
        generation: 0,
        owner: 0,
        ticket: 0,
        kind: Kind::OneShot,
    }
}

#[derive(Clone)]
struct LibraryCall {
    key: u64,
    issued: Issued,
}

struct HeldFetch {
    hop_id: u64,
    /// `None` for session-owned work (`EXACT_SESSION`); `Some(ticket)` for a call's request.
    ticket: Option<Ticket>,
    /// Test-clock deadline in milliseconds when `HopTimeout::LimitMs` was requested.
    deadline: Option<f64>,
}

/// Hostless session carrier for compiled app code (alone or beside `app.ts`).
pub(crate) struct HostlessLibraries {
    held_fetches: BTreeMap<u64, HeldFetch>,
    inbox: Arc<Mutex<ClientInbox>>,
    services: Arc<TestServices>,
    libraries: Libraries<LibraryCall>,
    scripts: Option<Scripts>,
    next_request: u64,
    epoch: u64,
    account_epoch: u64,
    cancelled: Vec<u64>,
    hear: ModuleNotice,
}

impl HostlessLibraries {
    pub fn open(
        built: &BuiltLibrary,
        plan: &exact_plan::Plan,
        faults: Option<&Faults>,
        script_bytes: Option<Vec<u8>>,
        actor: Vec<String>,
        make_script: impl FnOnce(Vec<u8>, Vec<exact_library_session::Library>) -> Result<Script, String>,
        hear: ModuleNotice,
        tell: Sender<crate::Msg>,
    ) -> Result<Self, String> {
        let inbox: Arc<Mutex<ClientInbox>> = Arc::default();
        let wake_tell = tell;
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let _ = wake_tell.send(crate::Msg::Carried);
        });
        let lib_wake = wake.clone();
        let mut libraries = Libraries::new(move || lib_wake());
        libraries.notify_on_idle();

        let services = Arc::new(TestServices::new(
            &built.app_root,
            plan,
            built.entries.clone(),
            built.grants.clone(),
            faults.cloned(),
            wake.clone(),
        )?);

        let expected = built.sources.join("\n");
        let services_c = services.clone();
        let mut next_owner = 0usize;
        libraries.install_loaded_all(&built.entries, &built.grants, &expected, |grants| {
            let owner = next_owner;
            next_owner += 1;
            let make_client: Arc<MakeClient> = {
                let inbox = inbox.clone();
                let wake = wake.clone();
                Arc::new(move || {
                    Ok(Arc::new(TestClient {
                        owner,
                        inbox: inbox.clone(),
                        owned: Mutex::default(),
                        wake: wake.clone(),
                    }))
                })
            };
            let (make_net, closes) = Network::new(grants, make_client)?;
            let services = services_c.clone();
            let make = move |replies: exact_library_session::Replies| {
                let net = make_net(replies.clone());
                services
                    .wrap(owner, net, replies)
                    .expect("valid test service grants")
            };
            Ok((make, closes))
        })?;
        libraries.set_plan(plan);

        let scripts = match script_bytes {
            Some(bytes) => {
                let direct = libraries.libraries();
                let script = make_script(bytes, direct)?;
                Some(Scripts::new(script, actor, hear.clone()))
            }
            None => None,
        };

        Ok(Self {
            held_fetches: BTreeMap::new(),
            inbox,
            services,
            libraries,
            scripts,
            // Disjoint from `Scripts`'s 1.. request ids so both share `State::held_replies`.
            next_request: 1u64 << 32,
            epoch: 0,
            account_epoch: 0,
            cancelled: Vec::new(),
            hear,
        })
    }

    pub fn shares_actor(&self, source: &String) -> bool {
        self.scripts.as_ref().is_some_and(|s| s.shares(source))
    }

    pub fn ask(&mut self, issued: Issued, asked: Asked) {
        if self.libraries.owner(&asked.source).is_some() {
            let call = EngineCall {
                capability: LibraryCall {
                    key: asked.key,
                    issued,
                },
                target: String::new(),
                source: asked.source,
                args: asked.args,
            };
            let mut batch = vec![call];
            self.libraries.take(&mut batch, |c| c.key);
            return;
        }
        if let Some(scripts) = &mut self.scripts {
            scripts.ask(issued, asked);
        } else {
            let reply = crate::carried::failed(
                &asked.source,
                "no compiled library or app.ts exports this source",
            );
            (self.hear)(Heard::Answered(Answered {
                key: asked.key,
                reply,
            }));
        }
    }

    fn take_done(&self, hop_id: u64) -> Option<OnHopDone> {
        self.inbox
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .live
            .remove(&hop_id)
    }

    fn pop_incoming(&self) -> Option<PendingHop> {
        self.inbox
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .incoming
            .pop_front()
    }

    fn is_hop_live(&self, hop_id: u64) -> bool {
        self.inbox
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .live
            .contains_key(&hop_id)
    }

    fn reset(&mut self, why: &str) {
        self.held_fetches.clear();
        self.services.clear_timers();
        let dropped = {
            let mut inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
            inbox.incoming.clear();
            std::mem::take(&mut inbox.live)
        };
        drop(dropped);
        self.libraries.reset(why);
    }

    fn retain_fetches(&mut self, keep: impl Fn(Option<Ticket>) -> bool) {
        let mut stale = Vec::new();
        {
            let inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
            self.held_fetches.retain(|_, held| {
                let alive = keep(held.ticket) && inbox.live.contains_key(&held.hop_id);
                if !alive {
                    stale.push(held.hop_id);
                }
                alive
            });
        }
        if !stale.is_empty() {
            let dropped: Vec<_> = {
                let mut inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
                stale
                    .into_iter()
                    .filter_map(|hop_id| inbox.live.remove(&hop_id))
                    .collect()
            };
            drop(dropped);
        }
    }

    fn expire_timeouts(&mut self, now_ms: f64) -> bool {
        let expired: Vec<u64> = self
            .held_fetches
            .iter()
            .filter_map(|(&id, held)| held.deadline.is_some_and(|due| due <= now_ms).then_some(id))
            .collect();
        let mut moved = false;
        for id in expired {
            if let Some(held) = self.held_fetches.remove(&id) {
                if let Some(done) = self.take_done(held.hop_id) {
                    done(Err("The request timed out.".into()));
                    moved = true;
                }
            }
        }
        moved
    }

    fn drain_requests(&mut self, door: &mut dyn Door, faults: Option<&Faults>) -> bool {
        let mut moved = false;
        while let Some(PendingHop { owner, hop_id, req }) = self.pop_incoming() {
            if !self.is_hop_live(hop_id) {
                continue;
            }
            let (ticket, capability, target) = if req.tag == abi::SESSION {
                (None, session_capability(), String::new())
            } else {
                let Some(call) = self.libraries.cap_for_call(owner, req.tag).cloned() else {
                    drop(self.take_done(hop_id));
                    continue;
                };
                let ticket = call.issued.capability.ticket;
                if !door.live(ticket) {
                    drop(self.take_done(hop_id));
                    continue;
                }
                (Some(ticket), call.issued.capability, call.issued.target)
            };
            let deadline = match req.timeout {
                HopTimeout::LimitMs(ms) => Some(door.now_ms() + ms as f64),
                HopTimeout::Idle | HopTimeout::None => None,
            };
            let work: Seen = Work {
                capability,
                target,
                method: req.method.as_str().into(),
                url: req.url,
                headers: req.headers,
                body: req.body,
                forced: false,
                cacheable: false,
            };
            self.next_request += 1;
            let id = self.next_request;
            moved = true;
            match door.request(work, id, faults) {
                Some(reply) => {
                    if let Some(done) = self.take_done(hop_id) {
                        done(reply_to_hop(reply));
                    }
                }
                None => {
                    self.held_fetches.insert(
                        id,
                        HeldFetch {
                            hop_id,
                            ticket,
                            deadline,
                        },
                    );
                }
            }
        }
        moved
    }

    fn drain_answers(&mut self, faults: Option<&Faults>) -> bool {
        let answers = self.libraries.answers();
        if answers.is_empty() {
            return false;
        }
        for (call, reply) in answers {
            if let Some(faults) = faults {
                match &reply {
                    Reply::Called(result) => faults.lock().called(call.issued.target, result),
                    Reply::CalledTable(_) => {
                        faults.lock().called(call.issued.target, &Ok(Vec::new()));
                    }
                    _ => {}
                }
            }
            (self.hear)(Heard::Answered(Answered {
                key: call.key,
                reply,
            }));
        }
        true
    }

    fn parked_calls(&self) -> BTreeSet<Ticket> {
        let mut parked: BTreeSet<Ticket> = self
            .held_fetches
            .values()
            .filter_map(|held| held.ticket)
            .collect();
        for (owner, call_id) in self.services.timer_parked_call_ids() {
            if let Some(call) = self.libraries.cap_for_call(owner, call_id) {
                parked.insert(call.issued.capability.ticket);
            }
        }
        parked
    }

    fn next_deadline(&self) -> Option<f64> {
        let fetch = self
            .held_fetches
            .values()
            .filter_map(|held| held.deadline)
            .reduce(f64::min);
        let svc = self.services.next_deadline_ms();
        fetch.into_iter().chain(svc).reduce(f64::min)
    }

    /// Whether any compiled turn, incoming hop, or unparked call is still actively running.
    /// Keeps `before data`, `release fetch`, `spawn` continuations, and step settlement
    /// deterministic without polling sleeps.
    pub fn busy(&self) -> bool {
        if self.libraries.is_busy() {
            return true;
        }
        if !self
            .inbox
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .incoming
            .is_empty()
        {
            return true;
        }
        let parked = self.parked_calls();
        self.libraries
            .has_unparked(|call| parked.contains(&call.issued.capability.ticket))
    }
}

/// Drive compiled libraries (and optional coexisting `app.ts`), routing their HTTP requests
/// through the test world and closing libraries on reload, navigation reset, or account change.
pub(crate) fn run<E: crate::Carries + crate::Resolved + crate::Provenance>(
    state: &mut State<E>,
    carried: &mut Option<Hostless>,
    faults: Option<&Faults>,
) -> bool {
    let Some(host) = carried.as_mut().and_then(Hostless::libraries) else {
        return false;
    };
    let mut moved = false;
    loop {
        let restarted = std::mem::take(&mut state.restarted);
        let nav_epoch = state.epoch();
        let acct_epoch = state.account_epoch();
        if restarted {
            host.epoch = nav_epoch;
            host.account_epoch = acct_epoch;
            host.reset("the app reloaded");
        } else if nav_epoch != host.epoch || acct_epoch != host.account_epoch {
            host.epoch = nav_epoch;
            host.account_epoch = acct_epoch;
            host.reset("the account changed");
        }

        host.libraries
            .retain(|call| !restarted && state.live(call.issued.capability.ticket));
        host.retain_fetches(|ticket| !restarted && ticket.is_none_or(|t| state.live(t)));
        moved |= host.services.advance(state.now_ms());
        moved |= host.expire_timeouts(state.now_ms());
        moved |= host.drain_requests(state, faults);
        moved |= host.drain_answers(faults);
        host.libraries.drain_streams(true, |notice| {
            let (ticket, action) = match notice {
                StreamNotice::Opened { cap, lossless } => (
                    cap.issued.capability.ticket,
                    StreamAction::Opened { lossless },
                ),
                StreamNotice::Sample {
                    cap,
                    sequence,
                    sample,
                } => {
                    let act = match sample {
                        StreamSampleData::Bytes(bytes) => StreamAction::Value { sequence, bytes },
                        StreamSampleData::Table(table) => StreamAction::Table { sequence, table },
                        StreamSampleData::RawBytes(bytes) => {
                            StreamAction::RawBytes { sequence, bytes }
                        }
                    };
                    (cap.issued.capability.ticket, act)
                }
                StreamNotice::Ended { cap } => (cap.issued.capability.ticket, StreamAction::Ended),
                StreamNotice::Failed { cap, failure } => {
                    (cap.issued.capability.ticket, StreamAction::Failed(failure))
                }
            };
            moved |= state.apply_compiled_stream(ticket, action);
        });
        let refreshes = host.libraries.take_refreshes();
        if !refreshes.is_empty() {
            moved |= state.refresh_compiled_sources(&refreshes);
        }

        if let Some(scripts) = &mut host.scripts {
            scripts.end(|ticket| !restarted && state.live(ticket));
            scripts.follow_navigation(nav_epoch, faults);
            scripts.advance(state, faults);
        }

        let Some(ready) = state.next_released() else {
            break;
        };
        moved = true;
        match ready.request {
            Some(id) if host.held_fetches.contains_key(&id) => {
                if let Some(held) = host.held_fetches.remove(&id) {
                    if let Some(done) = host.take_done(held.hop_id) {
                        done(reply_to_hop(ready.reply));
                    }
                }
            }
            Some(id) if host.scripts.is_some() => {
                host.scripts
                    .as_mut()
                    .unwrap()
                    .answer(id, ready.reply, state, faults);
            }
            _ => state.land_released(ready, faults),
        }
    }

    let mut calls = host.parked_calls();
    let mut requests: BTreeSet<u64> = host.held_fetches.keys().copied().collect();
    let mut timer = host.next_deadline();
    if let Some(scripts) = &mut host.scripts {
        let (s_calls, s_reqs, s_timer) = scripts.wait_state();
        calls.extend(s_calls);
        requests.extend(s_reqs);
        timer = timer.into_iter().chain(s_timer).reduce(f64::min);
        host.cancelled.extend(scripts.take_cancelled());
    }
    state.wait_for_scripts(calls, requests, timer);
    let cancelled = std::mem::take(&mut host.cancelled);
    if let Some(carried) = carried {
        for key in cancelled {
            carried.cancel(key);
        }
    }
    moved
}

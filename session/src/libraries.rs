//! Runs compiled app code (`app.rs`, `app.c`, `app.swift`) in hostless `exact test` and `exact`
//! sessions through `exact_library_session::{Libraries, network::Network}` with a transport backed
//! by the test's world (LLP 1279.000 D6). Optionally runs `app.ts` beside it, including direct
//! functions (`exact:app` and `exact:table`).

use crate::carried::{Hostless, Issued, ModuleNotice};
use crate::scripts::{resolve_hostless_ips, Door, Script, Scripts};
use crate::state::{Seen, State};
use crate::test_faults::Faults;
use exact_engine_api::{Call as EngineCall, Reply, Ticket, Work};
use exact_engine_carrier::{Answered, Asked, Heard};
use exact_library_build::{build_host_library, Host, Language};
use exact_library_session::network::{MakeTokenTransport, Network};
use exact_library_session::{
    load_dynamic_entry, DynamicEntry, Libraries, Replies, Request, Services, Token,
};
use exact_service_http::{CarrierError, HttpCalls, HttpRequest, HttpResponse, HttpTransport};
use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, Weak};

/// Built host library shared across tests in one `SuiteBuild`.
#[derive(Clone)]
pub(crate) struct BuiltLibrary {
    pub entry: DynamicEntry,
    pub grants: String,
    pub sources: Vec<String>,
}

/// Builds (or reuses from the shared `exact check` work directory) the native shared library for
/// `app` on this machine and loads its `exact_library_app` entry point.
pub(crate) fn build_library(
    app: &Path,
    plan: &exact_plan::Plan,
    lang: Language,
    exported_sources: &[String],
) -> Result<BuiltLibrary, String> {
    lang.check_host(Host::Hostless)?;
    let grants = if app.join("app.json").is_file() {
        let manifest = contract::Manifest::read(app)?;
        exact_library_build::grants(&manifest.json)?
    } else {
        String::new()
    };
    let plans = if lang == Language::Rust {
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
    let built = build_host_library(app, &root, plans.as_ref())?;
    let entry = load_dynamic_entry(&built.library)?;
    Ok(BuiltLibrary {
        entry,
        grants,
        sources: exported_sources.to_vec(),
    })
}

/// One-shot wait slot between a `Network` HTTP thread and the session's test world.
/// `None` = waiting; `Some(Some(reply))` = reply delivered; `Some(None)` = cancelled.
struct WaitSlot {
    state: Mutex<Option<Option<Reply>>>,
    changed: Condvar,
}

impl WaitSlot {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(None),
            changed: Condvar::new(),
        })
    }

    fn deliver(&self, reply: Option<Reply>) {
        let mut slot = self.state.lock().unwrap();
        if slot.is_none() {
            *slot = Some(reply);
            self.changed.notify_all();
        }
    }

    fn wait(&self) -> Option<Reply> {
        let mut slot = self.state.lock().unwrap();
        while slot.is_none() {
            slot = self.changed.wait(slot).unwrap();
        }
        slot.take().flatten()
    }
}

/// Dropped by `HttpCalls` when `Network::stop` or `Closes` cancels the request.
struct CancelGuard(Arc<WaitSlot>);

impl Drop for CancelGuard {
    fn drop(&mut self) {
        self.0.deliver(None);
    }
}

/// Dropped when the session drops a held fetch without delivering a reply.
struct Deliverer(Option<Arc<WaitSlot>>);

impl Deliverer {
    fn send(mut self, reply: Reply) {
        if let Some(slot) = self.0.take() {
            slot.deliver(Some(reply));
        }
    }
}

impl Drop for Deliverer {
    fn drop(&mut self) {
        if let Some(slot) = self.0.take() {
            slot.deliver(None);
        }
    }
}

struct PendingHttp {
    token: Token,
    request: HttpRequest,
    deliver: Deliverer,
}

struct TestTransport {
    call: Weak<HttpCalls<()>>,
    token: Token,
    requests_tx: Sender<PendingHttp>,
    in_transit: Arc<Mutex<BTreeSet<Token>>>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Drop for TestTransport {
    fn drop(&mut self) {
        if self.in_transit.lock().unwrap().remove(&self.token) {
            (self.wake)();
        }
    }
}

impl HttpTransport for TestTransport {
    fn resolve_ips(&self, host: &str) -> Result<Vec<IpAddr>, String> {
        resolve_hostless_ips(host)
    }

    fn send_hop(
        &self,
        request: &HttpRequest,
        _: IpAddr,
        _: &mut dyn FnMut(usize) -> Result<(), CarrierError>,
    ) -> Result<HttpResponse<Box<dyn std::io::Read>>, CarrierError> {
        let slot = WaitSlot::new();
        let cancel_slot = slot.clone();
        let wait = slot.clone();
        let req = request.clone();
        let token = self.token;
        let tx = self.requests_tx.clone();
        let wake = self.wake.clone();
        let _pending = HttpCalls::start(
            &self.call,
            move || CancelGuard(cancel_slot),
            move |_| {
                let _ = tx.send(PendingHttp {
                    token,
                    request: req,
                    deliver: Deliverer(Some(wait.clone())),
                });
                wake();
            },
        )
        .map_err(CarrierError::Transport)?;

        match slot.wait() {
            Some(Reply::Response {
                status,
                headers,
                body,
            }) => Ok(HttpResponse {
                status,
                headers,
                body: Box::new(std::io::Cursor::new(body)),
            }),
            Some(Reply::Failed { message, .. }) => Err(CarrierError::Transport(message)),
            Some(_) => unreachable!("an HTTP request gets a response or a failure"),
            None => Err(CarrierError::Transport("the request was cancelled".into())),
        }
    }
}

/// Wraps `Network` to track tokens currently between `Services::send` and parking/completion so
/// `exact test` never settles a step while a library HTTP request is still in transit.
struct TrackedNetwork {
    inner: Network,
    in_transit: Arc<Mutex<BTreeSet<Token>>>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Services for TrackedNetwork {
    fn send(&mut self, token: Token, request: Request) {
        self.in_transit.lock().unwrap().insert(token);
        self.inner.send(token, request);
    }

    fn stop(&mut self, token: Token) {
        let removed = self.in_transit.lock().unwrap().remove(&token);
        self.inner.stop(token);
        if removed {
            (self.wake)();
        }
    }
}

#[derive(Clone)]
struct LibraryCall {
    key: u64,
    issued: Issued,
}

struct HeldFetch {
    ticket: Ticket,
    token: Token,
    deliver: Deliverer,
}

/// Hostless session carrier for compiled app code (alone or beside `app.ts`).
pub(crate) struct HostlessLibraries {
    /// Held requests must drop before `libraries` so any blocked HTTP thread unblocks immediately.
    held_fetches: BTreeMap<u64, HeldFetch>,
    libraries: Libraries<LibraryCall>,
    scripts: Option<Scripts>,
    requests_rx: Receiver<PendingHttp>,
    in_transit: Arc<Mutex<BTreeSet<Token>>>,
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
        script_bytes: Option<Vec<u8>>,
        actor: Vec<String>,
        make_script: impl FnOnce(Vec<u8>, Vec<exact_library_session::Library>) -> Result<Script, String>,
        hear: ModuleNotice,
        tell: Sender<crate::Msg>,
    ) -> Result<Self, String> {
        let (requests_tx, requests_rx) = channel();
        let in_transit: Arc<Mutex<BTreeSet<Token>>> = Arc::default();
        let wake_tell = tell.clone();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let _ = wake_tell.send(crate::Msg::Carried);
        });
        let lib_wake = wake.clone();
        let mut libraries = Libraries::new(move || lib_wake());

        let expected = built.sources.join("\n");
        let transport: Arc<MakeTokenTransport> = {
            let requests_tx = requests_tx.clone();
            let in_transit = in_transit.clone();
            let wake = wake.clone();
            Arc::new(move |call, token| {
                Ok(Arc::new(TestTransport {
                    call,
                    token,
                    requests_tx: requests_tx.clone(),
                    in_transit: in_transit.clone(),
                    wake: wake.clone(),
                }))
            })
        };
        let tracked_transit = in_transit.clone();
        let tracked_wake = wake.clone();
        libraries.install_loaded(built.entry, &built.grants, &expected, |grants| {
            let (make_net, closes) = Network::with_token(grants, transport.clone())?;
            let in_transit = tracked_transit.clone();
            let wake = tracked_wake.clone();
            Ok((
                move |replies: Replies| TrackedNetwork {
                    inner: make_net(replies),
                    in_transit,
                    wake,
                },
                closes,
            ))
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
            libraries,
            scripts,
            requests_rx,
            in_transit,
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

    fn reset(&mut self, why: &str) {
        // Drop held fetches first so any parked HTTP transport thread unblocks immediately.
        self.held_fetches.clear();
        self.in_transit.lock().unwrap().clear();
        self.libraries.reset(why);
    }

    fn drain_requests(&mut self, door: &mut dyn Door, faults: Option<&Faults>) -> bool {
        let mut moved = false;
        while let Ok(pending) = self.requests_rx.try_recv() {
            let Some(call) = self
                .libraries
                .cap_for_call(pending.token.call_id())
                .cloned()
            else {
                self.in_transit.lock().unwrap().remove(&pending.token);
                drop(pending.deliver);
                continue;
            };
            let ticket = call.issued.capability.ticket;
            if !door.live(ticket) {
                self.in_transit.lock().unwrap().remove(&pending.token);
                drop(pending.deliver);
                continue;
            }
            let work: Seen = Work {
                capability: call.issued.capability.clone(),
                target: call.issued.target.clone(),
                method: pending.request.method.as_str().into(),
                url: pending.request.url,
                headers: pending.request.headers,
                body: pending.request.body,
                forced: false,
                cacheable: false,
            };
            self.next_request += 1;
            let id = self.next_request;
            moved = true;
            match door.request(work, id, faults) {
                Some(reply) => {
                    pending.deliver.send(reply);
                }
                None => {
                    self.in_transit.lock().unwrap().remove(&pending.token);
                    self.held_fetches.insert(
                        id,
                        HeldFetch {
                            ticket,
                            token: pending.token,
                            deliver: pending.deliver,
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
            if let (Reply::Called(result), Some(faults)) = (&reply, faults) {
                faults.lock().called(call.issued.target, result);
            }
            (self.hear)(Heard::Answered(Answered {
                key: call.key,
                reply,
            }));
        }
        true
    }

    fn parked_calls(&self) -> BTreeSet<Ticket> {
        let in_transit = self.in_transit.lock().unwrap();
        let mut parked = BTreeSet::new();
        for held in self.held_fetches.values() {
            let call_id = held.token.call_id();
            let busy = in_transit.iter().any(|t| t.call_id() == call_id);
            if !busy {
                parked.insert(held.ticket);
            }
        }
        parked
    }

    /// Whether any compiled call is actively running (not yet answered and not parked on a held
    /// fetch). Keeps `before data` and step settlement deterministic without polling sleeps.
    pub fn busy(&self) -> bool {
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
        if restarted {
            host.reset("the app reloaded");
        }
        let nav_epoch = state.epoch();
        let acct_epoch = state.account_epoch();
        if nav_epoch != host.epoch || acct_epoch != host.account_epoch {
            host.epoch = nav_epoch;
            host.account_epoch = acct_epoch;
            host.reset("the account changed");
        }

        host.libraries
            .retain(|call| !restarted && state.live(call.issued.capability.ticket));
        host.held_fetches
            .retain(|_, held| !restarted && state.live(held.ticket));
        moved |= host.drain_requests(state, faults);
        moved |= host.drain_answers(faults);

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
                    host.in_transit.lock().unwrap().insert(held.token);
                    held.deliver.send(ready.reply);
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
    let mut timer = None;
    if let Some(scripts) = &mut host.scripts {
        let (s_calls, s_reqs, s_timer) = scripts.wait_state();
        calls.extend(s_calls);
        requests.extend(s_reqs);
        timer = s_timer;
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

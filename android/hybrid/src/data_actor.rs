//! The app.ts module that `dataActor` keeps for a session (LLP 1192 D1). It runs on a worker of its
//! own, which also carries its timers, requests and WebSockets. A reset gives the worker a new
//! [`Scope`] and a new channel for its answers, so nothing of the old one can arrive.
use crate::app_http::{OwnerWake, Sender};
use crate::{core_engine::CoreEngine, Session};
use exact_core_engine::Capability;
use exact_engine_api::{Call, CallFailure, CallFailureKind, Engine, Reply, Verdict};
use exact_js_ibex::actor::{http::FetchReply, ActorOperation, ActorRead, ActorTicket};
use exact_js_ibex::IbexAppCarrier;
use exact_service_http::HttpCalls;
use exact_service_sockets::{AsyncWebSocketClient, WsEvent};
use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

mod work;

/// The addresses that a WebSocket to this URL may dial. The client dials these and does not look
/// the name up again. A lookup can block.
pub type ActorRoute = Arc<dyn Fn(&str) -> Result<Vec<SocketAddr>, String> + Send + Sync>;

/// How the module opens WebSockets.
pub struct ActorSockets {
    /// The addresses of a host name.
    pub resolve: Arc<dyn Fn(&str) -> Result<Vec<IpAddr>, String> + Send + Sync>,
    /// Opens the client that carries the WebSockets, for the first of them.
    pub open: Arc<MakeSockets>,
    /// A connection that is silent for this long is asked for a sign of life, and has as long
    /// again to give one.
    pub silence: Duration,
}

type MakeSockets =
    dyn Fn(ActorRoute) -> Result<Arc<dyn AsyncWebSocketClient>, String> + Send + Sync;

enum Job {
    /// Start over in this scope, and answer here.
    Reset(Arc<Scope>, mpsc::Sender<Vec<Event>>),
    Call(Call<Capability>),
    /// Ask an iterator for its next value, or end it.
    Pull(ActorTicket, bool),
    Socket(u64, WsEvent),
    Fetched(FetchReply),
    /// A call that this host does not carry, and why.
    Refused(ActorOperation, String),
    /// Close the sockets and stop.
    End,
}

enum Event {
    Answer(u64, Reply),
    Read(u64, ActorTicket, ActorRead),
}

struct Pending {
    cap: Capability,
    reader: Option<ActorTicket>,
    sequence: u64,
}

/// What runs between two resets.
#[derive(Default)]
struct Scope {
    over: AtomicBool,
    requests: Mutex<Vec<Weak<HttpCalls<()>>>>,
}

impl Scope {
    /// What the scope still owns. A panic of the worker leaves it usable.
    fn requests(&self) -> MutexGuard<'_, Vec<Weak<HttpCalls<()>>>> {
        self.requests.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Cancel the requests, even while the worker is busy.
    fn end(&self) {
        let requests = self.requests();
        self.over.store(true, Ordering::Release);
        Self::cancel(requests);
    }

    fn cancel(mut requests: MutexGuard<'_, Vec<Weak<HttpCalls<()>>>>) {
        for request in requests.drain(..).filter_map(|r| r.upgrade()) {
            request.retain(|_| false);
        }
    }

    fn over(&self) -> bool {
        self.over.load(Ordering::Acquire)
    }

    /// Hand something to the network, unless the scope is over. An end waits for `send`, so nothing
    /// of the scope leaves after it.
    fn sends(&self, send: impl FnOnce()) {
        let _live = self.requests();
        if !self.over() {
            send();
        }
    }

    /// The owner of one more request, or nothing after the end.
    fn request(&self) -> Option<Arc<HttpCalls<()>>> {
        let mut requests = self.requests();
        if self.over() {
            return None;
        }
        let owner = Arc::new(HttpCalls::default());
        owner.issue(0, ());
        requests.retain(|request| request.strong_count() > 0);
        requests.push(Arc::downgrade(&owner));
        Some(owner)
    }
}

type Idle = (mpsc::Receiver<Job>, mpsc::Sender<Vec<Event>>);

/// The session's end of a worker. Dropping it ends the module.
struct Worker {
    epoch: u64,
    scope: Arc<Scope>,
    jobs: mpsc::Sender<Job>,
    events: mpsc::Receiver<Vec<Event>>,
    pending: BTreeMap<u64, Pending>,
    /// What the thread takes when it starts. A launch can call before the host has a network.
    idle: Option<Idle>,
}

impl Worker {
    fn start(&mut self, host: &Host, spawn: impl FnOnce(&Self, Idle) -> std::io::Result<()>) {
        if let Some(idle) = self.idle.take() {
            // Calls queued before the host had a network already sent their jobs.
            // Wake their owner to see the disconnected reply channel.
            if spawn(self, idle).is_err() && !self.pending.is_empty() {
                host.posted.store(true, Ordering::Release);
                (host.wake)();
            }
        }
    }

    fn new(epoch: u64) -> Self {
        let (jobs, asked) = mpsc::channel();
        let (answers, events) = mpsc::channel();
        Self {
            epoch,
            scope: Arc::default(),
            jobs,
            events,
            pending: BTreeMap::new(),
            idle: Some((asked, answers)),
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.scope.end();
        let _ = self.jobs.send(Job::End);
    }
}

/// What every worker of the session shares.
struct Host {
    /// The client of `exact:http`. The worker starts once there is one.
    http: Option<Sender<()>>,
    sockets: Option<Arc<ActorSockets>>,
    wake: OwnerWake,
    /// The worker posted something since the last wake.
    posted: Arc<AtomicBool>,
}

pub(crate) struct Actor {
    sources: Vec<String>,
    host: Host,
    worker: Option<Worker>,
}

fn failed(message: &str) -> Reply {
    Reply::Called(Err(CallFailure::with_source_code(
        CallFailureKind::Unavailable,
        message,
        None,
    )))
}

impl Actor {
    /// `wake` runs on the worker, and the host then calls [`Session::wake_window`] on the owner
    /// thread.
    pub fn new((sources, wake): (Vec<String>, OwnerWake)) -> Box<Self> {
        Box::new(Self {
            sources,
            host: Host {
                http: None,
                sockets: None,
                wake,
                posted: Arc::default(),
            },
            worker: None,
        })
    }

    pub fn owns(&self, name: &str) -> bool {
        self.sources.iter().any(|s| s == name)
    }

    pub fn issue(
        &mut self,
        engine: &mut CoreEngine,
        app: &IbexAppCarrier,
        call: Call<Capability>,
    ) -> bool {
        if call.capability.info().kind() != exact_engine_api::Kind::OneShot {
            let why = "A source of dataActor answers only one-shot calls";
            engine.deliver(&call.capability, failed(why));
            return true;
        }
        let progressed = self.reconcile(engine);
        if self.worker.is_none() {
            self.worker = Some(Worker::new(engine.navigation_epoch()));
        }
        self.start(app);
        let worker = self.worker.as_mut().unwrap();
        let cap = call.capability.clone();
        if worker.jobs.send(Job::Call(call)).is_err() {
            engine.deliver(&cap, failed("dataActor worker closed"));
            self.close(engine);
            return true;
        }
        worker.pending.insert(
            cap.ticket(),
            Pending {
                cap,
                reader: None,
                sequence: 0,
            },
        );
        progressed
    }

    /// Start the worker once a call waits and the host has a network.
    fn start(&mut self, app: &IbexAppCarrier) {
        let host = &self.host;
        let (Some(http), Some(worker)) = (&host.http, &mut self.worker) else {
            return;
        };
        worker.start(host, |worker, (asked, answers)| {
            work::spawn(host, http, app, worker, asked, answers)
        });
    }

    pub fn install_http(&mut self, http: Sender<()>, app: Option<&IbexAppCarrier>) {
        self.host.http = Some(http);
        if let Some(app) = app {
            self.start(app);
        }
    }

    /// Whether the worker posted something since the last time.
    pub fn take_posted(&self) -> bool {
        self.host.posted.swap(false, Ordering::AcqRel)
    }

    fn close(&mut self, engine: &mut CoreEngine) {
        if let Some(mut worker) = self.worker.take() {
            for pending in std::mem::take(&mut worker.pending).into_values() {
                engine.deliver(&pending.cap, failed("dataActor worker closed"));
            }
        }
    }

    // Disconnect the old queue before retrying. A queued value cannot enter the new session.
    fn reset(&mut self, engine: &mut CoreEngine) -> bool {
        let Some(worker) = self
            .worker
            .as_mut()
            .filter(|w| w.epoch != engine.navigation_epoch())
        else {
            return false;
        };
        worker.epoch = engine.navigation_epoch();
        worker.scope.end();
        worker.scope = Arc::default();
        let (tx, rx) = mpsc::channel();
        worker.events = rx;
        let pending = std::mem::take(&mut worker.pending);
        if worker
            .jobs
            .send(Job::Reset(worker.scope.clone(), tx))
            .is_err()
        {
            self.worker = None;
        }
        for Pending { cap, .. } in pending.into_values() {
            if !engine.retry_actor_read(&cap) {
                engine.deliver(&cap, failed("[js:retired]"));
            }
        }
        true
    }

    // A reply can revoke a reader and release another call in the same turn.
    pub fn reconcile(&mut self, engine: &mut CoreEngine) -> bool {
        if self.reset(engine) {
            return true;
        }
        let Some(worker) = &mut self.worker else {
            return false;
        };
        let mut disconnected = false;
        worker.pending.retain(|_, p| {
            if engine.accepts_reply(&p.cap) {
                return true;
            }
            if let Some(reader) = p.reader.take() {
                disconnected |= worker.jobs.send(Job::Pull(reader, true)).is_err();
            }
            false
        });
        if disconnected {
            self.close(engine);
        }
        disconnected
    }

    pub fn drain(&mut self, engine: &mut CoreEngine) {
        if self.reconcile(engine) {
            return;
        }
        let Some(worker) = &mut self.worker else {
            return;
        };
        let batch = match worker.events.try_recv() {
            Ok(batch) => batch,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.close(engine);
                return;
            }
        };
        // Collect only what was waiting on entry. A pull can immediately post another value.
        let batches = std::iter::once(batch)
            .chain(worker.events.try_iter())
            .collect::<Vec<_>>();
        for event in batches.into_iter().flatten() {
            match event {
                Event::Answer(id, reply) => {
                    if let Some(p) = worker.pending.remove(&id) {
                        engine.deliver(&p.cap, reply);
                    }
                }
                Event::Read(id, ticket, read) => {
                    let Some(p) = worker.pending.get_mut(&id) else {
                        // Only an unseen open still needs cancellation. For a queued
                        // value the owner already cancelled the known reader above.
                        if matches!(read, ActorRead::Open)
                            && worker.jobs.send(Job::Pull(ticket, true)).is_err()
                        {
                            self.close(engine);
                            return;
                        }
                        continue;
                    };
                    let cap = &p.cap;
                    let accepted = match read {
                        ActorRead::Open => {
                            p.reader = Some(ticket.clone());
                            engine.open_actor_read(cap) == Verdict::Accepted
                        }
                        ActorRead::Value(bytes) => {
                            p.sequence += 1;
                            exact_plan::Value::from_bytes(&bytes).is_ok_and(|value| {
                                engine.publish_module_value(cap, p.sequence, value)
                                    == Verdict::Accepted
                            })
                        }
                        ActorRead::End => {
                            engine.finish_actor_read(cap);
                            worker.pending.remove(&id);
                            if worker.epoch != engine.navigation_epoch() {
                                break;
                            }
                            continue;
                        }
                    };
                    if !accepted && engine.accepts_reply(cap) {
                        engine.deliver(cap, failed("Invalid dataActor iterator result"));
                    }
                    let cancel = !accepted || !engine.accepts_reply(cap);
                    if cancel {
                        worker.pending.remove(&id);
                    }
                    if worker.epoch == engine.navigation_epoch()
                        && worker.jobs.send(Job::Pull(ticket, cancel)).is_err()
                    {
                        self.close(engine);
                        return;
                    }
                }
            }
            if worker.epoch != engine.navigation_epoch() {
                break;
            }
        }
        self.reset(engine);
    }
}

impl Session {
    /// Give the module of `dataActor` its WebSockets. Call this before
    /// [`Session::install_app_http`], which starts the worker.
    pub fn install_actor_sockets(&mut self, sockets: ActorSockets) {
        if let Some(actor) = &mut self.data_actor {
            actor.host.sockets = Some(Arc::new(sockets));
        }
    }
}

#[cfg(test)]
mod tests;

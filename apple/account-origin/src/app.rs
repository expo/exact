//! One serial bytecode worker per login. Retiring a login drops its reply queue
//! immediately, even if the worker is still finishing its last call.
use crate::carrier::{Completion, Inbox};
#[cfg(test)]
use crate::host::tests::kept_secrets;
#[cfg(all(exact_app_secrets, not(test)))]
use exact_apple_session::kept_secrets;
use exact_auth_door::{AccountEngine, DoorCapability};
use exact_engine_api::{Call, CallFailure, CallFailureKind, Engine, Reply};
use exact_js_ibex::IbexAppCarrier;
use exact_plan::Plan;
use std::sync::{mpsc, Arc, Weak};

#[cfg(feature = "account-actor")]
mod actor;
#[cfg(feature = "account-sockets")]
pub(crate) mod sockets;
#[cfg(feature = "account-actor")]
use exact_js_ibex::actor::{ActorInstance, ActorTicket};

type Scope = (u64, u64);

pub(crate) struct App {
    plan: Arc<Plan>,
    script: Arc<Vec<u8>>,
    live: Option<Worker>,
    #[cfg(feature = "account-actor")]
    sources: Vec<String>,
    #[cfg(feature = "account-actor")]
    epoch: u64,
}

struct Worker {
    scope: Scope,
    // A callback may briefly hold the sender. Only this worker owns the login.
    #[cfg(feature = "account-sockets")]
    _login: Arc<()>,
    inbox: Arc<Inbox>,
    #[cfg(not(feature = "account-actor"))]
    sender: mpsc::Sender<Work>,
    #[cfg(feature = "account-actor")]
    sender: Arc<mpsc::Sender<Work>>,
    #[cfg(feature = "account-actor")]
    readers: Vec<(DoorCapability, ActorTicket)>,
}

enum Work {
    Call(Job),
    #[cfg(feature = "account-actor")]
    Reset,
    #[cfg(feature = "account-actor")]
    Fetched(exact_js_ibex::actor::http::FetchReply, ActorInstance),
    #[cfg(feature = "account-actor")]
    Pull(ActorTicket, bool),
    #[cfg(feature = "account-actor")]
    Timer,
    #[cfg(feature = "account-sockets")]
    Socket(
        ActorInstance,
        u64,
        exact_js_ibex::actor::sockets::SocketEvent,
    ),
}

struct Job {
    reply: Weak<Inbox>,
    #[cfg(feature = "account-actor")]
    sequence: u64,
    #[cfg(feature = "account-actor")]
    reader: Option<Arc<()>>,
    call: Option<Call<DoorCapability>>,
    #[cfg(feature = "account-files")]
    files: Option<crate::files::Partition>,
}

impl Job {
    fn queue(&self) -> Option<Arc<Inbox>> {
        let queue = self.reply.upgrade()?;
        // The first value settles the call. Later updates wake the host only as they arrive.
        #[cfg(feature = "account-actor")]
        if self.sequence != 0 {
            queue.owe();
        }
        Some(queue)
    }

    fn finish(mut self, reply: Reply) {
        if let Some(queue) = self.queue() {
            queue.push(Completion::Called(
                self.call.take().unwrap().capability,
                reply,
            ));
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        if let Some(call) = self.call.take() {
            let Some(queue) = self.queue() else { return };
            queue.push(Completion::Called(
                call.capability,
                failure("app worker stopped"),
            ));
        }
    }
}

pub(super) fn failure(why: &str) -> Reply {
    Reply::Called(Err(CallFailure::new(
        CallFailureKind::Unavailable,
        why.to_owned(),
    )))
}

impl App {
    pub fn new(
        envelope: &[u8],
        script: Vec<u8>,
        #[cfg(feature = "account-actor")] sources: Vec<String>,
    ) -> Result<Self, String> {
        Ok(Self {
            plan: Arc::new(AccountEngine::running_plan(envelope)?),
            script: Arc::new(script),
            live: None,
            #[cfg(feature = "account-actor")]
            sources,
            #[cfg(feature = "account-actor")]
            epoch: 0,
        })
    }

    #[cfg(feature = "account-actor")]
    pub fn reset(&mut self, epoch: u64) {
        if self.epoch != epoch && !self.sources.is_empty() {
            if let Some(worker) = &self.live {
                let _ = worker.sender.send(Work::Reset);
            }
            self.epoch = epoch;
        }
    }

    #[cfg(feature = "account-actor")]
    pub fn cancel_left(&mut self, mut accepts: impl FnMut(&DoorCapability) -> bool) {
        if let Some(worker) = &mut self.live {
            worker.readers.retain(|(cap, ticket)| {
                if accepts(cap) {
                    return true;
                }
                let _ = worker.sender.send(Work::Pull(ticket.clone(), false));
                false
            });
        }
    }

    #[cfg(feature = "account-actor")]
    pub fn reader(
        &mut self,
        cap: &DoorCapability,
        ticket: ActorTicket,
        opens: bool,
    ) -> impl FnOnce(bool) + use<> {
        let worker = self.live.as_mut().unwrap();
        if opens {
            worker.readers.push((cap.clone(), ticket.clone()));
        }
        let sender = Arc::downgrade(&worker.sender);
        move |more| {
            if let Some(sender) = sender.upgrade() {
                let _ = sender.send(Work::Pull(ticket, more));
            }
        }
    }

    pub fn follow(&mut self, scope: Scope) {
        if self
            .live
            .as_ref()
            .is_some_and(|worker| worker.scope != scope)
        {
            self.live = None;
        }
    }

    pub fn inbox(&self) -> Option<&Inbox> {
        self.live.as_ref().map(|worker| &*worker.inbox)
    }

    pub fn ask(
        &mut self,
        scope: Scope,
        call: Call<DoorCapability>,
        host: &Arc<Inbox>,
        #[cfg(feature = "account-files")] files: Option<crate::files::Partition>,
    ) {
        if scope != (call.capability.generation(), call.capability.login()) {
            return;
        }
        #[cfg(feature = "account-actor")]
        let call = {
            let mut call = call;
            if self.sources.contains(&call.source) {
                call.capability.bind_actor(&call.source);
                if let Some(retired) = call.capability.retired_actor(self.epoch) {
                    host.owe();
                    host.push(Completion::Called(call.capability, retired));
                    return;
                }
            }
            call
        };
        let worker = self.live.get_or_insert_with(|| {
            let host = Arc::clone(host);
            let inbox = Inbox::new(Arc::new(move || host.wake()));
            let (sender, receiver) = mpsc::channel::<Work>();
            #[cfg(feature = "account-actor")]
            let sender = Arc::new(sender);
            #[cfg(feature = "account-actor")]
            let worker = Arc::downgrade(&sender);
            #[cfg(feature = "account-sockets")]
            let login = Arc::new(());
            #[cfg(feature = "account-sockets")]
            let sockets = sockets::Connections::new(Arc::downgrade(&login));
            let (plan, script) = (self.plan.clone(), self.script.clone());
            let _ = std::thread::Builder::new().spawn(move || {
                let carrier = IbexAppCarrier::from_plan(
                    (*plan).clone(),
                    (*script).clone(),
                    Default::default(),
                );
                #[cfg(any(exact_app_secrets, test))]
                let carrier = carrier.and_then(kept_secrets::install);
                #[cfg(feature = "account-actor")]
                let carrier = carrier.and_then(actor::install);
                let mut carrier = carrier;
                #[cfg(feature = "account-actor")]
                let mut actor = actor::Actor::default();
                #[cfg(feature = "account-sockets")]
                {
                    actor.sockets = sockets;
                }
                loop {
                    #[cfg(feature = "account-actor")]
                    let work = actor.next(&receiver);
                    #[cfg(not(feature = "account-actor"))]
                    let work = receiver.recv().ok();
                    let Some(work) = work else { break };
                    #[cfg(feature = "account-actor")]
                    if worker.strong_count() == 0 {
                        break;
                    }
                    let job = match work {
                        Work::Call(job) => job,
                        #[cfg(feature = "account-actor")]
                        event => {
                            actor.turn(event, &worker);
                            continue;
                        }
                    };
                    if job.reply.strong_count() == 0 {
                        break;
                    }
                    let call = job.call.as_ref().unwrap();
                    let kind = AccountEngine::info(call.capability.engine()).kind();
                    let reply = match &mut carrier {
                        #[cfg(feature = "account-actor")]
                        Ok(runtime) if call.capability.is_actor() => {
                            actor.start(runtime, job, &worker);
                            continue;
                        }
                        #[cfg(feature = "account-files")]
                        Ok(runtime) => crate::files::call(runtime, call, kind, job.files.as_ref()),
                        #[cfg(not(feature = "account-files"))]
                        Ok(runtime) => runtime.answer(call, kind),
                        Err(why) => failure(why),
                    };
                    job.finish(reply);
                }
            });
            Worker {
                scope,
                #[cfg(feature = "account-sockets")]
                _login: login,
                inbox,
                sender,
                #[cfg(feature = "account-actor")]
                readers: Vec::new(),
            }
        });
        worker.inbox.owe();
        let _ = worker.sender.send(Work::Call(Job {
            reply: Arc::downgrade(&worker.inbox),
            #[cfg(feature = "account-actor")]
            sequence: 0,
            #[cfg(feature = "account-actor")]
            reader: None,
            call: Some(call),
            #[cfg(feature = "account-files")]
            files,
        }));
    }
}

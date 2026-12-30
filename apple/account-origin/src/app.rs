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
    inbox: Arc<Inbox>,
    sender: mpsc::Sender<Work>,
}

enum Work {
    Call(Job),
    #[cfg(feature = "account-actor")]
    Reset,
}

struct Job {
    reply: Weak<Inbox>,
    call: Option<Call<DoorCapability>>,
    #[cfg(feature = "account-files")]
    files: Option<crate::files::Partition>,
}

impl Drop for Job {
    fn drop(&mut self) {
        if let (Some(queue), Some(call)) = (self.reply.upgrade(), self.call.take()) {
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
            let (plan, script) = (self.plan.clone(), self.script.clone());
            let _ = std::thread::Builder::new().spawn(move || {
                let carrier = IbexAppCarrier::from_plan(
                    (*plan).clone(),
                    (*script).clone(),
                    Default::default(),
                );
                #[cfg(any(exact_app_secrets, test))]
                let carrier = carrier.and_then(kept_secrets::install);
                let mut carrier = carrier;
                #[cfg(feature = "account-actor")]
                let mut actor = None;
                for work in receiver {
                    let mut job = match work {
                        Work::Call(job) => job,
                        #[cfg(feature = "account-actor")]
                        Work::Reset => {
                            actor = None;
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
                            actor_call(&mut actor, runtime, scope.1, call)
                        }
                        #[cfg(feature = "account-files")]
                        Ok(runtime) => crate::files::call(runtime, call, kind, job.files.as_ref()),
                        #[cfg(not(feature = "account-files"))]
                        Ok(runtime) => runtime.answer(call, kind),
                        Err(why) => failure(why),
                    };
                    if let Some(queue) = job.reply.upgrade() {
                        queue.push(Completion::Called(
                            job.call.take().unwrap().capability,
                            reply,
                        ));
                    }
                }
            });
            Worker {
                scope,
                inbox,
                sender,
            }
        });
        worker.inbox.owe();
        let _ = worker.sender.send(Work::Call(Job {
            reply: Arc::downgrade(&worker.inbox),
            call: Some(call),
            #[cfg(feature = "account-files")]
            files,
        }));
    }
}

#[cfg(feature = "account-actor")]
fn actor_call(
    actor: &mut Option<exact_js_ibex::IbexActorRuntime>,
    carrier: &IbexAppCarrier,
    login: u64,
    call: &Call<DoorCapability>,
) -> Reply {
    use exact_js_api::ExecutionMode;
    use exact_js_ibex::IbexActorRuntime;
    let vm = match actor {
        Some(vm) => vm,
        None => {
            match IbexActorRuntime::new(Default::default(), login, ExecutionMode::StatefulActor, [])
            {
                Ok(vm) => actor.insert(vm),
                Err(error) => return Reply::Called(Err(error.to_call_failure(&call.source))),
            }
        }
    };
    if let Err(error) = vm.start_local_call(&vm.instance(), carrier, &call.source, &call.args) {
        return Reply::Called(Err(error.to_call_failure(&call.source)));
    }
    // The account worker has no event loop. Never leave an unanswered ticket in the realm.
    if vm.next_timer_ms().is_none() && vm.take_requests().is_empty() && vm.take_sockets().is_empty()
    {
        if let Some((_, reply)) = vm.take_replies().pop() {
            // Ibex answers a promise with no remaining work with a tagged failure.
            let unsettled = matches!(&reply, Reply::Called(Err(error))
                if error.message.starts_with("[js:unsettled-microtask]"));
            if !unsettled {
                return reply;
            }
        }
    }
    *actor = None;
    failure(
        "An account dataActor must return one result without waiting for a host operation or timer",
    )
}

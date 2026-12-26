//! The session actor of `app.ts` (LLP 1192 D1) in a test. It keeps its module between calls, on
//! the thread that also runs the other functions, so one of those keeps it waiting as on a
//! device. A request belongs to the actor and outlives the call that made it.
use super::{failed, HttpRequest, HttpTransport, Local, Reply, Step, Transport};
use exact_engine_api::Kind;
use exact_js_api::{EngineConfig, ExecutionMode};
use exact_js_ibex::actor::http::{Fetch, FetchReply};
use exact_js_ibex::{carrier::HostlessCarrier, IbexActorRuntime};
use std::collections::BTreeMap;
use std::sync::mpsc::{channel, Receiver, SyncSender};
use std::sync::Arc;

pub(super) enum Input {
    Call {
        key: u64,
        kind: Kind,
        source: String,
        args: Vec<u8>,
    },
    Fetched(FetchReply),
    /// Forget the module, and fail the calls that wait.
    Reset,
}

/// What one input led to.
#[derive(Default)]
pub(super) struct Turn {
    /// The answers, by the keys of their calls.
    pub replies: Vec<(u64, Reply)>,
    pub fetch: Option<Fetch>,
    /// Errors that belong to no call.
    pub faults: Vec<String>,
    /// The module is gone, and with it every request.
    pub ended: bool,
}

pub(super) struct Actor {
    vm: IbexActorRuntime,
    /// The key of each call that waits, by its ticket.
    calls: BTreeMap<u64, u64>,
}

impl Actor {
    pub fn new() -> Result<Self, String> {
        let config = EngineConfig::default();
        let vm = IbexActorRuntime::new(config, 0, ExecutionMode::StatefulActor, []);
        let mut vm = vm.map_err(|e| e.to_string())?;
        vm.enable_http();
        Ok(Self {
            vm,
            calls: BTreeMap::new(),
        })
    }

    /// `local` answers a module operation at once.
    pub fn run(&mut self, app: &HostlessCarrier, input: Input, local: Option<&Local>) -> Turn {
        let mut turn = Turn::default();
        let instance = self.vm.instance();
        match input {
            Input::Call {
                key, kind, source, ..
            } if kind != Kind::OneShot && app.sends_http() => {
                let why = "Use a one-shot call for actor HTTP";
                turn.replies.push((key, failed(&source, why)));
            }
            Input::Call {
                key, source, args, ..
            } => match (self.vm).start_local_call(&instance, app.app(), &source, &args) {
                Ok(ticket) => drop(self.calls.insert(ticket.id, key)),
                Err(fault) => {
                    let reply = Reply::Called(Err(fault.to_call_failure(&source)));
                    turn.replies.push((key, reply));
                }
            },
            Input::Fetched(reply) => self.vm.complete_fetch(reply),
            Input::Reset => self.vm.retire(),
        }
        loop {
            let requests = self.vm.take_requests();
            if requests.is_empty() {
                break;
            }
            for (operation, request) in requests {
                let answer = local.expect("the plan declares each operation")(request);
                self.vm.complete_reply(&operation, answer);
            }
        }
        turn.fetch = self.vm.take_fetch();
        turn.ended = self.vm.instance() != instance;
        let answered = self.vm.take_replies().into_iter();
        let answered = answered.filter_map(|(t, reply)| Some((self.calls.remove(&t.id)?, reply)));
        turn.replies.extend(answered);
        let faults = self.vm.take_diagnostics().into_iter();
        turn.faults = faults.map(|(_, fault)| fault.to_string()).collect();
        turn
    }
}

/// A request of the actor on its own thread, which follows redirects and checks grants.
pub(super) struct Exchange(Receiver<Step>);

impl Exchange {
    pub fn start(fetch: Fetch) -> Result<Self, String> {
        let (step, steps) = channel();
        let run = move || {
            let transport: Arc<dyn HttpTransport> = Arc::new(Transport(step.clone()));
            let _ = step.send(Step::Fetched(fetch.send(transport)));
        };
        std::thread::Builder::new()
            .name("exact-test-fetch".into())
            .spawn(run)
            .map_err(|why| format!("send a request of app.ts: {why}"))?;
        Ok(Self(steps))
    }

    /// The next request to answer, or what the actor gets.
    pub fn next(&self) -> Result<(HttpRequest, SyncSender<Reply>), Option<FetchReply>> {
        loop {
            match self.0.recv() {
                Ok(Step::Requested(request, reply)) => return Ok((request, reply)),
                Ok(Step::Fetched(reply)) => return Err(Some(reply)),
                Ok(_) => {}
                Err(_) => return Err(None),
            }
        }
    }
}

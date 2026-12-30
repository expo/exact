//! Run app.ts beside the packages that it calls, on one thread per window (LLP 1231.000 D29).
//! A call of app.ts can wait for a package while the thread runs other calls.
use super::{arrays::Typed, Gate};
use crate::{
    answer::{Mail, Mailbox},
    worker::QUEUE_CAPACITY,
    Answer,
};
use exact_engine_api::Reply;
use exact_js_ibex::{
    carrier::{
        arrays::{framed, split},
        LocalCall,
    },
    IbexAppCarrier,
};
use exact_module_schema::local::provider_interface;
use exact_plan::{Plan, Value};
use std::{
    collections::BTreeMap,
    sync::{mpsc, Arc, Mutex},
    thread,
    time::Duration,
};

/// The keys of the engine count up from zero. A package's answer to app.ts has one with this bit.
const FROM_SCRIPT: u64 = 1 << 63;

enum Message {
    Call(String, Vec<u8>, Answer),
    /// A package has answered.
    Replied,
    Cancelled(u64),
    Closed,
}

/// The calls that the engine still waits for, each with what it has asked of packages.
type Live = BTreeMap<u64, Vec<u64>>;

pub(super) struct Script {
    send: mpsc::Sender<Message>,
    live: Arc<Mutex<Live>>,
    gate: Arc<Gate>,
}

impl Script {
    pub fn open(plan: Plan, module: Vec<u8>, gate: Arc<Gate>) -> Result<Self, String> {
        Self::open_inner(plan, module, gate, |plan, module| {
            IbexAppCarrier::from_plan(plan, module, Default::default())
        })
    }

    #[cfg(all(target_os = "linux", feature = "app-code-direct"))]
    pub fn open_with_libraries(
        plan: Plan,
        module: Vec<u8>,
        gate: Arc<Gate>,
        libraries: Vec<exact_library_session::Library>,
    ) -> Result<Self, String> {
        Self::open_inner(plan, module, gate, move |plan, module| {
            let app = IbexAppCarrier::from_plan(plan, module, Default::default())?;
            if libraries.is_empty() {
                Ok(app)
            } else {
                app.with_direct_libraries(libraries)
            }
        })
    }

    fn open_inner(
        plan: Plan,
        module: Vec<u8>,
        gate: Arc<Gate>,
        open: impl FnOnce(Plan, Vec<u8>) -> Result<IbexAppCarrier, String> + Send + 'static,
    ) -> Result<Self, String> {
        let (send, messages) = mpsc::channel();
        let (ready, started) = mpsc::sync_channel(1);
        let live = Arc::<Mutex<Live>>::default();
        let (calls, wake, packages) = (live.clone(), send.clone(), gate.clone());
        thread::Builder::new()
            .name("exact-app".into())
            .spawn(move || {
                let opened = open(plan, module);
                let _ = ready.send(opened.as_ref().map(|_| ()).map_err(Clone::clone));
                let Ok(app) = opened.map(IbexAppCarrier::with_local_arrays) else {
                    return;
                };
                let replies = Arc::<Mailbox>::default();
                replies.wake_with(Box::new(move || {
                    let _ = wake.send(Message::Replied);
                }));
                let running = Running {
                    app,
                    gate: packages,
                    replies,
                    live: calls,
                    requests: 0,
                    waiting: BTreeMap::new(),
                    calls: BTreeMap::new(),
                };
                running.serve(&messages);
            })
            .map_err(|e| e.to_string())?;
        started
            .recv()
            .map_err(|_| "The app.ts worker stopped before startup")??;
        Ok(Self { send, live, gate })
    }

    pub fn call(&self, source: &str, args: &[Value], answer: Answer) {
        let mut live = self.live.lock().unwrap();
        if live.len() < QUEUE_CAPACITY {
            live.insert(answer.key(), Vec::new());
            let args = Value::List(args.to_vec().into()).to_bytes();
            // A thread that has ended drops the answer, which fails the call.
            let _ = self.send.send(Message::Call(source.into(), args, answer));
            return;
        }
        drop(live);
        answer.give(Err("The application worker is busy".into()));
    }

    /// The thread can be running the call, or another one, so the packages hear of it from here.
    pub fn cancel(&self, key: u64) {
        let asked = self.live.lock().unwrap().remove(&key);
        if let Some(asked) = asked {
            asked
                .into_iter()
                .for_each(|package| self.gate.cancel(package));
            let _ = self.send.send(Message::Cancelled(key));
        }
    }
}

impl Drop for Script {
    fn drop(&mut self) {
        self.live.lock().unwrap().clear();
        let _ = self.send.send(Message::Closed);
    }
}

struct Running {
    app: IbexAppCarrier,
    gate: Arc<Gate>,
    replies: Arc<Mailbox>,
    live: Arc<Mutex<Live>>,
    requests: u64,
    calls: BTreeMap<u64, (Answer, LocalCall)>,
    /// What each package call answers.
    waiting: BTreeMap<u64, Waiting>,
}

struct Waiting {
    call: u64,
    request: u64,
    /// The operation, if its arguments and its reply have arrays beside them.
    typed: Option<Typed>,
}

impl Running {
    fn serve(mut self, messages: &mpsc::Receiver<Message>) {
        while let Some(message) = crate::idle::after_turn(messages, Duration::from_secs(1), || {
            self.app.release_idle_vm();
        }) {
            match message {
                Message::Call(source, args, answer) => {
                    if !self.live.lock().unwrap().contains_key(&answer.key()) {
                        answer.discard();
                        continue;
                    }
                    let call = self.app.start_local_call(&source, &args);
                    let activated = answer.activated;
                    self.advance(answer, call, activated);
                }
                Message::Replied => self.resume(),
                Message::Cancelled(key) => {
                    if let Some((answer, _)) = self.calls.remove(&key) {
                        answer.discard();
                    }
                    self.waiting.retain(|_, waiting| waiting.call != key);
                }
                Message::Closed => {
                    let calls = self.calls.into_values();
                    return calls.for_each(|(answer, _)| answer.discard());
                }
            }
        }
    }

    fn resume(&mut self) {
        for mail in self.replies.take(true) {
            let Mail::Called(package, result) = mail else {
                continue;
            };
            let Some(waiting) = self.waiting.remove(&package) else {
                continue;
            };
            // The function can have answered without waiting for this package.
            let Some((answer, mut call)) = self.calls.remove(&waiting.call) else {
                continue;
            };
            let result = match waiting.typed {
                Some(typed) => result.and_then(|value| typed.reply(&value).map_err(refused)),
                None => result,
            };
            match call.complete_reply(waiting.request, result) {
                Ok(()) => self.advance(answer, call, false),
                Err(e) => self.finish(answer, Reply::Called(Err(refused(e)))),
            }
        }
    }

    /// Give the function's value, or send what it asks of packages. A press reaches the calls
    /// that the function makes before it first waits.
    fn advance(&mut self, answer: Answer, mut call: LocalCall, activated: bool) {
        if let Some(reply) = call.take_reply() {
            return self.finish(answer, reply);
        }
        let key = answer.key();
        for request in call.take_requests() {
            self.requests += 1;
            let package = FROM_SCRIPT | self.requests;
            let mut reply = Answer::to(package, self.replies.clone());
            reply.activated = activated;
            let interface = provider_interface(&request.package);
            let export = self.gate.exports.values().find(|export| {
                export.package == interface && export.operation == request.operation
            });
            let typed = export
                .filter(|_| framed(&request.args))
                .and_then(|export| export.declared.clone())
                .map(|schema| Typed {
                    schema,
                    operation: request.operation,
                });
            let args = match &typed {
                Some(typed) => typed
                    .arguments(&request.args)
                    .map(|args| (Vec::new(), args)),
                None => split(&request.args).and_then(|(given, args)| {
                    let args = Value::from_bytes(args).map_err(|e| e.to_string())?;
                    Ok((given.into_iter().map(<[u8]>::to_vec).collect(), args))
                }),
            };
            let waiting = Waiting {
                call: key,
                request: request.id,
                typed,
            };
            self.waiting.insert(package, waiting);
            let (given, args) = match args {
                Ok((given, Value::List(args))) => (given, args),
                Ok(_) => {
                    reply.give(Err("Expected a module argument list".into()));
                    continue;
                }
                Err(e) => {
                    reply.give(Err(e));
                    continue;
                }
            };
            // The lock stays until the package has the request: a cancellation finds it, or comes
            // first and stops it.
            let mut live = self.live.lock().unwrap();
            let Some(asked) = live.get_mut(&key) else {
                reply.discard();
                break;
            };
            asked.push(package);
            let admitted = self.gate.admit(export, &args, given, reply);
            drop(live);
            if let Some((package, job)) = admitted {
                self.gate.dispatch(package, job);
            }
        }
        self.calls.insert(key, (answer, call));
    }

    fn finish(&mut self, answer: Answer, reply: Reply) {
        if self.live.lock().unwrap().remove(&answer.key()).is_none() {
            return answer.discard();
        }
        if let Reply::Called(result) = reply {
            answer.complete(result);
        }
    }
}

fn refused(message: String) -> exact_engine_api::CallFailure {
    exact_engine_api::CallFailure::new(exact_engine_api::CallFailureKind::Unavailable, message)
}

#[cfg(test)]
#[path = "script/tests.rs"]
mod tests;

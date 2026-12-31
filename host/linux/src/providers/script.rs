//! Run app.ts beside the packages that it calls, on one thread per window (LLP 1231.000 D29).
//! A call of app.ts can wait for a package while the thread runs other calls.
use super::Gate;
#[cfg(all(feature = "data-actor", feature = "services"))]
use crate::worker::{Owner, Requests};
use crate::{
    answer::{Mail, Read},
    worker::QUEUE_CAPACITY,
    Answer,
};
use exact_engine_api::{Call, CallFailure, Kind, Reply};
use exact_js_ibex::{carrier::LocalCall, IbexAppCarrier};
use exact_plan::{Plan, Value};
#[cfg(all(feature = "data-actor", feature = "services"))]
use std::sync::Weak;
use std::{
    collections::BTreeMap,
    sync::{mpsc, Arc, Mutex},
    thread,
    time::Duration,
};

mod packages;
pub(crate) use packages::Packages;
use packages::Replied;
#[cfg(all(feature = "data-actor", feature = "services"))]
pub(crate) use packages::FROM_ACTOR;
use packages::FROM_SCRIPT;

enum Message {
    Call(String, Vec<u8>, Answer),
    /// A package has answered.
    Replied,
    /// The page has shown the last value of this call.
    Next(u64),
    Cancelled(u64),
    Closed,
}

/// The calls that the engine still waits for, each with what it has asked of packages.
type Live = BTreeMap<u64, Vec<u64>>;

pub(super) struct Script {
    send: mpsc::Sender<Message>,
    live: Arc<Mutex<Live>>,
    gate: Arc<Gate>,
    /// The requests of `exact:http` that calls have under way.
    #[cfg(all(feature = "data-actor", feature = "services"))]
    sent: Option<Arc<Owner>>,
}

impl Script {
    pub fn open(plan: Plan, module: Vec<u8>, gate: Arc<Gate>) -> Result<Self, String> {
        Self::open_inner(
            plan,
            module,
            gate,
            Ok,
            #[cfg(all(feature = "data-actor", feature = "services"))]
            None,
        )
    }

    #[cfg(all(target_os = "linux", feature = "app-code-direct"))]
    pub fn open_with_libraries(
        plan: Plan,
        module: Vec<u8>,
        gate: Arc<Gate>,
        libraries: Vec<exact_library_session::Library>,
    ) -> Result<Self, String> {
        let lend = move |app: IbexAppCarrier| match libraries.is_empty() {
            true => Ok(app),
            false => app.with_direct_libraries(libraries),
        };
        Self::open_inner(
            plan,
            module,
            gate,
            lend,
            #[cfg(all(feature = "data-actor", feature = "services"))]
            None,
        )
    }

    /// The sources that `dataActor` does not name, which can send requests and use what `keep`
    /// gives them.
    #[cfg(all(feature = "data-actor", feature = "services"))]
    pub fn open_sending(
        plan: Plan,
        module: Vec<u8>,
        gate: Arc<Gate>,
        files: Arc<crate::app_files::AppFiles>,
        keep: impl crate::data_actor::Keep,
    ) -> Result<Self, String> {
        let sent = Arc::<Owner>::default();
        let owner = Arc::downgrade(&sent);
        let open = move |app| keep(files.connect(app, &owner)?);
        Self::open_inner(plan, module, gate, open, Some(sent))
    }

    fn open_inner(
        plan: Plan,
        module: Vec<u8>,
        gate: Arc<Gate>,
        open: impl FnOnce(IbexAppCarrier) -> Result<IbexAppCarrier, String> + Send + 'static,
        #[cfg(all(feature = "data-actor", feature = "services"))] sent: Option<Arc<Owner>>,
    ) -> Result<Self, String> {
        let (send, messages) = mpsc::channel();
        let (ready, started) = mpsc::sync_channel(1);
        let live = Arc::<Mutex<Live>>::default();
        let (calls, wake, packages) = (live.clone(), send.clone(), gate.clone());
        #[cfg(all(feature = "data-actor", feature = "services"))]
        let owner = sent.as_ref().map(Arc::downgrade);
        thread::Builder::new()
            .name("exact-app".into())
            .spawn(move || {
                let opened = IbexAppCarrier::from_plan(plan, module, Default::default());
                let opened = opened.and_then(open);
                let _ = ready.send(opened.as_ref().map(|_| ()).map_err(Clone::clone));
                let Ok(app) = opened else {
                    return;
                };
                let again = wake.clone();
                let replied = Box::new(move || drop(wake.send(Message::Replied)));
                let running = Running {
                    app: app.with_local_arrays().with_local_streams(),
                    packages: Packages::new(packages, FROM_SCRIPT, replied),
                    live: calls,
                    again,
                    calls: BTreeMap::new(),
                    #[cfg(all(feature = "data-actor", feature = "services"))]
                    sent: owner,
                };
                running.serve(&messages);
            })
            .map_err(|e| e.to_string())?;
        started
            .recv()
            .map_err(|_| "The app.ts worker stopped before startup")??;
        Ok(Self {
            send,
            live,
            gate,
            #[cfg(all(feature = "data-actor", feature = "services"))]
            sent,
        })
    }

    pub fn call(&self, source: &str, args: &[Value], answer: Answer) {
        let mut live = self.live.lock().unwrap();
        if live.len() < QUEUE_CAPACITY {
            live.insert(answer.key(), Vec::new());
            #[cfg(all(feature = "data-actor", feature = "services"))]
            if let Some(sent) = &self.sent {
                sent.issue(answer.key(), ());
            }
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
        #[cfg(all(feature = "data-actor", feature = "services"))]
        if let Some(sent) = &self.sent {
            sent.finish(std::iter::once(key));
        }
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
    packages: Packages,
    live: Arc<Mutex<Live>>,
    calls: BTreeMap<u64, (Answer, LocalCall)>,
    /// Comes back to a value of a function after the messages that already wait.
    again: mpsc::Sender<Message>,
    /// The window's end of the requests of `exact:http`, if the program links their client.
    #[cfg(all(feature = "data-actor", feature = "services"))]
    sent: Option<Weak<Owner>>,
}

impl Running {
    /// Say which call sends what the module sends next.
    fn enter(&self, _key: u64) {
        #[cfg(all(feature = "data-actor", feature = "services"))]
        if let Some(sent) = &self.sent {
            Owner::enter(sent, _key);
        }
    }

    /// Only a call for a mutation that an action sends can send requests and change secrets.
    fn start(&self, source: String, args: Vec<u8>, target: Option<(String, Kind)>) -> LocalCall {
        let Some((target, kind)) = target else {
            return self.app.start_local_call(&source, &args);
        };
        let call = Call {
            capability: (),
            target,
            source,
            args,
        };
        self.app.start_local_answer(&call, kind)
    }

    fn serve(mut self, messages: &mpsc::Receiver<Message>) {
        while let Some(message) = crate::idle::after_turn(messages, Duration::from_secs(1), || {
            self.app.release_idle_vm();
        }) {
            match message {
                Message::Call(source, args, mut answer) => {
                    if !self.live.lock().unwrap().contains_key(&answer.key()) {
                        answer.discard();
                        continue;
                    }
                    self.enter(answer.key());
                    let call = self.start(source, args, answer.target.take());
                    let activated = answer.activated;
                    self.advance(answer, call, activated);
                }
                Message::Replied => {
                    for reply in self.packages.replied() {
                        self.complete(reply);
                    }
                }
                Message::Next(key) => {
                    if let Some((answer, mut call)) = self.calls.remove(&key) {
                        self.enter(key);
                        call.pull();
                        self.advance(answer, call, false);
                    }
                }
                Message::Cancelled(key) => {
                    if let Some((answer, _)) = self.calls.remove(&key) {
                        answer.discard();
                    }
                    self.packages.forget(key);
                }
                Message::Closed => {
                    let calls = self.calls.into_values();
                    return calls.for_each(|(answer, _)| answer.discard());
                }
            }
        }
    }

    /// Give a function the reply to one of its requests.
    fn complete(&mut self, reply: Replied) {
        // The function can have answered without waiting for it.
        let Some((answer, mut call)) = self.calls.remove(&reply.call) else {
            return;
        };
        self.enter(reply.call);
        match call.complete_reply(reply.request, reply.result) {
            Ok(()) => self.advance(answer, call, false),
            Err(e) => self.finish(answer, Reply::Called(Err(refused(e)))),
        }
    }

    /// Give the function's value, or send what it asks of packages. A press reaches the calls
    /// that the function makes before it first waits.
    fn advance(&mut self, answer: Answer, mut call: LocalCall, activated: bool) {
        if let Some(reply) = call.take_reply() {
            return self.finish(answer, reply);
        }
        let key = answer.key();
        if let Some((sequence, value)) = call.take_value() {
            let again = self.again.clone();
            let next = Box::new(move || drop(again.send(Message::Next(key))));
            let read = Read {
                sequence,
                value,
                next,
            };
            answer.mailbox().put(Mail::Read(key, read));
        }
        let live = &self.live;
        let window = Arc::downgrade(answer.mailbox());
        self.packages.ask(
            key,
            call.take_requests(),
            activated,
            &window,
            |package, send| {
                let mut live = live.lock().unwrap();
                let Some(asked) = live.get_mut(&key) else {
                    return false;
                };
                asked.push(package);
                send();
                true
            },
        );
        self.calls.insert(key, (answer, call));
    }

    fn finish(&mut self, answer: Answer, reply: Reply) {
        // A function can answer before it has read a stream to its end.
        self.packages.forget(answer.key());
        #[cfg(all(feature = "data-actor", feature = "services"))]
        if let Some(sent) = self.sent.as_ref().and_then(Weak::upgrade) {
            sent.finish(std::iter::once(answer.key()));
        }
        if self.live.lock().unwrap().remove(&answer.key()).is_none() {
            return answer.discard();
        }
        if let Reply::Called(result) = reply {
            answer.complete(result);
        }
    }
}

fn refused(message: String) -> CallFailure {
    CallFailure::new(exact_engine_api::CallFailureKind::Unavailable, message)
}

#[cfg(test)]
#[path = "script/tests.rs"]
mod tests;
